//! Lanes of the arrangement as text: what plays when, and envelopes over it.
//!
//! ```text
//! lane Drums
//!   Intro x2
//!   Beat x8
//!   rest 4
//!   at b25 Beat+Fill
//!   envelope Drums -> Echo  b1=off b9=-6dB hold b11=off
//! end
//! lane Bass: Riff x4, rest 2 bars, Riff x4
//! ```
//!
//! What names no time begins where the one before it ended.

use super::find::{self, audio_cable, cable_name, lane_name, machine_name, new_name, pattern_name, sample_name, target, target_name};
use super::names::{cut, find_outside, setting, short, split, without_comment, words};
use super::pattern::Line;
use super::points::{read as read_points, read_gain_share, show as show_points, show_gain_share};
use super::units::{parse_number, read_gain, read_row, read_switch, read_time, show_gain, time_text};
use super::value::{Scale, Voice};
use hum_song::{AudioClip, Clip, ClipContent, EnvTarget, Envelope, Lane, LaneId, Shape, Song};

/// What happens to the clips that a lane has already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// The text says all of them.
    Replace,
    /// They stay; what names no time goes behind them.
    Behind,
    /// They stay; what names no time begins at this beat.
    From(f64),
}

/// The beginning of a lane's text: its name and its settings, and what stands behind a colon.
#[derive(Clone, Debug, Default)]
pub struct LaneHead<'a> {
    pub name: String,
    muted: Option<bool>,
    solo: Option<bool>,
    tape: Option<String>,
    pub items: Option<&'a str>,
}

pub fn read_head(text: &str) -> Result<LaneHead<'_>, String> {
    let (text, items) = match find_outside(text, ":") {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => (text, None),
    };
    let mut head = LaneHead { items, ..LaneHead::default() };
    let words = words(text);
    let is_setting = |word: &&&str| setting(word).is_some() || ["muted", "solo"].contains(&word.to_lowercase().as_str());
    let name = words.iter().take_while(|word| !is_setting(word)).count();
    head.name = words[..name].join(" ");
    if name == 0 {
        return Err("A lane needs a name: lane Drums: Intro x2, Beat x8".into());
    }
    for word in &words[name..] {
        match (setting(word).map(|s| (s.key.to_lowercase(), s.value)), word.to_lowercase().as_str()) {
            (None, "muted") => head.muted = Some(true),
            (None, "solo") => head.solo = Some(true),
            (Some((key, value)), _) if key == "muted" => head.muted = Some(read_switch(&value)?),
            (Some((key, value)), _) if key == "solo" => head.solo = Some(read_switch(&value)?),
            (Some((key, value)), _) if key == "tape" => head.tape = Some(value),
            _ => return Err(format!("\"{}\" is not a setting of a lane: muted, solo, tape=MACHINE.", short(word, 30))),
        }
    }
    Ok(head)
}

/// Writes the text of one lane into the song; `make` always makes a new one. Answers the lane and where the text ends.
/// After an error the song is half changed.
pub fn write_lane(
    song: &mut Song,
    voice: &mut dyn Voice,
    head: &LaneHead,
    body: &[Line],
    fill: Fill,
    make: bool,
) -> Result<(LaneId, f64), String> {
    let there = find::lane(song, &head.name).ok().filter(|_| !make);
    let id = match there {
        Some(id) => id,
        None => {
            let name = new_name(&head.name);
            let id = song.add_lane(&name);
            song.lane_mut(id).ok_or("the lane is gone")?.name = name;
            id
        }
    };
    let tape = head.tape.as_deref().map(|name| find::machine(song, name)).transpose()?;
    let lane = song.lane_mut(id).ok_or("the lane is gone")?;
    lane.muted = head.muted.unwrap_or(lane.muted);
    lane.solo = head.solo.unwrap_or(lane.solo);
    lane.tape = tape.or(lane.tape);
    if fill == Fill::Replace {
        lane.clips.clear();
    }
    let mut cursor = match fill {
        Fill::Replace => 0.0,
        Fill::Behind => lane.clips.iter().map(Clip::end).fold(0.0, f64::max),
        Fill::From(beat) => beat,
    };
    let items = head.items.into_iter().flat_map(|items| split(items, ',')).map(|item| (0, item));
    let body = body.iter().flat_map(|&(number, line)| split(without_comment(line), ',').into_iter().map(move |item| (number, item)));
    for (number, item) in items.chain(body).filter(|(_, item)| !item.is_empty()) {
        write_item(song, voice, id, item, &mut cursor).map_err(|why| if number > 0 { format!("Line {number}: {why}") } else { why })?;
    }
    Ok((id, cursor))
}

const ITEM: &str = "In a lane stand patterns (Beat, Beat x4, Beat len=6, at b17 Beat), rests (rest 4, rest 2 bars), audio clips \
                    (audio \"Vocals\" gain=-3dB) and envelopes (envelope Bass.Cutoff b1=20% b9=80%)";

fn write_item(song: &mut Song, voice: &mut dyn Voice, lane: LaneId, item: &str, cursor: &mut f64) -> Result<(), String> {
    let mut words = words(item);
    let first = words[0].to_lowercase();
    if first == "envelope" {
        return write_envelope(song, voice, lane, &words[1..]);
    }
    if first == "at" || first.starts_with("at=") {
        let (time, used) = match first.strip_prefix("at=") {
            Some(_) => (&words[0][3..], 1),
            None => (*words.get(1).ok_or("a time stands behind \"at\": at b17 Beat x4")?, 2),
        };
        *cursor = read_time(song, time)?;
        words.drain(..used);
    }
    let Some(first) = words.first().map(|word| word.to_lowercase()) else { return Ok(()) };
    if first == "rest" {
        let unit = words.get(2).map(|word| word.to_lowercase());
        let beats = words.get(1).and_then(|number| parse_number(number)).filter(|beats| (0.0..1e6).contains(beats));
        let bars = match unit.as_deref() {
            None | Some("beat" | "beats") => 1.0,
            Some("bar" | "bars") => f64::from(song.beats_per_bar),
            Some(_) => return Err("a rest is written as rest 4 (beats) or rest 2 bars".into()),
        };
        *cursor += beats.ok_or("a rest is written as rest 4 (beats) or rest 2 bars")? * bars;
        return Ok(());
    }
    let clip = if first == "audio" { audio_clip(song, lane, &words[1..], *cursor)? } else { pattern_clip(song, lane, &words, *cursor)? };
    *cursor = clip;
    Ok(())
}

/// `x4`
fn times(word: &str) -> Option<f64> {
    word.strip_prefix(['x', 'X']).and_then(parse_number).filter(|times| (0.001..=100_000.0).contains(times))
}

/// Answers where the clip ends.
fn pattern_clip(song: &mut Song, lane: LaneId, words: &[&str], start: f64) -> Result<f64, String> {
    let is_end = |word: &&&str| times(word).is_some() || setting(word).is_some() || word.eq_ignore_ascii_case("muted");
    let name = words.iter().take_while(|word| !is_end(word)).count();
    let raw = words[..name].join(" ");
    let id = find::pattern(song, &raw).map_err(|why| format!("{why} {ITEM}."))?;
    let pattern = song.pattern(id).ok_or("the pattern is gone")?;
    let (rows, lpb, whole) = (pattern.rows, f64::from(song.lpb_of(pattern)), song.pattern_beats(pattern));
    let (mut length, mut first_row, mut muted) = (None, 0, false);
    for word in &words[name..] {
        match (times(word), setting(word)) {
            (Some(count), _) => length = Some(count * whole),
            (_, Some(setting)) => match setting.key.to_lowercase().as_str() {
                "len" | "length" => length = Some(read_length(song, &setting.value)?),
                "from" => first_row = read_row(&setting.value, rows)?,
                "muted" => muted = read_switch(&setting.value)?,
                other => return Err(format!("\"{}\" is not a setting of a pattern in a lane: x4, len=6 (beats), from=08 (hex row), muted.", short(other, 30))),
            },
            _ => muted = true,
        }
    }
    let length = length.unwrap_or_else(|| whole - f64::from(first_row) / lpb);
    let clip = song.add_clip(lane, start, length, ClipContent::Pattern { pattern: id, first_row })?;
    song.clip_mut(clip).ok_or("the clip is gone")?.muted = muted;
    Ok(start + length)
}

/// Beats, or `2bars`.
fn read_length(song: &Song, text: &str) -> Result<f64, String> {
    let lower = text.to_lowercase();
    let beats = match lower.strip_suffix("bars").or(lower.strip_suffix("bar")) {
        Some(bars) => parse_number(bars).map(|bars| bars * f64::from(song.beats_per_bar)),
        None => parse_number(&lower),
    };
    beats.filter(|beats| (1e-6..1e7).contains(beats)).ok_or_else(|| format!("\"{}\" is not a length: beats, like 6, or 2bars.", short(text, 30)))
}

fn audio_clip(song: &mut Song, lane: LaneId, words: &[&str], start: f64) -> Result<f64, String> {
    let is_end = |word: &&&str| setting(word).is_some() || ["muted", "reverse"].contains(&word.to_lowercase().as_str());
    let name = words.iter().take_while(|word| !is_end(word)).count();
    let sample = find::sample(song, &words[..name].join(" "))?;
    let id = song.add_audio_clip(lane, sample, start)?;
    let mut audio = AudioClip::whole(sample);
    let (mut length, mut muted) = (None, false);
    let seconds = |text: &str| {
        let number = parse_number(text.trim_end_matches('s')).filter(|seconds| (0.0..1e6).contains(seconds));
        number.ok_or_else(|| format!("\"{}\" is not a time in seconds, like 0.25.", short(text, 30)))
    };
    for word in &words[name..] {
        let Some(setting) = setting(word) else {
            if word.eq_ignore_ascii_case("reverse") { audio.reverse = true } else { muted = true }
            continue;
        };
        let value = setting.value.as_str();
        match setting.key.to_lowercase().as_str() {
            "len" | "length" => length = Some(read_length(song, value)?),
            "offset" => audio.offset = seconds(value)?,
            "gain" => audio.gain = read_gain(value)?,
            "fade_in" => audio.fade_in = seconds(value)?,
            "fade_out" => audio.fade_out = seconds(value)?,
            "pitch" => {
                let pitch = parse_number(value.trim_end_matches("st")).filter(|pitch| pitch.abs() <= 120.0);
                audio.pitch = pitch.ok_or("the pitch of an audio clip is in semitones, like -12 or 2.5")? as f32;
            }
            "reverse" => audio.reverse = read_switch(value)?,
            "muted" => muted = read_switch(value)?,
            other => {
                let known = "len=8 (beats), offset, fade_in and fade_out (seconds), gain=-3dB, pitch=-12, reverse, muted";
                return Err(format!("\"{}\" is not a setting of an audio clip: {known}.", short(other, 30)));
            }
        }
    }
    if audio.pitch != 0.0 || audio.offset != 0.0 {
        // The rest of the sample, at the speed it then has.
        let whole = song.clip(id).map_or(0.0, |(_, clip)| clip.length);
        let sound = song.sample(sample).map_or(1.0, |sample| sample.frames as f64 / f64::from(sample.rate.max(1)));
        length = length.or(Some(whole * ((sound - audio.offset) / sound).max(0.0) / audio.speed()));
    }
    let clip = song.clip_mut(id).ok_or("the clip is gone")?;
    clip.muted = muted;
    clip.content = ClipContent::Audio(audio);
    let length = length.unwrap_or(clip.length);
    song.resize_clip(id, length)?;
    Ok(start + length)
}

/// What an envelope moves: a parameter, or the gain of an audio cable.
pub fn envelope_target(song: &Song, raw: &str) -> Result<EnvTarget, String> {
    if cut(raw, "->").is_some() {
        return audio_cable(song, raw.trim().trim_end_matches(" gain")).map(EnvTarget::CableGain);
    }
    target(song, raw).map(EnvTarget::Param)
}

pub fn envelope_name(song: &Song, target: EnvTarget) -> String {
    match target {
        EnvTarget::Param(target) => target_name(song, target),
        EnvTarget::CableGain(id) => cable_name(song, id),
    }
}

/// A value of an envelope from its words.
pub fn read_share(song: &Song, voice: &mut dyn Voice, target: EnvTarget, text: &str) -> Result<f32, String> {
    match target {
        EnvTarget::Param(target) => Scale::new(song, voice, target)?.read_share(text),
        EnvTarget::CableGain(_) => read_gain_share(text),
    }
}

pub fn show_share(song: &Song, voice: &mut dyn Voice, target: EnvTarget, share: f32) -> String {
    match target {
        EnvTarget::Param(target) => Scale::new(song, voice, target).map_or(share.to_string(), |mut scale| scale.exact_share(share)),
        EnvTarget::CableGain(_) => show_gain_share(share),
    }
}

/// `Bass.Cutoff b1=20% b9=80% hold`, with `hidden` at its end if it is not shown. It takes the place of one for the
/// same target in this lane.
fn write_envelope(song: &mut Song, voice: &mut dyn Voice, lane: LaneId, words: &[&str]) -> Result<(), String> {
    let hidden = words.last().is_some_and(|word| word.eq_ignore_ascii_case("hidden"));
    let words = &words[..words.len() - usize::from(hidden)];
    let start = words.iter().position(|word| setting(word).is_some()).unwrap_or(words.len());
    let target = envelope_target(song, &words[..start].join(" "))?;
    let points = read_points(&words[start..], Shape::Line, |text| read_time(song, text), |text| read_share(song, voice, target, text))?;
    let there = song.lane(lane).and_then(|lane| lane.envelopes.iter().find(|envelope| envelope.target == target)).map(|e| e.id);
    let id = match there {
        Some(id) => id,
        None => song.add_envelope(lane, target)?,
    };
    let lane = song.lane_mut(lane).ok_or("the lane is gone")?;
    let envelope = lane.envelopes.iter_mut().find(|envelope| envelope.id == id).ok_or("the envelope is gone")?;
    (envelope.points, envelope.shown) = (points, !hidden);
    Ok(())
}

pub fn envelope_line(song: &Song, voice: &mut dyn Voice, envelope: &Envelope) -> String {
    let points = show_points(&envelope.points, |at| time_text(song, at), |share| show_share(song, voice, envelope.target, share));
    let hidden = if envelope.shown { "" } else { " hidden" };
    let line = format!("envelope {}  {points}", envelope_name(song, envelope.target));
    format!("{}{hidden}", line.trim_end())
}

fn clip_line(song: &Song, clip: &Clip) -> String {
    let muted = if clip.muted { " muted" } else { "" };
    match &clip.content {
        ClipContent::Pattern { pattern, first_row } => {
            let name = pattern_name(song, *pattern);
            let whole = song.pattern(*pattern).map_or(1.0, |pattern| song.pattern_beats(pattern));
            let lpb = song.pattern(*pattern).map_or(4.0, |pattern| f64::from(song.lpb_of(pattern)));
            let from = if *first_row == 0 { String::new() } else { format!(" from={first_row:02X}") };
            let times = clip.length / whole;
            let length = if clip.length == whole - f64::from(*first_row) / lpb {
                String::new()
            } else if times * whole == clip.length && times.to_string().len() < 6 {
                format!(" x{times}")
            } else {
                format!(" len={}", clip.length)
            };
            format!("{name}{from}{length}{muted}")
        }
        ClipContent::Audio(audio) => {
            let mut line = format!("audio {} len={}", sample_name(song, audio.sample), clip.length);
            let mut set = |is_there: bool, text: String| {
                if is_there {
                    line.push_str(&text);
                }
            };
            set(audio.offset != 0.0, format!(" offset={}", audio.offset));
            set(audio.gain != 1.0, format!(" gain={}", show_gain(audio.gain)));
            set(audio.fade_in != 0.0, format!(" fade_in={}", audio.fade_in));
            set(audio.fade_out != 0.0, format!(" fade_out={}", audio.fade_out));
            set(audio.pitch != 0.0, format!(" pitch={}", audio.pitch));
            set(audio.reverse, " reverse".to_owned());
            line + muted
        }
    }
}

/// What of the lanes to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanePart {
    Clips,
    Envelopes,
    Both,
}

/// The text of a lane, `lane` to `end`.
pub fn show_lane(song: &Song, voice: &mut dyn Voice, lane: &Lane, part: LanePart) -> String {
    let mut text = format!("lane {}", lane_name(song, lane.id));
    text.push_str(if lane.muted { " muted" } else { "" });
    text.push_str(if lane.solo { " solo" } else { "" });
    text.extend(lane.tape.map(|tape| format!(" tape={}", machine_name(song, tape))));
    let mut end = 0.0;
    for clip in lane.clips.iter().filter(|_| part != LanePart::Envelopes) {
        // Where the ones before it end, it needs no time; the comment says it all the same.
        let line = clip_line(song, clip);
        let time = time_text(song, clip.start);
        text.push_str(&if clip.start == end { format!("\n  {line:<24} ; {time}") } else { format!("\n  at {time} {line}") });
        end = clip.end();
    }
    for envelope in lane.envelopes.iter().filter(|_| part != LanePart::Clips) {
        text.push_str(&format!("\n  {}", envelope_line(song, voice, envelope)));
    }
    text + "\nend"
}
