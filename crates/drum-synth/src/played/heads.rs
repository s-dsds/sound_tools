//! From a drum's measures to its modes: two heads of plastic or hide with the air between them, the air
//! around them that makes the low modes heavier and carries their sound away, what lies on them, and
//! what the microphones get of each. Down, the way the stick goes, is positive for both heads.

use super::bank::{Bank, Lanes, Mode, LANES};
use super::skin_table::{Shape, SkinTable};
use super::wires::ALONG;
use crate::dsp::Rng;
use std::f32::consts::PI;
use std::ops::Range;

const AIR: f32 = 1.2;
const SOUND: f32 = 343.0;
/// Shapes in which both heads move together, or against each other: three groups of modes.
pub const SHARED: usize = 12;

/// One head.
#[derive(Clone, Copy, Debug)]
pub struct Head {
    /// Kilograms per square metre.
    pub weight: f32,
    /// Where its lowest mode would be on its own, with the air on both sides of it, Hz.
    pub hz: f32,
    /// Seconds in which its lowest note would fall by 60 dB if nothing took it but the head.
    pub decay: f32,
    /// Part of the energy the material keeps for itself per radian.
    pub dull: f32,
    /// 0 to 1: how much lies on it.
    pub muffle: f32,
}

/// What a close microphone looks at.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    /// How much of the upper head it gets, and how much a second one at the lower head adds, wired the
    /// other way round so that the two agree where the heads swing together.
    pub top: f32,
    pub bottom: f32,
    /// How much of the spot that is struck.
    pub spot: f32,
    /// Where along the radius and how high above the head, metres.
    pub out: f32,
    pub up: f32,
    /// Which way round from where it is struck, radians.
    pub way: f32,
    /// Its presence: from about how many Hz on it is turned up, and how many times at most.
    pub presence: (f32, f32),
}

impl Near {
    fn lift(&self, hz: f32) -> f32 {
        let (from, most) = self.presence;
        let x = (hz / from).powi(2);
        ((1.0 + x) / (1.0 + x / (most * most))).sqrt()
    }
}

/// A drum, and where it is struck.
#[derive(Clone, Copy)]
pub struct Build<'a> {
    /// Radius and depth in metres.
    pub radius: f32,
    pub depth: f32,
    pub top: Head,
    pub bottom: Option<Head>,
    /// 0 to 1: how well the shell and the lower head keep the air in.
    pub closed: f32,
    /// Where the blow lands: how far out (0 to 1), which way round, how wide the spot is (metres).
    pub place: f32,
    pub angle: f32,
    pub spot: f32,
    /// How many modes the upper and the lower head have beyond the shared ones.
    pub top_modes: usize,
    pub bottom_modes: usize,
    /// How strongly a blow on the hoop drives the upper head.
    pub hoop: f32,
    pub near: Near,
    /// How loud the stick itself is, bent and ringing in the hand (0: a soft thing without a sound).
    pub stick: f32,
    /// How much of the blow reaches the shell through the skin.
    pub knock: f32,
    /// Modes of the shell: Hz, seconds, level.
    pub shell: &'a [(f32, f32, f32)],
    /// The note of the air in a shell that is open below: Hz, seconds, level.
    pub air: Option<(f32, f32, f32)>,
    /// Whether the second input is not the hoop but eight places on the upper head, where the ends of
    /// a brush lie.
    pub brush: bool,
    /// Whether the drum stands where it is and only the stick moves: then what is not the stick (the
    /// microphones, the wires) stays where it was from one blow to the next.
    pub stands: bool,
}

impl Build<'_> {
    /// Which way round everything but the stick is turned against the drum's own shapes.
    fn turned(&self) -> f32 {
        if self.stands { 0.0 } else { self.angle }
    }
}

/// Where the modes are in the bank.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    /// The shared shapes; then the rest of the upper head and the shell; then the lower head.
    pub shared: Range<usize>,
    pub top: Range<usize>,
    pub bottom: Range<usize>,
}

/// Share of a shape's movement a round microphone or ear far away gets at `x` = its radians across
/// the drum: the strength with which a clamped wave on a disc sends sound that way.
fn sends(t: &SkinTable, s: &Shape, x: f32) -> f32 {
    let d = s.j * s.j - x * x;
    // Where both waves match the quotient has a finite limit; stay clear of 0 / 0.
    let d = if d.abs() < 2.0 { 2.0f32.copysign(d) } else { d };
    s.j * s.edge * t.j(s.m, x) / d
}

/// What a blunt thing `x` radians wide leaves of a wave.
fn blunt(t: &SkinTable, x: f32) -> f32 {
    if x < 0.05 {
        1.0
    } else {
        2.0 * t.j(1, x) / x
    }
}

struct Maker<'a> {
    t: &'static SkinTable,
    b: &'a Build<'a>,
    area: f32,
}

impl Maker<'_> {
    /// The mode of a shape that moves the heads by `up` and `low` (over the root of a mass per area).
    /// `share` is how much of the energy is in the upper head, `many` how many modes like it this one
    /// stands for.
    fn mode(&self, s: &Shape, w: f32, up: f32, low: f32, share: f32, many: f32) -> Mode {
        let (b, t) = (self.b, self.t);
        let a = b.radius;
        let unit = 1.0 / (self.area * s.norm).sqrt();
        let turn = (s.m as f32 * b.angle).cos();
        let at = up * unit * t.j(s.m, s.j * b.place) * turn * blunt(t, s.j * b.spot / a) * many.sqrt();

        // The air: how much the outside hears. The lower head's half comes round the drum, late, and
        // the higher the less.
        let k = w / SOUND;
        let ka = k * a;
        let long = k * (b.depth + 0.8 * a);
        let round = (1.0 + long * long).sqrt().recip().max(0.3);
        let out = (up - low * round) + 0.5 * (up + low) * long.min(1.0) * round;
        let power = 2.0f32.sqrt().recip() * sends(t, s, 0.6 * ka) + 0.5 * sends(t, s, 0.95 * ka);
        let share_m = if s.m == 0 { 1.0 } else { 0.5 };
        let strength = AIR * w * a * a * unit;
        let air = 0.5 * PI * AIR * w * w * a.powi(4) / (2.0 * SOUND) * (power * out * unit).powi(2) * share_m;

        let hz = w / (2.0 * PI);
        let lost = |h: &Head| {
            let m = h.muffle.max(0.0).powf(1.5);
            6.91 / h.decay + h.dull * w * 0.5 + m * (8.0 + 0.12 * hz / (1.0 + hz / 3000.0))
        };
        let loss = air + share * lost(&b.top) + b.bottom.as_ref().map_or(0.0, |h| (1.0 - share) * lost(h));

        // The pair hangs a metre above, to both sides of where the drummer sits.
        let sign = [1.0, 1.0, -1.0, -1.0][s.m % 4];
        let pair = |x: f32, way: f32| strength * 0.5 * out * sends(t, s, x * ka) * sign * (s.m as f32 * (way - b.turned())).cos();

        // The close one gets the slow wave that clings to the head, less of the short ones, and what
        // leaves the drum nearby.
        let n = &b.near;
        let kappa = s.j / a;
        let cling = AIR * w * unit * t.j(s.m, s.j * n.out) * (s.m as f32 * (n.way - b.turned())).cos() * (-kappa * n.up).exp() / kappa;
        let leave = strength * 2.0 * sends(t, s, 0.8 * ka) * sign * (s.m as f32 * (n.way - b.turned())).cos();
        let spot = AIR * w * b.spot * b.spot * 0.5 / 0.1 * at / many.sqrt();
        let near = (n.top * up + n.bottom * low) * (cling + leave) + n.spot * spot;

        Mode { hz: f64::from(hz), loss: f64::from(loss), at, tap: 0.0, near: near * n.lift(hz), left: pair(0.62, 2.5), right: pair(0.7, 0.75) }
    }

    /// Mass per area of a head with the air it carries along on both sides.
    fn heavy(&self, h: &Head, j: f32) -> f32 {
        h.weight + 2.0 * AIR * self.b.radius / j
    }

    /// Pull per area on a head bent into this shape, over its displacement.
    fn stiff(&self, h: &Head, j: f32) -> f32 {
        const J01: f32 = 2.404_826;
        let w = 2.0 * PI * h.hz;
        // A trace of the plate in the skin: high modes are a little sharp.
        self.heavy(h, J01) * w * w * (j / J01).powi(2) * (1.0 + 2.0e-5 * j * j)
    }

    fn ring(&self, h: &Head, j: f32) -> f32 {
        (self.stiff(h, j) / self.heavy(h, j)).sqrt()
    }
}

/// Fills the bank. `under` gets the weights of the shared modes at the eight places along the wires.
pub fn build(bank: &mut Bank, b: &Build, under: &mut [Lanes; SHARED * 2], rng: &mut Rng) -> Parts {
    let t = SkinTable::get();
    let make = Maker { t, b, area: PI * b.radius * b.radius };
    let start = bank.cut();
    *under = [[0.0; LANES]; SHARED * 2];
    let along = |s: &Shape, place: f32| {
        let way = if place < 0.0 { PI } else { 0.0 };
        t.j(s.m, s.j * place.abs()) * (s.m as f32 * (way + 0.35 - b.turned())).cos() / (make.area * s.norm).sqrt()
    };
    for s in &t.shapes[..SHARED] {
        let (m1, k1) = (make.heavy(&b.top, s.j), make.stiff(&b.top, s.j));
        let Some(bottom) = &b.bottom else {
            // The air in an open shell only adds a little of its weight.
            bank.add(&make.mode(s, (k1 / m1).sqrt(), m1.sqrt().recip(), 0.0, 1.0, 1.0));
            continue;
        };
        let (m2, k2) = (make.heavy(bottom, s.j), make.stiff(bottom, s.j));
        // Shapes without lines across squeeze the air between the heads, which is a spring; the
        // others only push it from side to side, which is a weight.
        let kl = s.j * b.depth / b.radius;
        let (air_k, air_m) = if s.m == 0 {
            (AIR * SOUND * SOUND / b.depth * 4.0 / (s.j * s.j) * b.closed, 0.0)
        } else {
            (0.0, AIR * b.radius / s.j / kl.sinh() * b.closed)
        };
        let (a11, a22, a12) = (k1 + air_k, k2 + air_k, -air_k);
        let (b11, b22, b12) = (m1, m2, -air_m);
        // det(A - x B) = 0.
        let qa = b11 * b22 - b12 * b12;
        let qb = a11 * b22 + a22 * b11 - 2.0 * a12 * b12;
        let qc = a11 * a22 - a12 * a12;
        let root = (qb * qb - 4.0 * qa * qc).max(0.0).sqrt();
        for x in [(qb - root) / (2.0 * qa), (qb + root) / (2.0 * qa)] {
            // Either row of (A - x B) v = 0 gives the shape; take the one that says more.
            let (r1, r2) = ((a11 - x * b11, a12 - x * b12), (a12 - x * b12, a22 - x * b22));
            let (up, low) = if r1.0.abs() + r1.1.abs() > r2.0.abs() + r2.1.abs() { (-r1.1, r1.0) } else { (-r2.1, r2.0) };
            let size = (b11 * up * up + b22 * low * low + 2.0 * b12 * up * low).max(1e-12).sqrt().recip();
            let size = if up < 0.0 { -size } else { size };
            let (up, low) = (up * size, low * size);
            let share = (m1 * up * up / (m1 * up * up + m2 * low * low)).clamp(0.0, 1.0);
            let w = x.max(1.0).sqrt();
            if let Some(k) = bank.add(&make.mode(s, w, up, low, share, 1.0)) {
                under[k - start * LANES] = ALONG.map(|p| low * along(s, p));
            }
        }
    }
    let shared = start..bank.cut();

    // The rest of the upper head: every shape that can be heard for a while, then fewer and fewer,
    // each standing for its neighbours.
    let first = bank.used();
    let speed = 2.0 * PI * b.top.hz * b.radius / 2.4;
    let reach = |j: f32| 2.5 + 1.1 * j * speed / SOUND;
    thin(t, b.top_modes, reach, rng, |s, many| {
        let w = make.ring(&b.top, s.j);
        let mut mode = make.mode(s, w, make.heavy(&b.top, s.j).sqrt().recip(), 0.0, 1.0, many);
        // The hoop shakes the head from its edge, all shapes alike.
        mode.tap = if b.brush {
            let l = bank.room() % LANES;
            let (out, way) = (0.25 + 0.6 * (l as f32 * 0.37).fract(), b.angle + 0.18 * (l as f32 - 3.5));
            t.j(s.m, s.j * out) * (s.m as f32 * way).cos() / (make.heavy(&b.top, s.j) * make.area * s.norm).sqrt() * (many * LANES as f32).sqrt()
        } else {
            b.hoop * many.sqrt() * sign(rng_of(s)) / (make.heavy(&b.top, s.j) * make.area * 0.5).sqrt()
        };
        bank.add(&mode);
    });
    // Turn about, so that they do not all start the same way: the shell is late.
    for (&(hz, seconds, level), way) in b.shell.iter().zip([1.0f32, -1.0].into_iter().cycle()) {
        let n = AIR * 2.0 * PI * hz * 0.02 * level * b.near.lift(hz);
        let at = b.knock * level;
        bank.add(&Mode {
            hz: f64::from(hz),
            loss: 6.91 / f64::from(seconds),
            at,
            tap: 1.3 * level.min(1.0),
            near: n * way,
            left: n * 0.06,
            right: n * 0.06 * way,
        });
    }
    if b.stick > 0.0 {
        super::bronze::stick(bank, b.stick, 0.03);
    }
    if let Some((hz, seconds, level)) = b.air {
        // The middle of the head pumps it.
        let pump = t.j(0, 2.405 * b.place);
        let loud = AIR * 2.0 * PI * hz * level;
        bank.add(&Mode { hz: f64::from(hz), loss: 6.91 / f64::from(seconds), at: 4.0 * level * pump, tap: 0.0, near: 0.05 * loud, left: 0.012 * loud, right: 0.012 * loud });
    }
    let top = first..bank.cut();

    let first = bank.used();
    if let Some(bottom) = &b.bottom {
        let speed = 2.0 * PI * bottom.hz * b.radius / 2.4;
        let reach = |j: f32| 2.5 + 0.9 * j * speed / SOUND;
        thin(t, b.bottom_modes, reach, rng, |s, many| {
            let low = make.heavy(bottom, s.j).sqrt().recip();
            let mut mode = make.mode(s, make.ring(bottom, s.j), 0.0, low, 0.0, many);
            mode.at = 0.0;
            // Each of these is driven from one place along the wires.
            let place = ALONG[bank.room() % LANES];
            mode.tap = low * along(s, place) * (many * LANES as f32).sqrt() * 0.5;
            bank.add(&mode);
        });
    }
    let bottom = first..bank.cut();
    Parts { shared, top, bottom }
}

fn sign(x: u32) -> f32 {
    if crate::dsp::hash(x) & 1 == 0 {
        1.0
    } else {
        -1.0
    }
}

fn rng_of(s: &Shape) -> u32 {
    (s.j * 1000.0) as u32 + s.m as u32 * 7919
}

/// Goes through `count` of the shapes beyond the shared ones that have at most `reach` lines across
/// (more do not carry), closer together at the bottom; tells how many each stands for.
fn thin(t: &SkinTable, count: usize, reach: impl Fn(f32) -> f32, rng: &mut Rng, mut each: impl FnMut(&Shape, f32)) {
    let fits = |s: &&Shape| s.m as f32 <= reach(s.j);
    let total = t.shapes[SHARED..].iter().filter(fits).count();
    if count == 0 || total == 0 {
        return;
    }
    let count = count.min(total);
    // The first third as they are, then steps that grow evenly so that the last shape is reached.
    let plain = (count / 3) as f32;
    let (rest, left) = (count as f32 - plain, total as f32 - plain);
    let grow = (2.0 * (left / rest - 1.0) / rest).max(0.0);
    let mut shapes = t.shapes[SHARED..].iter().filter(fits).enumerate();
    let mut want = 0.0f32;
    let mut done = 0;
    while done < count {
        let step = if (done as f32) < plain { 1.0 } else { 1.0 + grow * (done as f32 - plain) };
        let pick = (want + step * 0.5 + 0.35 * (step - 1.0) * rng.noise()).max(0.0) as usize;
        want += step;
        done += 1;
        match shapes.by_ref().find(|(i, _)| *i >= pick) {
            Some((_, s)) => each(s, step),
            None => return,
        }
    }
}
