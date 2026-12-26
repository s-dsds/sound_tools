//! A client of the ALSA sequencer.

use super::ffi::{self, capability, kind, Address, Api, Event};
use super::{api, check, Params};
use crate::clock::now_ns;
use crate::error::Error;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::ptr::{null_mut, NonNull};

/// Events the kernel keeps for us until we read them (it allows 2000; it would give 200).
const KERNEL_EVENTS: usize = 1000;

pub struct Seq {
    api: &'static Api,
    handle: *mut c_void,
    client: u8,
}

// SAFETY: a client may be used from any thread, by one at a time. It is not `Sync`, so sharing it
// takes a lock.
unsafe impl Send for Seq {}

impl Drop for Seq {
    fn drop(&mut self) {
        // SAFETY: the handle is open and not used after this. Ports, connections and queues go too.
        unsafe { (self.api.snd_seq_close)(self.handle) };
    }
}

/// A port of another client that can be listened to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub address: Address,
    pub client_name: String,
    pub port_name: String,
}

fn c_string(name: &str) -> Result<CString, Error> {
    CString::new(name).map_err(|_| Error::Invalid("the name has a zero in it"))
}

/// # Safety
/// `text` is null or a string that ends in a zero.
unsafe fn owned(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: not null, and the caller promises the rest.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

impl Seq {
    pub fn open(name: &str) -> Result<Self, Error> {
        let name = c_string(name)?;
        let api = api()?;
        let mut handle = null_mut();
        // SAFETY: the name ends in a zero, and `handle` receives the client.
        check("open the MIDI sequencer", unsafe {
            (api.snd_seq_open)(&mut handle, c"default".as_ptr(), ffi::DUPLEX, ffi::NONBLOCK)
        })?;
        let mut seq = Self { api, handle, client: 0 };
        // SAFETY: the client is open.
        let client = check("ask for our client number", unsafe { (api.snd_seq_client_id)(handle) })?;
        seq.client = client as u8;
        // SAFETY: as above, and the name ends in a zero.
        check("name the MIDI client", unsafe { (api.snd_seq_set_client_name)(handle, name.as_ptr()) })?;
        // Fewer would do most of the time, so being refused is no reason to give up.
        // SAFETY: the client is open.
        unsafe { (api.snd_seq_set_client_pool_input)(handle, KERNEL_EVENTS) };
        Ok(seq)
    }

    #[cfg(test)]
    pub fn client(&self) -> u8 {
        self.client
    }

    /// Makes a port. With a queue, the kernel stamps what arrives there with that queue's time.
    pub fn create_port(&self, name: &str, capabilities: c_uint, queue: Option<c_int>) -> Result<u8, Error> {
        let name = c_string(name)?;
        let api = self.api;
        let info = Params::new(api.snd_seq_port_info_malloc, api.snd_seq_port_info_free)?;
        // SAFETY: client and description are valid, and the name outlives the calls.
        unsafe {
            (api.snd_seq_port_info_set_name)(info.pointer, name.as_ptr());
            (api.snd_seq_port_info_set_capability)(info.pointer, capabilities);
            (api.snd_seq_port_info_set_type)(info.pointer, ffi::APPLICATION);
            (api.snd_seq_port_info_set_midi_channels)(info.pointer, 16);
            if let Some(queue) = queue {
                (api.snd_seq_port_info_set_timestamping)(info.pointer, 1);
                (api.snd_seq_port_info_set_timestamp_real)(info.pointer, 1);
                (api.snd_seq_port_info_set_timestamp_queue)(info.pointer, queue);
            }
            check("create a MIDI port", (api.snd_seq_create_port)(self.handle, info.pointer))?;
            Ok((api.snd_seq_port_info_get_port)(info.pointer) as u8)
        }
    }

    /// Has our port receive what `from` sends. Being connected already is fine.
    pub fn connect(&self, port: u8, from: Address) -> Result<(), Error> {
        // SAFETY: the client is open; the rest are numbers.
        let result = unsafe { (self.api.snd_seq_connect_from)(self.handle, port.into(), from.client.into(), from.port.into()) };
        if result == -libc::EBUSY {
            return Ok(());
        }
        check("connect to the MIDI source", result).map(drop)
    }

    /// Ends that. Not being connected is fine.
    pub fn disconnect(&self, port: u8, from: Address) -> Result<(), Error> {
        // SAFETY: the client is open; the rest are numbers.
        let result = unsafe { (self.api.snd_seq_disconnect_from)(self.handle, port.into(), from.client.into(), from.port.into()) };
        if result == -libc::ENOENT {
            return Ok(());
        }
        check("disconnect from the MIDI source", result).map(drop)
    }

    /// Every port of another client that offers to be listened to, except those of the system.
    pub fn readable_ports(&self) -> Result<Vec<Port>, Error> {
        let api = self.api;
        let client = Params::new(api.snd_seq_client_info_malloc, api.snd_seq_client_info_free)?;
        let port = Params::new(api.snd_seq_port_info_malloc, api.snd_seq_port_info_free)?;
        let mut found = Vec::new();
        // SAFETY: the client and both descriptions are valid throughout. Asking for the next one
        // starts before the first (-1) and ends with an error after the last. The names are copied
        // before their description is used again.
        unsafe {
            (api.snd_seq_client_info_set_client)(client.pointer, -1);
            while (api.snd_seq_query_next_client)(self.handle, client.pointer) >= 0 {
                let number = (api.snd_seq_client_info_get_client)(client.pointer);
                if number == c_int::from(ffi::ANNOUNCE.client) || number == c_int::from(self.client) {
                    continue;
                }
                let client_name = owned((api.snd_seq_client_info_get_name)(client.pointer));
                (api.snd_seq_port_info_set_client)(port.pointer, number);
                (api.snd_seq_port_info_set_port)(port.pointer, -1);
                while (api.snd_seq_query_next_port)(self.handle, port.pointer) >= 0 {
                    if is_source((api.snd_seq_port_info_get_capability)(port.pointer)) {
                        let address = Address { client: number as u8, port: (api.snd_seq_port_info_get_port)(port.pointer) as u8 };
                        let port_name = owned((api.snd_seq_port_info_get_name)(port.pointer));
                        found.push(Port { address, client_name: client_name.clone(), port_name });
                    }
                }
            }
        }
        Ok(found)
    }

    /// The descriptors that become readable when an event comes in. Returns how many there are.
    pub fn poll_descriptors(&self, into: &mut [libc::pollfd]) -> usize {
        // SAFETY: `into` has room for as many as the call is told.
        let count = unsafe {
            (self.api.snd_seq_poll_descriptors)(self.handle, into.as_mut_ptr(), into.len() as c_uint, libc::POLLIN)
        };
        usize::try_from(count).unwrap_or(0).min(into.len())
    }

    /// The next event, or `None` if there is none now. `ENOSPC` means that the kernel had to drop
    /// some because we did not read them in time.
    pub fn read(&self) -> Result<Option<Event>, i32> {
        let mut event: *mut Event = null_mut();
        // SAFETY: `event` receives a pointer into the client's own buffer.
        let result = unsafe { (self.api.snd_seq_event_input)(self.handle, &mut event) };
        match NonNull::new(event) {
            // SAFETY: the event is valid until the next call, and copied before that.
            Some(event) if result >= 0 => Ok(Some(unsafe { event.as_ptr().read() })),
            _ if result >= 0 || result == -libc::EAGAIN => Ok(None),
            _ => Err(-result),
        }
    }

    /// Makes a queue and starts it: a clock the kernel can stamp events with.
    pub fn start_queue(&self) -> Result<c_int, Error> {
        // SAFETY: the client is open.
        let queue = check("create a MIDI queue", unsafe { (self.api.snd_seq_alloc_queue)(self.handle) })?;
        // SAFETY: as above; without an event of ours the library makes its own.
        check("start the MIDI queue", unsafe {
            (self.api.snd_seq_control_queue)(self.handle, queue, kind::QUEUE_START.into(), 0, null_mut())
        })?;
        // SAFETY: as above.
        check("start the MIDI queue", unsafe { (self.api.snd_seq_drain_output)(self.handle) })?;
        Ok(queue)
    }

    /// The time of a queue in nanoseconds.
    fn queue_time(&self, queue: c_int, status: &Params) -> Result<u64, Error> {
        // SAFETY: client and status are valid, and the time is read before the status is used again.
        unsafe {
            check("read the time of the MIDI queue", (self.api.snd_seq_get_queue_status)(self.handle, queue, status.pointer))?;
            Ok((*(self.api.snd_seq_queue_status_get_real_time)(status.pointer)).as_ns())
        }
    }

    /// What has to be added to the time of a queue to get `CLOCK_MONOTONIC`.
    pub fn queue_offset(&self, queue: c_int) -> Result<i64, Error> {
        let status = Params::new(self.api.snd_seq_queue_status_malloc, self.api.snd_seq_queue_status_free)?;
        let mut best = (u64::MAX, 0);
        for _ in 0..5 {
            let before = now_ns();
            let theirs = self.queue_time(queue, &status)?;
            let took = now_ns() - before;
            // The quickest answer pins it down best: the truth lies somewhere between question
            // and answer.
            if took < best.0 {
                best = (took, (before + took / 2) as i64 - theirs as i64);
            }
        }
        Ok(best.1)
    }

    #[cfg(test)]
    pub fn send(&self, mut event: Event) -> Result<(), Error> {
        // SAFETY: the client is open, and the event is complete and holds no pointer.
        check("send an event", unsafe { (self.api.snd_seq_event_output_direct)(self.handle, &mut event) }).map(drop)
    }
}

/// Whether a port with these capabilities can be listened to.
fn is_source(capabilities: c_uint) -> bool {
    use capability::{INACTIVE, NO_EXPORT, READ, SUBSCRIBE_READ, UMP_ENDPOINT};
    // The endpoint of a MIDI 2.0 device repeats what its other ports send: every note twice.
    capabilities & (READ | SUBSCRIBE_READ) == READ | SUBSCRIBE_READ && capabilities & (NO_EXPORT | INACTIVE | UMP_ENDPOINT) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ports_that_let_others_listen_are_sources() {
        use capability::*;
        assert!(is_source(READ | SUBSCRIBE_READ));
        assert!(is_source(READ | SUBSCRIBE_READ | WRITE | SUBSCRIBE_WRITE));
        assert!(!is_source(READ));
        assert!(!is_source(WRITE | SUBSCRIBE_WRITE));
        for unwanted in [NO_EXPORT, INACTIVE, UMP_ENDPOINT] {
            assert!(!is_source(READ | SUBSCRIBE_READ | unwanted));
        }
    }
}
