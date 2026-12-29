//! Commands for sound clips, and for rendering.

use crate::commands::Cmd;
use crate::edit;
use crate::run::lane_or_new;
use crate::state::ArrangeView;
use crate::words;
use hum_link::Point;
use hum_song::{AudioClip, ClipContent, SampleId};
use hum_ui::{Action, Ctx, Deed, FileRequest, RenderTo, RenderWhat};

/// Seconds that a song may ring on after its end.
const RING: f64 = 4.0;

impl ArrangeView {
    pub(crate) fn run_sound(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let beat = ctx.session.beat;
        match cmd {
            Cmd::Import => {
                let lane = ctx.session.lane;
                let lane = match lane.filter(|id| ctx.song().lane(*id).is_some()) {
                    Some(lane) => Some(lane),
                    None => ctx.edit("Add lane", |song| Ok(lane_or_new(song, lane))),
                };
                if let Some(lane) = lane {
                    ctx.session.lane = Some(lane);
                    let known = ctx.song().lane(lane).map_or(Vec::new(), |lane| lane.clips.iter().map(|clip| clip.id).collect());
                    self.awaited = Some((lane, known));
                    ctx.act(Action::Ask(FileRequest::ImportSound { raw: false, replace: None, place: Some((lane, beat)) }));
                }
            }
            Cmd::ChooseSample => self.ask_sample(ctx),
            Cmd::Louder => self.gain_by(ctx, 1.0),
            Cmd::Softer => self.gain_by(ctx, -1.0),
            Cmd::Reverse => self.on_sounds(ctx, "Play backwards", edit::turn),
            Cmd::FadeIn | Cmd::FadeOut => {
                let song = ctx.ws.song().clone();
                let clip = self.clip_here(&song, ctx.session).and_then(|id| edit::find_clip(&song, id)).map(|(_, clip)| clip);
                let Some(clip) = clip else { return ctx.say("There is no clip here") };
                let into = edit::seconds(&song, clip.start, (beat - clip.start).clamp(0.0, clip.length));
                let left = edit::lasts(&song, clip) - into;
                let id = clip.id;
                ctx.edit("Fade", |song| {
                    edit::each_sound(song, &[id], |_, audio, whole| match cmd {
                        Cmd::FadeIn => (audio.fade_in, audio.fade_out) = (into, audio.fade_out.min(whole - into)),
                        _ => (audio.fade_out, audio.fade_in) = (left, audio.fade_in.min(whole - left)),
                    })
                });
            }
            _ => {}
        }
    }

    fn on_sounds(&mut self, ctx: &mut Ctx, label: &str, change: impl Fn(&hum_song::Song, &mut AudioClip, f64)) {
        self.on_clips(ctx, label, true, |song, ids| edit::each_sound(song, ids, change));
    }

    fn gain_by(&mut self, ctx: &mut Ctx, db: f64) {
        if self.envelope.is_some() {
            return self.nudge_value(ctx, db as f32 * 0.1);
        }
        self.on_sounds(ctx, "Clip gain", |_, audio, _| audio.gain = edit_gain(audio.gain, db));
        let song = ctx.ws.song().clone();
        let first = self.chosen(&song, ctx.session).into_iter().find_map(|id| match &edit::find_clip(&song, id)?.1.content {
            ClipContent::Audio(audio) => Some(audio.gain),
            _ => None,
        });
        if let Some(gain) = first {
            ctx.say(format!("Clip gain {}", words::db(db_of(gain))));
        }
    }

    pub(crate) fn place_sample(&mut self, ctx: &mut Ctx, sample: SampleId) {
        let (lane, beat) = (ctx.session.lane, ctx.session.beat);
        let done = ctx.edit("Place sample", |song| {
            let lane = lane_or_new(song, lane);
            Ok((lane, edit::place_sample(song, lane, beat, sample)?))
        });
        if let Some((lane, id)) = done {
            self.go(ctx, Some(lane), beat);
            self.clicked = Some(id);
            self.picks.clear();
        }
    }

    pub(crate) fn render(&mut self, ctx: &mut Ctx, cmd: Cmd) {
        let song = ctx.ws.song().clone();
        let ids = self.chosen(&song, ctx.session);
        let first = ids.first().and_then(|id| edit::find_clip(&song, *id));
        let (what, name) = match cmd {
            Cmd::ClipToSample | Cmd::ClipToFile => match (first, crate::state::span_of(&song, &ids)) {
                (Some((at, clip)), _) if ids.len() == 1 => {
                    (RenderWhat::Clip { lane: song.lanes[at].id, clip: clip.id }, words::clip(&song, clip).1)
                }
                (Some(_), Some((from, to))) => (RenderWhat::Range { from, to }, format!("Clips at {}", words::place(&song, from))),
                _ => return ctx.say("There is no clip here"),
            },
            Cmd::PatternToSample | Cmd::PatternToFile => match first.map(|(_, clip)| (&clip.content, clip)) {
                Some((ClipContent::Pattern { pattern, .. }, clip)) => {
                    (RenderWhat::PatternAt { pattern: *pattern, beat: clip.start }, words::clip(&song, clip).1)
                },
                _ => return ctx.say("There is no pattern clip here"),
            },
            Cmd::RangeToSample | Cmd::RangeToFile => {
                let around = self.mark.map(|mark| (mark.from, mark.to)).or(song.loop_on.then_some((song.loop_start, song.loop_end)));
                let Some((from, to)) = around else { return ctx.say("Mark a block first, or set a loop") };
                (RenderWhat::Range { from, to }, format!("Bars {} to {}", words::place(&song, from), words::place(&song, to)))
            }
            _ if song.length() <= 0.0 => return ctx.say("The song has no clips yet"),
            _ => (RenderWhat::Song, if song.title.is_empty() { "Song".into() } else { song.title.clone() }),
        };
        let tail = if what == RenderWhat::Song { RING } else { 0.0 };
        match cmd {
            Cmd::ClipToSample | Cmd::PatternToSample | Cmd::RangeToSample | Cmd::SongToSample => {
                ctx.say(format!("Rendering {name}"));
                ctx.perform(Deed::Render { what, point: Point::Master, to: RenderTo::Sample(name), tail });
            }
            _ => ctx.act(Action::Ask(FileRequest::RenderFile { what, point: Point::Master, tail })),
        }
    }
}

pub fn db_of(gain: f32) -> f64 {
    20.0 * f64::from(gain.max(1e-6)).log10()
}

/// Louder by so many decibels; from -60 to +24.
pub fn edit_gain(gain: f32, by: f64) -> f32 {
    10f64.powf((db_of(gain).max(-60.0) + by).clamp(-60.0, 24.0) / 20.0) as f32
}
