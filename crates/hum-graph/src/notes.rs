//! A note cable at work: which events pass, how they are changed, and what still sounds through the cable.

use crate::meter::Peaks;
use crate::{CableKey, NoteRule};
use plugin_host::{Event, EventKind, Expression, NoteAddress};
use std::sync::Arc;

/// Notes that may sound through one cable. With one more, the oldest one is ended.
pub(crate) const HELD: usize = 128;

pub(crate) struct NoteWire {
    pub key: CableKey,
    /// Where it comes from: the place in the order of nodes.
    pub from: usize,
    /// The same cable in the stage before.
    pub old: Option<usize>,
    from_port: i16,
    to_port: i16,
    rule: NoteRule,
    pub muted: bool,
    /// About to be taken out.
    pub leaving: bool,
    /// Whoever played the notes is gone: they are to be ended.
    pub end: bool,
    /// Notes that began and did not end yet, as they came and as they went on, the oldest one first. A note ends the
    /// way it began, whatever has become of the rule by then.
    held: Vec<(NoteAddress, NoteAddress)>,
    pub meter: Arc<Peaks>,
    pub tapped: bool,
}

impl NoteWire {
    pub fn new(cable: &crate::NoteCable, from: usize, old: Option<usize>, meter: Arc<Peaks>) -> Self {
        let mut rule = cable.rule.clone();
        rule.velocity.retain(|(x, y)| x.is_finite() && y.is_finite());
        rule.velocity.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            key: cable.key,
            from,
            old,
            from_port: cable.from_port as i16,
            to_port: cable.to_port as i16,
            rule,
            muted: cable.muted,
            leaving: false,
            end: false,
            held: Vec::with_capacity(HELD),
            meter,
            tapped: false,
        }
    }

    /// Goes on with the notes of the same cable in the stage before.
    pub fn take_over(&mut self, old: &mut Self) {
        std::mem::swap(&mut self.held, &mut old.held);
        self.end = old.end;
    }

    pub fn holds_notes(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn forget_notes(&mut self) {
        self.held.clear();
        self.end = false;
    }

    pub fn end_notes(&mut self, mut send: impl FnMut(Event)) {
        self.held.drain(..).for_each(|(_, to)| send(Event::new(0, EventKind::NoteOff { note: to, velocity: 0.0 })));
        self.end = false;
    }

    /// Sends on what becomes of an event, at the same frame.
    pub fn carry(&mut self, event: &Event, mut send: impl FnMut(Event)) {
        let mut send = |kind| send(Event { kind, ..*event });
        match spelled_out(event.kind) {
            EventKind::NoteOn { note, velocity } if self.passes(note.port, note.channel) => {
                let Some(to) = self.address(note) else { return };
                let after = self.velocity(velocity);
                if after <= 0.0 && velocity > 0.0 {
                    return;
                }
                self.meter.see([after as f32; 2]);
                // The same note once more takes the place of the first one, which ends here if it was sent elsewhere.
                self.held.retain(|&(from, old)| {
                    if from == note && old != to {
                        send(EventKind::NoteOff { note: old, velocity: 0.0 });
                    }
                    from != note
                });
                if self.held.len() >= HELD {
                    let (_, oldest) = self.held.remove(0);
                    send(EventKind::NoteOff { note: oldest, velocity: 0.0 });
                }
                self.held.push((note, to));
                send(EventKind::NoteOn { note: to, velocity: after });
            }
            EventKind::NoteOff { note, velocity } if self.passes(note.port, note.channel) => {
                // One that is not held did not pass, or was ended before.
                self.release(note, |to| send(EventKind::NoteOff { note: to, velocity }));
            }
            EventKind::NoteChoke { note } if self.passes(note.port, note.channel) => {
                if !self.release(note, |to| send(EventKind::NoteChoke { note: to })) {
                    // Released before, but it may still ring.
                    self.single(note).into_iter().for_each(|note| send(EventKind::NoteChoke { note }));
                }
            }
            EventKind::NoteExpression { note, expression, value } if self.passes(note.port, note.channel) => {
                let mut held = false;
                for (_, to) in self.held.iter().filter(|(from, _)| is_meant(note, *from)) {
                    held = true;
                    send(EventKind::NoteExpression { note: *to, expression, value });
                }
                if !held {
                    self.single(note).into_iter().for_each(|note| send(EventKind::NoteExpression { note, expression, value }));
                }
            }
            EventKind::Midi { port, data } => {
                // From 0xF0 on there is no channel.
                let channel = if data[0] < 0xF0 { i16::from(data[0] & 0x0F) } else { -1 };
                if self.passes(port as i16, channel) {
                    send(EventKind::Midi { port: self.to_port as u16, data });
                }
            }
            // Parameters and the ends of voices are for the main thread, the song's position is for everyone.
            _ => {}
        }
    }

    /// Takes all notes out that this is about. False if there were none.
    fn release(&mut self, note: NoteAddress, mut send: impl FnMut(NoteAddress)) -> bool {
        let before = self.held.len();
        self.held.retain(|(from, to)| {
            let meant = is_meant(note, *from);
            if meant {
                send(*to);
            }
            !meant
        });
        self.held.len() < before
    }

    fn passes(&self, port: i16, channel: i16) -> bool {
        let channel_passes = self.rule.channel.is_none_or(|only| channel == i16::from(only) || channel == -1);
        (port == self.from_port || port == -1) && channel_passes
    }

    /// By the rule. None if the key does not pass.
    fn address(&self, note: NoteAddress) -> Option<NoteAddress> {
        let mut key = note.key;
        if key != -1 {
            let range = i16::from(self.rule.key_low)..=i16::from(self.rule.key_high);
            key += i16::from(self.rule.transpose);
            if !range.contains(&note.key) || !(0..=127).contains(&key) {
                return None;
            }
        }
        Some(NoteAddress { port: self.to_port, key, ..note })
    }

    /// For something about one note that is not held any more. What is about all notes ends here: at the target it
    /// would also reach notes that came another way.
    fn single(&self, note: NoteAddress) -> Option<NoteAddress> {
        self.address(note).filter(|_| note.key != -1 || note.id != -1)
    }

    fn velocity(&self, x: f64) -> f64 {
        let points = &self.rule.velocity;
        let point = |i: usize| (f64::from(points[i].0), f64::from(points[i].1));
        let Some(last) = points.len().checked_sub(1) else { return x };
        let y = match points.iter().position(|(at, _)| x <= f64::from(*at)) {
            None => point(last).1,
            Some(0) => point(0).1,
            Some(next) => {
                let ((x0, y0), (x1, y1)) = (point(next - 1), point(next));
                y0 + (y1 - y0) * ((x - x0) / (x1 - x0))
            }
        };
        y.clamp(0.0, 1.0)
    }
}

/// -1 on the left stands for every one. A note without an id is known by its key.
fn is_meant(address: NoteAddress, note: NoteAddress) -> bool {
    let fits = |wanted: i16, is: i16| wanted == -1 || wanted == is;
    let id = address.id == -1 || note.id == -1 || address.id == note.id;
    id && fits(address.port, note.port) && fits(address.channel, note.channel) && fits(address.key, note.key)
}

/// Notes of MIDI messages as note events, so that the rules, and the devices behind, know only one kind of note.
fn spelled_out(kind: EventKind) -> EventKind {
    let EventKind::Midi { port, data: [status, key, value] } = kind else { return kind };
    let note = NoteAddress { port: port as i16, channel: i16::from(status & 0x0F), key: i16::from(key & 0x7F), id: -1 };
    let value = f64::from(value & 0x7F) / 127.0;
    match status & 0xF0 {
        0x90 if value > 0.0 => EventKind::NoteOn { note, velocity: value },
        0x80 | 0x90 => EventKind::NoteOff { note, velocity: value },
        0xA0 => EventKind::NoteExpression { note, expression: Expression::Pressure, value },
        _ => kind,
    }
}
