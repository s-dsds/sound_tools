//! A form with the numbers of a clip.

use crate::ask::Ask;
use crate::edit::{self, Done};
use crate::sound::db_of;
use crate::state::ArrangeView;
use crate::words;
use hum_screen::input::{Key, KeyEvent, MouseEvent, MouseKind};
use hum_screen::widgets::{panel, Focus, NumberField, Reply, Toggle};
use hum_screen::{Cells, Color, Screen, Theme};
use hum_song::{AudioClip, Clip, ClipContent, ClipId, Song};
use hum_ui::Ctx;

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Start,
    Length,
    FirstRow,
    Offset,
    Gain,
    Pitch,
    FadeIn,
    FadeOut,
    Reverse,
    Muted,
}

enum Field {
    Number(NumberField),
    Switch(Toggle),
}

pub struct Details {
    pub clip: ClipId,
    title: String,
    fields: Vec<(What, &'static str, Field)>,
    focus: Focus,
    cells: Cells,
}

impl Details {
    fn new(song: &Song, clip: &Clip) -> Self {
        let beats = |value| NumberField::new(value, 0.0, 99_999.0).with_decimals(3).with_unit("beats").with_step(1.0);
        let time = |value| NumberField::new(value, 0.0, 99_999.0).with_decimals(3).with_unit("s").with_step(0.01);
        let mut fields = vec![
            (What::Start, "Start", Field::Number(beats(clip.start))),
            (What::Length, "Length", Field::Number(beats(clip.length))),
        ];
        match &clip.content {
            ClipContent::Pattern { pattern, first_row } => {
                let rows = song.pattern(*pattern).map_or(1, |pattern| pattern.rows.max(1));
                let row = NumberField::new(f64::from(*first_row), 0.0, f64::from(rows - 1));
                fields.push((What::FirstRow, "First row", Field::Number(row)));
            }
            ClipContent::Audio(audio) => {
                let gain = NumberField::new(db_of(audio.gain), -60.0, 24.0).with_decimals(1).with_unit("dB");
                let pitch = NumberField::new(f64::from(audio.pitch), -48.0, 48.0).with_decimals(2).with_unit("semitones");
                fields.push((What::Offset, "Begins in the sample", Field::Number(time(audio.offset))));
                fields.push((What::Gain, "Gain", Field::Number(gain)));
                fields.push((What::Pitch, "Pitch, as speed", Field::Number(pitch)));
                fields.push((What::FadeIn, "Fade in", Field::Number(time(audio.fade_in))));
                fields.push((What::FadeOut, "Fade out", Field::Number(time(audio.fade_out))));
                fields.push((What::Reverse, "", Field::Switch(Toggle::new("Backwards", audio.reverse))));
            }
        }
        fields.push((What::Muted, "", Field::Switch(Toggle::new("Muted", clip.muted))));
        let focus = Focus::new(fields.len());
        let (number, name) = words::clip(song, clip);
        Self { clip: clip.id, title: format!("Clip {number} {name}"), fields, focus, cells: Cells::default() }
    }

    /// A number is being typed that the clip does not have yet.
    pub fn is_typing(&self) -> bool {
        self.fields.iter().any(|(_, _, field)| matches!(field, Field::Number(field) if field.is_editing()))
    }

    /// Shows what the song holds now, but for a field that is typed into.
    fn refresh(&mut self, song: &Song) {
        let Some((_, clip)) = edit::find_clip(song, self.clip) else { return };
        for (what, _, field) in &mut self.fields {
            match field {
                Field::Number(field) if !field.is_editing() => field.set(number(clip, *what)),
                Field::Switch(toggle) if *what == What::Muted => toggle.set(clip.muted),
                Field::Switch(toggle) => toggle.set(sound(clip).is_some_and(|audio| audio.reverse)),
                _ => {}
            }
        }
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, area: Cells) {
        self.cells = area.centered(54, self.fields.len() as i32 + 6);
        screen.fill_rect(screen.area(), Color::BLACK.alpha(120));
        let inside = panel(screen, theme, self.cells, &self.title, true).inset_xy(2, 1);
        for (i, (_, label, field)) in self.fields.iter_mut().enumerate() {
            let line = inside.line(i as i32);
            screen.print(line.col, line.row, label, theme.dim, theme.panel);
            let place = Cells { col: line.col + 24, cols: line.cols - 24, ..line };
            match field {
                Field::Number(field) => field.draw(screen, theme, place, self.focus.is(i)),
                Field::Switch(toggle) => toggle.draw(screen, theme, place, self.focus.is(i)),
            }
        }
        let foot = inside.line(inside.rows - 1);
        screen.print(foot.col, foot.row, "Tab goes on, Up and Down change, Esc closes", theme.dim, theme.panel);
    }
}

fn sound(clip: &Clip) -> Option<&AudioClip> {
    match &clip.content {
        ClipContent::Audio(audio) => Some(audio),
        ClipContent::Pattern { .. } => None,
    }
}

fn number(clip: &Clip, what: What) -> f64 {
    let sound = |get: fn(&AudioClip) -> f64| sound(clip).map_or(0.0, get);
    match (what, &clip.content) {
        (What::Start, _) => clip.start,
        (What::Length, _) => clip.length,
        (What::FirstRow, ClipContent::Pattern { first_row, .. }) => f64::from(*first_row),
        (What::Offset, _) => sound(|audio| audio.offset),
        (What::Gain, _) => sound(|audio| db_of(audio.gain)),
        (What::Pitch, _) => sound(|audio| f64::from(audio.pitch)),
        (What::FadeIn, _) => sound(|audio| audio.fade_in),
        (What::FadeOut, _) => sound(|audio| audio.fade_out),
        _ => 0.0,
    }
}

fn set(song: &mut Song, id: ClipId, what: What, value: f64) -> Done<()> {
    edit::each(song, &[id], |song, clip| {
        let lasts = edit::lasts(song, clip);
        match (what, &mut clip.content) {
            (What::Start, _) => clip.start = value.max(0.0),
            (What::Length, _) => clip.length = value.max(edit::LEAST),
            (What::Muted, _) => clip.muted = value > 0.5,
            (What::FirstRow, ClipContent::Pattern { first_row, .. }) => *first_row = value as u32,
            (What::Offset, ClipContent::Audio(audio)) => audio.offset = value,
            (What::Gain, ClipContent::Audio(audio)) => audio.gain = 10f64.powf(value / 20.0) as f32,
            (What::Pitch, ClipContent::Audio(audio)) => audio.pitch = value as f32,
            (What::FadeIn, ClipContent::Audio(audio)) => audio.fade_in = value,
            (What::FadeOut, ClipContent::Audio(audio)) => audio.fade_out = value,
            (What::Reverse, ClipContent::Audio(audio)) => if audio.reverse != (value > 0.5) {
                edit::turn(song, audio, lasts);
            },
            _ => {}
        }
        Ok(())
    })
}

impl ArrangeView {
    pub(crate) fn ask_details(&mut self, ctx: &mut Ctx) {
        let song = ctx.ws.song().clone();
        match self.clip_here(&song, ctx.session).or(self.picks.first().copied()).and_then(|id| edit::find_clip(&song, id)) {
            Some((_, clip)) => self.ask = Some(Ask::Details(Details::new(&song, clip))),
            None => ctx.say("There is no clip here"),
        }
    }

    pub(crate) fn details_key(&mut self, ctx: &mut Ctx, event: &KeyEvent) {
        let Some(Ask::Details(details)) = &mut self.ask else { return };
        details.refresh(ctx.ws.song());
        let at = details.focus.at();
        let (what, _, field) = &mut details.fields[at];
        let (what, id) = (*what, details.clip);
        let mut close = false;
        let changed = match field {
            Field::Number(field) => match field.key(event, &mut self.clipboard) {
                Reply::Changed(value) => Some(value),
                Reply::Chosen(value) => {
                    details.focus.next();
                    Some(value)
                }
                Reply::Cancelled => {
                    close = true;
                    None
                }
                Reply::Used => None,
                Reply::Ignored => {
                    let typed = matches!(event.key, Key::Tab).then(|| field.commit()).flatten();
                    details.focus.key(event);
                    typed
                }
            },
            Field::Switch(toggle) => match toggle.key(event) {
                Reply::Changed(on) | Reply::Chosen(on) => Some(f64::from(u8::from(on))),
                Reply::Ignored if event.down => {
                    match event.key {
                        Key::Esc => close = true,
                        Key::Up => details.focus.previous(),
                        Key::Down => details.focus.next(),
                        _ => {
                            details.focus.key(event);
                        }
                    }
                    None
                }
                _ => None,
            },
        };
        if close {
            self.ask = None;
        }
        self.set_detail(ctx, id, what, changed);
    }

    pub(crate) fn details_mouse(&mut self, ctx: &mut Ctx, event: &MouseEvent) {
        let Some(Ask::Details(details)) = &mut self.ask else { return };
        if matches!(event.kind, MouseKind::Down(_)) && !details.cells.pixels(self.font).contains(event.x, event.y) {
            self.ask = None;
            return;
        }
        let id = details.clip;
        let mut changed = None;
        for (i, (what, _, field)) in details.fields.iter_mut().enumerate() {
            let (used, value) = match field {
                Field::Number(field) => {
                    let reply = field.mouse(event);
                    (!reply.is_ignored(), reply.changed())
                }
                Field::Switch(toggle) => {
                    let reply = toggle.mouse(event);
                    (!reply.is_ignored(), reply.changed().map(|on| f64::from(u8::from(on))))
                }
            };
            if used {
                details.focus.set(i);
                changed = value.map(|value| (*what, value));
            }
        }
        if let Some((what, value)) = changed {
            self.set_detail(ctx, id, what, Some(value));
        }
    }

    fn set_detail(&mut self, ctx: &mut Ctx, id: ClipId, what: What, value: Option<f64>) {
        let Some(value) = value else { return };
        let same = edit::find_clip(ctx.ws.song(), id).is_some_and(|(_, clip)| {
            !matches!(what, What::Muted | What::Reverse) && (number(clip, what) - value).abs() < 5e-4
        });
        if !same {
            ctx.edit_more("Clip details", |song| set(song, id, what, value));
        }
        if let Some(Ask::Details(details)) = &mut self.ask {
            details.refresh(ctx.ws.song());
        }
    }
}
