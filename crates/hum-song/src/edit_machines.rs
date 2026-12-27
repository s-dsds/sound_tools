//! Changing machines and the instrument list. Every function does all of its work or refuses and changes nothing.

use crate::error::finite;
use crate::{Column, Edit, EditError, EnvTarget, Instrument, Lane, Machine, MachineId, MachineKind, Note, Param};
use crate::{ParamTarget, Pattern, PluginRef, PortSide, Ports, Song};
use std::sync::Arc;

/// Knobs of a macro machine.
pub const MACRO_KNOBS: u32 = 8;

impl Ports {
    /// The names of one of the four lists.
    pub fn side(&self, side: PortSide) -> &[String] {
        match side {
            PortSide::AudioIn => &self.audio_in,
            PortSide::AudioOut => &self.audio_out,
            PortSide::NoteIn => &self.note_in,
            PortSide::NoteOut => &self.note_out,
        }
    }
}

impl MachineKind {
    /// The ports a built-in machine has. A plugin brings its own.
    pub fn ports(&self) -> Ports {
        let one = |name: &str| vec![name.to_owned()];
        match self {
            MachineKind::Master => Ports { audio_in: one("In"), ..Ports::default() },
            MachineKind::Tape => Ports { audio_out: one("Out"), ..Ports::default() },
            MachineKind::NoteHub => Ports { note_in: one("In"), note_out: one("Out"), ..Ports::default() },
            MachineKind::MidiIn(_) => Ports { note_out: one("Out"), ..Ports::default() },
            MachineKind::Macro | MachineKind::Plugin(_) => Ports::default(),
        }
    }

    /// The parameters a built-in machine starts with.
    pub fn params(&self) -> Vec<Param> {
        match self {
            MachineKind::Master => Song::new().master().params.clone(),
            MachineKind::Macro => (0..MACRO_KNOBS).map(|id| Param::unit(id, &format!("Knob {}", id + 1))).collect(),
            _ => Vec::new(),
        }
    }

    /// What it is, in a word or two.
    pub fn word(&self) -> &str {
        match self {
            MachineKind::Master => "Master",
            MachineKind::Plugin(plugin) if plugin.name.is_empty() => &plugin.id,
            MachineKind::Plugin(plugin) => &plugin.name,
            MachineKind::Tape => "Tape",
            MachineKind::Macro => "Macro",
            MachineKind::NoteHub => "Note hub",
            MachineKind::MidiIn(_) => "MIDI in",
        }
    }
}

impl Param {
    /// A parameter from 0 to 1 that stands at 0.
    pub fn unit(id: u32, name: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            module: String::new(),
            min: 0.0,
            max: 1.0,
            default: 0.0,
            value: 0.0,
            stepped: false,
            hidden: false,
            automatable: true,
        }
    }

    /// Makes sense of a range or value that is none. True if something had to change.
    pub(crate) fn tidy(&mut self) -> bool {
        let before = (self.min, self.max, self.default, self.value);
        if !self.min.is_finite() {
            self.min = 0.0;
        }
        if !self.max.is_finite() || self.max < self.min {
            self.max = self.min + 1.0;
        }
        // An infinite range would be lost in the file.
        if !(self.max - self.min).is_finite() {
            (self.min, self.max) = (0.0, 1.0);
        }
        let default = if self.default.is_finite() { self.default } else { self.min };
        self.default = default.clamp(self.min, self.max);
        self.value = if self.value.is_finite() { self.value.clamp(self.min, self.max) } else { self.default };
        before != (self.min, self.max, self.default, self.value)
    }
}

impl Machine {
    pub fn param(&self, id: u32) -> Option<&Param> {
        self.params.iter().find(|param| param.id == id)
    }
}

impl Song {
    /// Adds a plugin's machine. With an empty name it gets the plugin's, with a number behind if that is taken.
    pub fn add_plugin(
        &mut self,
        name: &str,
        plugin: PluginRef,
        ports: Ports,
        mut params: Vec<Param>,
        place: (i32, i32),
    ) -> Edit<MachineId> {
        if plugin.id.is_empty() {
            return Err(EditError::BadValue("a plugin is found by its id, which is empty here".to_owned()));
        }
        params.iter_mut().for_each(|param| _ = param.tidy());
        Ok(self.push_machine(name, MachineKind::Plugin(plugin), ports, params, place))
    }

    /// Adds a built-in machine (not a master, of which there is one) with its ports and parameters.
    pub fn add_machine(&mut self, name: &str, kind: MachineKind, place: (i32, i32)) -> Edit<MachineId> {
        match kind {
            MachineKind::Master => Err(EditError::MasterStays),
            MachineKind::Plugin(_) => Err(EditError::NeedsPlugin),
            kind => {
                let (ports, params) = (kind.ports(), kind.params());
                Ok(self.push_machine(name, kind, ports, params, place))
            }
        }
    }

    fn push_machine(&mut self, name: &str, kind: MachineKind, ports: Ports, params: Vec<Param>, place: (i32, i32)) -> MachineId {
        let name = if name.is_empty() { self.free_machine_name(kind.word()) } else { name.to_owned() };
        let id = MachineId(self.fresh_id());
        let machine = Machine { id, name, kind, place, muted: false, bypassed: false, solo: false, ports, params, state: None };
        self.machines.push(Arc::new(machine));
        id
    }

    /// `base`, or `base 2` and so on if a machine is called that already.
    pub fn free_machine_name(&self, base: &str) -> String {
        free_name(base, |name| self.machines.iter().any(|machine| machine.name == name))
    }

    pub(crate) fn check_machine(&self, id: MachineId) -> Edit<&Machine> {
        self.machine(id).ok_or(EditError::NoMachine(id))
    }

    /// The parameter a target stands for.
    pub fn target(&self, target: ParamTarget) -> Edit<&Param> {
        let machine = self.check_machine(target.machine)?;
        machine.param(target.param).ok_or_else(|| EditError::NoParam { machine: machine.name.clone(), param: target.param })
    }

    pub fn rename_machine(&mut self, id: MachineId, name: &str) -> Edit {
        self.machine_mut(id).ok_or(EditError::NoMachine(id))?.name = name.to_owned();
        Ok(())
    }

    /// Puts a box somewhere by hand: from now on all of them stay where they are.
    pub fn move_machine(&mut self, id: MachineId, place: (i32, i32)) -> Edit {
        self.machine_mut(id).ok_or(EditError::NoMachine(id))?.place = place;
        self.tidy = false;
        Ok(())
    }

    /// Keeps a parameter's last value, brought into its range and to a whole number if it takes only those. Answers
    /// what was kept.
    pub fn set_param(&mut self, target: ParamTarget, plain: f64) -> Edit<f64> {
        let param = self.target(target)?;
        let plain = finite(plain, "a parameter's value")?.clamp(param.min, param.max.max(param.min));
        let plain = if param.stepped { plain.round() } else { plain };
        let machine = self.machine_mut(target.machine).ok_or(EditError::NoMachine(target.machine))?;
        machine.params.iter_mut().filter(|param| param.id == target.param).for_each(|param| param.value = plain);
        Ok(plain)
    }

    /// Removes a machine with all that would point at nothing without it: its cables, its instruments, and the
    /// columns, curves and envelopes for its parameters. Notes stay in the patterns. The master stays, and so does a
    /// tape machine while its lane has audio clips.
    pub fn remove_machine(&mut self, id: MachineId) -> Edit {
        if self.check_machine(id)?.kind == MachineKind::Master {
            return Err(EditError::MasterStays);
        }
        let has_audio = |lane: &&Arc<Lane>| lane.clips.iter().any(|clip| clip.content.is_audio());
        if let Some(lane) = self.lanes.iter().filter(|lane| lane.tape == Some(id)).find(has_audio) {
            return Err(EditError::TapeInUse { lane: lane.name.clone() });
        }
        self.machines.retain(|machine| machine.id != id);
        self.instruments.retain(|instrument| instrument.machine != id);
        for instrument in &mut self.instruments {
            instrument.z_param = instrument.z_param.filter(|target| target.machine != id);
        }
        let cables = self.cables.iter().filter(|cable| cable.from == id || cable.to == id);
        let cables: Vec<_> = cables.map(|cable| cable.id).collect();
        cables.into_iter().for_each(|cable| _ = self.disconnect(cable));
        self.drop_targets(|target| target.machine == id);
        for lane in self.lanes.iter_mut().filter(|lane| lane.tape == Some(id)) {
            Arc::make_mut(lane).tape = None;
        }
        Ok(())
    }

    /// Takes out the columns, curves and envelopes for some parameters. Patterns and lanes without them stay shared.
    pub(crate) fn drop_targets(&mut self, gone: impl Fn(ParamTarget) -> bool) {
        let is_gone = |column: &Column| matches!(column, Column::Param(param) if gone(param.target));
        let touches = |pattern: &Pattern| {
            pattern.curves.iter().any(|curve| gone(curve.target)) || pattern.tracks.iter().flat_map(|t| &t.columns).any(is_gone)
        };
        for pattern in self.patterns.iter_mut().filter(|pattern| touches(pattern)) {
            let pattern = Arc::make_mut(pattern);
            pattern.curves.retain(|curve| !gone(curve.target));
            pattern.tracks.iter_mut().for_each(|track| track.columns.retain(|column| !is_gone(column)));
        }
        self.drop_envelopes(|target| matches!(target, EnvTarget::Param(target) if gone(target)));
    }

    pub(crate) fn drop_envelopes(&mut self, gone: impl Fn(EnvTarget) -> bool) {
        for lane in self.lanes.iter_mut().filter(|lane| lane.envelopes.iter().any(|envelope| gone(envelope.target))) {
            Arc::make_mut(lane).envelopes.retain(|envelope| !gone(envelope.target));
        }
    }

    /// The machine whose level is the song's.
    pub fn master_id(&self) -> MachineId {
        self.master().id
    }

    /// Makes a machine playable from patterns under a number: the given one, or the lowest that is free. An empty
    /// name takes the machine's. If the machine has a parameter called "Offset", the sample-offset command sets it.
    pub fn add_instrument(&mut self, machine: MachineId, number: Option<u8>, name: &str) -> Edit<u8> {
        let player = self.check_machine(machine)?;
        if player.ports.note_in.is_empty() {
            return Err(EditError::TakesNoNotes(player.name.clone()));
        }
        let number = match number {
            Some(number) => self.check_number_is_free(number).map(|()| number)?,
            None => (1..=u8::MAX).find(|&n| self.instrument(n).is_none()).ok_or(EditError::NoFreeInstrument)?,
        };
        let offset = player.params.iter().find(|param| param.name.trim().eq_ignore_ascii_case("offset"));
        let instrument = Instrument {
            number,
            name: if name.is_empty() { player.name.clone() } else { name.to_owned() },
            machine,
            transpose: 0,
            offset_param: offset.map(|param| param.id),
            z_param: None,
        };
        self.put_instrument(instrument);
        Ok(number)
    }

    fn check_number_is_free(&self, number: u8) -> Edit {
        match self.instrument(number) {
            _ if number == 0 => Err(EditError::BadValue("instrument 00 stands for none; numbers go from 01 to FF".to_owned())),
            Some(taken) => Err(EditError::InstrumentTaken { number, name: taken.name.clone() }),
            None => Ok(()),
        }
    }

    fn put_instrument(&mut self, instrument: Instrument) {
        let at = self.instruments.partition_point(|other| other.number < instrument.number);
        self.instruments.insert(at, instrument);
    }

    /// For its name, transposition and the parameters of its commands.
    pub fn instrument_mut(&mut self, number: u8) -> Option<&mut Instrument> {
        self.instruments.iter_mut().find(|instrument| instrument.number == number)
    }

    pub fn rename_instrument(&mut self, number: u8, name: &str) -> Edit {
        self.instrument_mut(number).ok_or(EditError::NoInstrument(number))?.name = name.to_owned();
        Ok(())
    }

    /// Notes that name it stay in the patterns and are silent.
    pub fn remove_instrument(&mut self, number: u8) -> Edit<Instrument> {
        let at = self.instruments.iter().position(|instrument| instrument.number == number);
        Ok(self.instruments.remove(at.ok_or(EditError::NoInstrument(number))?))
    }

    /// Gives an instrument another number, which must be free. With `rewrite` the cells and tracks that name the old
    /// number follow, so that the song sounds as before.
    pub fn renumber_instrument(&mut self, from: u8, to: u8, rewrite: bool) -> Edit {
        self.instrument(from).ok_or(EditError::NoInstrument(from))?;
        if from == to {
            return Ok(());
        }
        self.check_number_is_free(to)?;
        let mut instrument = self.remove_instrument(from)?;
        instrument.number = to;
        self.put_instrument(instrument);
        for pattern in self.patterns.iter_mut().filter(|pattern| rewrite && pattern.names_instrument(from)) {
            for track in &mut Arc::make_mut(pattern).tracks {
                if track.instrument == from {
                    track.instrument = to;
                }
                for column in &mut track.columns {
                    let Column::Notes(notes) = column else { continue };
                    notes.cells.iter_mut().filter(|cell| cell.instrument == from).for_each(|cell| cell.instrument = to);
                }
            }
        }
        Ok(())
    }
}

impl Pattern {
    pub fn names_instrument(&self, number: u8) -> bool {
        self.instruments().contains(&number)
    }

    /// The numbers of all instruments that its notes and its tracks name, sorted.
    pub fn instruments(&self) -> Vec<u8> {
        let mut named = [false; 256];
        for track in &self.tracks {
            named[usize::from(track.instrument)] = true;
            for column in &track.columns {
                let Column::Notes(notes) = column else { continue };
                notes.cells.iter().for_each(|cell| named[usize::from(cell.instrument)] = true);
            }
        }
        (1..=u8::MAX).filter(|&number| named[usize::from(number)]).collect()
    }

    /// How many notes begin in it.
    pub fn note_count(&self) -> usize {
        let notes = self.tracks.iter().flat_map(|track| &track.columns).filter_map(|column| match column {
            Column::Notes(notes) => Some(notes),
            Column::Param(_) => None,
        });
        notes.flat_map(|notes| &notes.cells).filter(|cell| matches!(cell.note, Note::Key(_))).count()
    }
}

/// `base`, or `base 2`, `base 3` and so on until none is called that.
pub(crate) fn free_name(base: &str, is_taken: impl Fn(&str) -> bool) -> String {
    if !is_taken(base) {
        return base.to_owned();
    }
    // Counting on from the number that is there: "Bass 2" is followed by "Bass 3".
    let stem = base.trim_end_matches(|c: char| c.is_ascii_digit());
    let (stem, first) = match base[stem.len()..].parse::<u32>() {
        Ok(number) if stem.ends_with(' ') && stem.trim() != "" => (stem.trim_end(), number.saturating_add(1)),
        _ => (base, 2),
    };
    let mut names = (first..=u32::MAX).map(|number| format!("{stem} {number}"));
    names.find(|name| !is_taken(name)).unwrap_or_else(|| base.to_owned())
}
