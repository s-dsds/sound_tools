//! What the rack does with the plugins once they are there: hears them, restarts them, asks what they hold and lets them go.

use super::*;
use crate::stereo::PluginDevice;

impl Rack {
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
    pub(super) fn came_back(&mut self, device: Box<dyn NodeDevice>, world: &mut World) {
        let Ok(device) = device.downcast::<PluginDevice>() else { return };
        if let Some(at) = self.leaving.iter().position(|hosted| hosted.serial == device.serial) {
            let mut hosted = self.leaving.swap_remove(at);
            _ = hosted.plugin.deactivate(device.device);
            return;
        }
        let mut seats = self.seats.values_mut().filter_map(|seat| if let Seat::Plugin(hosted) = seat { Some(hosted) } else { None });
        let Some(hosted) = seats.find(|hosted| hosted.serial == device.serial) else { return };
        let id = hosted.id;
        match hosted.plugin.restart(device.device) {
            Ok(processor) => {
                let device = hosted.device(processor, MAX_FRAMES);
                let missed = hosted.is_back();
                self.remote.put(wiring::node(id), Box::new(device));
                // It may have other ports now, or be late by another amount.
                if let Some(song) = self.song.clone() {
                    self.change_wires(&song, Vec::new(), &mut world.news);
                }
                self.send_again(id, missed);
            }
            Err(error) => {
                // Its processor is gone, so there is nothing to wait for.
                if let Some(mut hosted) = self.unseat(id) {
                    close_window(&mut hosted, world);
                }
                let why = format!("it did not come back from the restart it had asked for: {error}");
                world.news.push(Happened::MachineFailed { machine: id, why });
            }
        }
    }

    /// Sends values that may have come while the plugin was away. What a pattern or an envelope set in that time is lost
    /// until they set it again: only the sequencer knows where such a parameter stands, and what was sent last from here
    /// is where the song starts it.
    fn send_again(&mut self, machine: MachineId, values: Vec<(u32, f64)>) {
        let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&machine) else { return };
        for (id, value) in values {
            if !self.moved.contains(&ParamTarget { machine, param: id }) {
                let order = self.orders.send(Order::Send { machine, kind: EventKind::ParamValue { id, value } });
                hosted.sent(id, value, order);
            }
        }
    }

    /// Writes what the plugins hold into the song.
    pub fn capture(&mut self, song: &mut Song, news: &mut Vec<Happened>) {
        let obeyed = self.orders.obeyed();
        for machine in &mut song.machines {
            let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&machine.id) else { continue };
            let same = matches!(&machine.kind, MachineKind::Plugin(plugin) if plugin.id == hosted.named.id);
            let was_told = hosted.keeps_back;
            if let Some(now) = same.then(|| hosted.captured(machine, &self.moved, obeyed)).flatten() {
                *machine = Arc::new(now);
            }
            if hosted.keeps_back && !was_told {
                let why = "its plugin could not save its sound, so the song keeps the one from before. It is asked again with the next save";
                news.push(Happened::Message(format!("{}: {why}", machine.name)));
            }
        }
    }

    /// The machines whose plugins could not save their state at the last capture.
    pub fn not_captured(&self) -> Vec<MachineId> {
        let keeps_back = |seat: &Seat| matches!(seat, Seat::Plugin(hosted) if hosted.keeps_back);
        self.seats.iter().filter(|(_, seat)| keeps_back(seat)).map(|(id, _)| *id).collect()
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

    pub fn plugin(&self, machine: MachineId) -> Option<&Plugin> {
        if let Some(Seat::Plugin(hosted)) = self.seats.get(&machine) { Some(&hosted.plugin) } else { None }
    }

    pub fn plugin_mut(&mut self, machine: MachineId) -> Option<&mut Plugin> {
        if let Some(Seat::Plugin(hosted)) = self.seats.get_mut(&machine) { Some(&mut hosted.plugin) } else { None }
    }

    /// The machine's plugin is of no use any more: it goes, and the song keeps what it has of it.
    pub(super) fn fail(&mut self, machine: MachineId, why: String, world: &mut World) {
        if let Some(hosted) = self.unseat(machine) {
            self.leave(hosted, world);
            self.remote.take(wiring::node(machine));
        }
        world.news.push(Happened::MachineFailed { machine, why });
    }

    /// Takes a plugin away, and the machine is one whose plugin is missing.
    fn unseat(&mut self, machine: MachineId) -> Option<Hosted> {
        let seat = self.seats.get_mut(&machine).filter(|seat| matches!(seat, Seat::Plugin(_)))?;
        let song = self.song.as_ref().and_then(|song| song.machine(machine));
        let Seat::Plugin(hosted) = &*seat else { return None };
        let missing = Seat::Missing(hosted.named.clone(), song.and_then(|machine| machine.state.clone()));
        let Seat::Plugin(hosted) = std::mem::replace(seat, missing) else { return None };
        Some(*hosted)
    }

    /// Keeps a plugin that is no longer wanted until its processor is back.
    pub(super) fn leave(&mut self, mut hosted: Hosted, world: &mut World) {
        close_window(&mut hosted, world);
        self.leaving.push(hosted);
    }
}

fn close_window(hosted: &mut Hosted, world: &mut World) {
    if world.windows.close(hosted.id, &mut hosted.plugin) {
        world.news.push(Happened::EditorClosed(hosted.id));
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
