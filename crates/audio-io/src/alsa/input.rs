//! The thread that reads MIDI, and the list of sources it keeps.

use super::ffi::{self, capability, kind, Address, Event};
use super::seq::{Port, Seq};
use super::stamps::Offsets;
use crate::clock::now_ns;
use crate::error::Error;
use crate::midi::{midi_queue, MidiEvent, MidiReceiver, MidiSender, Source, SourceId};
use crate::midi_input::{MidiInputConfig, Stamping};
use crate::schedule;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

type OnChange = Box<dyn FnMut(&[Source]) + Send>;

struct Entry {
    port: Port,
    source: Source,
}

/// Under one lock: the client itself, and what we know about the others. The audio thread never
/// comes here. The lock is not held while waiting, and holding it does no harm to the times of
/// events, which the kernel has noted already.
struct State {
    seq: Seq,
    port: u8,
    entries: Vec<Entry>,
    /// What the application does not want to hear, whether it is there or not.
    refused: Vec<SourceId>,
    /// The same by name, for those that nobody has seen yet.
    left_out: Vec<String>,
}

pub struct Input {
    state: Arc<Mutex<State>>,
    stamping: Stamping,
    wake: Arc<OwnedFd>,
    thread: Option<JoinHandle<()>>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    // What a panic left behind is still a valid list.
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Input {
    pub fn open(config: &MidiInputConfig, on_change: OnChange, kernel_time: bool) -> Result<(Self, MidiReceiver), Error> {
        let seq = Seq::open(&config.name)?;
        // Without a queue (there are 32 for the whole system) we can still note the time ourselves,
        // only less exactly: when we read an event, not when it came in.
        let clock = if kernel_time { QueueClock::start(&seq).ok() } else { None };
        let stamping = if clock.is_some() { Stamping::Kernel } else { Stamping::Arrival };
        let port = seq.create_port("in", capability::WRITE | capability::SUBSCRIBE_WRITE, clock.as_ref().map(|c| c.queue))?;
        // Before looking at who is there, so that nobody can slip in between.
        seq.connect(port, ffi::ANNOUNCE)?;
        let mut state = State { seq, port, entries: Vec::new(), refused: Vec::new(), left_out: config.left_out.clone() };
        state.look(|_| true);
        let state = Arc::new(Mutex::new(state));

        // SAFETY: takes numbers only, and gives a descriptor or -1.
        let wake = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        if wake < 0 {
            return Err(system_error("create an event descriptor", std::io::Error::last_os_error()));
        }
        // SAFETY: the descriptor is new, so nobody else owns it.
        let wake = Arc::new(unsafe { OwnedFd::from_raw_fd(wake) });
        let (sender, receiver) = midi_queue(config.capacity);
        let listener = Listener { state: Arc::clone(&state), wake: Arc::clone(&wake), sender, clock, on_change };
        let thread = std::thread::Builder::new().name("midi-input".into()).spawn(move || listener.run());
        let thread = thread.map_err(|e| system_error("start the MIDI thread", e))?;
        Ok((Self { state, stamping, wake, thread: Some(thread) }, receiver))
    }

    pub fn sources(&self) -> Vec<Source> {
        lock(&self.state).list()
    }

    pub fn set_connected(&self, id: SourceId, connected: bool) -> Result<(), Error> {
        let mut state = lock(&self.state);
        let state = &mut *state;
        let entry = state.entries.iter_mut().find(|e| e.source.id == id).ok_or(Error::Invalid("there is no such MIDI source"))?;
        if connected {
            state.seq.connect(state.port, entry.port.address)?;
        } else {
            state.seq.disconnect(state.port, entry.port.address)?;
        }
        entry.source.connected = connected;
        state.refused.retain(|refused| *refused != id);
        if connected {
            state.left_out.retain(|name| *name != entry.source.name);
        } else {
            state.refused.push(id);
        }
        Ok(())
    }

    pub fn stamping(&self) -> Stamping {
        self.stamping
    }

    pub fn is_listening(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

#[cfg(test)]
impl Input {
    pub fn address(&self) -> Address {
        let state = lock(&self.state);
        Address { client: state.seq.client(), port: state.port }
    }

    pub fn source_addresses(&self) -> Vec<Address> {
        lock(&self.state).entries.iter().map(|e| e.port.address).collect()
    }

    pub fn while_held<R>(&self, work: impl FnOnce() -> R) -> R {
        let _held = lock(&self.state);
        work()
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let one = 1u64;
        // SAFETY: writes the eight bytes an event descriptor takes, from a variable that has them.
        unsafe { libc::write(self.wake.as_raw_fd(), (&raw const one).cast(), 8) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn system_error(action: &'static str, error: std::io::Error) -> Error {
    Error::Device { action, code: error.raw_os_error().unwrap_or(0), text: error.to_string() }
}

impl State {
    fn list(&self) -> Vec<Source> {
        self.entries.iter().map(|e| e.source.clone()).collect()
    }

    /// Does what an announcement asks for. True if the list changed.
    ///
    /// Announcements and events come in one stream, in the order they happened, and the numbers of
    /// clients are used again. So the list follows the stream step by step, and each step touches
    /// only the port it is about. Looking at everybody instead would show things that are still to
    /// come in the stream, and take the events of one device for those of the next at its address.
    /// What remains: a client that comes, plays and goes before we have read any of it is known only
    /// by its number, and may be taken for the one that has the number by then.
    fn announced(&mut self, kind: u8, about: Address) -> bool {
        match kind {
            kind::CLIENT_EXIT => self.left(|address| address.client == about.client),
            kind::PORT_EXIT => self.left(|address| address == about),
            kind::PORT_START | kind::PORT_CHANGE => self.look(|address| address == about),
            // It may have another name now. Its ports tell of themselves.
            kind::CLIENT_CHANGE => {
                let known: Vec<Address> = self.entries.iter().map(|e| e.port.address).collect();
                self.look(|address| address.client == about.client && known.contains(&address))
            }
            _ => false,
        }
    }

    /// Takes out those who left. The kernel frees a number before it announces that its owner has
    /// gone, so somebody new may be there already and even be known to us: hence the look.
    fn left(&mut self, who: impl Fn(Address) -> bool) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| !who(e.port.address));
        let gone = self.entries.len() != before;
        self.look(who) || gone
    }

    /// Compares part of the list with who is there, and connects to those who are new. True if it
    /// changed.
    fn look(&mut self, concerns: impl Fn(Address) -> bool) -> bool {
        // If the system does not answer now, the next announcement brings us here again.
        let Ok(ports) = self.seq.readable_ports() else { return false };
        let mut changed = false;
        let (seq, our_port) = (&self.seq, self.port);
        self.entries.retain(|entry| {
            let stays = !concerns(entry.port.address) || ports.contains(&entry.port);
            if !stays {
                changed = true;
                // It may only have a new name, which makes it another source. Otherwise this fails,
                // as there is nothing left to disconnect.
                let _ = seq.disconnect(our_port, entry.port.address);
            }
            stays
        });
        for port in ports {
            if !concerns(port.address) || self.entries.iter().any(|e| e.port.address == port.address) {
                continue;
            }
            let id = new_id(&port, |id| self.entries.iter().any(|e| e.source.id == id));
            let name = display_name(&port);
            let wanted = !self.refused.contains(&id) && !self.left_out.contains(&name);
            let connected = wanted && self.seq.connect(self.port, port.address).is_ok();
            self.entries.push(Entry { source: Source { id, name, connected }, port });
            changed = true;
        }
        changed
    }
}

/// An id made from the names, so that it is the same after plugging the device in again and in the
/// next run of the program; the numbers ALSA gives out are not. Of several devices with the same
/// names the first free id is taken, in the order they appear.
fn new_id(port: &Port, taken: impl Fn(SourceId) -> bool) -> SourceId {
    let mut twin = 0u32;
    loop {
        // FNV-1a: small, and the same for ever, which the hasher of the standard library is not.
        let mut hash = 0x811c_9dc5u32;
        let number = [0, port.address.port];
        let parts = [port.client_name.as_bytes(), &number, port.port_name.as_bytes(), &twin.to_le_bytes()];
        for byte in parts.into_iter().flatten() {
            hash = (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
        }
        let id = SourceId(hash);
        if id != SourceId::UNLISTED && !taken(id) {
            return id;
        }
        twin += 1;
    }
}

/// Most drivers repeat the name of the device in that of its port.
fn display_name(port: &Port) -> String {
    let (client, own) = (port.client_name.trim(), port.port_name.trim());
    if own.is_empty() {
        client.into()
    } else if own.starts_with(client) {
        own.into()
    } else {
        format!("{client}: {own}")
    }
}

/// The bytes of a channel message; `None` for everything else. System exclusive is among what is
/// left out for now: it does not fit three bytes. So are clock and transport, and the 14 bit and
/// (non-)registered controllers that only programs send in one piece; devices send those as
/// plain controllers.
fn bytes(event: &Event) -> Option<[u8; 3]> {
    let seven = |value: i32| value.clamp(0, 127) as u8;
    let note = |status: u8| {
        let [channel, key, value] = event.note();
        [status | (channel & 15), key & 127, value & 127]
    };
    let (channel, number, value) = event.control();
    let channel = channel & 15;
    match event.kind {
        kind::NOTE_ON => Some(note(0x90)),
        kind::NOTE_OFF => Some(note(0x80)),
        kind::KEY_PRESSURE => Some(note(0xa0)),
        kind::CONTROLLER if number < 128 => Some([0xb0 | channel, number as u8, seven(value)]),
        kind::PROGRAM => Some([0xc0 | channel, seven(value), 0]),
        kind::CHANNEL_PRESSURE => Some([0xd0 | channel, seven(value), 0]),
        kind::PITCH_BEND => {
            let bend = (value.clamp(-8192, 8191) + 8192) as u16;
            Some([0xe0 | channel, (bend & 127) as u8, (bend >> 7) as u8])
        }
        _ => None,
    }
}

/// The queue that the kernel stamps events with. Why it does that and not we: see [`Offsets`].
struct QueueClock {
    queue: i32,
    offsets: Offsets,
    compared_ns: u64,
}

/// Often enough to notice a late tick of the queue, and not once per event of a dense stream.
const COMPARE_EVERY_NS: u64 = 500_000;

impl QueueClock {
    fn start(seq: &Seq) -> Result<Self, Error> {
        let queue = seq.start_queue()?;
        // Until the timer of the queue has ticked, its time can be off by a tick from what it is ever
        // after. So we let it run first, and take the middle one of several looks: one of them may
        // meet a late tick.
        let mut looks = [0; 5];
        for look in &mut looks {
            std::thread::sleep(Duration::from_millis(2));
            *look = seq.queue_offset(queue)?;
        }
        looks.sort_unstable();
        let now = now_ns();
        Ok(Self { queue, offsets: Offsets::new(looks[2], now), compared_ns: now })
    }

    /// The time of an event read at `arrival`, or `None` if the kernel did not stamp it.
    fn time(&mut self, seq: &Seq, event: &Event, arrival: u64) -> Option<u64> {
        if event.flags & ffi::STAMPED_REAL == 0 || i32::from(event.queue) != self.queue {
            return None;
        }
        if arrival.saturating_sub(self.compared_ns) > COMPARE_EVERY_NS {
            if let Ok(offset) = seq.queue_offset(self.queue) {
                self.offsets.note(offset, arrival);
                self.compared_ns = arrival;
            }
        }
        Some(self.offsets.time(event.time.as_ns(), arrival))
    }
}

struct Listener {
    state: Arc<Mutex<State>>,
    wake: Arc<OwnedFd>,
    sender: MidiSender,
    clock: Option<QueueClock>,
    on_change: OnChange,
}

impl Listener {
    fn run(mut self) {
        schedule::raise(schedule::MIDI);
        let mut waits = [libc::pollfd { fd: self.wake.as_raw_fd(), events: libc::POLLIN, revents: 0 }; 5];
        let count = 1 + lock(&self.state).seq.poll_descriptors(&mut waits[1..]);
        loop {
            // SAFETY: the first `count` entries hold descriptors that stay open as long as `self`.
            let ready = unsafe { libc::poll(waits.as_mut_ptr(), count as libc::nfds_t, -1) };
            if ready < 0 {
                if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                return;
            }
            let broken = waits[1..count].iter().any(|w| w.revents & (libc::POLLERR | libc::POLLNVAL | libc::POLLHUP) != 0);
            if waits[0].revents != 0 || broken {
                return;
            }
            match self.read_all() {
                Ok(Some(list)) => (self.on_change)(&list),
                Ok(None) => {}
                Err(_) => return,
            }
        }
    }

    /// Reads what is there. Gives the new list if it changed.
    fn read_all(&mut self) -> Result<Option<Vec<Source>>, i32> {
        let mut state = lock(&self.state);
        let mut changed = false;
        loop {
            match state.seq.read() {
                Ok(None) => break,
                Ok(Some(event)) if event.source.client == ffi::ANNOUNCE.client => {
                    changed |= state.announced(event.kind, event.address());
                }
                Ok(Some(event)) => {
                    let arrival = now_ns();
                    let stamped = self.clock.as_mut().and_then(|clock| clock.time(&state.seq, &event, arrival));
                    let time_ns = stamped.unwrap_or(arrival);
                    let source = match state.entries.iter().find(|e| e.port.address == event.source) {
                        Some(entry) if !entry.source.connected => continue,
                        Some(entry) => entry.source.id,
                        None => SourceId::UNLISTED,
                    };
                    if let Some(bytes) = bytes(&event) {
                        self.sender.send(MidiEvent { time_ns, source, bytes });
                    }
                }
                Err(libc::EINTR) => {}
                Err(libc::ENOSPC) => {
                    // The kernel ran out of room. How many events are lost it does not say, and there
                    // may have been announcements among them: so everybody is connected anew.
                    self.sender.count_lost(1);
                    state.entries.clear();
                    changed |= state.look(|_| true);
                }
                Err(code) => return Err(code),
            }
        }
        Ok(changed.then(|| state.list()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(client: &str, name: &str, number: u8) -> Port {
        Port { address: Address { client: 20, port: number }, client_name: client.into(), port_name: name.into() }
    }

    #[test]
    fn ids_depend_on_the_names_and_not_on_the_client_number() {
        let first = new_id(&port("Keys", "Keys MIDI 1", 0), |_| false);
        let mut elsewhere = port("Keys", "Keys MIDI 1", 0);
        elsewhere.address.client = 99;
        assert_eq!(new_id(&elsewhere, |_| false), first);
        // Written down, as saved settings will refer to it.
        assert_eq!(first, SourceId(3_409_123_681));
        assert_ne!(new_id(&port("Keys", "Keys MIDI 2", 0), |_| false), first);
        assert_ne!(new_id(&port("Keys", "Keys MIDI 1", 1), |_| false), first);
        assert_ne!(new_id(&elsewhere, |id| id == first), first, "a twin gets another one");
    }

    #[test]
    fn names_are_not_said_twice() {
        assert_eq!(display_name(&port("Keys", "Keys MIDI 1", 0)), "Keys MIDI 1");
        assert_eq!(display_name(&port("Program", "out", 0)), "Program: out");
        assert_eq!(display_name(&port("Program", "", 0)), "Program");
    }

    #[test]
    fn what_is_out_of_range_is_not_turned_into_another_message() {
        let mut event = Event { kind: kind::NOTE_ON, ..Event::default() };
        event.data[..3].copy_from_slice(&[0x73, 200, 255]);
        assert_eq!(bytes(&event), Some([0x93, 72, 127]));
        event = Event { kind: kind::CONTROLLER, ..Event::default() };
        event.data[4..8].copy_from_slice(&300u32.to_ne_bytes());
        assert_eq!(bytes(&event), None);
        event = Event { kind: kind::PITCH_BEND, ..Event::default() };
        event.data[8..].copy_from_slice(&i32::MAX.to_ne_bytes());
        assert_eq!(bytes(&event), Some([0xe0, 127, 127]));
        assert_eq!(bytes(&Event { kind: 130, ..Event::default() }), None, "system exclusive");
    }
}
