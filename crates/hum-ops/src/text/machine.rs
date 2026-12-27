//! Machines as lines: `Bass  type=Growl ins=02 Cutoff=800Hz "Osc 1 Level"=-6dB`, and what there is to choose from.

use super::find::{self, new_name, param_label};
use super::names::{in_quotes, loose, quote, setting, short, unknown, words, Setting};
use super::units::{parse_number, read_instrument, read_switch};
use super::value::{Scale, Voice};
use hum_link::{Link, PluginChoice};
use hum_song::{Machine, MachineId, MachineKind, MidiSource, ParamTarget, Song, MACRO_KNOBS};

/// Settings of a machine line that are not parameters. A parameter with such a name stands in quotes.
const OWN: [&str; 17] = ["solo", "type", "name", "knobs", "at", "ins", "instrument", "muted", "mute", "bypassed", "bypass", "device", "sound", "preset", "to", "gain", "pan"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Number {
    /// The next free one, if the machine takes notes.
    #[default]
    Free,
    None,
    This(u8),
}

/// What a line says of a machine.
#[derive(Clone, Debug, Default)]
pub struct MachineLine {
    pub name: String,
    pub kind: Option<String>,
    pub rename: Option<String>,
    pub at: Option<(i32, i32)>,
    pub number: Number,
    pub muted: Option<bool>,
    pub bypassed: Option<bool>,
    pub solo: Option<bool>,
    pub device: Option<String>,
    pub sound: Option<String>,
    /// Names for the knobs of a macro; an empty one leaves a knob as it is.
    pub knobs: Vec<String>,
    /// Where its sound goes, if the line says it: names of machines, or whole cables without their beginning.
    pub to: Option<Vec<String>>,
    pub params: Vec<(String, String)>,
}

pub fn read_place(text: &str) -> Result<(i32, i32), String> {
    let place = text.split_once(',').and_then(|(x, y)| Some((x.trim().parse::<i32>().ok()?, y.trim().parse::<i32>().ok()?)));
    place.filter(|(x, y)| x.abs() < 1_000_000 && y.abs() < 1_000_000).ok_or_else(|| {
        format!("\"{}\" is not a place in the machine view: write two whole numbers, like at=20,4.", short(text, 30))
    })
}

/// `Filter, Dirt,, Space`; a comma within a name has a backslash before it.
pub fn read_knobs(text: &str) -> Result<Vec<String>, String> {
    let names: Vec<_> = text.replace("\\,", "\0").split(',').map(|name| name.trim().replace('\0', ",")).collect();
    if names.len() > MACRO_KNOBS as usize {
        return Err(format!("A macro has {MACRO_KNOBS} knobs, and these are {} names.", names.len()));
    }
    Ok(names)
}

impl MachineLine {
    /// `text` begins with the machine's name.
    pub fn read(text: &str) -> Result<Self, String> {
        let words = words(text);
        let is_flag = |word: &str| ["muted", "bypassed", "solo"].contains(&word.to_lowercase().as_str());
        let name = words.iter().take_while(|word| setting(word).is_none() && !is_flag(word)).count();
        if name == 0 {
            return Err("A line for a machine begins with its name: Bass type=Growl Cutoff=800Hz.".into());
        }
        let mut line = Self { name: words[..name].join(" "), ..Self::default() };
        for word in &words[name..] {
            match setting(word) {
                Some(setting) => line.set(setting)?,
                None if word.eq_ignore_ascii_case("muted") => line.muted = Some(true),
                None if word.eq_ignore_ascii_case("bypassed") => line.bypassed = Some(true),
                None if word.eq_ignore_ascii_case("solo") => line.solo = Some(true),
                None => return Err(format!("\"{}\" is not understood: write settings as NAME=VALUE, with quotes around a name or value that has blanks.", short(word, 40))),
            }
        }
        Ok(line)
    }

    fn set(&mut self, setting: Setting) -> Result<(), String> {
        let Setting { key, value, quoted_key } = setting;
        let own = key.to_lowercase();
        if !quoted_key && ["params", "parameters"].contains(&own.as_str()) {
            return Err(format!("In a line the parameters stand one by one, without \"{key}\": {} type=Growl \"Filter 1 Cutoff\"=800Hz Volume=-3dB.", self.name));
        }
        if quoted_key || !OWN.contains(&own.as_str()) {
            self.params.push((key, value));
            return Ok(());
        }
        match own.as_str() {
            "type" => self.kind = Some(value),
            "name" => self.rename = Some(value),
            "knobs" => self.knobs = read_knobs(&value)?,
            "at" => self.at = Some(read_place(&value)?),
            "ins" | "instrument" => {
                self.number = if value.eq_ignore_ascii_case("none") { Number::None } else { Number::This(read_instrument(&value)?) }
            }
            "muted" | "mute" => self.muted = Some(read_switch(&value)?),
            "bypassed" | "bypass" => self.bypassed = Some(read_switch(&value)?),
            "solo" => self.solo = Some(read_switch(&value)?),
            "device" => self.device = Some(value),
            "sound" | "preset" => self.sound = Some(value),
            // "[]" is how the form for one machine says it.
            "to" if ["none", "[]"].contains(&value.trim().to_lowercase().as_str()) => self.to = Some(Vec::new()),
            "to" => self.to = Some(value.split(',').map(|to| to.trim().to_owned()).filter(|to| !to.is_empty()).collect()),
            _ => {
                return Err(format!(
                    "A machine has no {own} of its own: how loud it is and where it stands is on its cables, like {} -> Master gain=-6dB pan=-0.3. \
                     If you mean a parameter with this name, put it in quotes: \"{key}\"=...",
                    self.name
                ))
            }
        }
        Ok(())
    }
}

/// Hum's own machines, with the words for them.
const OWN_KINDS: [(&str, &str); 5] = [
    ("tape", "plays the audio clips of a lane (a lane makes its own when it needs one)"),
    ("macro", "eight knobs that do nothing by themselves: cables carry them to any parameters, each with its own curve"),
    ("note_hub", "takes notes and passes them on to several machines, each cable with its own rule"),
    ("midi_in", "notes and controllers from outside; device=\"NAME\" for one device"),
    ("master", "the way out; every song has exactly one"),
];

/// Something that a machine can be made of.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Own(MachineKind),
    Plugin(PluginChoice),
}

pub fn own_kinds() -> impl Iterator<Item = (&'static str, &'static str)> {
    OWN_KINDS.into_iter().take(4)
}

/// The word for a machine's type that leads back to it.
pub fn type_word(plugins: &[PluginChoice], machine: &Machine) -> String {
    match &machine.kind {
        MachineKind::Master => "master".into(),
        MachineKind::Tape => "tape".into(),
        MachineKind::Macro => "macro".into(),
        MachineKind::NoteHub => "note_hub".into(),
        MachineKind::MidiIn(_) => "midi_in".into(),
        MachineKind::Plugin(plugin) => {
            let mut same = plugins.iter().filter(|choice| choice.name.eq_ignore_ascii_case(&plugin.name));
            let is_only = same.next().is_some_and(|choice| choice.id == plugin.id) && same.next().is_none();
            quote(if is_only && own_kind(&plugin.name).is_none() { &plugin.name } else { &plugin.id })
        }
    }
}

/// Whether a word names the type that a machine has.
pub fn is_type(plugins: &[PluginChoice], machine: &Machine, word: &str) -> bool {
    let is_plugin = matches!(&machine.kind, MachineKind::Plugin(plugin) if plugin.id == word || plugin.name.eq_ignore_ascii_case(word));
    is_plugin
        || match (choice(plugins, word), &machine.kind) {
            (Ok(Choice::Plugin(choice)), MachineKind::Plugin(plugin)) => choice.id == plugin.id,
            (Ok(Choice::Own(MachineKind::MidiIn(_))), MachineKind::MidiIn(_)) => true,
            (Ok(Choice::Own(kind)), own) => kind == *own,
            _ => false,
        }
}

fn own_kind(text: &str) -> Option<MachineKind> {
    Some(match loose(text).as_str() {
        "tape" => MachineKind::Tape,
        "macro" | "macros" | "knobs" => MachineKind::Macro,
        "notehub" | "hub" => MachineKind::NoteHub,
        "midiin" | "midi" => MachineKind::MidiIn(MidiSource::All),
        "master" => MachineKind::Master,
        _ => return None,
    })
}

/// What a word for a type means: one of Hum's own machines, or a plugin by its name or id.
pub fn choice(plugins: &[PluginChoice], text: &str) -> Result<Choice, String> {
    let text = text.trim();
    let by = |is_it: &dyn Fn(&PluginChoice) -> bool| plugins.iter().find(|plugin| is_it(plugin)).cloned().map(Choice::Plugin);
    let found = by(&|plugin| plugin.id == text)
        .or_else(|| by(&|plugin| plugin.name.eq_ignore_ascii_case(text)))
        .or_else(|| own_kind(text).map(Choice::Own))
        .or_else(|| by(&|plugin| plugin.id.eq_ignore_ascii_case(text) || (!loose(text).is_empty() && loose(&plugin.name) == loose(text))));
    found.ok_or_else(|| {
        let names: Vec<_> = plugins.iter().map(|plugin| plugin.name.clone()).chain(own_kinds().map(|kind| kind.0.to_owned())).collect();
        let text = unknown("type", text, &names).replace("There is no type", "There is no plugin or machine type");
        format!("{text} machine_types shows what each of them is.")
    })
}

/// A place for a new machine near the others: what makes sound stands left of what it goes to.
pub fn free_place(song: &Song, makes_sound: bool) -> (i32, i32) {
    let master = song.master().place;
    let x = master.0 - if makes_sound { 52 } else { 26 };
    let taken = |y: i32| song.machines.iter().any(|machine| (machine.place.0 - x).abs() < 22 && (machine.place.1 - y).abs() < 5);
    (0..400).flat_map(|n| [n * 6, -n * 6]).map(|y| master.1 + y).find(|&y| !taken(y)).map_or((x, master.1), |y| (x, y))
}

/// Adds the machine that a line describes, without its sound, its parameters and its cables. `old` is a song that may
/// have it already: then what the plugin holds comes along, and it works for a plugin that is missing here too.
pub fn add(song: &mut Song, link: &mut dyn Link, line: &MachineLine, old: Option<&Song>) -> Result<MachineId, String> {
    // A place that is given is kept, and so are all others from now on.
    song.tidy &= line.at.is_none();
    let kind = line.kind.as_deref().ok_or_else(|| format!("{} needs a type: write {} type=Growl. machine_types shows what there is.", line.name, line.name))?;
    let name = new_name(&line.name);
    let known = old.and_then(|old| {
        let machine = find::machine(old, &line.name).ok().and_then(|id| old.machine(id));
        let fits = |machine: &&Machine| matches!(&machine.kind, MachineKind::Plugin(plugin) if plugin.id == kind || plugin.name.eq_ignore_ascii_case(kind));
        machine.filter(fits)
    });
    if let Some(known) = known {
        let place = line.at.unwrap_or(known.place);
        let MachineKind::Plugin(plugin) = known.kind.clone() else { return Err("not a plugin".into()) };
        let mut params = known.params.clone();
        params.iter_mut().for_each(|param| param.value = param.default);
        let id = song.add_plugin(&name, plugin, known.ports.clone(), params, place)?;
        // Under its old number the engine knows the plugin again and does not load it anew.
        let kept = if song.machine(known.id).is_none() { known.id } else { id };
        let machine = song.machine_mut(id).ok_or("the machine is gone")?;
        // An empty name was given one.
        (machine.id, machine.name, machine.state) = (kept, name, known.state.clone());
        return Ok(kept);
    }
    let id = match choice(&link.plugins(), kind)? {
        Choice::Own(MachineKind::MidiIn(_)) => {
            let source = line.device.clone().map_or(MidiSource::All, MidiSource::Device);
            song.add_machine(&name, MachineKind::MidiIn(source), line.at.unwrap_or_else(|| free_place(song, true)))?
        }
        Choice::Own(kind) => song.add_machine(&name, kind, line.at.unwrap_or_else(|| free_place(song, true)))?,
        Choice::Plugin(plugin) => {
            let template = link.template(&plugin.format, &plugin.id).map_err(|why| format!("{} could not be loaded: {why}", plugin.name))?;
            let place = line.at.unwrap_or_else(|| free_place(song, !template.ports.note_in.is_empty()));
            song.add_plugin(&name, template.plugin, template.ports, template.params, place)?
        }
    };
    Ok(id)
}

/// Finds a sound of a plugin by its name, alone or with its group before it.
pub fn find_sound(sounds: &[(String, String)], text: &str, machine: &str) -> Result<usize, String> {
    let full = |sound: &(String, String)| if sound.0.is_empty() { sound.1.clone() } else { format!("{}/{}", sound.0, sound.1) };
    let by = |is_it: &dyn Fn(&(String, String)) -> bool| sounds.iter().position(|sound| is_it(sound));
    let only = |is_it: &dyn Fn(&(String, String)) -> bool| {
        let mut found = sounds.iter().enumerate().filter(|(_, sound)| is_it(sound));
        found.next().filter(|_| found.next().is_none()).map(|(index, _)| index)
    };
    let wanted = loose(text);
    // Some plugins have a sound once for each of their bodies: "Old Flats (Round)" and "Old Flats (Wood)". The name
    // without its bracket means the first of them.
    let is_variant = |name: &str| name.to_lowercase().strip_prefix(&text.to_lowercase()).is_some_and(|rest| rest.starts_with(" (") && rest.ends_with(')'));
    let found = by(&|sound| full(sound).eq_ignore_ascii_case(text) || sound.1.eq_ignore_ascii_case(text))
        .or_else(|| by(&|sound| !wanted.is_empty() && (is_variant(&sound.1) || is_variant(&full(sound)))))
        .or_else(|| only(&|sound| !wanted.is_empty() && (loose(&full(sound)) == wanted || loose(&sound.1) == wanted)))
        .or_else(|| only(&|sound| wanted.len() > 2 && loose(&full(sound)).contains(&wanted)));
    found.ok_or_else(|| {
        if sounds.is_empty() {
            return format!("{machine} has no sounds to choose from; set its parameters instead.");
        }
        let names: Vec<_> = sounds.iter().map(full).collect();
        let text = unknown("sound", text, &names).replacen("There is no", &format!("{machine} has no"), 1);
        format!("{text} machine_read lists them.")
    })
}

/// What of a line can be changed on a machine that is there: name, place, switches. Not its parameters.
pub fn change(song: &mut Song, id: MachineId, line: &MachineLine) -> Result<(), String> {
    if let Some(name) = &line.rename {
        if song.machines.iter().any(|machine| machine.id != id && machine.name.eq_ignore_ascii_case(name)) {
            return Err(format!("There is a machine called \"{name}\" already."));
        }
        let old = song.machine(id).map(|machine| machine.name.clone()).unwrap_or_default();
        song.rename_machine(id, name)?;
        // Instruments and tracks that were called like the machine go on being so.
        song.instruments.iter_mut().filter(|instrument| instrument.machine == id && instrument.name == old).for_each(|i| i.name = name.clone());
    }
    if let Some(place) = line.at {
        song.move_machine(id, place)?;
    }
    if let Number::This(number) = line.number {
        match find::instrument_of(song, id) {
            Some(old) => song.renumber_instrument(old, number, true)?,
            None => _ = song.add_instrument(id, Some(number), "")?,
        }
    }
    let can_be_solo = song.can_be_solo(id);
    let machine = song.machine_mut(id).ok_or("the machine is gone")?;
    if !line.knobs.is_empty() && machine.kind != MachineKind::Macro {
        return Err(format!("{} has no knobs to name: only a macro has.", line.name));
    }
    for (param, name) in machine.params.iter_mut().zip(&line.knobs).filter(|(_, name)| !name.is_empty()) {
        param.name.clone_from(name);
    }
    if line.solo == Some(true) && !can_be_solo {
        return Err(format!("{} cannot be solo: only a machine that gives sound can, and not the master.", line.name));
    }
    machine.solo = line.solo.unwrap_or(machine.solo);
    machine.muted = line.muted.unwrap_or(machine.muted);
    machine.bypassed = line.bypassed.unwrap_or(machine.bypassed);
    if let (Some(device), MachineKind::MidiIn(source)) = (&line.device, &mut machine.kind) {
        *source = if device.eq_ignore_ascii_case("all") { MidiSource::All } else { MidiSource::Device(device.clone()) };
    }
    Ok(())
}

/// Sets parameters from their words; answers what they are now, like `Cutoff = 800 Hz (was 200 Hz)`. What did not come
/// out as it was wanted goes to the `notes`.
pub fn set_params(
    song: &mut Song,
    voice: &mut dyn Voice,
    id: MachineId,
    params: &[(String, String)],
    notes: &mut Vec<String>,
) -> Result<Vec<String>, String> {
    let mut changes = Vec::new();
    for (name, value) in params {
        let machine = song.machine(id).ok_or("the machine is gone")?;
        let target = ParamTarget { machine: id, param: find::param(song, machine, name)? };
        let label = param_label(machine, target.param);
        let mut scale = Scale::new(song, voice, target)?;
        let plain = scale.read(value)?;
        let (now, before) = (scale.show(plain), scale.show(song.target(target)?.value));
        changes.push(if now == before { format!("{label} = {now}") } else { format!("{label} = {now} (was {before})") });
        notes.extend(scale.snapped(value, plain).map(|note| format!("{}: {note}.", find::target_name(song, target))));
        song.set_param(target, plain)?;
    }
    Ok(changes)
}

/// A parameter's name as the key of a setting: in quotes if it could be taken for a setting of the machine.
fn param_key(label: &str) -> String {
    if OWN.contains(&label.to_lowercase().as_str()) || parse_number(label).is_some() { in_quotes(label) } else { quote(label) }
}

/// The parameters that do not stand at their defaults, as settings.
pub fn changed_params(song: &Song, voice: &mut dyn Voice, machine: &Machine) -> Vec<String> {
    let labels = find::param_labels(machine);
    let mut changed = Vec::new();
    for (param, label) in machine.params.iter().zip(&labels) {
        if param.value == param.default {
            continue;
        }
        let target = ParamTarget { machine: machine.id, param: param.id };
        if let Ok(mut scale) = Scale::new(song, voice, target) {
            changed.push(format!("{}={}", param_key(label), scale.exact(param.value)));
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_is_found_by_its_name_with_or_without_its_group_and_bracket() {
        let sounds = [("Init", "Init (Round)"), ("Dub", "Old Flats (Round)"), ("Dub", "Old Flats (Wood)"), ("Dub", "Big Knob"), ("Echo", "Big Knob Two")];
        let sounds = sounds.map(|(group, name)| (group.to_owned(), name.to_owned()));
        let find = |text: &str| find_sound(&sounds, text, "Bass");
        assert_eq!(find("old flats"), Ok(1));
        assert_eq!(find("Dub/Old Flats"), Ok(1));
        assert_eq!(find("Old Flats (Wood)"), Ok(2));
        assert_eq!((find("big knob"), find("bigknob"), find("knob two")), (Ok(3), Ok(3), Ok(4)));
        assert!(find("Old").unwrap_err().contains("Bass has no sound \"Old\""));
        assert!(find("").is_err());
    }

    #[test]
    fn a_line_with_a_list_of_parameters_is_told_how_to_write_them() {
        assert!(MachineLine::read("Echo type=Dubwise params={Mix=100%}").unwrap_err().contains("one by one"));
        assert_eq!(MachineLine::read("Echo \"Params\"=3").unwrap().params, [("Params".to_owned(), "3".to_owned())]);
    }
}
