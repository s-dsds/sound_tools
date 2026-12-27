//! Changing what the panel shows.

use super::{Field, Selected};
use crate::curve::{self, Reply};
use crate::popup::{Popup, Typing};
use crate::{connect, graph, text, MachinesView};
use hum_screen::widgets::TextPrompt;
use hum_song::{Cable, CableId, CableKind, Machine, MachineId, MachineKind, MidiSource, Param, ParamTarget, Song, Transfer};
use hum_ui::{piano, Ctx};

/// The curve of a cable that has one.
pub fn transfer(cable: &Cable) -> Option<&Transfer> {
    match &cable.kind {
        CableKind::Audio { .. } => None,
        CableKind::Notes { rule, .. } => Some(&rule.velocity),
        CableKind::Control { transfer, .. } => Some(transfer),
    }
}

/// How far a key moves a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Steps; a tenth of one with Shift.
    By(f64),
    Lowest,
    Highest,
    Default,
    /// To a share of the range, 0 to 1: by the mouse.
    To(f64),
}

impl Move {
    /// From one share of a range to the next, with this many steps in it.
    fn share(self, now: f64, steps: f64, default: f64) -> f64 {
        match self {
            Move::By(by) => (now + by / steps).clamp(0.0, 1.0),
            Move::Lowest => 0.0,
            Move::Highest => 1.0,
            Move::Default => default,
            Move::To(share) => share.clamp(0.0, 1.0),
        }
    }

    /// The same for whole numbers: a fine step is a whole one too.
    fn whole(self, now: i32, low: i32, high: i32, default: i32) -> i32 {
        let next = match self {
            Move::By(by) => now + if by.abs() >= 1.0 { by as i32 } else { by.signum() as i32 },
            Move::Lowest => low,
            Move::Highest => high,
            Move::Default => default,
            Move::To(share) => low + (share.clamp(0.0, 1.0) * f64::from(high - low)).round() as i32,
        };
        next.clamp(low, high)
    }
}

impl super::Panel {
    pub fn sound_of(&self, machine: MachineId) -> Option<usize> {
        self.sound.filter(|(of, _)| *of == machine).map(|(_, sound)| sound)
    }
}

impl MachinesView {
    pub(crate) fn change(&mut self, ctx: &mut Ctx, selected: Selected, field: Field, how: Move) {
        let song = ctx.song().clone();
        match (selected, field) {
            (_, Field::Cable(id)) => change_gain(ctx, &song, id, how),
            (Selected::Machine(id), _) => {
                let Some(machine) = song.machine(id) else { return };
                match field {
                    Field::Param(param) => {
                        if let Some(param) = machine.params.iter().find(|p| p.id == param) {
                            let steps = if param.stepped { (param.max - param.min).max(1.0) } else { 100.0 };
                            let how = match how {
                                Move::By(by) if param.stepped => Move::By(if by.abs() < 1.0 { by.signum() } else { by }),
                                how => how,
                            };
                            let share = how.share(param.normalized(param.value), steps, param.normalized(param.default));
                            set_param(ctx, machine, param, param.plain(share));
                        }
                    }
                    Field::Number => self.step_number(ctx, &song, machine, how),
                    Field::Sound => {
                        let count = self.panel.sounds.as_ref().map_or(0, |(_, sounds)| sounds.len()) as i32;
                        let last = self.panel.sound_of(id);
                        let next = match (last, how) {
                            (None, Move::By(_)) => 0,
                            _ => how.whole(last.unwrap_or(0) as i32, 0, count - 1, 0),
                        };
                        if count > 0 && last != Some(next as usize) {
                            self.load_sound(ctx, id, next as usize);
                        }
                    }
                    Field::Source => step_source(ctx, machine, how),
                    Field::Mute | Field::Bypass => self.press(ctx, selected, field),
                    _ => {}
                }
            }
            (Selected::Cable(id), Field::Gain) => change_gain(ctx, &song, id, how),
            (Selected::Cable(_), Field::CableMute) => self.press(ctx, selected, field),
            (Selected::Cable(id), _) => change_rule(ctx, &song, id, field, how),
        }
    }

    /// Enter, or a double click.
    pub(crate) fn press(&mut self, ctx: &mut Ctx, selected: Selected, field: Field) {
        let song = ctx.song().clone();
        let machine = if let Selected::Machine(id) = selected { song.machine(id) } else { None };
        let ask = |title: String, message: &str, text: String| {
            Some(Popup::Type(TextPrompt::new(&title, message, &text), Typing::Value(field)))
        };
        let end = |target| if let Selected::Cable(id) = selected { connect::end_chooser(&song, id, target) } else { None };
        let kind = if let Selected::Cable(id) = selected { graph::cable(&song, id).map(|c| c.kind.clone()) } else { None };
        match (field, kind) {
            (Field::Do(cmd), _) => self.run(ctx, cmd),
            (Field::Name, _) => self.run(ctx, crate::commands::Cmd::Rename),
            (Field::Number, _) => self.run(ctx, crate::commands::Cmd::Number),
            (Field::Mute | Field::CableMute, _) => self.run(ctx, crate::commands::Cmd::Mute),
            (Field::Bypass, _) => self.run(ctx, crate::commands::Cmd::Bypass),
            (Field::Sound, _) => self.choose_sound(ctx, machine),
            (Field::Cable(id) | Field::Rule(id), _) => ctx.session.cable = Some(id),
            (Field::Knob, _) => self.popup = end(false),
            (Field::Target, _) => self.popup = end(true),
            (Field::Param(id), _) => {
                let Some(param) = machine.and_then(|m| m.params.iter().find(|p| p.id == id)) else { return };
                let range = format!("{} to {}, or a share such as 75 %:", number(param.min), number(param.max));
                self.popup = ask(param.name.clone(), &range, number(param.value));
            }
            (Field::Gain, Some(CableKind::Audio { gain, .. })) => {
                let db = if gain > 0.0 { format!("{:.1}", crate::levels::decibels(gain)) } else { text::GAIN.0.to_string() };
                self.popup = ask("Gain".into(), "In dB, from -60 (silent) to 12:", db);
            }
            (Field::Pan, Some(CableKind::Audio { pan, .. })) => {
                self.popup = ask("Pan".into(), "From -100 (left) to 100 (right):", format!("{:.0}", pan * 100.0));
            }
            (Field::Low, Some(CableKind::Notes { rule, .. })) => {
                self.popup = ask("Lowest key".into(), "A note such as C-3:", piano::name(rule.key_low));
            }
            (Field::High, Some(CableKind::Notes { rule, .. })) => {
                self.popup = ask("Highest key".into(), "A note such as B-6:", piano::name(rule.key_high));
            }
            (Field::Transpose, Some(CableKind::Notes { rule, .. })) => {
                self.popup = ask("Transpose".into(), "Semitones, -60 to 60:", rule.transpose.to_string());
            }
            (Field::Curve, Some(CableKind::Notes { rule, .. })) => self.popup = self.ask_point(&rule.velocity),
            (Field::Curve, Some(CableKind::Control { transfer, .. })) => self.popup = self.ask_point(&transfer),
            _ => {}
        }
    }

    fn ask_point(&self, transfer: &Transfer) -> Option<Popup> {
        let (x, y) = transfer.points.get(self.panel.curve.point).copied()?;
        let text = format!("{} {}", number(f64::from(x) * 100.0), number(f64::from(y) * 100.0));
        let prompt = TextPrompt::new("Point of the curve", "What goes in and what comes out, in percent:", &text);
        Some(Popup::Type(prompt, Typing::Value(Field::Curve)))
    }

    /// Takes a value that was typed for a field. An error says what is wrong with the text.
    pub(crate) fn type_value(&mut self, ctx: &mut Ctx, selected: Selected, field: Field, typed: &str) -> Result<(), String> {
        let song = ctx.song().clone();
        let plain = typed.trim_end_matches(['%', ' ']).replace(',', ".");
        let value = || plain.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("\"{typed}\" is no number"));
        if let (Selected::Machine(id), Field::Param(param)) = (selected, field) {
            let machine = song.machine(id).ok_or("that machine is gone")?;
            let param = machine.params.iter().find(|p| p.id == param).ok_or("that parameter is gone")?;
            let value = if typed.ends_with('%') { param.plain(value()? / 100.0) } else { value()?.clamp(param.min, param.max) };
            set_param(ctx, machine, param, if param.stepped { value.round() } else { value });
            return Ok(());
        }
        let Selected::Cable(id) = selected else { return Ok(()) };
        let key = || piano::parse(typed).ok_or_else(|| format!("\"{typed}\" is no note: write C-3 or F#4"));
        match field {
            Field::Gain => {
                let gain = text::from_db(value()? as f32);
                ctx.ws.edit("Gain", |song| with_audio(song, id, |g, _| *g = gain))
            }
            Field::Pan => {
                let pan = (value()? as f32 / 100.0).clamp(-1.0, 1.0);
                ctx.ws.edit("Pan", |song| with_audio(song, id, |_, p| *p = pan))
            }
            Field::Low | Field::High => {
                set_key(ctx, id, field, key()?);
                Ok(())
            }
            Field::Transpose => {
                let semitones = value()?.clamp(-60.0, 60.0) as i8;
                ctx.ws.edit("Transpose", |song| with_rule(song, id, |rule| rule.transpose = semitones))
            }
            Field::Curve => {
                let (x, y) = curve::parse(typed).ok_or_else(|| format!("\"{typed}\" is no pair of percentages such as 75 33"))?;
                let cable = graph::cable(&song, id).ok_or("that cable is gone")?;
                if let Some(Reply::Changed(next)) = transfer(cable).map(|t| self.panel.curve.place(t, x, y)) {
                    set_curve(ctx, id, next);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Carries out what the curve's picture answered. False if the event was not for it.
    pub(crate) fn curve_replied(&mut self, ctx: &mut Ctx, cable: CableId, reply: Reply) -> bool {
        match reply {
            Reply::Ignored => return false,
            Reply::Used => {}
            Reply::Changed(next) => set_curve(ctx, cable, next),
            Reply::Refused(why) => ctx.say(why),
            Reply::Type => self.press(ctx, Selected::Cable(cable), Field::Curve),
        }
        true
    }

    pub(crate) fn load_sound(&mut self, ctx: &mut Ctx, machine: MachineId, sound: usize) {
        if let Err(why) = ctx.link().load_sound(machine, sound) {
            return ctx.say(why);
        }
        let name = ctx.link().sounds(machine).get(sound).map_or_else(String::new, |(_, name)| name.clone());
        ctx.ws.capture(&format!("Sound {name}"));
        self.panel.sound = Some((machine, sound));
    }

    fn step_number(&mut self, ctx: &mut Ctx, song: &Song, machine: &Machine, how: Move) {
        let now = graph::number_of(song, machine.id);
        let free = |n: &u8| song.instrument(*n).is_none();
        let next = match (how, now) {
            (Move::Default, Some(_)) => {
                ctx.edit("No instrument number", |song| {
                    graph::drop_number(song, machine.id);
                    Ok(())
                });
                return;
            }
            (Move::By(by), Some(now)) if by > 0.0 => (now..=255).skip(1).find(free),
            (Move::By(_), Some(now)) => (1..now).rev().find(free),
            (Move::By(_), None) => return self.run(ctx, crate::commands::Cmd::Number),
            _ => None,
        };
        if let Some(number) = next {
            if ctx.edit_more("Instrument number", |song| graph::give_number(song, machine.id, number)).is_some() {
                ctx.session.instrument = number;
            }
        }
    }
}

/// "0.5", "440": no more digits than it takes.
fn number(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.to_owned() }
}

/// Moves a parameter as a hand would: the engine hears it at once and moves what hangs on it by cables; the song
/// remembers it.
fn set_param(ctx: &mut Ctx, machine: &Machine, param: &Param, plain: f64) {
    if plain == param.value {
        return;
    }
    let target = ParamTarget { machine: machine.id, param: param.id };
    ctx.link().set_param(target, plain);
    ctx.edit_more(&format!("{} {}", machine.name, param.name), |song| {
        let machine = song.machine_mut(target.machine).ok_or("that machine is gone")?;
        let param = machine.params.iter_mut().find(|p| p.id == target.param).ok_or("that parameter is gone")?;
        param.value = plain;
        Ok(())
    });
}

fn step_source(ctx: &mut Ctx, machine: &Machine, how: Move) {
    let MachineKind::MidiIn(now) = &machine.kind else { return };
    let devices = ctx.link().sources().into_iter().map(|s| MidiSource::Device(s.name));
    let all: Vec<MidiSource> = std::iter::once(MidiSource::All).chain(devices).collect();
    let at = all.iter().position(|s| s == now).unwrap_or(0) as i32;
    let next = &all[how.whole(at, 0, all.len() as i32 - 1, 0) as usize];
    if next != now {
        ctx.edit("MIDI device", |song| {
            song.machine_mut(machine.id).ok_or("that machine is gone")?.kind = MachineKind::MidiIn(next.clone());
            Ok(())
        });
    }
}

fn with_audio(song: &mut Song, id: CableId, change: impl FnOnce(&mut f32, &mut f32)) -> Result<(), String> {
    graph::change_cable(song, id, |cable| {
        if let CableKind::Audio { gain, pan, .. } = &mut cable.kind {
            change(gain, pan);
        }
    })
}

fn with_rule(song: &mut Song, id: CableId, change: impl FnOnce(&mut hum_song::NoteRule)) -> Result<(), String> {
    graph::change_cable(song, id, |cable| {
        if let CableKind::Notes { rule, .. } = &mut cable.kind {
            change(rule);
        }
    })
}

/// In half decibels. Works on every cable; one that carries no sound has no gain.
pub fn change_gain(ctx: &mut Ctx, song: &Song, id: CableId, how: Move) {
    let Some(CableKind::Audio { gain, .. }) = graph::cable(song, id).map(|c| &c.kind) else { return };
    let steps = f64::from(text::GAIN.1 - text::GAIN.0) * 2.0;
    let now = f64::from(text::gain_share(*gain));
    let share = how.share(now, steps, f64::from(text::gain_share(1.0)));
    if (share - now).abs() > 1e-6 {
        ctx.edit_more("Gain", |song| with_audio(song, id, |gain, _| *gain = text::gain_at(share as f32)));
    }
}

/// The lowest and the highest key push each other.
pub fn set_key(ctx: &mut Ctx, id: CableId, field: Field, key: u8) {
    let label = if field == Field::Low { "Lowest key" } else { "Highest key" };
    ctx.edit_more(label, |song| {
        with_rule(song, id, |rule| {
            if field == Field::Low {
                (rule.key_low, rule.key_high) = (key, rule.key_high.max(key));
            } else {
                (rule.key_low, rule.key_high) = (rule.key_low.min(key), key);
            }
        })
    });
}

fn set_curve(ctx: &mut Ctx, id: CableId, next: Transfer) {
    ctx.edit_more("Curve", |song| {
        graph::change_cable(song, id, |cable| match &mut cable.kind {
            CableKind::Notes { rule, .. } => rule.velocity = next,
            CableKind::Control { transfer, .. } => *transfer = next,
            CableKind::Audio { .. } => {}
        })
    });
}

fn change_rule(ctx: &mut Ctx, song: &Song, id: CableId, field: Field, how: Move) {
    let Some(cable) = graph::cable(song, id) else { return };
    // A large step of keys is an octave.
    let octaves = matches!(field, Field::Low | Field::High | Field::Transpose);
    let how = match how {
        Move::By(by) if octaves && by.abs() == 10.0 => Move::By(by * 1.2),
        how => how,
    };
    let ports = |machine: MachineId, names: fn(&Machine) -> usize| song.machine(machine).map_or(0, names) as i32;
    match (field, &cable.kind) {
        (Field::Pan, CableKind::Audio { pan, .. }) => {
            let share = how.share(f64::from(pan + 1.0) / 2.0, 40.0, 0.5);
            let next = ((share * 2.0 - 1.0) * 100.0).round() as f32 / 100.0;
            if next != *pan {
                ctx.edit_more("Pan", |song| with_audio(song, id, |_, pan| *pan = next));
            }
        }
        (Field::FromPort | Field::ToPort, CableKind::Audio { from_port, to_port, .. } | CableKind::Notes { from_port, to_port, .. }) => {
            let audio = matches!(cable.kind, CableKind::Audio { .. });
            let from = field == Field::FromPort;
            let count = match (from, audio) {
                (true, true) => ports(cable.from, |m| m.ports.audio_out.len()),
                (true, false) => ports(cable.from, |m| m.ports.note_out.len()),
                (false, true) => ports(cable.to, |m| m.ports.audio_in.len()),
                (false, false) => ports(cable.to, |m| m.ports.note_in.len()),
            };
            let now = i32::from(if from { *from_port } else { *to_port });
            let next = how.whole(now, 0, (count - 1).max(0), 0);
            if next != now {
                ctx.edit_more("Port", |song| {
                    graph::change_cable(song, id, |cable| {
                        if let CableKind::Audio { from_port, to_port, .. } | CableKind::Notes { from_port, to_port, .. } = &mut cable.kind {
                            *(if from { from_port } else { to_port }) = next as u16;
                        }
                    })
                });
            }
        }
        (Field::Low, CableKind::Notes { rule, .. }) => set_key(ctx, id, field, how.whole(rule.key_low.into(), 0, 127, 0) as u8),
        (Field::High, CableKind::Notes { rule, .. }) => set_key(ctx, id, field, how.whole(rule.key_high.into(), 0, 127, 127) as u8),
        (Field::Transpose, CableKind::Notes { rule, .. }) => {
            let next = how.whole(rule.transpose.into(), -60, 60, 0) as i8;
            if next != rule.transpose {
                ctx.edit_more("Transpose", |song| with_rule(song, id, |rule| rule.transpose = next));
            }
        }
        (Field::Channel, CableKind::Notes { rule, .. }) => {
            let next = how.whole(rule.channel.map_or(0, |c| i32::from(c) + 1), 0, 16, 0);
            let next = u8::try_from(next - 1).ok();
            if next != rule.channel {
                ctx.edit_more("Channel", |song| with_rule(song, id, |rule| rule.channel = next));
            }
        }
        _ => {}
    }
}
