//! The main thread's side of a machine that is a plugin, and what the song and the plugin know of each other.

use crate::editors::Windows;
use crate::finder::{params, ports, Finder};
use crate::stereo::{PluginDevice, Stereo};
use hum_song::{Blob, Machine, MachineId, Param, ParamTarget, PluginRef};
use hum_link::Happened;
use plugin_host::{LogLevel, Notice, ParamChange, Plugin, Processor};
use std::collections::{HashMap, HashSet};

/// What a plugin is activated with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Activation {
    pub sample_rate: f64,
    pub max_frames: usize,
    /// It plays into a file.
    pub offline: bool,
}

pub(crate) struct Hosted {
    pub id: MachineId,
    pub plugin: Plugin,
    pub named: PluginRef,
    /// Names this loading. Its device carries the same number.
    pub serial: u64,
    /// The processor is on its way back, to be restarted.
    pub restarting: bool,
    /// The state it was last given or last gave. What the song holds is compared with this.
    state: Option<Blob>,
    /// Its state when it was made, for a song in which it has none.
    first: Option<Blob>,
    /// Its state has to be asked for at the next capture: it says that it or a value changed, or the song never had one.
    dirty: bool,
    /// It could not save its state when it was asked last, and is asked again.
    pub keeps_back: bool,
    /// Values that came from here or from the plugin's own window, so that nothing is sent back to where it came from.
    known: HashMap<u32, f64>,
    /// Those of them that the audio thread may not have passed on yet: value, and the number of the order.
    under_way: HashMap<u32, (f64, u64)>,
    /// Values that were sent while it was away for a restart, in that order: they may have come to an empty place.
    missed: Vec<(u32, f64)>,
    /// What it said while a state was loaded and has not been looked at yet.
    put_off: Vec<Notice>,
}

/// Values this close are the same: plugins keep them in single precision, or as a share of their range.
fn same(min: f64, max: f64, a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * (max - min).abs()
}

impl Hosted {
    /// Loads the plugin with the state and the values that the song has of it, ready to play.
    pub fn load(machine: &Machine, named: &PluginRef, finder: &mut Finder, with: Activation, serial: u64) -> Result<(Self, PluginDevice), String> {
        let mut plugin = finder.load(named)?;
        if with.offline {
            plugin.set_offline(true);
        }
        let first = plugin.save_state().ok().map(Blob::from_bytes);
        if let Some(state) = &machine.state {
            plugin.load_state(state.as_bytes()).map_err(|error| error.to_string())?;
        }
        let mut hosted = Self {
            id: machine.id,
            plugin,
            named: named.clone(),
            serial,
            restarting: false,
            state: machine.state.clone().or_else(|| first.clone()),
            first,
            dirty: false,
            keeps_back: false,
            known: HashMap::new(),
            under_way: HashMap::new(),
            missed: Vec::new(),
            put_off: Vec::new(),
        };
        // Before the first block these take effect at once.
        for (id, value) in hosted.differing(machine) {
            _ = hosted.plugin.set_param(id, value);
            hosted.known.insert(id, value);
        }
        hosted.forget_news();
        // All of it is read when it is activated.
        hosted.put_off.clear();
        hosted.dirty = machine.state.is_none();
        let processor = hosted.plugin.activate(with.sample_rate, with.max_frames).map_err(|error| error.to_string())?;
        let device = hosted.device(processor, with.max_frames);
        Ok((hosted, device))
    }

    pub fn device(&self, processor: Processor, max_frames: usize) -> PluginDevice {
        let channels = |ports: &[plugin_host::AudioPort]| ports.iter().map(|port| port.channels).collect::<Vec<_>>();
        let (inputs, outputs) = (channels(self.plugin.audio_inputs()), channels(self.plugin.audio_outputs()));
        Stereo::new(processor, self.serial, &inputs, &outputs, max_frames)
    }

    pub fn ports(&self) -> (u16, u16) {
        (self.plugin.audio_inputs().len() as u16, self.plugin.audio_outputs().len() as u16)
    }

    /// What the plugin says of its values and its state because it was given them from here is no news. All else is, such
    /// as that it wants to be restarted, and it is not going to say so twice.
    fn forget_news(&mut self) {
        let echo = |notice: &Notice| {
            matches!(notice, Notice::Param { change: ParamChange::Value(_), .. } | Notice::ParamsRescanned { .. } | Notice::StateDirty)
        };
        self.put_off.extend(self.plugin.poll().into_iter().filter(|notice| !echo(notice)));
        (self.dirty, self.keeps_back) = (false, false);
    }

    /// The values of the song that the plugin does not have. Only those it can be given.
    fn differing(&self, machine: &Machine) -> Vec<(u32, f64)> {
        let differs = |param: &&Param| {
            let settable = self.plugin.param(param.id).is_some_and(|info| !info.flags.read_only);
            settable && self.plugin.param_value(param.id).is_none_or(|value| !same(param.min, param.max, value, param.value))
        };
        machine.params.iter().filter(differs).map(|param| (param.id, param.value)).collect()
    }

    /// The song's state of the machine is another one than before. If the plugin does not have it already, as after an
    /// undo, it is loaded, and the values are returned that are then to be set. The error means that the plugin refuses
    /// the state. `obeyed` is the number of the last order that the audio thread has carried out.
    pub fn follow_state(&mut self, machine: &Machine, obeyed: u64) -> Result<Option<Vec<(u32, f64)>>, String> {
        let wanted = machine.state.as_ref().or(self.first.as_ref());
        let Some(wanted) = wanted.filter(|wanted| Some(*wanted) != self.state.as_ref()).cloned() else { return Ok(None) };
        self.plugin.load_state(wanted.as_bytes()).map_err(|error| error.to_string())?;
        self.state = Some(wanted);
        self.forget_news();
        let mut sets = self.differing(machine);
        for (id, value) in self.start_over(obeyed) {
            if sets.iter().all(|(set, _)| *set != id) {
                sets.push((id, value));
            }
        }
        Ok(Some(sets))
    }

    /// Loads one of the plugin's own sounds. Returns the values that are then to be set; the song hears of all of them
    /// with the next capture.
    pub fn load_sound(&mut self, index: usize, obeyed: u64) -> Result<Vec<(u32, f64)>, String> {
        self.plugin.load_sound(index).map_err(|error| error.to_string())?;
        self.dirty = true;
        Ok(self.start_over(obeyed))
    }

    /// The plugin has just been given all of its values, and none that was sent before counts any more. Those still on
    /// their way would arrive all the same, so the plugin's values for them are returned, to be sent after them.
    fn start_over(&mut self, obeyed: u64) -> Vec<(u32, f64)> {
        self.known.clear();
        self.missed.clear();
        let late = std::mem::take(&mut self.under_way).into_iter().filter(|(_, (_, order))| *order > obeyed);
        late.filter_map(|(id, _)| Some((id, self.plugin.param_value(id)?))).collect()
    }

    fn is_read_only(&self, id: u32) -> bool {
        self.plugin.param(id).is_some_and(|info| info.flags.read_only)
    }

    /// Whether a value that the song has now is news to the plugin.
    pub fn wants(&self, id: u32, value: f64) -> bool {
        let settable = self.plugin.param(id).filter(|info| !info.flags.read_only);
        settable.is_some_and(|info| self.known.get(&id).is_none_or(|known| !same(info.min, info.max, *known, value)))
    }

    /// A value is on its way with the order of this number.
    pub fn sent(&mut self, id: u32, value: f64, order: u64) {
        self.known.insert(id, value);
        self.under_way.insert(id, (value, order));
        if self.restarting {
            self.has_come(id);
            self.missed.push((id, value));
        }
    }

    fn has_come(&mut self, id: u32) {
        self.missed.retain(|(missed, _)| *missed != id);
    }

    /// It is back from its restart. Returns the values that it missed. Only those from meanwhile: the one that made it want
    /// a restart is not to do so again.
    pub fn is_back(&mut self) -> Vec<(u32, f64)> {
        self.restarting = false;
        std::mem::take(&mut self.missed)
    }

    /// The value that a parameter is going to have, if the plugin does not have it yet.
    fn coming(&self, id: u32, obeyed: u64) -> Option<f64> {
        let under_way = self.under_way.get(&id).filter(|(_, order)| *order > obeyed).map(|(value, _)| *value);
        under_way.or_else(|| self.missed.iter().find(|(missed, _)| *missed == id).map(|(_, value)| *value))
    }

    /// What the plugin says it is: "drum", "sampler".
    pub fn features(&self) -> &[String] {
        &self.plugin.info().features
    }

    /// The song moves this parameter from the value on that was sent last.
    pub fn is_moved(&mut self, id: u32) {
        self.has_come(id);
        self.under_way.remove(&id);
    }

    /// Asks the plugin how it is and says what is to be known of it. True if it wants to be restarted.
    pub fn poll(&mut self, windows: &mut Windows, news: &mut Vec<Happened>) -> bool {
        let mut restart = false;
        let (mut state, mut shape) = (false, false);
        let mut notices = std::mem::take(&mut self.put_off);
        notices.append(&mut self.plugin.poll());
        for notice in notices {
            windows.hear(self.id, &mut self.plugin, &notice);
            match notice {
                // A meter: the song has no use for where it stands.
                Notice::Param { id, .. } if self.is_read_only(id) => {}
                Notice::Param { id, change } => {
                    let target = ParamTarget { machine: self.id, param: id };
                    news.push(match change {
                        ParamChange::Begin => Happened::ParamHeld { target, held: true },
                        ParamChange::End => Happened::ParamHeld { target, held: false },
                        ParamChange::Value(plain) => {
                            self.known.insert(id, plain);
                            self.has_come(id);
                            self.under_way.remove(&id);
                            // More than the value may have changed, and not every plugin says so.
                            self.dirty = true;
                            Happened::ParamMoved { target, plain }
                        }
                    });
                }
                Notice::ParamsRescanned { values, infos, all, .. } => {
                    if values {
                        self.dirty = true;
                        self.known.clear();
                    }
                    shape |= infos || all;
                    state |= values;
                }
                Notice::StateDirty => {
                    self.dirty = true;
                    state = true;
                }
                Notice::AudioPortsChanged | Notice::NotePortsChanged => shape = true,
                Notice::RestartWanted => restart = true,
                Notice::Log { level: LogLevel::Error, text } => {
                    news.push(Happened::Message(format!("{}: {text}", self.plugin.info().name)));
                }
                _ => {}
            }
        }
        news.extend(state.then_some(Happened::StateChanged(self.id)));
        news.extend(shape.then_some(Happened::ShapeChanged(self.id)));
        restart
    }

    /// The machine as the plugin has it now, or None if the song has it like that already. Parameters in `moved` are
    /// moved by the song itself: their value of the moment is not kept, but the one they start from. Nor is that of a
    /// meter. `obeyed` is the number of the last order that the audio thread has carried out.
    pub fn captured(&mut self, machine: &Machine, moved: &HashSet<ParamTarget>, obeyed: u64) -> Option<Machine> {
        self.under_way.retain(|_, (_, order)| *order > obeyed);
        if self.dirty && self.plugin.has_state() {
            // After an error it stays due, and the state from before is better than none.
            let saved = self.plugin.save_state();
            (self.dirty, self.keeps_back) = (saved.is_err(), saved.is_err());
            self.state = saved.ok().map(Blob::from_bytes).or(self.state.take());
        }
        let mut now = params(&self.plugin);
        for param in &mut now {
            let before = machine.param(param.id);
            let is_moved = moved.contains(&ParamTarget { machine: machine.id, param: param.id });
            let stays = is_moved || self.is_read_only(param.id);
            let value = self.coming(param.id, obeyed).unwrap_or(param.value);
            param.value = match before {
                Some(before) if stays || same(param.min, param.max, before.value, value) => before.value.clamp(param.min, param.max),
                _ => value,
            };
            if !is_moved {
                // The song has it from here, so it need not be sent when the song comes back with it.
                self.known.insert(param.id, param.value);
            }
        }
        let ports = ports(&self.plugin);
        let state = self.state.clone().or_else(|| machine.state.clone());
        if now == machine.params && ports == machine.ports && state == machine.state {
            return None;
        }
        Some(Machine { params: now, ports, state, ..machine.clone() })
    }

    /// The value at this moment, with what is on its way there.
    pub fn value(&self, id: u32, obeyed: u64) -> Option<f64> {
        self.coming(id, obeyed).or_else(|| self.plugin.param_value(id))
    }
}
