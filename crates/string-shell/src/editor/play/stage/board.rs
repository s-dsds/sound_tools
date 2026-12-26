//! Where everything on the stage is. The strings lie to scale: a hand, a pickup and a fret are where they
//! are on the real thing.

use string_engine::params::defaults;
use string_engine::player::settings::Settings;
use string_engine::Kind;
use ui_kit::{Pos, Rect};

/// The nut and the bridge.
pub const NUT: f32 = 40.0;
pub const BRIDGE: f32 = 1168.0;
const SPAN: f32 = BRIDGE - NUT;
/// Where open strings are marked.
const OPEN: f32 = 20.0;
/// The strings are closer together at the nut, by this much.
const TAPER: f32 = 0.14;

pub struct Board {
    pub kind: Kind,
    pub stage: Rect,
    /// Strings.
    pub count: usize,
    /// Middle of the strings, and from one to the next at the bridge.
    pub mid: f32,
    pub gap: f32,
    /// Where the right hand strikes at the two ends of Place, in pixels from the bridge.
    far: f32,
    near: f32,
}

impl Board {
    pub fn new(kind: Kind, stage: Rect) -> Self {
        let count = kind.tuning().len();
        let settings = Settings::new(kind, &defaults(kind));
        let from_bridge = |place: f32| settings.metres(kind, place, 0.0) / kind.scale_length() as f32 * SPAN;
        Self {
            kind, stage, count, mid: stage.y + 143.0, gap: if count > 4 { 30.0 } else { 44.0 },
            far: from_bridge(0.0), near: from_bridge(1.0),
        }
    }

    // ---- along the strings --------------------------------------------------------------------

    /// Where a string is stopped at `fret`.
    pub fn x(&self, fret: f32) -> f32 {
        NUT + SPAN * (1.0 - (-fret / 12.0).exp2())
    }

    /// The end of the fingerboard.
    pub fn end(&self) -> f32 {
        self.x(f32::from(self.kind.frets())) + if self.kind == Kind::Upright { 0.0 } else { 9.0 }
    }

    /// Where the finger is that stops a string at `fret`: behind the fret, if there are any.
    pub fn finger(&self, fret: f32, frets: bool) -> f32 {
        let at = |fret: f32| {
            let x = self.x(fret);
            if frets { x - 0.5 * (x - self.x(fret - 1.0)).min(44.0) } else { x }
        };
        if fret >= 1.0 { at(fret) } else { OPEN + (at(1.0) - OPEN) * fret.max(0.0) }
    }

    /// The fret a finger at `x` stops the string at; None: that is over the body.
    pub fn fret(&self, x: f32, frets: bool) -> Option<u8> {
        if x <= NUT {
            return Some(0);
        }
        let exact = -12.0 * (1.0 - (x - NUT) / SPAN).max(1e-3).log2();
        let fret = if frets { exact.ceil() } else { exact.round() };
        (x < self.end() && fret <= f32::from(self.kind.frets())).then_some(fret as u8)
    }

    /// Where the hand strikes at `place`, 0..=1 as the parameter.
    pub fn hand(&self, place: f32) -> f32 {
        BRIDGE - self.far * (self.near / self.far).powf(place.clamp(0.0, 1.0))
    }

    /// The other way round.
    pub fn place(&self, x: f32) -> f32 {
        (((BRIDGE - x).max(1.0) / self.far).ln() / (self.near / self.far).ln()).clamp(0.0, 1.0)
    }

    /// So many metres from the bridge.
    pub fn from_bridge(&self, metres: f32) -> f32 {
        BRIDGE - metres / self.kind.scale_length() as f32 * SPAN
    }

    // ---- across them --------------------------------------------------------------------------

    /// How far apart the strings are at `x`.
    pub fn gap_at(&self, x: f32) -> f32 {
        self.gap * (1.0 - TAPER * (1.0 - ((x - NUT) / SPAN).clamp(0.0, 1.0)))
    }

    /// String `i` at `x`; the lowest is the nearest, at the bottom.
    pub fn y(&self, i: usize, x: f32) -> f32 {
        self.mid + (0.5 * (self.count - 1) as f32 - i as f32) * self.gap_at(x)
    }

    /// The highest and the lowest string at `x`.
    pub fn top(&self, x: f32) -> f32 {
        self.y(self.count - 1, x)
    }
    pub fn bottom(&self, x: f32) -> f32 {
        self.y(0, x)
    }

    pub fn string(&self, i: usize, x: f32) -> Pos {
        Pos::new(x, self.y(i, x))
    }

    /// The string at a point, as a number that also says between which two it is; the lowest is 0.
    pub fn across(&self, at: Pos) -> f32 {
        0.5 * (self.count - 1) as f32 - (at.y - self.mid) / self.gap_at(at.x)
    }

    /// The string nearest to a point on or beside them.
    pub fn nearest(&self, at: Pos) -> usize {
        self.across(at).round().clamp(0.0, (self.count - 1) as f32) as usize
    }

    /// Where strings can be touched.
    pub fn strings(&self) -> Rect {
        let half = 0.5 * self.count as f32 * self.gap;
        Rect::new(self.stage.x + 6.0, self.mid - half, BRIDGE - self.stage.x - 6.0, 2.0 * half)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: Rect = Rect::new(0.0, 52.0, 1240.0, 300.0);

    #[test]
    fn the_hand_is_drawn_where_it_strikes() {
        for kind in Kind::INSTRUMENTS {
            let b = Board::new(kind, STAGE);
            let s = Settings::new(kind, &defaults(kind));
            for place in [0.0, 0.2, 0.5, 0.8, 1.0f32] {
                let x = b.hand(place);
                assert!((b.from_bridge(s.metres(kind, place, 0.0)) - x).abs() < 0.1, "{kind:?} {place}");
                assert!((b.place(x) - place).abs() < 1e-3);
            }
            assert!(b.hand(0.0) < b.hand(1.0) && b.hand(1.0) < BRIDGE);
            assert_eq!((b.place(-1e9), b.place(1e9)), (0.0, 1.0));
        }
    }

    #[test]
    fn a_finger_stops_the_fret_it_is_shown_at() {
        for (kind, frets) in Kind::INSTRUMENTS.into_iter().flat_map(|k| [(k, true), (k, false)]) {
            let b = Board::new(kind, STAGE);
            for fret in 0..kind.frets() {
                assert_eq!(b.fret(b.finger(f32::from(fret), frets), frets), Some(fret), "{kind:?} {frets}");
            }
            assert_eq!(b.fret(b.end() + 20.0, frets), None);
            assert_eq!(b.fret(f32::NAN, frets), None);
        }
    }

    #[test]
    fn every_string_is_found_where_it_is() {
        for kind in Kind::INSTRUMENTS {
            let b = Board::new(kind, STAGE);
            for i in 0..b.count {
                for x in [20.0, 300.0, 1100.0] {
                    assert_eq!(b.nearest(b.string(i, x)), i);
                    assert!(b.strings().contains(b.string(i, x)));
                }
            }
            assert!(b.top(500.0) < b.bottom(500.0));
        }
    }
}
