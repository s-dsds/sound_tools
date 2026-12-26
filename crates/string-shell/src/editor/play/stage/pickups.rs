//! What listens to the strings: pickups where they are on the instrument, or, before a double bass, a
//! microphone that comes closer and a cable on which it is mixed with the pickup of the bridge.

use super::board::{Board, BRIDGE};
use crate::editor::{widgets, Ctx};
use string_engine::look::{self, CoilView};
use string_engine::params::{body, pickup, BODY, PICKUP};
use string_engine::Kind;
use ui_kit::{Align, Color, Interaction, MouseCursor, Pos, Rect, Text, Ui};

const SELECT: usize = PICKUP.at(pickup::SELECT);
const HEIGHT: usize = PICKUP.at(pickup::HEIGHT);
const TONE: usize = PICKUP.at(pickup::TONE);
const LEAD: usize = PICKUP.at(pickup::CABLE);
const BLEND: usize = BODY.at(body::BLEND);
const DISTANCE: usize = BODY.at(body::DISTANCE);
const NEAR: usize = BODY.at(body::NEAR);

/// How wide a coil is drawn, against the part of the string that it hears.
const DRAWN: f32 = 0.62;

/// A pickup of the list that is heard by itself: what it is called, and its entry. Where the engine has its
/// coils is asked there; a humbucker is two of them in one case.
struct Coil {
    name: &'static str,
    alone: usize,
}

const fn coil(name: &'static str, alone: usize) -> Coil {
    Coil { name, alone }
}

/// From the neck to the bridge.
const GUITAR: [Coil; 4] = [coil("Neck", 0), coil("Middle", 2), coil("Bridge", 4), coil("Humbucker", 5)];
const BASS: [Coil; 4] = [coil("Hollow body", 4), coil("Neck", 1), coil("Split", 0), coil("Bridge", 3)];
/// Two at a time: entry of the list and the two pickups, the one farther from the bridge first.
const GUITAR_PAIRS: [(usize, [usize; 2]); 2] = [(1, [0, 1]), (3, [1, 2])];
const BASS_PAIRS: [(usize, [usize; 2]); 1] = [(2, [1, 3])];

fn coils(kind: Kind) -> &'static [Coil] {
    match kind {
        Kind::Upright | Kind::Dubwise => &[],
        Kind::Roots => &BASS,
        Kind::Offbeat | Kind::Wacka => &GUITAR,
    }
}

fn pairs(kind: Kind) -> &'static [(usize, [usize; 2])] {
    match kind {
        Kind::Upright | Kind::Dubwise => &[],
        Kind::Roots => &BASS_PAIRS,
        Kind::Offbeat | Kind::Wacka => &GUITAR_PAIRS,
    }
}

/// Whether coil `i` listens when entry `chosen` of the list is.
fn listens(kind: Kind, i: usize, chosen: usize) -> bool {
    coils(kind)[i].alone == chosen || pairs(kind).iter().any(|(entry, two)| *entry == chosen && two.contains(&i))
}

/// The coils of pickup `i` while entry `chosen` is heard: one of two that are heard together may lie somewhere
/// else than by itself.
fn views(kind: Kind, i: usize, chosen: usize) -> impl Iterator<Item = CoilView> {
    let paired = pairs(kind).iter().find(|(entry, _)| *entry == chosen).and_then(|(_, two)| two.iter().position(|p| *p == i));
    let two = match paired {
        Some(which) => [look::coils(kind, chosen)[which], None],
        None => look::coils(kind, coils(kind)[i].alone),
    };
    two.into_iter().flatten()
}

/// Each coil of pickup `i` under the strings, and all of it.
fn parts(b: &Board, i: usize, chosen: usize) -> Vec<Rect> {
    let part = |view: CoilView| {
        let (x, half) = (b.from_bridge(view.place), 0.5 * DRAWN * (b.from_bridge(0.0) - b.from_bridge(view.width)));
        let (y0, y1) = (b.top(x) - 0.5 * b.gap, b.bottom(x) + 0.5 * b.gap);
        Rect::new(x - half, y0, 2.0 * half, y1 - y0)
    };
    views(b.kind, i, chosen).map(part).collect()
}

fn bar(b: &Board, i: usize, chosen: usize) -> Rect {
    let all = parts(b, i, chosen);
    let (x0, x1) = all.iter().fold((BRIDGE, 0.0f32), |(x0, x1), part| (x0.min(part.x), x1.max(part.right())));
    all.first().map_or(Rect::default(), |first| Rect { x: x0, w: (x1 - x0).max(0.0), ..*first })
}

/// Whether pickup `i` is drawn: not where one that listens is, and the humbucker, whose case is over the coil
/// by the bridge, only while it does.
fn is_seen(b: &Board, i: usize, chosen: usize) -> bool {
    let on = |i: usize| listens(b.kind, i, chosen);
    let mine = bar(b, i, chosen);
    let under = |k: usize| on(k) && bar(b, k, chosen).x < mine.right() && mine.x < bar(b, k, chosen).right();
    on(i) || coils(b.kind)[i].name != "Humbucker" && !(0..coils(b.kind).len()).any(under)
}

/// The line their names are on, from the top of the stage.
fn names_at(b: &Board) -> f32 {
    b.bottom(BRIDGE) + 0.5 * b.gap + 15.0
}

/// Middle of the name of coil `i`: under where it is by itself, but the humbucker's beside those of the coils
/// it is between.
fn name_at(b: &Board, i: usize) -> Pos {
    let x = |i: usize| bar(b, i, coils(b.kind)[i].alone).center().x;
    Pos::new(if coils(b.kind)[i].name == "Humbucker" { x(i - 1) + 62.0 } else { x(i) }, names_at(b))
}

/// The sign between two coils that are heard together.
fn plus_at(b: &Board, two: [usize; 2]) -> Pos {
    let [p, q] = two.map(|i| name_at(b, i).x);
    // Not on the name of the coil between them.
    let x = if b.kind == Kind::Roots { p + 0.27 * (q - p) } else { 0.5 * (p + q) };
    Pos::new(x, names_at(b))
}

/// The name under the pickup that is entry `entry` of the list by itself.
pub fn name_of(b: &Board, entry: usize) -> Option<Rect> {
    let i = coils(b.kind).iter().position(|c| c.alone == entry)?;
    let at = name_at(b, i);
    Some(Rect::new(at.x - 30.0, at.y - 9.0, 60.0, 18.0))
}

pub struct Pickups {
    bars: Vec<(Rect, bool, bool)>,
    pluses: Vec<(usize, Pos, bool)>,
    chosen: usize,
    /// The tone, and the cable that leads away from it.
    knobs: [Rect; 2],
}

impl Pickups {
    pub fn touch(ui: &mut Ui, b: &Board, ctx: &mut Ctx, free: bool) -> Self {
        let chosen = ctx.value(SELECT) as usize;
        let knobs = [138.0, 72.0].map(|up| Rect::new(b.stage.right() - 59.0, b.stage.bottom() - up, 54.0, 58.0));
        let names = ctx.kind.pickup_names();
        let pick = |ctx: &mut Ctx, entry: usize| ctx.choose(SELECT, entry);
        let mut pluses = Vec::new();
        for (entry, two) in pairs(b.kind) {
            let at = plus_at(b, *two);
            let it = if free { ui.interact(Ui::id_n(Ui::id("pickups"), *entry), Rect::new(at.x - 11.0, at.y - 10.0, 22.0, 20.0)) } else { Interaction::default() };
            if it.clicked {
                pick(ctx, *entry);
            }
            if it.hovered {
                ui.set_cursor(MouseCursor::Hand);
                ctx.say(format!("Pickup  {}  \u{b7}  Click to hear both.", names.get(*entry).unwrap_or(&"")));
            }
            pluses.push((*entry, at, it.hovered));
        }
        let mut bars = Vec::new();
        for (i, c) in coils(b.kind).iter().enumerate() {
            let rect = bar(b, i, chosen);
            let on = listens(b.kind, i, chosen);
            // Only what is seen can be clicked.
            let seen = is_seen(b, i, chosen);
            let at = name_at(b, i);
            let word = Rect::new(at.x - 30.0, at.y - 9.0, 60.0, 18.0);
            let mut it = Interaction::default();
            if free {
                // By the pointer alone: this has to stay the same while the button is down.
                let area = if word.contains(ui.input.mouse) || !seen { word } else { rect };
                it = ui.interact(Ui::id_n(Ui::id("pickup"), i), area);
            }
            if on {
                // Pulled up it comes closer to the strings.
                ctx.pull(ui, HEIGHT, it, Pos::new(0.0, -120.0));
                // One of two that are heard together, by itself.
                if it.clicked && c.alone != chosen && it.from_press.x.abs().max(it.from_press.y.abs()) < 3.0 {
                    pick(ctx, c.alone);
                }
                if it.hovered && !it.held {
                    ctx.say(format!("Pickup  {}  \u{b7}  Height  {}  \u{b7}  Drag it up: closer to the strings, louder, with more bite.", c.name, ctx.value_text(HEIGHT)));
                }
            } else {
                if it.clicked {
                    pick(ctx, c.alone);
                }
                if it.hovered {
                    ui.set_cursor(MouseCursor::Hand);
                    ctx.say(format!("Pickup  {}  \u{b7}  Click to choose it.", c.name));
                }
            }
            bars.push((rect, on, it.hovered || it.held));
        }
        Self { bars, pluses, chosen, knobs }
    }

    pub fn hot(&self, ui: &Ui) -> bool {
        self.bars.iter().any(|b| b.2) || self.pluses.iter().any(|p| p.2) || self.knobs.iter().any(|k| ui.hovers(*k))
    }

    /// Behind the strings.
    pub fn paint(&self, ui: &mut Ui, b: &Board, ctx: &Ctx) {
        let t = ui.theme;
        let near = ctx.position(HEIGHT) as f32;
        let level = if ctx.playing { ctx.tel.strings.iter().fold(0.0f32, |most, s| most.max(s.level)).clamp(0.0, 1.0) } else { 0.0 };
        for (i, c) in coils(b.kind).iter().enumerate() {
            let (rect, on, hot) = self.bars[i];
            let split = c.name == "Split";
            if on {
                // The nearer to the strings, the more of them it takes in.
                let spread = 16.0 + 34.0 * near;
                let glow = 0.22 + 0.22 * near + 0.16 * level;
                ui.p.shadow(rect.inset_xy(0.0, 8.0), 0.5 * rect.w, spread, t.accent.alpha(glow));
            } else if !is_seen(b, i, self.chosen) {
                continue;
            }
            // A split coil is two halves, one for the low strings and one a little further along.
            let halves: Vec<Rect> = if split {
                let h = 0.5 * rect.h + 2.0;
                vec![Rect { x: rect.x - 9.0, y: rect.bottom() - h, h, ..rect }, Rect { x: rect.x + 9.0, h, ..rect }]
            } else {
                parts(b, i, self.chosen)
            };
            for part in halves {
                let r = (0.5 * part.w).min(10.0);
                let (top, low) = if on {
                    (t.accent.alpha(0.30 + 0.30 * near), t.accent.alpha(0.20 + 0.25 * near))
                } else {
                    let ground = if hot { t.control_hover } else { t.control };
                    (ground.alpha(0.92), ground.mix(t.bg, 0.35).alpha(0.92))
                };
                ui.p.rrect(part, r, t.bg.alpha(0.55));
                ui.p.rrect_gradient(part, r, top, low);
                ui.p.rrect_stroke(part, r, 1.0, if on { t.accent.alpha(0.85) } else { t.text_dim.alpha(if hot { 0.7 } else { 0.28 }) });
                // Its magnets, one under each string.
                for s in 0..b.count {
                    let at = b.string(s, part.center().x);
                    if at.y > part.y + 3.0 && at.y < part.bottom() - 3.0 {
                        ui.p.circle(at, 2.6, if on { t.accent.mix(Color::WHITE, 0.4).alpha(0.8) } else { t.text_dim.alpha(0.5) });
                    }
                }
            }
        }
    }

    /// Their names, and the tone knob on the body.
    pub fn words(&self, ui: &mut Ui, b: &Board, ctx: &mut Ctx) {
        let t = ui.theme;
        for (i, c) in coils(b.kind).iter().enumerate() {
            let (rect, on, hot) = self.bars[i];
            let at = name_at(b, i);
            // Heard with another one it may lie farther along: then a line leads there from its name.
            if on && c.name != "Humbucker" && (rect.center().x - at.x).abs() > 20.0 {
                let (x, y) = (rect.center().x, at.y - 9.0);
                let way = [Pos::new(at.x, at.y - 6.0), Pos::new(at.x, y), Pos::new(x, y), Pos::new(x, rect.bottom())];
                ui.p.polyline(&way, 1.4, t.accent.alpha(0.7));
            }
            let color = if on { t.accent } else if hot { t.text } else { t.text_dim };
            let style = Text::new(10.5, color).align(Align::Center);
            ui.p.text(at, c.name, Text { bold: on, ..style });
        }
        for (entry, at, hot) in &self.pluses {
            let on = *entry == self.chosen;
            ui.p.circle(*at, 7.5, if on { t.accent } else if *hot { t.control_hover } else { t.control.alpha(0.8) });
            let color = if on { ctx.look.ink } else if *hot { t.text } else { t.text_dim };
            ui.p.line(Pos::new(at.x - 3.5, at.y), Pos::new(at.x + 3.5, at.y), 1.5, color);
            ui.p.line(Pos::new(at.x, at.y - 3.5), Pos::new(at.x, at.y + 3.5), 1.5, color);
        }
        ctx.knob(ui, TONE, self.knobs[0], "Tone");
        ctx.knob(ui, LEAD, self.knobs[1], "Cable");
    }

    pub fn typed(&self, ui: &mut Ui, ctx: &mut Ctx) {
        if let Some((rect, ..)) = self.bars.iter().find(|b| b.1) {
            let c = rect.center();
            ctx.typed_over(ui, HEIGHT, Rect::new(c.x - 45.0, rect.y - 4.0, 90.0, 22.0));
        }
    }
}

// ---- the double bass ----------------------------------------------------------------------------------

/// How far out the ring before the microphone is that says how much weight what is near gets.
const RING: (f32, f32) = (25.0, 72.0);
/// Where the microphone goes, from far away to close by; the cable of the mix.
const FAR: f32 = 210.0;
const CLOSE: f32 = 560.0;
const CABLE: (f32, f32) = (664.0, 1128.0);

pub struct Microphone {
    at: Pos,
    mix: Pos,
    /// The handle on the ring before it.
    ring: Pos,
    it: Interaction,
    blend: Interaction,
    near: Interaction,
}

impl Microphone {
    pub fn touch(ui: &mut Ui, b: &Board, ctx: &mut Ctx, free: bool) -> Self {
        let y = b.stage.bottom() - 40.0;
        let at = |ctx: &Ctx| Pos::new(CLOSE - (CLOSE - FAR) * ctx.position(DISTANCE) as f32, y);
        let mix = |ctx: &Ctx| Pos::new(CABLE.0 + (CABLE.1 - CABLE.0) * ctx.position(BLEND) as f32, b.stage.bottom() - 13.0);
        let ring = |ctx: &Ctx| Pos::new(at(ctx).x + 18.0 + RING.0 + (RING.1 - RING.0) * ctx.position(NEAR) as f32, y);
        let (mut it, mut blend, mut near) = (Interaction::default(), Interaction::default(), Interaction::default());
        if free {
            let start = at(ctx).x + 18.0 + RING.0;
            near = ctx.dot(ui, "near", [NEAR], ring(ctx), |to| [(to.x - start) / (RING.1 - RING.0)]);
            blend = ctx.dot(ui, "blend", [BLEND], mix(ctx), |to| [(to.x - CABLE.0) / (CABLE.1 - CABLE.0)]);
            let here = at(ctx);
            it = ui.interact(Ui::id("microphone"), Rect::new(here.x - 34.0, y - 15.0, 62.0, 30.0));
            ctx.pull_dot(ui, [DISTANCE], it, here, |to| [(CLOSE - to.x) / (CLOSE - FAR)]);
        }
        Self { at: at(ctx), mix: mix(ctx), ring: ring(ctx), it, blend, near }
    }

    pub fn hot(&self) -> bool {
        [self.it, self.blend, self.near].iter().any(|it| it.hovered || it.held)
    }

    pub fn paint(&self, ui: &mut Ui, b: &Board, ctx: &Ctx) {
        let t = ui.theme;
        let pickup = ctx.position(BLEND) as f32;
        let (mic, hot) = (1.0 - pickup, self.it.hovered || self.it.held);
        // The way it goes.
        let y = self.at.y;
        ui.p.line(Pos::new(FAR - 24.0, y), Pos::new(CLOSE + 26.0, y), 1.0, t.text_dim.alpha(0.25));
        for k in 0..=4 {
            let x = FAR + (CLOSE - FAR) * k as f32 / 4.0;
            ui.p.vline(x + 26.0, y - 3.0, y + 3.0, t.text_dim.alpha(0.35));
        }
        // What it hears comes from the body.
        let level = if ctx.playing { ctx.tel.peak[0].max(ctx.tel.peak[1]).clamp(0.0, 1.0).sqrt() } else { 0.0 };
        let mouth = Pos::new(self.at.x + 18.0, y);
        let reach = self.ring.x - mouth.x;
        for k in 0..4 {
            let r = 14.0 + (reach - 14.0) * k as f32 / 3.0;
            let alpha = (0.55 - 0.08 * k as f32) * (0.35 + 0.65 * mic) * (0.55 + 0.45 * level);
            ui.p.arc(mouth, r, -0.55, 0.55, 1.6, t.accent.alpha(alpha));
        }
        widgets::handle(ui, self.ring, 5.0, self.near.hovered || self.near.held);
        // A capsule in its basket, and the body of the microphone behind it.
        let lit = t.text_dim.mix(t.text, if hot { 0.9 } else { 0.55 });
        let tube = Rect::new(self.at.x - 32.0, y - 7.0, 34.0, 14.0);
        ui.p.rrect_gradient(tube, 4.0, lit.mix(t.bg, 0.35), lit.mix(t.bg, 0.7));
        let basket = Rect::new(self.at.x - 2.0, y - 11.0, 26.0, 22.0);
        ui.p.rrect_gradient(basket, 10.0, lit, lit.mix(t.bg, 0.45));
        for k in 1..5 {
            ui.p.vline(basket.x + 4.5 * k as f32 + 1.0, basket.y + 3.0, basket.bottom() - 3.0, t.bg.alpha(0.45));
        }
        ui.p.rrect_stroke(basket, 10.0, if hot { 2.0 } else { 1.0 }, if hot { t.accent } else { Color::WHITE.alpha(0.35) });
        let close = self.near.hovered || self.near.held;
        let word = if close {
            format!("Proximity {}", ctx.value_text(NEAR))
        } else if hot {
            format!("Distance {}", ctx.value_text(DISTANCE))
        } else {
            "Microphone".to_owned()
        };
        ui.p.text(Pos::new(self.at.x - 4.0, y - 21.0), &word, Text::new(10.5, if hot || close { t.text } else { t.text_dim }).align(Align::Center));

        // From the microphone along the floor to the pickup under the bridge.
        let floor = self.mix.y;
        // It falls behind the microphone in a loop.
        let (tail, turn) = (Pos::new(self.at.x - 32.0, y), Pos::new(self.at.x - 26.0, floor));
        let loops = |u: f32| {
            let v = 1.0 - u;
            let at = |a: f32, b: f32, c: f32, d: f32| v * v * v * a + 3.0 * v * v * u * b + 3.0 * v * u * u * c + u * u * u * d;
            Pos::new(at(tail.x, tail.x - 20.0, turn.x - 32.0, turn.x), at(tail.y, tail.y, turn.y, turn.y))
        };
        let mut cable: Vec<Pos> = (0..=14).map(|k| loops(k as f32 / 14.0)).collect();
        cable.push(Pos::new(self.mix.x, floor));
        ui.p.polyline(&cable, 2.0, t.accent.alpha(0.18 + 0.72 * mic));
        let foot = b.bottom(BRIDGE) + 20.0;
        let up = [Pos::new(self.mix.x, floor), Pos::new(BRIDGE - 6.0, floor), Pos::new(BRIDGE + 5.0, floor - 11.0), Pos::new(BRIDGE + 5.0, foot)];
        ui.p.polyline(&up, 2.0, t.accent2.alpha(0.18 + 0.72 * pickup));
        ui.p.rrect(Rect::new(BRIDGE - 3.0, foot - 4.0, 16.0, 7.0), 3.0, t.accent2.mix(t.bg, 0.5 - 0.5 * pickup));
        let warm = self.blend.hovered || self.blend.held;
        widgets::handle(ui, self.mix, widgets::HANDLE, warm);
        let share = |part: f32| format!("{:.0} %", 100.0 * part);
        let style = Text::new(10.5, if warm { t.text } else { t.text_dim });
        ui.p.text(Pos::new(CABLE.0 - 16.0, floor - 15.0), &format!("mic {}", share(mic)), style.align(Align::Left));
        ui.p.text(Pos::new(CABLE.1 + 16.0, floor - 15.0), &format!("pickup {}", share(pickup)), style.align(Align::Right));
    }

    pub fn typed(&self, ui: &mut Ui, ctx: &mut Ctx) {
        ctx.typed_over(ui, DISTANCE, Rect::new(self.at.x - 45.0, self.at.y - 11.0, 90.0, 22.0));
        ctx.typed_over(ui, NEAR, Rect::new(self.ring.x - 45.0, self.ring.y - 11.0, 90.0, 22.0));
        ctx.typed_over(ui, BLEND, Rect::new(self.mix.x - 45.0, self.mix.y - 15.0, 90.0, 22.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pickup_of_the_list_is_in_the_picture_once() {
        for kind in [Kind::Offbeat, Kind::Wacka, Kind::Roots] {
            let mut entries: Vec<usize> = coils(kind).iter().map(|c| c.alone).chain(pairs(kind).iter().map(|p| p.0)).collect();
            entries.sort_unstable();
            assert_eq!(entries, (0..kind.pickup_names().len()).collect::<Vec<_>>());
            for c in coils(kind) {
                assert_eq!(kind.pickup_names()[c.alone], c.name, "{kind:?}");
            }
            for (entry, [p, q]) in pairs(kind) {
                assert_eq!(kind.pickup_names()[*entry], format!("{} + {}", coils(kind)[*p].name, coils(kind)[*q].name));
                assert!(listens(kind, *p, *entry) && listens(kind, *q, *entry));
            }
        }
    }

    #[test]
    fn pickups_are_drawn_where_the_engine_listens() {
        for kind in [Kind::Offbeat, Kind::Wacka, Kind::Roots] {
            let b = Board::new(kind, Rect::new(0.0, 52.0, 1240.0, 300.0));
            for chosen in 0..kind.pickup_names().len() {
                let on = |i: &usize| listens(kind, *i, chosen);
                let all = 0..coils(kind).len();
                let lit = all.clone().filter(on).flat_map(|i| parts(&b, i, chosen));
                let mut lit: Vec<f32> = lit.map(|part| part.center().x).collect();
                let mut heard: Vec<f32> = look::coils(kind, chosen).iter().flatten().map(|c| b.from_bridge(c.place)).collect();
                lit.sort_by(f32::total_cmp);
                heard.sort_by(f32::total_cmp);
                assert_eq!(lit.len(), heard.len());
                assert!(lit.iter().zip(&heard).all(|(a, b)| (a - b).abs() < 0.1), "{kind:?} {chosen}: {lit:?} {heard:?}");
                // What is drawn lies side by side.
                let mut bars: Vec<Rect> = all.filter(|i| is_seen(&b, *i, chosen)).map(|i| bar(&b, i, chosen)).collect();
                bars.sort_by(|p, q| p.x.total_cmp(&q.x));
                assert!(bars.windows(2).all(|two| two[0].right() < two[1].x), "{kind:?} {chosen}: {bars:?}");
            }
        }
    }

    #[test]
    fn no_name_lies_on_another() {
        for kind in [Kind::Offbeat, Kind::Wacka, Kind::Roots] {
            let b = Board::new(kind, Rect::new(0.0, 52.0, 1240.0, 300.0));
            // The names are at most six pixels a letter wide.
            let mut all: Vec<(f32, f32)> =
                (0..coils(kind).len()).map(|i| (name_at(&b, i).x, 3.0 * coils(kind)[i].name.len() as f32)).collect();
            all.extend(pairs(kind).iter().map(|(_, two)| (plus_at(&b, *two).x, 8.0)));
            all.sort_by(|p, q| p.0.total_cmp(&q.0));
            for two in all.windows(2) {
                assert!(two[0].0 + two[0].1 < two[1].0 - two[1].1, "{kind:?}: {two:?}");
            }
        }
    }
}
