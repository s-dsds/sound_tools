//! Cables as lines: `Drums -> Room  gain=-14dB pan=-0.3`, `Hub -> Bass  notes keys=C-3..B-4 transpose=+12`, and
//! `Heat."Knob 1" -> Bass.Cutoff  0%=200Hz 75%=1kHz 100%=8kHz`, where one parameter moves another through a curve.

use super::find::{self, cable_name, machine_name, End};
use super::names::{cut, setting, short, words};
use super::units::{parse_number, read_gain, read_key, read_pan, show_gain, show_key};
use super::value::{Scale, Voice};
use hum_song::{Cable, CableId, CableKind, NoteRule, ParamTarget, PortSide, Song, Transfer};

/// What a cable line says, before its names are looked up.
#[derive(Clone, Debug, Default)]
pub struct CableLine {
    pub from: String,
    pub to: String,
    pub notes: bool,
    pub audio: bool,
    pub muted: Option<bool>,
    pub inverted: Option<bool>,
    pub gain: Option<f32>,
    pub pan: Option<f32>,
    pub keys: Option<(u8, u8)>,
    pub transpose: Option<i8>,
    pub velocity: Option<Transfer>,
    /// The inner one is none for all channels.
    pub channel: Option<Option<u8>>,
    /// Of a control cable: (what the knob shows, what the parameter then shows).
    pub points: Vec<(String, String)>,
    pub direct: bool,
}

const FORM: &str = "write a cable like Drums -> Room gain=-14dB, Hub -> Bass notes transpose=+12, or Heat.Knob -> Bass.Cutoff 0%=200Hz 100%=8kHz";

fn channel(text: &str) -> Result<Option<u8>, String> {
    if text.eq_ignore_ascii_case("all") {
        return Ok(None);
    }
    let number = text.parse::<u8>().ok().filter(|number| (1..=16).contains(number));
    number.map(|number| Some(number - 1)).ok_or_else(|| format!("\"{}\" is not a channel: 1 to 16, or all.", short(text, 20)))
}

/// `0:0.2,0.5:0.9,1:1`
fn read_transfer(text: &str) -> Result<Transfer, String> {
    let point = |pair: &str| {
        let (from, to) = pair.split_once(':')?;
        Some((parse_number(from)? as f32, parse_number(to)? as f32))
    };
    let points = text.split(',').filter(|pair| !pair.trim().is_empty()).map(point).collect::<Option<Vec<_>>>();
    let transfer = Transfer { points: points.ok_or("a velocity curve is written like 0:0.2,0.5:0.9,1:1 (velocity in, velocity out)")? };
    transfer.check()?;
    Ok(transfer)
}

fn show_transfer(transfer: &Transfer) -> String {
    transfer.points.iter().map(|(from, to)| format!("{from}:{to}")).collect::<Vec<_>>().join(",")
}

pub fn read_keys(text: &str) -> Result<(u8, u8), String> {
    let (low, high) = text.split_once("..").unwrap_or((text, text));
    Ok((read_key(low)?, read_key(high)?))
}

pub fn read_transpose(text: &str) -> Result<i8, String> {
    let number = parse_number(text.trim_end_matches("st").trim()).filter(|n| n.fract() == 0.0 && (-120.0..=120.0).contains(n));
    number.map(|number| number as i8).ok_or_else(|| format!("\"{}\" is not a number of semitones, like +12 or -5.", short(text, 20)))
}

impl CableLine {
    pub fn read(text: &str) -> Result<Self, String> {
        let (from, rest) = cut(text, "->").ok_or_else(|| format!("\"{}\" is not a cable: {FORM}.", short(text, 60)))?;
        let rest = words(rest);
        let is_name = |word: &&&str| setting(word).is_none() && !["muted", "notes", "audio", "inverted", "direct"].contains(&word.to_lowercase().as_str());
        let name = rest.iter().take_while(is_name).count();
        let mut line = Self { from: from.to_owned(), to: rest[..name].join(" "), ..Self::default() };
        if from.is_empty() || name == 0 {
            return Err(format!("A cable needs two ends: {FORM}."));
        }
        for word in &rest[name..] {
            line.word(word)?;
        }
        Ok(line)
    }

    fn word(&mut self, word: &str) -> Result<(), String> {
        let Some(setting) = setting(word) else {
            match word.to_lowercase().as_str() {
                "muted" => self.muted = Some(true),
                "notes" => self.notes = true,
                "audio" => self.audio = true,
                "inverted" => self.inverted = Some(true),
                "direct" => self.direct = true,
                _ => return Err(format!("\"{}\" is not understood: {FORM}.", short(word, 40))),
            }
            return Ok(());
        };
        let value = setting.value.as_str();
        match setting.key.to_lowercase().as_str() {
            "gain" | "gain_db" => self.gain = Some(read_gain(value)?),
            "pan" => self.pan = Some(read_pan(value)?),
            "muted" | "mute" => self.muted = Some(super::units::read_switch(value)?),
            "inverted" => self.inverted = Some(super::units::read_switch(value)?),
            "keys" => self.keys = Some(read_keys(value)?),
            "transpose" => self.transpose = Some(read_transpose(value)?),
            "velocity" => self.velocity = Some(read_transfer(value)?),
            "channel" => self.channel = Some(channel(value)?),
            _ => self.points.push((setting.key, setting.value)),
        }
        Ok(())
    }
}

/// Both ends of a cable line name parameters.
fn control_ends(song: &Song, line: &CableLine) -> Option<(ParamTarget, ParamTarget)> {
    Some((find::target(song, &line.from).ok()?, find::target(song, &line.to).ok()?))
}

/// Makes the cable, or changes only what the line says of one that is there. Answers whether it is new.
pub fn put(song: &mut Song, voice: &mut dyn Voice, line: &CableLine) -> Result<(CableId, bool), String> {
    let ends = (find::end(song, &line.from), find::end(song, &line.to));
    if let (Ok(from), Ok(to)) = &ends {
        if let Some((key, _)) = line.points.first() {
            return Err(format!("\"{}\" is not a setting of a cable for sound or notes: gain, pan, muted, inverted, keys, transpose, velocity, channel.", short(key, 30)));
        }
        return put_wire(song, line, from, to);
    }
    let Some((knob, param)) = control_ends(song, line) else {
        // The error of the end that is wrong, in the words for what it looks like.
        let is_control = [&line.from, &line.to].iter().any(|end| find::target(song, end).is_ok());
        for (raw, end) in [(&line.from, ends.0), (&line.to, ends.1)] {
            if is_control || super::names::find_outside(raw, ".").is_some() {
                find::target(song, raw)?;
            } else if let Err(why) = end {
                return Err(why);
            }
        }
        return Err(format!("A cable goes from machine to machine, or from parameter to parameter: {FORM}."));
    };
    if line.gain.is_some() || line.pan.is_some() || line.notes || line.audio || line.keys.is_some() || line.transpose.is_some() {
        return Err(format!("{} -> {} carries a value from one parameter to another: it has points like 0%=200Hz 100%=8kHz, and no gain, pan or note rule.", line.from, line.to));
    }
    let transfer = if line.direct { Some(Transfer { points: Vec::new() }) } else { read_curve(song, voice, knob, param, &line.points)? };
    let there = song.cables.iter().find(|cable| cable.from == knob.machine && cable.to == param.machine && is_control(cable, knob.param, param.param));
    let (id, is_new) = match there.map(|cable| cable.id) {
        Some(id) => {
            if let Some(transfer) = transfer {
                song.set_transfer(id, transfer)?;
            }
            (id, false)
        }
        None => (song.connect_control(knob, param, transfer.unwrap_or_else(Transfer::identity))?, true),
    };
    if let Some(muted) = line.muted {
        song.mute_cable(id, muted)?;
    }
    Ok((id, is_new))
}

fn is_control(cable: &Cable, from: u32, to: u32) -> bool {
    matches!(cable.kind, CableKind::Control { knob, param, .. } if (knob, param) == (from, to))
}

fn read_curve(song: &Song, voice: &mut dyn Voice, knob: ParamTarget, param: ParamTarget, points: &[(String, String)]) -> Result<Option<Transfer>, String> {
    let mut curve = Vec::with_capacity(points.len());
    for (from, to) in points {
        let from = Scale::new(song, voice, knob)?.read_share(from)?;
        curve.push((from, Scale::new(song, voice, param)?.read_share(to)?));
    }
    curve.sort_by(|a, b| a.0.total_cmp(&b.0));
    if curve.len() == 1 {
        return Err("One point makes no curve: give at least two, like 0%=200Hz 100%=8kHz.".into());
    }
    Ok(Some(Transfer { points: curve }).filter(|transfer| !transfer.points.is_empty()))
}

fn put_wire(song: &mut Song, line: &CableLine, from: &End, to: &End) -> Result<(CableId, bool), String> {
    let has = |id, side| song.machine(id).is_some_and(|machine| !machine.ports.side(side).is_empty());
    let only_notes = !has(from.machine, PortSide::AudioOut) && has(from.machine, PortSide::NoteOut);
    let has_rule = line.keys.is_some() || line.transpose.is_some() || line.velocity.is_some() || line.channel.is_some();
    if !line.audio && (line.notes || has_rule || only_notes) {
        if line.gain.is_some() || line.pan.is_some() {
            return Err("A cable for notes has no gain and no pan. It has keys, transpose, velocity and channel.".into());
        }
        let (from_port, to_port) = (from.port(song, PortSide::NoteOut)?, to.port(song, PortSide::NoteIn)?);
        let ports = (from_port, to_port);
        let is_it = |cable: &&Cable| {
            let same = matches!(cable.kind, CableKind::Notes { from_port, to_port, .. } if (from_port, to_port) == ports);
            cable.from == from.machine && cable.to == to.machine && same
        };
        let there = song.cables.iter().find(is_it);
        let mut rule = match there.map(|cable| &cable.kind) {
            Some(CableKind::Notes { rule, .. }) => rule.clone(),
            _ => NoteRule::default(),
        };
        (rule.key_low, rule.key_high) = line.keys.unwrap_or((rule.key_low, rule.key_high));
        rule.transpose = line.transpose.unwrap_or(rule.transpose);
        rule.velocity = line.velocity.clone().unwrap_or(rule.velocity);
        rule.channel = line.channel.unwrap_or(rule.channel);
        let there = there.map(|cable| cable.id);
        let id = match there {
            Some(id) => {
                song.set_note_rule(id, rule)?;
                id
            }
            None => song.connect_notes((from.machine, from_port), (to.machine, to_port), rule)?,
        };
        if let Some(muted) = line.muted {
            song.mute_cable(id, muted)?;
        }
        return Ok((id, there.is_none()));
    }
    for (id, side, why) in [(from.machine, PortSide::AudioOut, "gives no sound"), (to.machine, PortSide::AudioIn, "takes no sound")] {
        if !has(id, side) {
            let role = if has(id, PortSide::NoteIn) { ": it makes its own from notes" } else { "" };
            let role = if side == PortSide::AudioIn { role } else { "" };
            return Err(format!("{} {why}{role}. machine_read shows the inputs and outputs of a machine.", machine_name(song, id)));
        }
    }
    let ports = (from.port(song, PortSide::AudioOut)?, to.port(song, PortSide::AudioIn)?);
    let is_it = |cable: &&Cable| {
        let same = matches!(cable.kind, CableKind::Audio { from_port, to_port, .. } if (from_port, to_port) == ports);
        cable.from == from.machine && cable.to == to.machine && same
    };
    let there = song.cables.iter().find(is_it).map(|cable| (cable.id, cable.kind.clone()));
    let (id, before) = match there {
        Some((id, CableKind::Audio { gain, .. })) => (id, Some(gain)),
        _ => (song.connect_audio((from.machine, ports.0), (to.machine, ports.1))?, None),
    };
    if line.gain.is_some() || line.inverted.is_some() {
        let old = before.unwrap_or(1.0);
        let gain = line.gain.unwrap_or(old.abs());
        let inverted = line.inverted.unwrap_or(old < 0.0);
        song.set_cable_gain(id, if inverted { -gain } else { gain })?;
    }
    if let Some(pan) = line.pan {
        song.set_cable_pan(id, pan)?;
    }
    if let Some(muted) = line.muted {
        song.mute_cable(id, muted)?;
    }
    Ok((id, before.is_none()))
}

/// The line that makes the same cable, without the word "cable" before it.
pub fn show(song: &Song, voice: &mut dyn Voice, cable: &Cable) -> String {
    let mut line = cable_name(song, cable.id);
    match &cable.kind {
        CableKind::Audio { gain, pan, .. } => {
            line.push_str(&format!("  gain={}", show_gain(*gain)));
            line.push_str(if *gain < 0.0 { " inverted" } else { "" });
            if *pan != 0.0 {
                line.push_str(&format!(" pan={pan}"));
            }
        }
        CableKind::Notes { rule, .. } => {
            line.push_str("  notes");
            if (rule.key_low, rule.key_high) != (0, 127) {
                line.push_str(&format!(" keys={}..{}", show_key(rule.key_low), show_key(rule.key_high)));
            }
            if rule.transpose != 0 {
                line.push_str(&format!(" transpose={:+}", rule.transpose));
            }
            if rule.velocity != Transfer::identity() {
                line.push_str(&format!(" velocity={}", show_transfer(&rule.velocity)));
            }
            line.extend(rule.channel.map(|channel| format!(" channel={}", channel + 1)));
        }
        CableKind::Control { knob, param, transfer } => {
            let ends = (ParamTarget { machine: cable.from, param: *knob }, ParamTarget { machine: cable.to, param: *param });
            line.push_str(if transfer.points.is_empty() { "  direct" } else { " " });
            for &(from, to) in &transfer.points {
                let mut share = |target, share: f32| Scale::new(song, voice, target).map_or(share.to_string(), |mut scale| scale.exact_share(share));
                line.push_str(&format!(" {}={}", share(ends.0, from), share(ends.1, to)));
            }
        }
    }
    line.push_str(if cable.muted { " muted" } else { "" });
    line
}
