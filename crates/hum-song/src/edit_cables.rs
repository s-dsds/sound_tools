//! Connecting machines. Every function does all of its work or refuses and changes nothing.

use crate::error::finite;
use crate::{Cable, CableId, CableKind, Edit, EditError, EnvTarget, Machine, MachineId, NoteRule, ParamTarget, PortSide};
use crate::{MachineKind, Song, Transfer};

/// One end of a sound or note cable: a machine and the number of its port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plug {
    pub machine: MachineId,
    pub port: u16,
}

/// The first port.
impl From<MachineId> for Plug {
    fn from(machine: MachineId) -> Self {
        Self { machine, port: 0 }
    }
}

impl From<(MachineId, u16)> for Plug {
    fn from((machine, port): (MachineId, u16)) -> Self {
        Self { machine, port }
    }
}

impl Transfer {
    /// Refuses points that are out of range or out of order.
    pub fn check(&self) -> Edit {
        for &(from, to) in &self.points {
            if !(0.0..=1.0).contains(&from) || !(0.0..=1.0).contains(&to) {
                return Err(EditError::BadValue(format!("a transfer curve stays within 0 and 1; ({from}, {to}) does not")));
            }
        }
        if self.points.windows(2).any(|pair| pair[0].0 > pair[1].0) {
            return Err(EditError::BadValue("the points of a transfer curve must go from left to right".to_owned()));
        }
        Ok(())
    }
}

impl NoteRule {
    /// Refuses keys, channels and curves that do not exist.
    pub fn check(&self) -> Edit {
        self.velocity.check()?;
        if self.key_low > self.key_high || self.key_high > 127 {
            let why = format!("keys pass from a lowest to a highest one, up to 127; not {} to {}", self.key_low, self.key_high);
            return Err(EditError::BadValue(why));
        }
        match self.channel.filter(|&channel| channel > 15) {
            Some(channel) => Err(EditError::BadValue(format!("channels go from 0 to 15, not {channel}"))),
            None => Ok(()),
        }
    }
}

impl CableKind {
    pub fn word(&self) -> &'static str {
        match self {
            CableKind::Audio { .. } => "audio",
            CableKind::Notes { .. } => "notes",
            CableKind::Control { .. } => "control",
        }
    }

    /// Both ends of the cable are the same, whatever its rule.
    fn same_ends(&self, other: &CableKind) -> bool {
        use CableKind::{Audio, Control, Notes};
        match (self, other) {
            (Audio { from_port: a, to_port: b, .. }, Audio { from_port: c, to_port: d, .. }) => (a, b) == (c, d),
            (Notes { from_port: a, to_port: b, .. }, Notes { from_port: c, to_port: d, .. }) => (a, b) == (c, d),
            (Control { knob: a, param: b, .. }, Control { knob: c, param: d, .. }) => (a, b) == (c, d),
            _ => false,
        }
    }

    /// The rule on the cable makes sense.
    pub(crate) fn check_rule(&self) -> Edit {
        match self {
            CableKind::Audio { gain, pan, .. } => {
                finite((*gain).into(), "the gain")?;
                if !(-1.0..=1.0).contains(pan) {
                    return Err(EditError::BadValue(format!("the pan goes from -1 (left) to 1 (right), not {pan}")));
                }
                Ok(())
            }
            CableKind::Notes { rule, .. } => rule.check(),
            CableKind::Control { transfer, .. } => transfer.check(),
        }
    }
}

fn check_port(machine: &Machine, side: PortSide, port: u16) -> Edit {
    let there = machine.ports.side(side);
    if usize::from(port) < there.len() {
        return Ok(());
    }
    Err(EditError::NoPort { machine: machine.name.clone(), side, port, there: there.to_vec() })
}

/// Plugins whose further outputs only repeat what is in the first one: the microphones of Drummer. Nothing is lost there.
const REPEATING: [&str; 1] = ["com.dsds.drummer"];

impl Song {
    /// Sound at unity gain. A machine alone stands for its first port: `connect_audio(synth, master)`.
    pub fn connect_audio(&mut self, from: impl Into<Plug>, to: impl Into<Plug>) -> Edit<CableId> {
        let (from, to) = (from.into(), to.into());
        let kind = CableKind::Audio { from_port: from.port, to_port: to.port, gain: 1.0, pan: 0.0 };
        self.connect(from.machine, to.machine, kind)
    }

    pub fn connect_notes(&mut self, from: impl Into<Plug>, to: impl Into<Plug>, rule: NoteRule) -> Edit<CableId> {
        let (from, to) = (from.into(), to.into());
        self.connect(from.machine, to.machine, CableKind::Notes { from_port: from.port, to_port: to.port, rule })
    }

    /// The parameter `knob` moves the parameter `param` through a curve.
    pub fn connect_control(&mut self, knob: ParamTarget, param: ParamTarget, transfer: Transfer) -> Edit<CableId> {
        self.connect(knob.machine, param.machine, CableKind::Control { knob: knob.param, param: param.param, transfer })
    }

    /// Any kind of cable, with its rule. Refuses ends that do not exist, a second cable between the same ends, and
    /// a loop of sound and note cables.
    pub fn connect(&mut self, from: MachineId, to: MachineId, kind: CableKind) -> Edit<CableId> {
        self.check_cable(from, to, &kind, &self.cables)?;
        let id = CableId(self.fresh_id());
        self.cables.push(Cable { id, from, to, muted: false, kind });
        Ok(id)
    }

    /// Whether such a cable could be there next to `others`.
    pub(crate) fn check_cable(&self, from: MachineId, to: MachineId, kind: &CableKind, others: &[Cable]) -> Edit {
        let (source, sink) = (self.check_machine(from)?, self.check_machine(to)?);
        match *kind {
            CableKind::Audio { from_port, to_port, .. } => {
                check_port(source, PortSide::AudioOut, from_port)?;
                check_port(sink, PortSide::AudioIn, to_port)?;
            }
            CableKind::Notes { from_port, to_port, .. } => {
                check_port(source, PortSide::NoteOut, from_port)?;
                check_port(sink, PortSide::NoteIn, to_port)?;
            }
            CableKind::Control { knob, param, .. } => {
                self.target(ParamTarget { machine: from, param: knob })?;
                self.target(ParamTarget { machine: to, param })?;
                if (from, knob) == (to, param) {
                    return Err(EditError::Loop(vec![source.name.clone(); 2]));
                }
            }
        }
        kind.check_rule()?;
        let same = |cable: &&Cable| cable.from == from && cable.to == to && cable.kind.same_ends(kind);
        if let Some(cable) = others.iter().find(same) {
            return Err(EditError::AlreadyConnected(cable.id));
        }
        if !matches!(kind, CableKind::Control { .. }) {
            if let Some(way) = path(others, to, from) {
                let name = |id| self.machine(id).map_or(String::new(), |machine| machine.name.clone());
                return Err(EditError::Loop(std::iter::once(from).chain(way).map(name).collect()));
            }
        }
        Ok(())
    }

    /// Also removes the envelopes that moved its gain.
    pub fn disconnect(&mut self, id: CableId) -> Edit<Cable> {
        let at = self.cables.iter().position(|cable| cable.id == id).ok_or(EditError::NoCable(id))?;
        self.drop_envelopes(|target| target == EnvTarget::CableGain(id));
        Ok(self.cables.remove(at))
    }

    pub fn cable(&self, id: CableId) -> Option<&Cable> {
        self.cables.iter().find(|cable| cable.id == id)
    }

    fn cable_mut(&mut self, id: CableId) -> Edit<&mut Cable> {
        self.cables.iter_mut().find(|cable| cable.id == id).ok_or(EditError::NoCable(id))
    }

    pub fn mute_cable(&mut self, id: CableId, muted: bool) -> Edit {
        self.cable_mut(id)?.muted = muted;
        Ok(())
    }

    /// Linear; a negative gain turns the wave upside down.
    pub fn set_cable_gain(&mut self, id: CableId, new: f32) -> Edit {
        finite(new.into(), "the gain")?;
        match &mut self.cable_mut(id)?.kind {
            CableKind::Audio { gain, .. } => *gain = new,
            _ => return Err(EditError::WrongCable { cable: id, wanted: "audio" }),
        }
        Ok(())
    }

    /// -1 left, 0 middle, 1 right.
    pub fn set_cable_pan(&mut self, id: CableId, new: f32) -> Edit {
        if !(-1.0..=1.0).contains(&new) {
            return Err(EditError::BadValue(format!("the pan goes from -1 (left) to 1 (right), not {new}")));
        }
        match &mut self.cable_mut(id)?.kind {
            CableKind::Audio { pan, .. } => *pan = new,
            _ => return Err(EditError::WrongCable { cable: id, wanted: "audio" }),
        }
        Ok(())
    }

    pub fn set_note_rule(&mut self, id: CableId, new: NoteRule) -> Edit {
        new.check()?;
        match &mut self.cable_mut(id)?.kind {
            CableKind::Notes { rule, .. } => *rule = new,
            _ => return Err(EditError::WrongCable { cable: id, wanted: "notes" }),
        }
        Ok(())
    }

    /// The curve of a control cable. That of velocities is in the note rule.
    pub fn set_transfer(&mut self, id: CableId, new: Transfer) -> Edit {
        new.check()?;
        match &mut self.cable_mut(id)?.kind {
            CableKind::Control { transfer, .. } => *transfer = new,
            _ => return Err(EditError::WrongCable { cable: id, wanted: "control" }),
        }
        Ok(())
    }

    pub fn cables_into(&self, machine: MachineId) -> impl Iterator<Item = &Cable> {
        self.cables.iter().filter(move |cable| cable.to == machine)
    }

    pub fn cables_out_of(&self, machine: MachineId) -> impl Iterator<Item = &Cable> {
        self.cables.iter().filter(move |cable| cable.from == machine)
    }

    /// Sound outputs without a cable, of machines of which another output has one: what is sent there is lost, and likely
    /// by mistake.
    pub fn outputs_without_cable(&self) -> Vec<(MachineId, u16)> {
        let mut found = Vec::new();
        let repeats = |kind: &MachineKind| matches!(kind, MachineKind::Plugin(plugin) if REPEATING.contains(&plugin.id.as_str()));
        for machine in self.machines.iter().filter(|machine| machine.ports.audio_out.len() > 1 && !repeats(&machine.kind)) {
            let ports = self.cables_out_of(machine.id).filter_map(|cable| match cable.kind {
                CableKind::Audio { from_port, .. } => Some(from_port),
                _ => None,
            });
            let used: Vec<u16> = ports.collect();
            if !used.is_empty() {
                let all = 0..machine.ports.audio_out.len().min(usize::from(u16::MAX)) as u16;
                found.extend(all.filter(|port| !used.contains(port)).map(|port| (machine.id, port)));
            }
        }
        found
    }
}

/// The machines on a way along sound and note cables, both ends included. From a machine to itself it is that one.
fn path(cables: &[Cable], from: MachineId, to: MachineId) -> Option<Vec<MachineId>> {
    let mut found = vec![(from, 0)];
    let mut next = 0;
    while let Some(&(here, _)) = found.get(next) {
        if here == to {
            let mut way = vec![here];
            while next > 0 {
                next = found[next].1;
                way.push(found[next].0);
            }
            way.reverse();
            return Some(way);
        }
        let wires = cables.iter().filter(|cable| cable.from == here && !matches!(cable.kind, CableKind::Control { .. }));
        for cable in wires {
            if !found.iter().any(|&(seen, _)| seen == cable.to) {
                found.push((cable.to, next));
            }
        }
        next += 1;
    }
    None
}
