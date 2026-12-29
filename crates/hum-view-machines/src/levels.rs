//! What moves by itself on the plane: the levels of boxes and cables, and the notes that pass.

use hum_link::{Link, NoteSeen, Point};
use hum_song::{CableId, CableKind, MachineId, MachineKind, ParamTarget, Song, MASTER_VOLUME};
use std::collections::HashMap;

/// The scale of the small bars, in dB of full level.
const BOTTOM: f32 = -54.0;
/// How fast a bar falls, in dB a second.
const FALL: f32 = 30.0;
/// From here on an output counts as one that sounds: -60 dB, as in a render.
const SOUNDS: f32 = 1e-3;
/// How long a cable stays bright after a note, in seconds.
const GLOW: f32 = 0.35;

#[derive(Default)]
pub struct Levels {
    /// 0 to 1 on the scale of the bars.
    machines: HashMap<MachineId, f32>,
    cables: HashMap<CableId, f32>,
    /// The key that passed a note cable last.
    keys: HashMap<CableId, u8>,
    /// Outputs that sounded though no cable leads from them, while one leads from another output of the machine. They stay
    /// until they have one: the hit that was lost is over when somebody looks.
    lost: Vec<(MachineId, u16)>,
    /// The notes that passed the cable that is looked at.
    pub notes: Vec<NoteSeen>,
    seen: Vec<NoteSeen>,
    last: f64,
}

impl Levels {
    pub fn machine(&self, id: MachineId) -> f32 {
        self.machines.get(&id).copied().unwrap_or(0.0)
    }

    pub fn cable(&self, id: CableId) -> f32 {
        self.cables.get(&id).copied().unwrap_or(0.0)
    }

    pub fn key(&self, id: CableId) -> Option<u8> {
        self.keys.get(&id).copied()
    }

    /// The first output of a machine whose sound goes nowhere.
    pub fn lost(&self, id: MachineId) -> Option<u16> {
        self.lost.iter().filter(|(machine, _)| *machine == id).map(|(_, port)| *port).min()
    }

    /// Asks the engine for everything once. `watched` is the note cable whose notes are kept.
    pub fn listen(&mut self, song: &Song, link: &mut dyn Link, watched: Option<CableId>, now: f64) {
        let seconds = (now - self.last).clamp(0.0, 1.0) as f32;
        self.last = now;
        self.notes.clear();
        if self.machines.len() > song.machines.len() + 32 || self.cables.len() > song.cables.len() + 32 {
            // Others than those there are now have gathered.
            self.machines.clear();
            self.cables.clear();
            self.keys.clear();
        }
        let fall = |bar: &mut f32, to: f32, speed: f32| *bar = to.max(*bar - speed * seconds);
        // Power that comes in at the master. The program's own meter asks for the master's level, and asking a second
        // time in one frame would find nothing.
        let (mut left, mut right) = (0.0f32, 0.0f32);
        let master = song.master();
        for cable in &song.cables {
            let bar = self.cables.entry(cable.id).or_default();
            match &cable.kind {
                CableKind::Audio { .. } => {
                    let (l, r) = link.level(Point::Cable(cable.id));
                    if cable.to == master.id {
                        (left, right) = (left + l * l, right + r * r);
                    }
                    fall(bar, scale(l.max(r)), FALL / -BOTTOM);
                }
                CableKind::Notes { .. } => {
                    self.seen.clear();
                    link.notes_seen(cable.id, &mut self.seen);
                    let loudest = self.seen.iter().map(|note| note.velocity).fold(0.0, f32::max);
                    fall(bar, loudest, 1.0 / GLOW);
                    if let Some(note) = self.seen.iter().rev().find(|note| note.velocity > 0.0) {
                        self.keys.insert(cable.id, note.key);
                    }
                    if watched == Some(cable.id) {
                        self.notes.extend_from_slice(&self.seen);
                    }
                }
                CableKind::Control { knob, transfer, .. } => {
                    let value = knob_now(song, link, ParamTarget { machine: cable.from, param: *knob });
                    *bar = value.map_or(0.0, |value| transfer.at(value as f32).clamp(0.0, 1.0));
                }
            }
        }
        let open = song.outputs_without_cable();
        self.lost.retain(|output| open.contains(output));
        for machine in &song.machines {
            let level = if machine.kind == MachineKind::Master {
                let volume = machine.params.iter().find(|p| p.id == MASTER_VOLUME).map_or(1.0, |p| p.value as f32);
                left.max(right).sqrt() * volume
            } else {
                let ports = 0..machine.ports.audio_out.len().min(usize::from(u16::MAX)) as u16;
                let mut loudest = 0.0f32;
                for port in ports {
                    let (l, r) = link.level(Point::Machine { machine: machine.id, port });
                    let output = (machine.id, port);
                    if l.max(r) > SOUNDS && open.contains(&output) && !self.lost.contains(&output) {
                        self.lost.push(output);
                    }
                    loudest = loudest.max(l).max(r);
                }
                loudest
            };
            fall(self.machines.entry(machine.id).or_default(), scale(level), FALL / -BOTTOM);
        }
    }
}

/// Where a knob stands at this moment, 0 to 1: as the engine has it, else as the song has it.
pub fn knob_now(song: &Song, link: &dyn Link, target: ParamTarget) -> Option<f64> {
    let param = song.machine(target.machine)?.params.iter().find(|p| p.id == target.param)?;
    Some(param.normalized(link.param_now(target).unwrap_or(param.value)))
}

/// A linear level on the bars: 0 at the bottom of the scale, 1 at full level.
pub fn scale(level: f32) -> f32 {
    (1.0 - decibels(level) / BOTTOM).clamp(0.0, 1.0)
}

pub fn decibels(level: f32) -> f32 {
    20.0 * level.max(1e-6).log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph;
    use hum_link::Fake;

    #[test]
    fn a_bar_rises_at_once_and_falls_slowly() {
        let mut song = Song::new();
        let master = song.master().id;
        let tape = song.add_machine("", MachineKind::Tape, (0, 0)).unwrap();
        let cable = song.connect(tape, master, graph::plain_audio()).unwrap();
        let (mut fake, mut levels) = (Fake::new(), Levels::default());
        fake.levels.insert(Point::Cable(cable), (0.5, 1.0));
        levels.listen(&song, &mut fake, None, 1.0);
        assert_eq!(levels.cable(cable), 1.0, "the louder side counts");
        assert_eq!(levels.machine(master), 1.0, "what comes in at the master is its level");
        assert_eq!(levels.machine(tape), 0.0);
        fake.levels.clear();
        levels.listen(&song, &mut fake, None, 1.5);
        assert!(levels.cable(cable) > 0.6 && levels.cable(cable) < 0.8, "{}", levels.cable(cable));
        levels.listen(&song, &mut fake, None, 2.5);
        levels.listen(&song, &mut fake, None, 3.5);
        assert_eq!(levels.cable(cable), 0.0);
    }

    #[test]
    fn an_output_that_sounds_without_a_cable_is_kept_until_it_has_one() {
        let mut b = hum_song::Builder::new("Kit", 120.0);
        let kit = b.synth("Kit", &[]);
        let master = b.song.master_id();
        let mut song = b.song.clone();
        song.machine_mut(kit).unwrap().ports.audio_out = ["Main", "Out 2", "Out 3"].map(String::from).to_vec();
        let (mut fake, mut levels) = (Fake::new(), Levels::default());
        let at = |port| Point::Machine { machine: kit, port };
        fake.levels.insert(at(0), (0.5, 0.5));
        levels.listen(&song, &mut fake, None, 0.0);
        assert_eq!(levels.lost(kit), None);
        fake.levels.insert(at(2), (0.0, 0.1));
        levels.listen(&song, &mut fake, None, 1.0);
        fake.levels.clear();
        levels.listen(&song, &mut fake, None, 9.0);
        assert_eq!(levels.lost(kit), Some(2));
        song.connect_audio((kit, 2), (master, 0)).unwrap();
        levels.listen(&song, &mut fake, None, 10.0);
        assert_eq!(levels.lost(kit), None);
        // A machine that leads nowhere at all is no slip of the hand, and looks like it.
        let cables: Vec<_> = song.cables.iter().map(|cable| cable.id).collect();
        cables.into_iter().for_each(|cable| _ = song.disconnect(cable));
        fake.levels.insert(at(2), (0.0, 0.1));
        levels.listen(&song, &mut fake, None, 11.0);
        assert_eq!(levels.lost(kit), None);
    }

    #[test]
    fn a_control_cable_shows_the_value_that_comes_out_of_it() {
        let mut song = Song::new();
        let master = song.master().id;
        let knobs = song.add_machine("", MachineKind::Macro, (0, 0)).unwrap();
        let cable = song.connect(knobs, master, graph::plain_control(2, 0)).unwrap();
        let (mut fake, mut levels) = (Fake::new(), Levels::default());
        fake.live.insert(ParamTarget { machine: knobs, param: 2 }, 0.75);
        levels.listen(&song, &mut fake, None, 0.0);
        assert_eq!(levels.cable(cable), 0.75);
    }
}
