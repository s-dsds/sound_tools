//! Playing on the picture: a press on a string is a note, along the string it slides, and across the
//! strings a guitar is strummed and a bass goes from string to string.

use super::board::Board;
use crate::core::Core;
use crate::editor::Ctx;
use std::sync::Arc;
use string_engine::kind::MAX_STRINGS;
use string_engine::params::{chord, play, CHORD, PLAY, STRINGS};
use string_engine::player::chords::note_name;
use string_engine::Kind;
use ui_kit::{MouseCursor, Pos, Ui};

/// How hard a click plays, and how hard the slowest and the fastest strum are, 0..=1.
const CLICK: f32 = 0.78;
const SOFT: f32 = 0.45;
const FULL: f32 = 0.93;
/// Pixels per second of a strum that is as hard as it gets.
const FAST: f32 = 1500.0;
/// A finger that slides on a guitar plays its next fret after so many seconds: the player takes a key that
/// follows sooner for the rest of a chord (up to 0.08 s, and a large block of the host brings two up to 0.05 s closer).
const SLIDES: f32 = 0.13;
/// The chord of a hand that holds none: a finger across all strings and three more, frets from the first.
const BARRE: [u8; MAX_STRINGS] = [0, 2, 2, 1, 0, 0];

/// Keys that are down because of the pointer. They come up with this, whatever happens to the window.
struct Down {
    core: Arc<Core>,
    keys: Vec<u8>,
}

impl Drop for Down {
    fn drop(&mut self) {
        self.keys.iter().for_each(|key| self.core.release_key(*key));
        self.core.release_pointer();
    }
}

#[derive(Default)]
pub struct Mouse {
    down: Option<Down>,
    /// The string and the fret the pointer was at last, and the string where it last struck or turned.
    at: Option<(usize, Option<u8>)>,
    from: usize,
    /// The way across the strings it goes: 1 up to the higher ones.
    way: i32,
    /// Seconds since it was on that string.
    since: f32,
    /// The fret a finger that slides has got to, and seconds since it did.
    slid: Option<u8>,
    rests: f32,
    /// The chord that was held last, by its frets: a strum over the body plays it again.
    hand: [Option<u8>; MAX_STRINGS],
}

/// The key of a string stopped at a fret, if the instrument has it.
fn key(kind: Kind, string: usize, fret: u8) -> Option<u8> {
    let key = kind.tuning().get(string)?.checked_add(fret)?;
    let (low, high) = kind.range();
    (low..=high).contains(&key).then_some(key)
}

/// The name of a key, as the window writes chords: "Eb3".
pub fn name(key: u8) -> String {
    format!("{}{}", note_name(key), i32::from(key) / 12 - 1)
}

/// How hard a strum is that went so many pixels in so many seconds.
fn force(pixels: f32, seconds: f32) -> f32 {
    let speed = pixels.abs() / seconds.max(1e-3);
    SOFT + (FULL - SOFT) * (speed / FAST).clamp(0.0, 1.0)
}

impl Mouse {
    pub fn is_down(&self) -> bool {
        self.down.is_some()
    }

    /// The finger is not yet where the pointer is.
    pub fn is_late(&self) -> bool {
        self.way == 0 && self.at().is_some_and(|(_, fret)| fret.is_some() && fret != self.slid)
    }

    /// The string and the fret under the pointer while it plays.
    pub fn at(&self) -> Option<(usize, Option<u8>)> {
        self.at.filter(|_| self.is_down())
    }

    /// What was held for a sound that is gone, or the button is up.
    pub fn let_go(&mut self) {
        self.down = None;
        self.at = None;
    }

    /// Remembers what the left hand holds.
    pub fn follow(&mut self, ctx: &Ctx) {
        let held = ctx.tel.strings.iter().filter(|s| s.held).count();
        if ctx.playing && ctx.kind.is_guitar() && held > 2 {
            for (mine, view) in self.hand.iter_mut().zip(&ctx.tel.strings) {
                *mine = (view.held && view.fret.is_finite()).then(|| view.fret.round().clamp(0.0, 24.0) as u8);
            }
        }
    }

    /// `free`: the pointer is on nothing else. `frets`: whether there are any.
    pub fn touch(&mut self, ui: &mut Ui, b: &Board, ctx: &mut Ctx, free: bool, frets: bool) {
        if !ui.input.down {
            self.let_go();
        }
        if !free {
            return;
        }
        let it = ui.interact(Ui::id("strings"), b.strings());
        let mouse = ui.input.mouse;
        let spot = (b.nearest(mouse), b.fret(mouse.x, frets));
        if it.hovered || it.held {
            ui.set_cursor(MouseCursor::Hand);
            self.explain(ctx, spot);
        }
        if it.pressed {
            self.down = Some(Down { core: Arc::clone(&ctx.core), keys: Vec::new() });
            (self.at, self.from, self.way, self.since) = (Some(spot), spot.0, 0, 0.0);
            self.press(ctx, spot);
        } else if it.held && self.is_down() {
            self.since += ui.input.dt.clamp(0.0, 0.5);
            self.rests += ui.input.dt.clamp(0.0, 0.5);
            self.drag(b, ctx, spot);
        }
        if it.released {
            self.let_go();
        }
    }

    /// One string, by itself.
    fn press(&mut self, ctx: &Ctx, (string, fret): (usize, Option<u8>)) {
        // Over the body the string sounds as the left hand holds it.
        let view = ctx.tel.strings[string];
        let held = (ctx.playing && view.held && view.fret.is_finite()).then(|| view.fret.round().clamp(0.0, 24.0) as u8);
        let fret = fret.or(held).or(self.hand[string]).unwrap_or(0);
        (self.slid, self.rests) = (Some(fret), 0.0);
        if let Some(key) = key(ctx.kind, string, fret) {
            ctx.core.press_string(key, CLICK, string);
        }
    }

    fn drag(&mut self, b: &Board, ctx: &mut Ctx, spot: (usize, Option<u8>)) {
        let Some(last) = self.at else { return };
        self.at = Some(spot);
        if spot.0 == last.0 {
            if self.is_late() && (!ctx.kind.is_guitar() || self.rests >= SLIDES) {
                // Along the string: the finger slides.
                (self.slid, self.rests) = (spot.1, 0.0);
                if let Some(key) = spot.1.and_then(|fret| key(ctx.kind, spot.0, fret)) {
                    // Without a legato two keys of a guitar are a chord, however far apart they come.
                    if ctx.kind.is_guitar() && !has_legato(ctx) {
                        ctx.core.release_pointer();
                    }
                    ctx.core.press_string(key, CLICK, spot.0);
                }
            }
            return;
        }
        let way = if spot.0 > last.0 { 1 } else { -1 };
        let gone = (spot.0 as f32 - last.0 as f32) * b.gap;
        let hard = force(gone, self.since);
        self.since = 0.0;
        if !ctx.kind.is_guitar() {
            ctx.core.release_pointer();
            self.press(ctx, spot);
        } else if way != self.way {
            // It turned, or has only begun: a stroke over the whole chord.
            self.strum(ctx, spot.1, hard);
        }
        self.way = way;
    }

    /// The chord in the hand, struck once; its own style and direction are up to the player.
    fn strum(&mut self, ctx: &Ctx, fret: Option<u8>, hard: f32) {
        let kind = ctx.kind;
        let one = ctx.core.pointer_key();
        ctx.core.release_pointer();
        // Where one key is a whole chord, it is played again.
        if ctx.value(CHORD.at(chord::KEYS)) >= 0.5 {
            if let Some(key) = one {
                ctx.core.press_pointer(key, hard);
            }
            return;
        }
        let shape: Vec<u8> = if ctx.playing && ctx.tel.strings.iter().filter(|s| s.held).count() > 2 || fret.is_none() {
            let known = self.hand.iter().any(Option::is_some);
            let frets = |i: usize| if known { self.hand[i] } else { Some(BARRE[i]) };
            (0..kind.tuning().len()).filter_map(|i| key(kind, i, frets(i)?)).collect()
        } else {
            (0..kind.tuning().len()).filter_map(|i| key(kind, i, BARRE[i] + fret.unwrap_or(0))).collect()
        };
        let Some(down) = &mut self.down else { return };
        down.keys.drain(..).for_each(|key| ctx.core.release_key(key));
        shape.iter().for_each(|key| ctx.core.press_key(*key, hard));
        down.keys = shape;
    }

    fn explain(&self, ctx: &mut Ctx, (string, fret): (usize, Option<u8>)) {
        let across = if ctx.kind.is_guitar() { "Across the strings: a strum, as hard as it is fast" } else { "Across: from string to string" };
        let what = match fret.and_then(|fret| key(ctx.kind, string, fret)) {
            Some(key) => format!("Click: {}", name(key)),
            None => "Click: the string as it is held".to_owned(),
        };
        let along = if has_legato(ctx) { "a slide" } else { "fret by fret" };
        ctx.say(format!("{what}  \u{b7}  Along the string: {along}  \u{b7}  {across}"));
    }
}

/// Whether a note goes over into the next one.
fn has_legato(ctx: &Ctx) -> bool {
    ctx.value(PLAY.at(play::LEGATO)) >= 0.5
}

/// Whether the instrument has frets as it is set up now.
pub fn has_frets(ctx: &Ctx) -> bool {
    use string_engine::params::strings::FRETLESS;
    ctx.kind != Kind::Upright && !(ctx.kind == Kind::Roots && ctx.is_on(STRINGS.at(FRETLESS)))
}

/// Where a ring shows what a click would play: only on the neck.
pub fn ghost(b: &Board, at: Pos, frets: bool) -> Option<(Pos, u8)> {
    let string = b.nearest(at);
    let fret = b.fret(at.x, frets)?;
    Some((b.string(string, b.finger(f32::from(fret), frets)), key(b.kind, string, fret)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Command;

    fn sent(core: &Core) -> Vec<Command> {
        let mut commands = Vec::new();
        core.take_commands(&mut commands);
        commands
    }

    #[test]
    fn keys_come_up_when_the_mouse_is_gone() {
        let core = Core::with_folder(Kind::Wacka, None);
        let mut mouse = Mouse { down: Some(Down { core: core.clone(), keys: vec![45, 52] }), ..Mouse::default() };
        core.press_key(45, 0.5);
        core.press_key(52, 0.5);
        core.press_pointer(60, 0.5);
        sent(&core);
        mouse.let_go();
        let all = sent(&core);
        for key in [45, 52, 60] {
            assert!(all.contains(&Command::NoteOff(key)), "{key} in {all:?}");
        }
        assert!(!mouse.is_down() && core.pointer_key().is_none());
        core.shutdown();
    }

    #[test]
    fn a_fast_strum_is_a_hard_one() {
        assert!(force(60.0, 0.02) > force(60.0, 0.3));
        for (pixels, seconds) in [(0.0, 0.0), (1e9, 0.0), (-60.0, 0.05)] {
            assert!((SOFT..=FULL).contains(&force(pixels, seconds)));
        }
    }

    #[test]
    fn only_keys_the_instrument_has_are_played() {
        assert_eq!(key(Kind::Roots, 0, 0), Some(28));
        assert_eq!((key(Kind::Roots, 3, 40), key(Kind::Roots, 9, 0), key(Kind::Wacka, 5, 250)), (None, None, None));
    }
}
