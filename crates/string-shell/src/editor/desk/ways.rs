//! The ways of the sound as beams of light: as wide as they are open, as bright as what goes through them, and
//! the light takes its time. The end of one that leads into an echo or a room is pulled up and down.

use super::cast::{Cast, Route, Seat, Sort, DISC};
use super::past::{Of, Past};
use super::{Desk, Mood};
use crate::core::Nudge;
use crate::editor::rig::alive::lit;
use crate::editor::{widgets, Ctx};
use string_engine::rig::graph::LOUDEST;
use string_engine::rig::{End, BOXES, CABLES};
use string_engine::Rig;
use ui_kit::{Color, Interaction, MouseCursor, Painter, Pos, Rect, Shade, Theme, Ui};

/// How far light gets in a second, in pixels: seen to move, and yet there with the sound.
const SPEED: f32 = 2600.0;
/// Between a picture and the line on which the ends of its beams are pulled.
const BESIDE: f32 = 21.0;
/// Radius of such an end.
const END: f32 = 7.5;
/// Longest piece of a beam that is of one brightness.
const PIECE: f32 = 26.0;

/// The line on which the end of a beam goes up and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub x: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Track {
    pub fn beside(picture: Rect) -> Self {
        let low = (0.08 * picture.h).min(18.0);
        Self { x: picture.x - BESIDE, top: picture.y + 30.0, bottom: picture.bottom() - low }
    }

    /// Fine where it is quiet: a quarter of the way up lets a sixteenth of the most through.
    pub fn y(&self, gain: f32) -> f32 {
        self.bottom - (gain.clamp(0.0, LOUDEST) / LOUDEST).sqrt() * (self.bottom - self.top)
    }

    pub fn gain(&self, y: f32) -> f32 {
        let up = ((self.bottom - y) / (self.bottom - self.top).max(1.0)).clamp(0.0, 1.0);
        LOUDEST * up * up
    }
}

/// One beam.
pub struct Way {
    pub cable: usize,
    pub from: End,
    pub to: End,
    pub path: Vec<Pos>,
    /// How far along each point is.
    along: Vec<f32>,
    pub track: Option<Track>,
    /// Several that end on one line stand a little apart.
    aside: f32,
    /// As its cable is set; and how open it is now, with the hands and the pads.
    pub gain: f32,
    pub open: f32,
    pub dry: bool,
}

impl Way {
    /// Where its end is taken hold of.
    pub fn end(&self) -> Option<Pos> {
        self.track.map(|track| Pos::new(track.x - self.aside, track.y(self.gain)))
    }
}

fn is_sent(rig: &Rig, end: End) -> bool {
    matches!(end, End::Box(b) if rig.device(b.into()).is_some_and(|m| super::cast::sort(&m).is_sent()))
}

/// The cables that Drop closes: where the dry sound leaves for the way out, past echoes and rooms. Without
/// any of those it is what comes in.
pub fn dry(rig: &Rig) -> [bool; CABLES] {
    let cables = || rig.cables.iter().flatten();
    // Whatever an echo or a room has been in.
    let mut wet: [bool; BOXES] = std::array::from_fn(|i| is_sent(rig, End::Box(i as u8)));
    if !wet.contains(&true) {
        return rig.cables.map(|c| c.is_some_and(|c| matches!(c.from, End::Input(_))));
    }
    for _ in 0..BOXES {
        for c in cables() {
            if let (End::Box(a), End::Box(b)) = (c.from, c.to) {
                wet[usize::from(b)] |= wet[usize::from(a)];
            }
        }
    }
    let is_wet = |end: End| matches!(end, End::Box(b) if wet[usize::from(b)]);
    rig.cables.map(|c| c.is_some_and(|c| !is_wet(c.from) && !is_sent(rig, c.to) && (c.to == End::Output || is_wet(c.to))))
}

/// Points of a curve with two pulls, without the first.
fn bend(path: &mut Vec<Pos>, [b, c, d]: [Pos; 3]) {
    let Some(a) = path.last().copied() else { return };
    let pieces = ((a.distance(b) + b.distance(c) + c.distance(d)) / 14.0).clamp(4.0, 40.0) as usize;
    for i in 1..=pieces {
        let t = i as f32 / pieces as f32;
        let u = 1.0 - t;
        let weigh = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        path.push(Pos::new(weigh(a.x, b.x, c.x, d.x), weigh(a.y, b.y, c.y, d.y)));
    }
}

fn straight(path: &mut Vec<Pos>, to: Pos) {
    let Some(a) = path.last().copied() else { return };
    let pieces = (a.distance(to) / PIECE).ceil().clamp(1.0, 60.0) as usize;
    path.extend((1..=pieces).map(|i| {
        let t = i as f32 / pieces as f32;
        // On whole pixels: there the light of one piece ends and that of the next begins without a seam.
        let x = a.x + t * (to.x - a.x);
        Pos::new(if i < pieces { x.round() } else { x }, a.y + t * (to.y - a.y))
    }));
}

/// Level first and level last.
fn sway(path: &mut Vec<Pos>, to: Pos) {
    let Some(a) = path.last().copied() else { return };
    let pull = 0.55 * (to.x - a.x).max(24.0);
    bend(path, [Pos::new(a.x + pull, a.y), Pos::new(to.x - pull, to.y), to]);
}

fn route(cast: &Cast, way: Route, a: Pos, b: Pos, lane: usize) -> Vec<Pos> {
    // Room for a beam to leave its lane.
    let turn = 46.0;
    let mut path = vec![a];
    match way {
        Route::Direct if (a.y - b.y).abs() < 0.5 => straight(&mut path, b),
        Route::Direct => sway(&mut path, b),
        Route::Over | Route::Under => {
            let y = cast.lane(way == Route::Over, lane);
            if a.x > cast.into.right() + 0.5 {
                sway(&mut path, Pos::new(a.x + turn, y));
            } else {
                path[0].y = y;
            }
            if way == Route::Over {
                straight(&mut path, Pos::new(cast.out.x, y));
            } else {
                straight(&mut path, Pos::new((b.x - turn).max(a.x + turn), y));
                sway(&mut path, b);
            }
        }
        Route::Back => {
            let y = cast.lane(false, lane);
            bend(&mut path, [Pos::new(a.x + turn, a.y), Pos::new(a.x + turn, y), Pos::new(a.x, y)]);
            straight(&mut path, Pos::new(b.x - 4.0, y));
            bend(&mut path, [Pos::new(b.x - turn, y), Pos::new(b.x - turn, b.y), b]);
        }
    }
    path
}

/// All beams of a rig, as open as `open` says.
pub fn ways(rig: &Rig, cast: &Cast, open: &[f32; CABLES]) -> Vec<Way> {
    let dry = dry(rig);
    let mut lanes = [0usize; 2];
    let mut arrived = [0usize; BOXES];
    let mut all = Vec::new();
    for (cable, c) in rig.cables.iter().enumerate().filter_map(|(i, c)| c.map(|c| (i, c))) {
        let Some(way) = cast.route(c.from, c.to).filter(|_| c.from != End::Input(1)) else { continue };
        let leaves = match c.from {
            End::Input(_) => Pos::new(cast.into.right(), cast.axis),
            End::Box(b) => match cast.seats[usize::from(b)] {
                Some(Seat::Picture(r)) => Pos::new(r.right() + 5.0, cast.axis),
                Some(Seat::Disc(at)) => Pos::new(at.x + DISC + 1.0, at.y),
                None => continue,
            },
            End::Output => continue,
        };
        let (mut track, mut aside) = (None, 0.0);
        let arrives = match c.to {
            End::Output => Pos::new(cast.out.x, cast.axis),
            End::Box(b) => match cast.seats[usize::from(b)] {
                Some(Seat::Picture(r)) if is_sent(rig, c.to) => {
                    let line = Track::beside(r);
                    aside = 15.0 * arrived[usize::from(b)].min(2) as f32;
                    arrived[usize::from(b)] += 1;
                    track = Some(line);
                    Pos::new(line.x - aside, line.y(open[cable]))
                }
                Some(Seat::Picture(r)) => Pos::new(r.x - 5.0, cast.axis),
                Some(Seat::Disc(at)) => Pos::new(at.x - DISC - 1.0, at.y),
                None => continue,
            },
            End::Input(_) => continue,
        };
        let row = usize::from(way != Route::Over);
        let path = route(cast, way, leaves, arrives, lanes[row]);
        lanes[row] += usize::from(way != Route::Direct);
        let mut far = 0.0;
        let along = path.iter().enumerate().map(|(i, at)| {
            far += if i > 0 { path[i - 1].distance(*at) } else { 0.0 };
            far
        });
        all.push(Way {
            cable, from: c.from, to: c.to, along: along.collect(), path, track, aside, gain: c.gain, open: open[cable], dry: dry[cable],
        });
    }
    all
}

fn width(open: f32) -> f32 {
    if open <= 0.001 { 1.2 } else { 2.0 + 7.0 * (open / LOUDEST).clamp(0.0, 1.0).sqrt() }
}

/// One beam, with the light that is on its way through it.
fn draw(p: &mut Painter, t: &Theme, way: &Way, past: &Past, mood: &Mood, hot: bool) {
    let color = if way.dry { t.text } else { t.accent };
    let gone = if way.dry { mood.drop } else { 0.0 };
    let wide = width(way.open * (1.0 - gone));
    let rest = if way.open <= 0.001 { 0.14 } else { 0.26 } * (1.0 - 0.7 * gone) + if hot { 0.14 } else { 0.0 };
    if way.open <= 0.001 {
        // Closed: a trace of where it would go.
        for (i, pair) in way.path.windows(2).enumerate() {
            if i % 2 == 0 {
                p.line(pair[0], pair[1], wide, color.alpha(rest));
            }
        }
        return;
    }
    p.polyline(&way.path, wide, color.mix(t.bg, 0.45).alpha(rest));
    // Pieces of about the same length, each as bright as what is passing there, and one into the other.
    let bright = |far: f32| (12.0 * lit(past.at(Of::Cable(way.cable), far / SPEED)) * (1.0 - gone)).round() / 12.0;
    let last = way.path.len() - 1;
    let mut cuts = vec![(0, bright(0.0))];
    for i in 1..=last {
        if way.along[i] - way.along[cuts[cuts.len() - 1].0] >= PIECE || i == last {
            cuts.push((i, bright(way.along[i])));
        }
    }
    // As bright at both ends as in between: one piece.
    let mut i = 1;
    while i + 1 < cuts.len() {
        if cuts[i - 1].1 == cuts[i].1 && cuts[i].1 == cuts[i + 1].1 { _ = cuts.remove(i) } else { i += 1 }
    }
    for pair in cuts.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if a.max(b) < 0.05 {
            continue;
        }
        for (more, share, white) in [(16.0, 0.08, 0.0), (6.0, 0.15, 0.0), (0.0, 1.0, 0.45)] {
            let ink = |light: f32| color.mix(Color::WHITE, white * light).alpha(share * light);
            strip(p, &way.path[from..=to], wide + more, ink(a), ink(b));
        }
    }
}

/// A piece of a beam with square ends, so that the next one goes on where it stops.
fn strip(p: &mut Painter, line: &[Pos], wide: f32, from: Color, to: Color) {
    let (Some(a), Some(b)) = (line.first().copied(), line.last().copied()) else { return };
    let side = |i: usize, way: f32| {
        let (before, after) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
        let long = before.distance(after).max(1e-3);
        let (x, y) = ((after.x - before.x) / long, (after.y - before.y) / long);
        Pos::new(line[i].x - 0.5 * way * wide * y, line[i].y + 0.5 * way * wide * x)
    };
    let shape: Vec<Pos> = (0..line.len()).map(|i| side(i, 1.0)).chain((0..line.len()).rev().map(|i| side(i, -1.0))).collect();
    p.polygon_shaded(&shape, if from == to { Shade::Flat(from) } else { Shade::Along(a, b, from, to) });
}

pub fn draw_all(p: &mut Painter, t: &Theme, ways: &[Way], past: &Past, mood: &Mood, hot: Option<usize>) {
    // The dry way lies over the others: it is what one hears first.
    for dry in [false, true] {
        for way in ways.iter().filter(|way| way.dry == dry) {
            draw(p, t, way, past, mood, hot == Some(way.cable));
        }
    }
}

/// The ends that can be pulled, over everything.
pub fn draw_ends(ui: &mut Ui, ways: &[Way], past: &Past, hot: Option<usize>) {
    let t = ui.theme;
    for way in ways {
        let (Some(track), Some(at)) = (way.track, way.end()) else { continue };
        let is_hot = hot == Some(way.cable);
        if way.aside == 0.0 {
            ui.p.rrect(Rect::new(track.x - 1.0, track.top, 2.0, track.bottom - track.top), 1.0, t.border);
            // As loud as it came in.
            let y = track.y(1.0);
            ui.p.line(Pos::new(track.x - 4.0, y), Pos::new(track.x + 4.0, y), 1.4, t.text_faint);
        }
        let light = lit(past.at(Of::Cable(way.cable), 0.0));
        let color = if way.open > 0.001 || is_hot { t.accent } else { t.text_faint };
        // From the end into the picture.
        let x = track.x + BESIDE - 4.0;
        let y = track.y(way.open);
        if way.open > 0.001 {
            ui.p.line(Pos::new(track.x - way.aside, y), Pos::new(x, y), width(way.open), color.alpha(0.25 + 0.7 * light));
        }
        widgets::glow(&mut ui.p, at, 15.0 + 10.0 * light, color.alpha(0.35 + 0.5 * light));
        ui.p.circle(at, if is_hot { END + 1.5 } else { END }, t.bg);
        ui.p.circle_stroke(at, if is_hot { END + 1.5 } else { END }, 2.4, color.mix(Color::WHITE, 0.4 * light));
        if way.gain > 0.001 {
            ui.p.circle(at, 2.6, color);
        }
    }
}

impl Desk {
    /// What the pointer does to the ends of the beams: the cable that is under it or in the hand.
    pub(super) fn pull_ways(&mut self, ui: &mut Ui, ctx: &mut Ctx, ways: &[Way]) -> Option<usize> {
        let mouse = ui.input.mouse;
        let mut hot = None;
        for place in 0..BOXES {
            let here = || ways.iter().filter(move |w| w.to == End::Box(place as u8) && w.track.is_some());
            let Some(track) = here().find_map(|w| w.track) else { continue };
            let wide = here().map(|w| w.aside).fold(0.0, f32::max);
            let strip = Rect::new(track.x - wide - 15.0, track.top - 10.0, wide + 27.0, track.bottom - track.top + 20.0);
            let it = ui.interact(Ui::id_n(Ui::id("desk-ways"), place), strip);
            let far = |w: &&Way| w.end().map_or(f32::MAX, |at| at.distance(mouse));
            let near = here().min_by(|a, b| far(a).total_cmp(&far(b)));
            if let Some(way) = near.filter(|_| it.hovered && !it.held && self.pulled.is_none()) {
                hot = Some(way.cable);
            }
            if let Some(way) = near.filter(|_| it.pressed) {
                self.pulled = Some((way.cable, way.gain));
                ctx.begin_gesture();
            }
            if it.held {
                hot = self.pull_way(ui, ctx, it, &track).or(hot);
            }
            if it.hovered || it.held {
                ui.set_cursor(MouseCursor::NsResize);
            }
            if it.released {
                self.pulled = None;
                ctx.end_gesture();
            } else if let Some(cable) = hot.filter(|_| it.hovered && !it.held) {
                if ui.input.wheel.y != 0.0 {
                    let gain = ctx.doc.rig.cables[cable].map_or(1.0, |c| c.gain);
                    set(ctx, cable, track.gain(track.y(gain) - 0.02 * ui.input.wheel.y * (track.bottom - track.top)));
                }
            }
            if let Some(cable) = hot.filter(|_| it.hovered || it.held) {
                let gain = ctx.doc.rig.cables[cable].map_or(0.0, |c| c.gain);
                let level = if gain <= 0.0005 { "closed".to_owned() } else { format!("{:.0} %", 100.0 * gain) };
                ctx.say(format!(
                    "{}  {level}  \u{b7}  Pull it up or down  \u{b7}  Shift: fine  \u{b7}  Double click: 100 %", name(ctx, cable)
                ));
            }
        }
        hot
    }

    fn pull_way(&mut self, ui: &Ui, ctx: &mut Ctx, it: Interaction, track: &Track) -> Option<usize> {
        let (cable, at) = self.pulled?;
        if ctx.doc.rig.cables.get(cable).copied().flatten().is_none() {
            self.pulled = None;
            return None;
        }
        let fine = if ui.input.shift { 0.1 } else { 1.0 };
        let to = if it.pressed && it.double { 1.0 } else { track.gain(track.y(at) + fine * it.delta.y) };
        if to != at {
            self.pulled = Some((cable, to));
            set(ctx, cable, to);
        }
        Some(cable)
    }
}

fn set(ctx: &mut Ctx, cable: usize, gain: f32) {
    // It stays at 100 % for a moment on its way.
    let gain = if (gain - 1.0).abs() < 0.02 { 1.0 } else if gain < 0.0004 { 0.0 } else { gain.clamp(0.0, LOUDEST) };
    ctx.nudge_rig(Nudge::Cable(cable), "Cable level", |b| {
        if let Some(c) = b.rig.cables[cable].as_mut() {
            c.gain = gain;
        }
    });
}

/// "Big Knob → Tape Echo".
pub fn name(ctx: &Ctx, cable: usize) -> String {
    match ctx.doc.rig.cables.get(cable).copied().flatten() {
        Some(c) => format!("{} \u{2192} {}", ctx.end_name(c.from), ctx.end_name(c.to)),
        None => String::new(),
    }
}

/// Whether Throw opens this cable: one that leads into an echo, not its own way back.
pub fn has_thrown(rig: &Rig, cable: usize) -> bool {
    let echo = |end: End| matches!(end, End::Box(b) if rig.device(b.into()).is_some_and(|m| super::cast::sort(&m) == Sort::Echo));
    rig.cables.get(cable).copied().flatten().is_some_and(|c| echo(c.to)) && !rig.plan().late[cable]
}

pub fn has_echo(rig: &Rig) -> bool {
    (0..CABLES).any(|cable| has_thrown(rig, cable))
}

#[cfg(test)]
mod tests {
    use super::*;
    use string_engine::rigs::desks;

    #[test]
    fn a_beam_is_as_high_as_it_is_open() {
        let track = Track { x: 0.0, top: 100.0, bottom: 300.0 };
        for gain in [0.0, 0.01, 0.25, 1.0, 1.7, 2.0] {
            assert!((track.gain(track.y(gain)) - gain).abs() < 1e-3);
        }
        assert_eq!((track.y(9.0), track.gain(-50.0), track.gain(900.0)), (100.0, 2.0, 0.0));
        assert!(Track { x: 0.0, top: 5.0, bottom: 5.0 }.gain(f32::NAN).is_finite() || LOUDEST > 0.0);
    }

    #[test]
    fn drop_closes_the_dry_way_out_and_not_the_ways_into_echoes() {
        let rig = desks::named("Dub Station").unwrap().board.rig;
        let dry = dry(&rig);
        let closed: Vec<(End, End)> = rig.cables.iter().zip(dry).filter(|(_, dry)| *dry).filter_map(|(c, _)| c.map(|c| (c.from, c.to))).collect();
        assert_eq!(closed, [(End::Input(0), End::Output)]);
        // Without an echo or a room it is what comes in.
        let mut rig = Rig::EMPTY;
        let b = End::Box(rig.add("phaser", 0.0, 0.0).unwrap());
        let into = rig.connect(End::Input(0), b, 1.0).unwrap();
        rig.connect(b, End::Output, 1.0);
        assert_eq!(super::dry(&rig).iter().position(|d| *d), Some(into));
        assert_eq!(super::dry(&rig).iter().filter(|d| **d).count(), 1);
    }

    #[test]
    fn a_tape_that_both_ways_run_into_goes_on_playing_the_echoes() {
        let mut rig = Rig::EMPTY;
        let [echo, tape] = ["tape_echo", "tape"].map(|key| End::Box(rig.add(key, 0.0, 0.0).unwrap()));
        let straight = rig.connect(End::Input(0), tape, 1.0).unwrap();
        for (a, b) in [(End::Input(0), echo), (echo, tape), (tape, End::Output)] {
            rig.connect(a, b, 1.0).unwrap();
        }
        let closed: Vec<usize> = (0..CABLES).filter(|i| super::dry(&rig)[*i]).collect();
        assert_eq!(closed, [straight]);
    }

    #[test]
    fn beams_leave_and_arrive_where_things_stand() {
        let stage = Rect::new(0.0, 52.0, 1240.0, 480.0);
        for desk in desks::desks() {
            let rig = &desk.board.rig;
            let cast = Cast::of(rig, stage);
            let open = std::array::from_fn(|i| rig.cables[i].map_or(0.0, |c| c.gain));
            let ways = ways(rig, &cast, &open);
            assert_eq!(ways.len(), rig.cables.iter().flatten().count(), "{}", desk.name());
            for way in ways {
                assert!(way.path.len() >= 2 && way.path.iter().all(|at| at.x.is_finite() && stage.contains(*at)), "{}", desk.name());
                let (first, last) = (way.path[0], way.path[way.path.len() - 1]);
                assert!(way.from != End::Input(0) || first.x == cast.into.right());
                assert!(way.to != End::Output || last.x == cast.out.x);
                assert_eq!(way.track.is_some(), is_sent(rig, way.to));
            }
        }
    }
}
