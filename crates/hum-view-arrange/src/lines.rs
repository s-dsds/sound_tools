//! Commands for envelopes: one of the lane's envelopes can be taken up, then the keys change its points.

use crate::commands::Cmd;
use crate::edit;
use crate::run::lane_or_new;
use crate::state::ArrangeView;
use crate::words;
use hum_link::Link;
use hum_song::{EnvTarget, EnvelopeId, Shape, Song};
use hum_ui::Ctx;

impl ArrangeView {
    pub(crate) fn run_lines(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        match cmd {
            Cmd::AddEnvelope => self.ask_machine(ctx),
            Cmd::NextEnvelope => self.next_envelope(ctx),
            Cmd::HideEnvelope => self.hide(ctx),
            _ => {
                let Some(id) = self.envelope_or_say(ctx) else { return };
                match cmd {
                    Cmd::RemoveEnvelope => {
                        ctx.edit("Remove envelope", |song| edit::remove_envelope(song, id));
                        self.envelope = None;
                    }
                    Cmd::SetPoint => self.ask_value(ctx, id, None),
                    Cmd::Shape => {
                        let Some(index) = self.point_or_before(ctx, id) else { return ctx.say("There is no point before the cursor") };
                        if let Some(shape) = ctx.edit("Point shape", |song| edit::next_shape(song, id, index)) {
                            ctx.say(format!("After this point: {}", shape_name(shape)));
                        }
                    }
                    _ => match self.point_here(ctx, id) {
                        Some(index) => {
                            ctx.edit("Remove point", |song| edit::remove_point(song, id, index));
                        }
                        None => ctx.say("There is no point here"),
                    },
                }
            }
        }
    }

    /// The envelope taken up, or the only one the lane has.
    fn envelope_or_say(&mut self, ctx: &mut Ctx) -> Option<EnvelopeId> {
        let lane = ctx.session.lane.and_then(|id| ctx.song().lane(id));
        let only = lane.filter(|lane| lane.envelopes.len() == 1).map(|lane| lane.envelopes[0].id);
        self.envelope = self.envelope.or(only);
        if self.envelope.is_none() {
            ctx.say("Take up an envelope first: W; V adds one");
        }
        self.envelope
    }

    fn next_envelope(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        let Some(lane) = ctx.session.lane.and_then(|id| song.lane(id)) else { return };
        let at = lane.envelopes.iter().position(|envelope| Some(envelope.id) == self.envelope);
        let next = lane.envelopes.get(at.map_or(0, |at| at + 1));
        self.envelope = next.map(|envelope| envelope.id);
        match next {
            Some(envelope) => {
                if !envelope.shown {
                    let id = envelope.id;
                    ctx.edit("Show envelope", |song| edit::envelope_mut(song, id).map(|envelope| envelope.shown = true));
                }
                let (of, name) = words::target(&song, envelope.target);
                ctx.say(format!("Editing {name} of {of}; W for the next, or none"));
            }
            None if lane.envelopes.is_empty() => ctx.say("The lane has no envelope; V adds one"),
            None => ctx.say("Editing clips"),
        }
    }

    fn hide(&mut self, ctx: &mut Ctx) {
        let (one, lane) = (self.envelope, ctx.session.lane);
        ctx.edit("Hide or show envelope", |song| {
            if let Some(id) = one {
                let envelope = edit::envelope_mut(song, id)?;
                envelope.shown = !envelope.shown;
                return Ok(());
            }
            let lane = edit::lane(song, lane.ok_or("there is no lane yet")?)?;
            if lane.envelopes.is_empty() {
                return Err("The lane has no envelope; V adds one".into());
            }
            let show = lane.envelopes.iter().all(|envelope| !envelope.shown);
            lane.envelopes.iter_mut().for_each(|envelope| envelope.shown = show);
            Ok(())
        });
    }

    /// The point in the cursor's cell: the one at the cursor itself before others.
    pub(crate) fn point_here(&self, ctx: &Ctx, id: EnvelopeId) -> Option<usize> {
        let (song, beat) = (ctx.ws.song(), ctx.session.beat);
        let points = &edit::envelope(song, id)?.1.points;
        let step = self.step.beats(song);
        points.iter().position(|point| self.in_cell(point.at, beat, step))
    }

    /// The point in the cell, or the last one before it.
    fn point_or_before(&self, ctx: &Ctx, id: EnvelopeId) -> Option<usize> {
        let before = |points: &[hum_song::Point]| points.partition_point(|point| point.at <= ctx.session.beat).checked_sub(1);
        self.point_here(ctx, id).or_else(|| before(&edit::envelope(ctx.ws.song(), id)?.1.points))
    }

    /// Moves the value at the cursor. Where there is no point yet there is one then.
    pub(crate) fn nudge_value(&mut self, ctx: &mut Ctx, by: f32) {
        let Some(id) = self.envelope else { return };
        let here = self.point_here(ctx, id);
        let beat = ctx.session.beat;
        ctx.edit_more("Envelope value", |song| {
            let points = &edit::envelope(song, id).ok_or("that envelope is gone")?.1.points;
            let (at, now) = match here {
                Some(index) => (points[index].at, points[index].value),
                None => (beat, edit::value_at(points, beat).unwrap_or(0.5)),
            };
            edit::set_point(song, id, at, now + by)
        });
    }

    /// Moves the point at the cursor in time, and the cursor with it.
    pub(crate) fn shift_point(&mut self, ctx: &mut Ctx, by: f64) {
        let Some((id, index)) = self.envelope.and_then(|id| Some((id, self.point_here(ctx, id)?))) else {
            return ctx.say("There is no point here");
        };
        let at = ctx.edit_more("Move point", |song| {
            let point = edit::envelope(song, id).ok_or("that envelope is gone")?.1.points[index];
            edit::move_point(song, id, index, point.at + by, point.value)?;
            Ok(edit::envelope(song, id).map_or(0.0, |(_, envelope)| envelope.points[index].at))
        });
        if let Some(at) = at {
            (ctx.session.beat, self.reveal) = (at, true);
        }
    }

    pub(crate) fn set_value(&mut self, ctx: &mut Ctx, id: EnvelopeId, at: f64, text: &str) {
        let Some(target) = edit::envelope(ctx.ws.song(), id).map(|(_, envelope)| envelope.target) else { return };
        match value_from(ctx.ws.song(), target, text) {
            Some(value) => {
                ctx.edit("Set point", |song| edit::set_point(song, id, at, value));
            }
            None => ctx.say(format!("\"{}\" is no number", text.trim())),
        }
    }

    pub(crate) fn add_envelope(&mut self, ctx: &mut Ctx, target: EnvTarget) {
        let lane = ctx.session.lane;
        let done = ctx.edit("Add envelope", |song| {
            let lane = lane_or_new(song, lane);
            Ok((lane, edit::add_envelope(song, lane, target)?))
        });
        if let Some((lane, id)) = done {
            ctx.session.lane = Some(lane);
            (self.envelope, self.reveal) = (Some(id), true);
        }
    }
}

pub fn shape_name(shape: Shape) -> &'static str {
    match shape {
        Shape::Line => "line",
        Shape::Hold => "hold",
        Shape::Smooth => "smooth",
    }
}

/// How values of a target are typed.
enum Unit {
    Percent,
    Plain(f64, f64),
    Decibels,
}

fn unit(song: &Song, target: EnvTarget) -> Unit {
    match (target, edit::param(song, target)) {
        (EnvTarget::CableGain(_), _) => Unit::Decibels,
        (_, Some(param)) if (param.min, param.max) != (0.0, 1.0) => Unit::Plain(param.min, param.max),
        _ => Unit::Percent,
    }
}

/// What may be typed, and the value as one would type it.
pub fn typing(song: &Song, target: EnvTarget, value: f32) -> (String, String) {
    match unit(song, target) {
        Unit::Percent => ("0 to 100 percent".into(), words::number(f64::from((value * 1000.0).round()) / 10.0)),
        Unit::Plain(min, max) => {
            let plain = edit::param(song, target).map_or(0.0, |param| param.plain(f64::from(value)));
            (format!("{} to {}", words::number(min), words::number(max)), words::number((plain * 100.0).round() / 100.0))
        }
        Unit::Decibels => ("Decibels, up to +12".into(), words::number((edit::gain_db(value).max(-90.0) * 10.0).round() / 10.0)),
    }
}

fn value_from(song: &Song, target: EnvTarget, text: &str) -> Option<f32> {
    let text = text.trim().replace(',', ".");
    let number: f64 = text.trim_end_matches(['%', ' ']).parse().ok()?;
    Some(match unit(song, target) {
        Unit::Decibels => edit::gain_value(number),
        Unit::Plain(..) if !text.ends_with('%') => edit::param(song, target)?.normalized(number) as f32,
        _ => (number / 100.0).clamp(0.0, 1.0) as f32,
    })
}

/// A value in the words of the plugin.
pub fn value_text(link: &mut dyn Link, song: &Song, target: EnvTarget, value: f32) -> String {
    match (target, edit::param(song, target)) {
        (EnvTarget::CableGain(_), _) => words::db(edit::gain_db(value)),
        (EnvTarget::Param(at), Some(param)) => {
            let plain = param.plain(f64::from(value));
            link.param_text(at, plain).unwrap_or_else(|| words::number(plain))
        }
        _ => format!("{:.0}%", value * 100.0),
    }
}
