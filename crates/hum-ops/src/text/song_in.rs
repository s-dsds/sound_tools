//! Makes a song of the text that [`song_out`](super::song_out) writes, or changes the open one by it.
//!
//! The text is read in stages, because the values of parameters are said in the plugins' own words and the plugins have
//! to be loaded for that: first the machines, then their sounds, then everything else. The mistakes of one stage
//! are answered together.

use super::cable::{self, read_transpose, CableLine};
use super::find::{self, new_name};
use super::machine::{self, MachineLine, Number};
use super::names::{setting, short, unquote, without_comment, words};
use super::pattern::{self, lines, Line, Mode};
use super::sequence::{read_head, write_lane, Fill, LaneHead};
use super::units::{parse_number, read_instrument, read_key, read_time};
use super::value::{Scale, Voice};
use crate::Workspace;
use hum_link::Link;
use hum_song::{Loop, LoopMode, MachineId, ParamTarget, Song, MASTER_TEMPO, MASTER_VOLUME, MAX_ROWS};
use std::path::{Path, PathBuf};

/// A part of the text, with the line it begins in.
#[derive(Debug)]
enum Part<'a> {
    Song(&'a str),
    Message(String),
    Loop(&'a str),
    Marker(&'a str),
    Machine(MachineLine),
    Instrument(&'a str),
    Cable(CableLine),
    Sample(&'a str),
    Pattern(&'a str, Vec<Line<'a>>),
    Lane(LaneHead<'a>, Vec<Line<'a>>),
}

/// The words a line of the text can begin with, outside of patterns and lanes.
const WORDS: [&str; 10] = ["song", "message", "loop", "marker", "machine", "instrument", "cable", "sample", "pattern", "lane"];
/// More mistakes than this say nothing new.
const MOST_MISTAKES: usize = 8;

fn first_word(line: &str) -> (String, &str) {
    let end = line.find(char::is_whitespace).unwrap_or(line.len());
    (line[..end].to_lowercase(), line[end..].trim())
}

/// The mistakes so far, as one refusal.
#[derive(Default)]
struct Mistakes(Vec<String>);

impl Mistakes {
    fn add(&mut self, line: usize, why: String) {
        self.0.push(if why.starts_with("Line ") { why } else { format!("Line {line}: {why}") });
    }

    fn check(&self) -> Result<(), String> {
        match self.0.len() {
            0 => Ok(()),
            1 => Err(self.0[0].clone()),
            many => {
                let more = if many > MOST_MISTAKES { format!("\nand {} more.", many - MOST_MISTAKES) } else { String::new() };
                Err(format!("{many} lines are wrong:\n{}{more}", self.0[..many.min(MOST_MISTAKES)].join("\n")))
            }
        }
    }
}

fn read_parts(text: &str) -> Result<Vec<(usize, Part<'_>)>, String> {
    let mut parts = Vec::new();
    let mut mistakes = Mistakes::default();
    let mut lines = lines(text).into_iter().peekable();
    while let Some((number, line)) = lines.next() {
        let line = without_comment(line);
        // Headings and fences around the text do no harm.
        if line.is_empty() || line.starts_with("```") || line.starts_with("# ") || line.eq_ignore_ascii_case("end") {
            continue;
        }
        let (word, rest) = first_word(line);
        let mut body = Vec::new();
        if word == "pattern" || word == "lane" {
            // Up to its end, or to what cannot be a part of it.
            while let Some((_, next)) = lines.peek() {
                let next = first_word(without_comment(next)).0;
                if WORDS.contains(&next.as_str()) {
                    break;
                }
                body.extend(lines.next());
                if next == "end" {
                    body.pop();
                    break;
                }
            }
        }
        let part = match word.as_str() {
            "song" => Ok(Part::Song(rest)),
            "message" => Ok(Part::Message(unquote(rest))),
            "loop" => Ok(Part::Loop(rest)),
            "marker" => Ok(Part::Marker(rest)),
            "machine" => MachineLine::read(rest).map(Part::Machine),
            "instrument" => Ok(Part::Instrument(rest)),
            "cable" => CableLine::read(rest).map(Part::Cable),
            "sample" => Ok(Part::Sample(rest)),
            "pattern" => Ok(Part::Pattern(rest, body)),
            "lane" => read_head(rest).map(|head| Part::Lane(head, body)),
            _ if line.contains("->") => CableLine::read(line).map(Part::Cable),
            _ => Err(format!("\"{}\" is not understood. A line begins with one of: {}. What stands in a pattern or a lane goes before its end.", short(line, 60), WORDS.join(", "))),
        };
        match part {
            Ok(part) => parts.push((number, part)),
            Err(why) => mistakes.add(number, why),
        }
    }
    mistakes.check()?;
    Ok(parts)
}

/// What reading the text came to.
#[derive(Debug, Default)]
pub struct Built {
    /// What was made or changed, by its name.
    pub done: Vec<String>,
    pub warnings: Vec<String>,
}

/// Does what the text says. With `anew` it is all of the song; otherwise what it names is added or changed and the rest
/// stays. Belongs into [`Workspace::together`]: after an error the song is half made.
pub fn build(ws: &mut Workspace, text: &str, anew: bool) -> Result<Built, String> {
    let parts = read_parts(text)?;
    if parts.is_empty() {
        return Err(format!("There is nothing in this text. Its lines begin with: {}. guide with topic=\"song_text\" shows a whole song.", WORDS.join(", ")));
    }
    let old = ws.song().clone();
    let mut built = Built::default();
    let folder = ws.folder().map(Path::to_path_buf);
    let machines: Vec<(usize, &MachineLine)> =
        parts.iter().filter_map(|(number, part)| if let Part::Machine(line) = part { Some((*number, line)) } else { None }).collect();

    let ids = ws.edit_linked("Build", |song, link| {
        if anew {
            // No part gets a number that one of the old song had: undo brings that back.
            *song = Song { next_id: song.next_id, ..Song::new() };
        }
        make_machines(song, link, &machines, &parts, &old, &mut built)
    })?;
    let sounds: Vec<_> = machines.iter().zip(&ids).filter_map(|((number, line), id)| Some((*number, *id, line.sound.as_deref()?))).collect();
    let mut mistakes = Mistakes::default();
    for &(number, id, sound) in &sounds {
        if let Err(why) = load_sound(ws, id, sound) {
            mistakes.add(number, why);
        }
    }
    mistakes.check()?;
    if !sounds.is_empty() {
        ws.capture("Sounds");
    }
    ws.edit_linked("Build", |song, link| {
        let mut maker = Maker { song, voice: link, old: &old, folder: folder.as_deref(), anew, built: &mut built };
        maker.settings(&parts)?;
        maker.params(&machines, &ids)?;
        maker.rest(&parts, &machines)
    })?;
    Ok(built)
}

pub fn load_sound(ws: &mut Workspace, id: MachineId, sound: &str) -> Result<String, String> {
    let name = find::machine_name(ws.song(), id);
    let sounds = ws.link().sounds(id);
    let index = machine::find_sound(&sounds, sound, &name)?;
    ws.link().load_sound(id, index).map_err(|why| format!("{name}: the sound could not be loaded: {why}"))?;
    Ok(sounds[index].1.clone())
}

fn make_machines(
    song: &mut Song,
    link: &mut dyn Link,
    machines: &[(usize, &MachineLine)],
    parts: &[(usize, Part)],
    old: &Song,
    built: &mut Built,
) -> Result<Vec<MachineId>, String> {
    let mut mistakes = Mistakes::default();
    let mut ids = Vec::with_capacity(machines.len());
    let known = song.machines.len();
    for &(number, line) in machines {
        match make_machine(song, link, line, old, &ids) {
            Ok(id) => ids.push(id),
            Err(why) => mistakes.add(number, why),
        }
    }
    mistakes.check()?;
    if song.machines.len() > known {
        let names: Vec<_> = song.machines[known..].iter().map(|machine| find::machine_name(song, machine.id)).collect();
        built.done.push(format!("machines {}", names.join(", ")));
    }
    // Numbers that the text gives come first, so that nobody else takes them.
    for &(number, ref part) in parts {
        if let Part::Instrument(text) = part {
            put_instrument(song, text).unwrap_or_else(|why| mistakes.add(number, why));
        }
    }
    for (&(number, line), &id) in machines.iter().zip(&ids) {
        if let Number::This(wanted) = line.number {
            let number_line = MachineLine { number: line.number, ..MachineLine::default() };
            if song.instrument(wanted).is_none_or(|there| there.machine != id) {
                machine::change(song, id, &number_line).unwrap_or_else(|why| mistakes.add(number, why));
            }
        }
    }
    for (&(number, line), &id) in machines.iter().zip(&ids) {
        let takes_notes = song.machine(id).is_some_and(|machine| !machine.ports.note_in.is_empty());
        if line.number == Number::Free && takes_notes && find::instrument_of(song, id).is_none() {
            if let Err(why) = song.add_instrument(id, None, "") {
                mistakes.add(number, why.to_string());
            }
        }
    }
    mistakes.check()?;
    Ok(ids)
}

/// `used` are those that lines before this one stand for: the same name again is another machine.
fn make_machine(song: &mut Song, link: &mut dyn Link, line: &MachineLine, old: &Song, used: &[MachineId]) -> Result<MachineId, String> {
    let is_master = line.kind.as_deref().is_some_and(|kind| kind.eq_ignore_ascii_case("master"));
    let there = if is_master { Some(song.master_id()) } else { find::machine(song, &line.name).ok().filter(|id| !used.contains(id)) };
    let switches = MachineLine { number: Number::Free, ..line.clone() };
    if let Some(id) = there {
        let name = new_name(&line.name);
        if is_master && song.master().name != name {
            song.rename_machine(id, &name)?;
        }
        let machine = song.machine(id).ok_or("the machine is gone")?;
        let word = machine::type_word(&link.plugins(), machine);
        let is_same = line.kind.as_ref().is_none_or(|kind| machine::is_type(&link.plugins(), machine, kind));
        if !is_same {
            return Err(format!("There is a machine {} already, and it is a {word}. Give the new one another name.", line.name));
        }
        machine::change(song, id, &switches)?;
        return Ok(id);
    }
    let id = machine::add(song, link, line, Some(old))?;
    machine::change(song, id, &MachineLine { rename: None, at: None, device: None, ..switches })?;
    Ok(id)
}

/// `03 Bass name="Bass up" transpose=+12 offset=Offset z=Room.Mix`
fn put_instrument(song: &mut Song, text: &str) -> Result<(), String> {
    let words = words(text);
    let number = read_instrument(words.first().ok_or("an instrument has a number and a machine: instrument 03 Bass transpose=+12")?)?;
    let name = words[1..].iter().take_while(|word| setting(word).is_none()).count();
    let machine = find::machine(song, &words[1..1 + name].join(" "))?;
    let settings: Vec<_> = words[1 + name..].iter().filter_map(|word| setting(word)).collect();
    if settings.len() + name + 1 < words.len() {
        return Err("write an instrument as: instrument 03 Bass name=\"Bass up\" transpose=+12".into());
    }
    match song.instrument(number).map(|there| there.machine == machine) {
        Some(true) => {}
        Some(false) => return Err(format!("Instrument {number:02X} belongs to another machine already.")),
        None => _ = song.add_instrument(machine, Some(number), "")?,
    }
    for setting in settings {
        let none = setting.value.eq_ignore_ascii_case("none");
        let owner = song.machine(machine).ok_or("the machine is gone")?;
        match setting.key.to_lowercase().as_str() {
            "name" => instrument(song, number)?.name = setting.value,
            "transpose" => instrument(song, number)?.transpose = read_transpose(&setting.value)?,
            "offset" => {
                let param = if none { None } else { Some(find::param(song, owner, &setting.value)?) };
                instrument(song, number)?.offset_param = param;
            }
            "z" => {
                // The quotes around its parts are gone, so it may name a machine with blanks as it is.
                let target = if none { None } else { Some(find::target(song, &setting.value)?) };
                instrument(song, number)?.z_param = target;
            }
            other => return Err(format!("\"{}\" is not a setting of an instrument: name, transpose, offset (what Oxx sets), z (what Zxx sets).", short(other, 30))),
        }
    }
    Ok(())
}

fn instrument(song: &mut Song, number: u8) -> Result<&mut hum_song::Instrument, String> {
    song.instrument_mut(number).ok_or_else(|| format!("There is no instrument {number:02X}."))
}

/// Everything after the machines.
struct Maker<'a> {
    song: &'a mut Song,
    voice: &'a mut dyn Link,
    old: &'a Song,
    folder: Option<&'a Path>,
    anew: bool,
    built: &'a mut Built,
}

/// A whole number of 1 to 255 from a setting.
fn small(what: &str, text: &str) -> Result<u8, String> {
    text.trim().parse::<u8>().ok().filter(|&number| number > 0).ok_or_else(|| format!("{what} is a whole number from 1 to 255, not \"{}\".", short(text, 20)))
}

/// Title, tempo and time of the song from the words behind `song`.
pub fn read_song_line(song: &mut Song, voice: &mut dyn Voice, text: &str) -> Result<(), String> {
    let words = words(text);
    let title = words.iter().take_while(|word| setting(word).is_none()).count();
    if title > 0 {
        song.title = unquote(&words[..title].join(" "));
    }
    for word in &words[title..] {
        let Some(setting) = setting(word) else {
            return Err(format!("\"{}\" is not understood: song \"Title\" bpm=172 lpb=4.", short(word, 40)));
        };
        set_song(song, voice, &setting.key, &setting.value)?;
    }
    Ok(())
}

/// One setting of the song; answers what it is now.
pub fn set_song(song: &mut Song, voice: &mut dyn Voice, key: &str, value: &str) -> Result<String, String> {
    let master = song.master_id();
    let mut param = |param: u32, value: &str| {
        let target = ParamTarget { machine: master, param };
        let mut scale = Scale::new(song, voice, target)?;
        let plain = scale.read(value)?;
        let words = scale.show(plain);
        song.set_param(target, plain)?;
        Ok::<_, String>(words)
    };
    Ok(match key.to_lowercase().as_str() {
        "title" => {
            song.title = value.to_owned();
            format!("title \"{value}\"")
        }
        "author" => {
            song.author = value.to_owned();
            format!("author \"{value}\"")
        }
        "message" => {
            song.message = value.to_owned();
            "message".into()
        }
        "bpm" | "tempo" => format!("tempo {}", param(MASTER_TEMPO, value)?),
        "volume" => format!("volume {}", param(MASTER_VOLUME, value)?),
        "lpb" => {
            song.lpb = small("lpb (rows in a beat)", value)?;
            format!("{} rows in a beat", song.lpb)
        }
        "tpl" => {
            song.tpl = small("tpl (ticks in a row)", value)?;
            format!("{} ticks in a row", song.tpl)
        }
        "beats_per_bar" => {
            song.beats_per_bar = small("beats_per_bar", value)?;
            format!("{} beats in a bar", song.beats_per_bar)
        }
        _ => return Err(format!("\"{}\" is not a setting of the song: title, author, bpm, lpb, tpl, beats_per_bar, volume.", short(key, 30))),
    })
}

/// `b5 b21 on`, `off`
pub fn read_loop(song: &mut Song, text: &str) -> Result<(), String> {
    let words = words(text);
    let (last, times) = match words.split_last() {
        Some((last, times)) if ["on", "off"].contains(&last.to_lowercase().as_str()) => (*last, times),
        _ => ("on", &words[..]),
    };
    match times {
        [] => {}
        [from, to] => {
            let (from, to) = (read_time(song, from)?, read_time(song, to)?);
            if to <= from {
                return Err("The loop ends before it begins: loop b5 b9 repeats bars 5 to 8.".into());
            }
            (song.loop_start, song.loop_end) = (from, to);
        }
        _ => return Err("Write a loop as: loop b5 b9 on (bars 5 to 8 again and again), or: loop off".into()),
    }
    song.loop_on = last.eq_ignore_ascii_case("on");
    Ok(())
}

/// `b17 "The Drop"`; `b17 remove` takes one away. A marker of that name moves.
pub fn read_marker(song: &mut Song, text: &str, is_new: bool) -> Result<(), String> {
    let all = words(text);
    let (time, name) = all.split_first().ok_or("write a marker as: marker b17 \"Drop\"")?;
    let (at, name) = (read_time(song, time)?, name.join(" "));
    if name.eq_ignore_ascii_case("remove") {
        let index = song.markers.iter().position(|marker| marker.at == at).ok_or_else(|| format!("There is no marker at {time}."))?;
        song.remove_marker(index)?;
        return Ok(());
    }
    let name = unquote(&name);
    if !is_new {
        song.markers.retain(|marker| marker.name.is_empty() || !marker.name.eq_ignore_ascii_case(&name));
    }
    song.add_marker(at, &name)?;
    Ok(())
}

impl Maker<'_> {
    /// Before all else: bars count in the beats that the song has then.
    fn settings(&mut self, parts: &[(usize, Part)]) -> Result<(), String> {
        let mut mistakes = Mistakes::default();
        for (number, part) in parts {
            if let Part::Song(text) = part {
                read_song_line(self.song, &mut self.voice, text).unwrap_or_else(|why| mistakes.add(*number, why));
            }
        }
        let messages: Vec<_> = parts.iter().filter_map(|(_, part)| if let Part::Message(text) = part { Some(text.as_str()) } else { None }).collect();
        if !messages.is_empty() {
            self.song.message = messages.join("\n");
        }
        for (number, part) in parts {
            let result = match part {
                Part::Loop(text) => read_loop(self.song, text),
                Part::Marker(text) => read_marker(self.song, text, self.anew),
                _ => Ok(()),
            };
            result.unwrap_or_else(|why| mistakes.add(*number, why));
        }
        mistakes.check()
    }

    fn params(&mut self, machines: &[(usize, &MachineLine)], ids: &[MachineId]) -> Result<(), String> {
        let mut mistakes = Mistakes::default();
        for ((number, line), &id) in machines.iter().zip(ids) {
            // One after the other, so that all that is wrong is named.
            for param in &line.params {
                let result = machine::set_params(self.song, &mut self.voice, id, std::slice::from_ref(param));
                result.map_or_else(|why| mistakes.add(*number, why), |_| ());
            }
        }
        mistakes.check()
    }

    fn rest(&mut self, parts: &[(usize, Part)], machines: &[(usize, &MachineLine)]) -> Result<(), String> {
        let mut mistakes = Mistakes::default();
        for (number, line) in machines {
            for to in line.to.iter().flatten().filter(|to| !to.eq_ignore_ascii_case("none")) {
                let cable = CableLine::read(&format!("{} -> {to}", line.name)).and_then(|cable| cable::put(self.song, &mut self.voice, &cable));
                cable.map_or_else(|why| mistakes.add(*number, why), |_| ());
            }
        }
        for (number, part) in parts {
            let result = match part {
                Part::Cable(line) => cable::put(self.song, &mut self.voice, line).map(|_| ()),
                Part::Sample(text) => self.sample(text),
                _ => Ok(()),
            };
            result.unwrap_or_else(|why| mistakes.add(*number, why));
        }
        mistakes.check()?;
        let mut names = Vec::new();
        for (number, part) in parts {
            if let Part::Pattern(head, body) = part {
                match self.pattern(head, body) {
                    Ok(name) => names.push(name),
                    Err(why) => mistakes.add(*number, why),
                }
            }
        }
        mistakes.check()?;
        if !names.is_empty() {
            self.built.done.push(format!("patterns {}", names.join(", ")));
        }
        let mut lanes = Vec::new();
        for (number, part) in parts {
            if let Part::Lane(head, body) = part {
                match write_lane(self.song, &mut self.voice, head, body, Fill::Replace, self.anew) {
                    Ok(id) => lanes.push(find::lane_name(self.song, id)),
                    Err(why) => mistakes.add(*number, why),
                }
            }
        }
        if !lanes.is_empty() {
            self.built.done.push(format!("lanes {}", lanes.join(", ")));
        }
        mistakes.check()
    }

    /// `Beat rows=64 lpb=8 from=Other`
    fn pattern(&mut self, head: &str, body: &[Line]) -> Result<String, String> {
        let (name, settings) = pattern_settings(head)?;
        let there = if self.anew { None } else { find::pattern(self.song, &name).ok() };
        let source = settings.from.as_deref().map(|from| find::pattern(self.song, from)).transpose()?;
        let id = match there {
            Some(id) => {
                // The text says all of the pattern.
                let pattern = self.song.pattern_mut(id).ok_or("the pattern is gone")?;
                pattern.tracks.clear();
                pattern.curves.clear();
                id
            }
            None => self.song.add_pattern(&new_name(&name), settings.rows.unwrap_or(64), &[])?,
        };
        let copy = source.and_then(|source| self.song.pattern(source)).cloned();
        let pattern = self.song.pattern_mut(id).ok_or("the pattern is gone")?;
        // An empty name was given one.
        pattern.name = new_name(&name);
        if let Some(copy) = copy {
            (pattern.rows, pattern.lpb, pattern.tracks, pattern.curves) = (copy.rows, copy.lpb, copy.tracks, copy.curves);
        }
        if let Some(rows) = settings.rows {
            pattern.resize(rows)?;
        }
        pattern.lpb = settings.lpb.unwrap_or(pattern.lpb);
        let written = pattern::write(self.song, &mut self.voice, id, body, Mode::Merge)?;
        let name = find::pattern_name(self.song, id);
        self.built.warnings.extend(written.warnings.into_iter().map(|warning| format!("pattern {name}: {warning}")));
        Ok(name)
    }

    /// `Vocals file="samples/vocals.wav" root=C-5 loop=100-900 slices=100,400`
    fn sample(&mut self, text: &str) -> Result<(), String> {
        let words = words(text);
        let count = words.iter().take_while(|word| setting(word).is_none()).count();
        let name = words[..count].join(" ");
        let settings: Vec<_> = words[count..].iter().map(|word| setting(word).ok_or(*word)).collect();
        let value = |wanted: &str| settings.iter().flatten().find(|s| s.key.eq_ignore_ascii_case(wanted)).map(|s| s.value.as_str());
        let there = if self.anew { None } else { find::sample(self.song, &name).ok() };
        let id = match (there, value("file")) {
            (Some(id), None) => id,
            (Some(id), Some(file)) => {
                self.song.sample_mut(id).ok_or("the sample is gone")?.file = file.to_owned();
                id
            }
            (None, None) => return Err(format!("sample {name} needs its file: sample Break file=\"samples/break.wav\". sample_find finds files, sample_load brings one in.")),
            (None, Some(file)) => {
                let known = self.old.samples.iter().find(|sample| sample.file == file);
                let number = |key: &str| value(key).and_then(|value| value.parse::<u64>().ok());
                let (frames, rate, channels) = match (number("frames"), known) {
                    (Some(frames), _) => (frames, number("rate").unwrap_or(48_000), number("channels").unwrap_or(2)),
                    (None, Some(known)) => (known.frames, known.rate.into(), known.channels.into()),
                    (None, None) => measure_file(file, self.folder)?,
                };
                let narrow = "a sample has a rate in hertz and one or two channels";
                let (rate, channels) = (u32::try_from(rate).map_err(|_| narrow)?, u8::try_from(channels).map_err(|_| narrow)?);
                let id = self.song.add_sample(&new_name(&name), file, frames, rate, channels)?;
                self.song.sample_mut(id).ok_or("the sample is gone")?.name = new_name(&name);
                id
            }
        };
        let sample = self.song.sample_mut(id).ok_or("the sample is gone")?;
        for setting in settings {
            let (key, value) = match setting {
                Ok(setting) => (setting.key.to_lowercase(), setting.value),
                Err(word) => (word.to_lowercase(), String::new()),
            };
            match key.as_str() {
                "file" | "frames" | "rate" | "channels" => {}
                "root" => sample.root = read_key(&value)?,
                "cents" => sample.cents = parse_number(&value).filter(|cents| cents.abs() <= 1200.0).ok_or("cents go from -1200 to 1200")? as f32,
                "loop" if value.eq_ignore_ascii_case("off") => sample.looping = None,
                "loop" => {
                    let ends = value.split_once('-').and_then(|(a, b)| Some((a.trim().parse::<u64>().ok()?, b.trim().parse::<u64>().ok()?)));
                    let (start, end) = ends.filter(|(start, end)| start < end).ok_or("a loop is two places in frames: loop=1000-48000")?;
                    sample.looping = Some(Loop { start, end, mode: LoopMode::Forward });
                }
                "pingpong" => sample.looping.as_mut().ok_or("pingpong stands behind loop=1000-48000")?.mode = LoopMode::PingPong,
                "slices" => {
                    let slices = value.split(',').filter(|s| !s.trim().is_empty()).map(|s| s.trim().parse::<u64>().ok()).collect::<Option<Vec<_>>>();
                    sample.slices = slices.ok_or("slices are the frames where they begin: slices=12000,24000")?;
                    sample.slices.sort_unstable();
                }
                other => return Err(format!("\"{}\" is not a setting of a sample: file, root=C-5, cents, loop=1000-48000, pingpong, slices.", short(other, 30))),
            }
        }
        Ok(())
    }
}

/// Frames, rate and channels of a sound file.
fn measure_file(file: &str, folder: Option<&Path>) -> Result<(u64, u64, u64), String> {
    let path = folder.map_or_else(|| PathBuf::from(file), |folder| hum_song::sample_path(file, folder));
    let sound = sample_kit::loader::load(&path).map_err(|why| format!("The sound file {file} could not be read: {why}. sample_find finds files."))?;
    Ok((sound.frames() as u64, sound.sample_rate() as u64, sound.channels().len() as u64))
}

#[derive(Debug, Default)]
struct PatternSettings {
    rows: Option<u32>,
    lpb: Option<u8>,
    from: Option<String>,
}

/// How many rows a pattern has, in decimal.
pub fn read_row_count(text: &str) -> Result<u32, String> {
    let rows = text.trim().parse::<u32>().ok().filter(|rows| (1..=MAX_ROWS).contains(rows));
    rows.ok_or_else(|| format!("\"{}\" is not a number of rows: a pattern has 1 to {MAX_ROWS}, written in decimal, like rows=64.", short(text, 20)))
}

fn pattern_settings(head: &str) -> Result<(String, PatternSettings), String> {
    let words = words(head.trim_end_matches(':'));
    let name = words.iter().take_while(|word| setting(word).is_none()).count();
    if name == 0 {
        return Err("A pattern needs a name: pattern Beat rows=64".into());
    }
    let mut settings = PatternSettings::default();
    for word in &words[name..] {
        let setting = setting(word).ok_or_else(|| format!("\"{}\" is not understood: pattern Beat rows=64 lpb=4", short(word, 40)))?;
        match setting.key.to_lowercase().as_str() {
            "rows" => settings.rows = Some(read_row_count(&setting.value)?),
            "lpb" => settings.lpb = Some(small("lpb (rows in a beat)", &setting.value)?),
            "from" => settings.from = Some(setting.value),
            other => return Err(format!("\"{}\" is not a setting of a pattern: rows=64, lpb=4, from=ANOTHER to start from a copy.", short(other, 30))),
        }
    }
    Ok((words[..name].join(" "), settings))
}
