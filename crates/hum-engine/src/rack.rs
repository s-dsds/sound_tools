//! The main thread's side of one song that plays: its machines, and what has to be done when the song changes.

use crate::cores;
use crate::gain::Gain;
use crate::hosted::{Activation, Hosted};
use crate::late::{Delay, Waiting};
use crate::orders::{orders, Dial, Order, Orders, Said};
use crate::playback::Playback;
use crate::plumbing::{Knobs, Relay};
use crate::stereo::PluginDevice;
use crate::tapes::Tapes;
use crate::values::Values;
use crate::wiring::{self, Lateness, Level};
use crate::world::World;
use hum_graph::{graph_with, Message, NodeDevice, NodeId, Remote};
use hum_link::Happened;
use hum_seq::{Plan, Player};
use hum_song::{Blob, CableId, Machine, MachineId, MachineKind, ParamTarget, PluginRef, Song, MASTER_TEMPO};
use hum_tape::Reading;
use plugin_host::{EventKind, Plugin};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// The longest piece of sound that is made in one go.
pub(crate) const MAX_FRAMES: usize = 512;
/// Events that a machine can get in such a piece. An envelope takes eight.
const EVENTS: usize = 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct How {
    pub sample_rate: f64,
    /// May wait for the disk: nobody listens yet.
    pub reading: Reading,
}

/// Follows a song with [`follow`](Self::follow) and keeps its [`Playback`] in step with it.
pub(crate) struct Rack {
    how: How,
    song: Option<Arc<Song>>,
    /// The machines that take part, if not all do.
    only: Option<HashSet<MachineId>>,
    seats: BTreeMap<MachineId, Seat>,
    /// Plugins of machines that are gone, whose processors are still on their way back.
    leaving: Vec<Hosted>,
    /// Names the loadings of plugins.
    serials: u64,
    faders: HashSet<CableId>,
    late: Lateness,
    /// As the audio thread has them.
    late_nodes: BTreeMap<NodeId, u32>,
    layout: Option<hum_graph::Layout>,
    plan: Arc<Plan>,
    remote: Remote,
    orders: Orders,
    tapes: Tapes,
    /// Parameters that the song moves by itself while it plays.
    moved: HashSet<ParamTarget>,
}

/// What stands for a machine of the song.
enum Seat {
    Plugin(Box<Hosted>),
    /// A plugin that could not be had, or not with this state. The song keeps what it knows of it.
    Missing(PluginRef, Option<Blob>),
    /// Parameters of Hum's own machines.
    Own(MachineKind, Arc<Values>),
}

impl Seat {
    /// It still is what the song wants there.
    fn serves(&self, machine: &Machine) -> bool {
        match (self, &machine.kind) {
            (Seat::Plugin(hosted), MachineKind::Plugin(plugin)) => (&hosted.named.format, &hosted.named.id) == (&plugin.format, &plugin.id),
            (Seat::Missing(missing, state), MachineKind::Plugin(plugin)) => missing == plugin && *state == machine.state,
            (Seat::Own(kind, _), other) => kind == other,
            _ => false,
        }
    }
}

impl Rack {
    /// An empty one, and what plays it. `only` leaves machines out that nobody will hear.
    pub fn new(how: How, only: Option<HashSet<MachineId>>) -> (Self, Playback) {
        // A device that sleeps through a silence may wake up elsewhere than one that did not, which nobody hears; but a file
        // is to be the same however the song was cut into blocks.
        let sleep = how.reading == Reading::Live;
        let plain = hum_graph::Settings::new(how.sample_rate, MAX_FRAMES);
        let settings = hum_graph::Settings { events: EVENTS, sleep, threads: cores::threads(), ..plain };
        let (remote, graph) = graph_with(settings, cores::worker_start(how.reading));
        let (orders, inbox) = orders();
        let plan = Arc::new(Plan::compile(&Song::new(), None));
        let alone = Arc::new(AtomicBool::new(false));
        let player = Player::new(plan.clone(), how.sample_rate);
        let playback = Playback::new(player, graph, inbox, alone.clone(), how.sample_rate, MAX_FRAMES);
        let tapes = Tapes::new(how, alone);
        let rack = Self {
            how,
            song: None,
            only,
            seats: BTreeMap::new(),
            leaving: Vec::new(),
            serials: 0,
            faders: HashSet::new(),
            late: Lateness::default(),
            late_nodes: BTreeMap::new(),
            layout: None,
            plan,
            remote,
            orders,
            tapes,
            moved: HashSet::new(),
        };
        (rack, playback)
    }

    pub fn song(&self) -> Option<&Arc<Song>> {
        self.song.as_ref()
    }

    pub fn dial(&self) -> &Dial {
        &self.orders.dial
    }

    pub fn remote(&mut self) -> &mut Remote {
        &mut self.remote
    }

    fn takes_part(&self, machine: MachineId) -> bool {
        self.only.as_ref().is_none_or(|only| only.contains(&machine))
    }

    /// Plays this song from now on. Does what is needed to get there from the one before, and no more.
    pub fn follow(&mut self, song: &Arc<Song>, world: &mut World) {
        let old = self.song.replace(song.clone());
        if old.as_ref().is_some_and(|old| Arc::ptr_eq(old, song)) {
            return;
        }
        let old = old.as_deref();
        let devices = self.change_machines(old, song, world);
        self.change_wires(song, devices, &mut world.news);
        self.change_sequence(old, song);
        self.change_values(old, song, world);
        self.tapes.follow(old, song, world);
    }

    /// Loads the plugins of machines that are new or have become another one, and lets those go that are not needed.
    fn change_machines(&mut self, old: Option<&Song>, song: &Song, world: &mut World) -> Vec<(NodeId, Box<dyn NodeDevice>)> {
        let machines: BTreeMap<MachineId, &Machine> = song.machines.iter().map(|machine| (machine.id, &**machine)).collect();
        let stays = |id: &MachineId, seat: &Seat| machines.get(id).is_some_and(|machine| seat.serves(machine));
        let gone: Vec<MachineId> = self.seats.iter().filter(|(id, seat)| !stays(id, seat)).map(|(id, _)| *id).collect();
        for id in gone {
            if let Some(Seat::Plugin(hosted)) = self.seats.remove(&id) {
                self.leave(*hosted, world);
            }
            self.tapes.remove(id);
        }
        let mut devices = Vec::new();
        for machine in machines.into_values() {
            if self.takes_part(machine.id) && !self.seats.contains_key(&machine.id) {
                // Another machine may have had this place; its device has to go, whatever comes for it.
                let was_there = old.is_some_and(|old| old.machine(machine.id).is_some());
                match self.seat(machine, world) {
                    Some(device) => devices.push((wiring::node(machine.id), device)),
                    None if was_there => self.remote.take(wiring::node(machine.id)),
                    None => {}
                }
            }
        }
        devices
    }

    /// Gives a machine its seat, and makes the device that plays it.
    fn seat(&mut self, machine: &Machine, world: &mut World) -> Option<Box<dyn NodeDevice>> {
        let values = Arc::new(Values::of(&machine.params));
        let device: Box<dyn NodeDevice> = match &machine.kind {
            MachineKind::Plugin(plugin) => {
                self.serials += 1;
                let offline = self.how.reading == Reading::Waiting;
                let with = Activation { sample_rate: self.how.sample_rate, max_frames: MAX_FRAMES, offline };
                match Hosted::load(machine, plugin, &mut world.finder, with, self.serials) {
                    Ok((hosted, device)) => {
                        self.seats.insert(machine.id, Seat::Plugin(Box::new(hosted)));
                        return Some(Box::new(device));
                    }
                    Err(why) => {
                        world.news.push(Happened::MachineFailed { machine: machine.id, why });
                        self.seats.insert(machine.id, Seat::Missing(plugin.clone(), machine.state.clone()));
                        return None;
                    }
                }
            }
            MachineKind::Master => {
                let volume = values.get(hum_song::MASTER_VOLUME).unwrap_or(1.0);
                Box::new(Gain::new(volume, Some(values.clone())))
            }
            MachineKind::Macro => Box::new(Knobs(values.clone())),
            MachineKind::NoteHub | MachineKind::MidiIn(_) => Box::new(Relay),
            MachineKind::Tape => self.tapes.add(machine.id),
        };
        self.seats.insert(machine.id, Seat::Own(machine.kind.clone(), values));
        Some(device)
    }

    /// Has the graph be what the song says, with these devices for its new machines.
    fn change_wires(&mut self, song: &Song, mut devices: Vec<(NodeId, Box<dyn NodeDevice>)>, news: &mut Vec<Happened>) {
        let mut faders = wiring::faders(song);
        faders.retain(|cable| song.cable(*cable).is_some_and(|cable| self.takes_part(cable.from) && self.takes_part(cable.to)));
        let ports = |machine: &Machine| match self.seats.get(&machine.id) {
            Some(Seat::Plugin(hosted)) => hosted.ports(),
            _ => (machine.ports.audio_in.len() as u16, machine.ports.audio_out.len() as u16),
        };
        let own = |machine| self.plugin(machine).map_or(0, Plugin::latency);
        let late = Lateness::of(song, |machine| self.takes_part(machine), own);
        let layout = wiring::layout(song, &faders, &late, |machine| self.takes_part(machine), ports);
        for cable in song.cables.iter().filter(|cable| faders.contains(&cable.id) && !self.faders.contains(&cable.id)) {
            let gain = wiring::gain(cable).unwrap_or(1.0);
            devices.push((wiring::fader(cable.id), Box::new(Gain::new(gain.into(), None))));
        }
        for (cable, frames) in late.waits.iter().filter(|(cable, frames)| self.late.waits.get(cable) != Some(frames)) {
            devices.push((wiring::delay(*cable), Box::new(Delay::new(*frames))));
        }
        let nodes = late.nodes(song, &faders);
        if nodes != self.late_nodes {
            self.orders.send(Order::Late(Box::new(Waiting::new(&nodes))));
            self.late_nodes = nodes;
        }
        (self.faders, self.late) = (faders, late);
        self.change_layout(layout, news);
        for (node, device) in devices {
            self.remote.put(node, device);
        }
    }

    fn change_layout(&mut self, layout: hum_graph::Layout, news: &mut Vec<Happened>) {
        if let Some(levels) = self.layout.as_ref().and_then(|old| wiring::levels(old, &layout)) {
            for level in levels {
                match level {
                    Level::Gain(cable, gain) => self.remote.set_gain(cable, gain),
                    Level::Pan(cable, pan) => self.remote.set_pan(cable, pan),
                    Level::CableMuted(cable, muted) => self.remote.set_cable_muted(cable, muted),
                    Level::Muted(node, muted) => self.remote.set_muted(node, muted),
                    Level::Bypassed(node, bypassed) => self.remote.set_bypassed(node, bypassed),
                }
            }
            self.layout = Some(layout);
            return;
        }
        let (plan, left_out) = wiring::plan(layout.clone());
        news.extend(left_out.iter().map(|cable| Happened::Message(format!("cable {} closes a loop and carries nothing", cable.0))));
        self.remote.apply(plan);
        self.layout = Some(layout);
    }

    fn change_sequence(&mut self, old: Option<&Song>, song: &Song) {
        if old.is_some_and(|old| plays_the_same(old, song)) {
            return;
        }
        self.plan = Arc::new(Plan::compile(song, Some(&self.plan)));
        self.orders.send(Order::Plan(self.plan.clone()));
        let before = std::mem::replace(&mut self.moved, crate::moved::moved(song));
        let left_alone: Vec<ParamTarget> = before.difference(&self.moved).copied().collect();
        self.put_back(&left_alone);
    }

    /// Has the parameters that the song moves stand where the song has them, whatever was played last. Without this a
    /// song would not begin twice in the same way.
    fn put_all_back(&mut self) {
        let moved: Vec<ParamTarget> = self.moved.iter().copied().collect();
        self.put_back(&moved);
    }

    fn put_back(&mut self, targets: &[ParamTarget]) {
        let Some(song) = self.song.clone() else { return };
        // The sequencer sees to the master itself.
        for target in targets.iter().filter(|target| target.machine != song.master_id()) {
            let Some(param) = song.machine(target.machine).and_then(|machine| machine.param(target.param)) else { continue };
            // What hangs on it is moved as well, and has a value of its own to go back to.
            let kind = EventKind::ParamValue { id: param.id, value: param.value };
            let order = self.orders.send(Order::Send { machine: target.machine, kind });
            if let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&target.machine) {
                hosted.sent(param.id, param.value, order);
                if self.moved.contains(target) {
                    // The song goes on from there at once, and only the plugin can say how far it is.
                    hosted.is_moved(param.id);
                }
            }
        }
    }

    /// Passes on values, states and gains that were edited.
    fn change_values(&mut self, old: Option<&Song>, song: &Song, world: &mut World) {
        let Some(old) = old else { return };
        let obeyed = self.orders.obeyed();
        let playing = self.dial().playing.load(std::sync::atomic::Ordering::Relaxed) && self.dial().audition().is_none();
        for cable in song.cables.iter().filter(|cable| !playing && self.faders.contains(&cable.id)) {
            let gain = wiring::gain(cable);
            if let Some(gain) = gain.filter(|_| old.cable(cable.id).and_then(wiring::gain) != gain) {
                self.orders.send(Order::Fader { cable: cable.id, gain });
            }
        }
        for machine in &song.machines {
            let Some(before) = old.machines.iter().find(|before| before.id == machine.id) else { continue };
            if Arc::ptr_eq(before, machine) {
                continue;
            }
            let edited = machine.params.iter().filter(|param| before.param(param.id).is_none_or(|old| old.value != param.value));
            let edited = edited.map(|param| (param.id, param.value));
            let sets: Vec<(u32, f64)> = match self.seats.get_mut(&machine.id) {
                Some(Seat::Plugin(hosted)) if before.state != machine.state => match hosted.follow_state(machine, obeyed) {
                    Ok(Some(differing)) => differing,
                    Ok(None) => edited.filter(|(id, value)| hosted.wants(*id, *value)).collect(),
                    Err(why) => {
                        self.fail(machine.id, why, world);
                        continue;
                    }
                },
                Some(Seat::Plugin(hosted)) => edited.filter(|(id, value)| hosted.wants(*id, *value)).collect(),
                // The tempo comes with the sequencer's plan.
                Some(Seat::Own(kind, values)) => {
                    let is_tempo = |id| *kind == MachineKind::Master && id == MASTER_TEMPO;
                    edited.filter(|(id, value)| !is_tempo(*id) && values.get(*id) != Some(*value)).collect()
                }
                _ => continue,
            };
            for (param, value) in sets {
                self.set(ParamTarget { machine: machine.id, param }, value);
            }
        }
    }

    /// The machine's plugin is of no use any more: it goes, and the song keeps what it has of it.
    fn fail(&mut self, machine: MachineId, why: String, world: &mut World) {
        if let Some(Seat::Plugin(hosted)) = self.seats.remove(&machine) {
            let state = self.song.as_ref().and_then(|song| song.machine(machine)?.state.clone());
            self.seats.insert(machine, Seat::Missing(hosted.named.clone(), state));
            self.leave(*hosted, world);
            self.remote.take(wiring::node(machine));
        }
        world.news.push(Happened::MachineFailed { machine, why });
    }

    /// Keeps a plugin that is no longer wanted until its processor is back.
    fn leave(&mut self, mut hosted: Hosted, world: &mut World) {
        if world.windows.close(hosted.id, &mut hosted.plugin) {
            world.news.push(Happened::EditorClosed(hosted.id));
        }
        self.leaving.push(hosted);
    }

    /// Sets a parameter, and what hangs on it through control cables.
    pub fn set(&mut self, target: ParamTarget, value: f64) {
        let order = self.orders.send(Order::Set { target, value, itself: true });
        if let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&target.machine) {
            hosted.sent(target.param, value, order);
        }
    }

    /// Has a plugin load one of the sounds it brings.
    pub fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<(), String> {
        let obeyed = self.orders.obeyed();
        let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&machine) else {
            return Err("this machine is no plugin that runs".to_owned());
        };
        for (param, value) in hosted.load_sound(index, obeyed)? {
            self.set(ParamTarget { machine, param }, value);
        }
        Ok(())
    }

    /// Looks for the files of all samples anew: names may lead elsewhere now.
    pub fn find_sounds(&mut self, world: &mut World) {
        if let Some(song) = self.song.clone() {
            world.news.retain(|happened| !matches!(happened, Happened::SampleFailed { .. }));
            self.tapes.start_over();
            self.tapes.follow(Some(&song), &song, world);
        }
    }

    /// Files that were read in the background are there now, or could not be read.
    pub fn sounds_arrived(&mut self, world: &mut World) {
        let arrived = world.pool.arrived();
        let Some(song) = self.song.clone().filter(|_| !arrived.is_empty()) else { return };
        for sample in &song.samples {
            let path = world.pool.path(sample);
            let Some((_, why)) = arrived.iter().find(|(arrived, _)| *arrived == path) else { continue };
            world.news.push(match why {
                None => Happened::SampleReady(sample.id),
                Some(why) => {
                    self.tapes.is_broken(sample.id, why.clone());
                    Happened::SampleFailed { sample: sample.id, why: why.clone() }
                }
            });
        }
        self.tapes.refresh(&song, world);
    }

    /// Returns the order's number.
    pub fn order(&mut self, order: Order) -> u64 {
        self.orders.send(order)
    }

    /// The dial shows what the order of this number led to.
    pub fn is_shown(&self, order: u64) -> bool {
        self.dial().shown.load(std::sync::atomic::Ordering::Acquire) >= order
    }

    pub fn hear(&mut self) -> Option<Said> {
        self.orders.hear()
    }

    pub fn play_song(&mut self, from: f64) -> u64 {
        self.put_all_back();
        self.orders.send(Order::PlaySong { from })
    }

    pub fn seek(&mut self, beat: f64) -> u64 {
        self.put_all_back();
        self.orders.send(Order::Seek(beat))
    }

    /// Plays one pattern by itself. The song's envelopes rest, so the cables they draw go back to their own gain.
    pub fn play_pattern(&mut self, pattern: hum_song::PatternId, from_row: u32, looped: bool) -> u64 {
        self.put_all_back();
        let order = self.orders.send(Order::PlayPattern { pattern, from_row, looped });
        let song = self.song.clone();
        for cable in song.iter().flat_map(|song| &song.cables).filter(|cable| self.faders.contains(&cable.id)) {
            if let Some(gain) = wiring::gain(cable) {
                self.orders.send(Order::Fader { cable: cable.id, gain });
            }
        }
        order
    }

    /// Follows `kept`, which is this song with what the plugins held a moment ago. What is edited from now on is the song,
    /// so it is the one to compare with.
    pub fn follow_kept(&mut self, kept: Song, song: Arc<Song>, world: &mut World) {
        self.follow(&Arc::new(kept), world);
        self.song = Some(song);
    }

    /// What has to be done regularly: hears the plugins and the audio thread, and drops what they are done with.
    pub fn tend(&mut self, world: &mut World) {
        self.orders.send_on();
        self.tapes.tend();
        while let Some(message) = self.remote.receive() {
            match message {
                Message::Device { device, .. } => self.came_back(device, world),
                Message::Failed { node, .. } => {
                    if let Some(machine) = wiring::machine(node) {
                        let why = "it stopped working and is silent".to_owned();
                        world.news.push(Happened::MachineFailed { machine, why });
                    }
                }
                Message::NotFinite { node, .. } => {
                    let song = self.song.as_ref();
                    let name = wiring::machine(node).and_then(|id| song?.machine(id).map(|machine| machine.name.clone()));
                    world.news.push(Happened::Message(format!("{} sent sound that is no number", name.unwrap_or_default())));
                }
                // What a plugin does to its parameters it also says itself, see below.
                Message::Event { .. } => {}
            }
        }
        for seat in self.seats.values_mut() {
            let Seat::Plugin(hosted) = seat else { continue };
            let first = world.news.len();
            if hosted.poll(&mut world.windows, &mut world.news) && !hosted.restarting {
                hosted.restarting = true;
                self.remote.take(wiring::node(hosted.id));
            }
            for happened in &world.news[first..] {
                if let Happened::ParamMoved { target, plain } = *happened {
                    self.orders.send(Order::Set { target, value: plain, itself: false });
                }
            }
        }
        for hosted in &mut self.leaving {
            hosted.plugin.poll();
        }
        world.windows.tend(&mut Seats(&mut self.seats), &mut world.news);
    }

    /// A device is no longer needed by the audio thread, and meets its other half again.
    fn came_back(&mut self, device: Box<dyn NodeDevice>, world: &mut World) {
        let Ok(device) = device.downcast::<PluginDevice>() else { return };
        if let Some(at) = self.leaving.iter().position(|hosted| hosted.serial == device.serial) {
            let mut hosted = self.leaving.swap_remove(at);
            _ = hosted.plugin.deactivate(device.device);
            return;
        }
        let mut seats = self.seats.values_mut().filter_map(|seat| if let Seat::Plugin(hosted) = seat { Some(hosted) } else { None });
        let Some(hosted) = seats.find(|hosted| hosted.serial == device.serial) else { return };
        hosted.restarting = false;
        let id = hosted.id;
        match hosted.plugin.restart(device.device) {
            Ok(processor) => {
                let device = hosted.device(processor, MAX_FRAMES);
                self.remote.put(wiring::node(id), Box::new(device));
                // It may have other ports now, or be late by another amount.
                if let Some(song) = self.song.clone() {
                    self.change_wires(&song, Vec::new(), &mut world.news);
                }
            }
            Err(error) => self.fail(id, error.to_string(), world),
        }
    }

    /// Writes what the plugins hold into the song.
    pub fn capture(&mut self, song: &mut Song) {
        let obeyed = self.orders.obeyed();
        for machine in &mut song.machines {
            let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&machine.id) else { continue };
            let same = matches!(&machine.kind, MachineKind::Plugin(plugin) if plugin.id == hosted.named.id);
            if let Some(now) = same.then(|| hosted.captured(machine, &self.moved, obeyed)).flatten() {
                *machine = Arc::new(now);
            }
        }
    }

    /// Tries again to get the plugins that could not be had.
    pub fn retry(&mut self, world: &mut World) {
        let before = self.seats.len();
        self.seats.retain(|_, seat| !matches!(seat, Seat::Missing(..)));
        if let Some(song) = self.song.clone().filter(|_| self.seats.len() < before) {
            // Another `Arc`, so that it is looked at.
            self.follow(&Arc::new((*song).clone()), world);
        }
    }

    pub fn value(&self, target: ParamTarget) -> Option<f64> {
        match self.seats.get(&target.machine)? {
            Seat::Plugin(hosted) => hosted.value(target.param, self.orders.obeyed()),
            Seat::Own(MachineKind::Master, _) if target.param == MASTER_TEMPO => Some(self.dial().tempo()),
            Seat::Own(_, values) => values.get(target.param),
            Seat::Missing(..) => None,
        }
    }

    pub fn plugin(&self, machine: MachineId) -> Option<&Plugin> {
        if let Some(Seat::Plugin(hosted)) = self.seats.get(&machine) { Some(&hosted.plugin) } else { None }
    }

    pub fn plugin_mut(&mut self, machine: MachineId) -> Option<&mut Plugin> {
        if let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&machine) { Some(&mut hosted.plugin) } else { None }
    }

    /// How many frames after the song's place its sound gets to a point.
    pub fn latency(&self, point: hum_link::Point) -> u32 {
        self.song.as_ref().map_or(0, |song| self.late.at(song, point))
    }

    /// The tempo that the song starts with.
    pub fn tempo(&self) -> f64 {
        self.plan.tempo()
    }

    /// Everything that was sent has arrived, and nothing is on its way back.
    pub fn is_settled(&self) -> bool {
        self.orders.is_done() && self.remote.pending() == 0 && self.leaving.is_empty()
    }

    /// Takes everything apart, for when no more is played. `playback` is the one that was made with this rack.
    pub fn dismantle(mut self, playback: Playback, world: &mut World) {
        for seat in std::mem::take(&mut self.seats).into_values() {
            if let Seat::Plugin(hosted) = seat {
                self.leave(*hosted, world);
            }
        }
        for (_, device) in playback.dismantle() {
            self.came_back(device, world);
        }
        while let Some(message) = self.remote.receive() {
            if let Message::Device { device, .. } = message {
                self.came_back(device, world);
            }
        }
    }
}

/// Where the windows find the plugins.
struct Seats<'a>(&'a mut BTreeMap<MachineId, Seat>);

impl hum_editors::Plugins for Seats<'_> {
    fn plugin(&mut self, id: hum_editors::Id) -> Option<&mut Plugin> {
        match self.0.get_mut(&MachineId(u32::try_from(id).ok()?))? {
            Seat::Plugin(hosted) => Some(&mut hosted.plugin),
            _ => None,
        }
    }
}

/// Nothing that the sequencer reads differs. It takes over what stayed anyway, so this only saves the rest.
fn plays_the_same(old: &Song, new: &Song) -> bool {
    fn same<T>(old: &[Arc<T>], new: &[Arc<T>]) -> bool {
        old.len() == new.len() && old.iter().zip(new).all(|(old, new)| Arc::ptr_eq(old, new))
    }
    let numbers = |song: &Song| (song.lpb, song.tpl, song.beats_per_bar, song.loop_on, song.loop_start, song.loop_end);
    same(&old.patterns, &new.patterns)
        && same(&old.lanes, &new.lanes)
        && same(&old.machines, &new.machines)
        && old.cables == new.cables
        && old.instruments == new.instruments
        && numbers(old) == numbers(new)
}
