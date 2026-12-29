//! Drums that are struck by hands (and two that are struck by sticks). A drum stays: its modes keep ringing when it
//! is struck again, a hand that lands takes something from them, and a hand that lies there takes everything soon.
//!
//! A stroke is several fingers. Each lands at its own place and its own moment, a thousandth of a second or so from
//! the others, and presses for as long as flesh does: shorter the harder it comes. That, and nothing random in the pitch, is
//! why two strokes are not the same.

use crate::bank::{Struck, Tap, FRAMES, LANES};
use crate::keys::{Touch, SKINS};
use crate::rng::{scramble, Rng};
use crate::shapes::{shapes, MODES};

const HEAD: usize = MODES / LANES;

/// A drum as it is built.
pub struct Build {
    pub hz: f64,
    /// Seconds its note rings at Ring 100 %.
    pub ring: f64,
    /// The air in the shell: Hz, seconds, how loud.
    air: (f64, f64, f32),
    /// The shell itself: Hz, seconds, how loud.
    shell: [(f64, f64, f32); 3],
    /// How long hands and sticks press on it, against a conga.
    press: f32,
    /// How soon high shapes die, against low ones.
    dull: f64,
    /// dB.
    trim: f32,
}

const WOOD: [(f64, f64, f32); 3] = [(430.0, 0.05, 0.5), (760.0, 0.04, 0.4), (1240.0, 0.03, 0.3)];
const STEEL: [(f64, f64, f32); 3] = [(1130.0, 0.16, 0.8), (2070.0, 0.14, 0.8), (3410.0, 0.10, 0.6)];

/// Tumba, conga, quinto, two bongos, two timbales.
pub const DRUMS: [Build; SKINS] = [
    Build { hz: 155.0, ring: 0.62, air: (74.0, 0.30, 1.0), shell: WOOD, press: 1.0, dull: 0.75, trim: -1.5 },
    Build { hz: 195.0, ring: 0.52, air: (82.0, 0.26, 0.9), shell: WOOD, press: 1.0, dull: 0.75, trim: 0.0 },
    Build { hz: 250.0, ring: 0.44, air: (92.0, 0.22, 0.7), shell: WOOD, press: 1.0, dull: 0.75, trim: 2.5 },
    Build { hz: 330.0, ring: 0.26, air: (190.0, 0.08, 0.25), shell: WOOD, press: 0.62, dull: 0.8, trim: 1.0 },
    Build { hz: 440.0, ring: 0.21, air: (240.0, 0.07, 0.2), shell: WOOD, press: 0.62, dull: 0.8, trim: 3.0 },
    Build { hz: 330.0, ring: 0.50, air: (150.0, 0.10, 0.2), shell: STEEL, press: 1.0, dull: 0.45, trim: -9.5 },
    Build { hz: 262.0, ring: 0.60, air: (130.0, 0.12, 0.25), shell: STEEL, press: 1.0, dull: 0.45, trim: -9.5 },
];

/// How hands and sticks meet a skin.
struct Stroke {
    fingers: usize,
    /// Where: 0 the middle, 1 the edge; and radians from the first to the last finger.
    place: f32,
    fan: f32,
    /// Part of the radius that one finger covers: shapes finer than that are not moved.
    wide: f32,
    /// Seconds a finger presses at full force, and between the first and the last.
    press: f32,
    apart: f32,
    /// How much of it is sudden.
    edge: f32,
    force: f32,
    /// Seconds the hand stays, and how fast it takes what rings, per second.
    stays: (f32, f32),
    /// How much of it the air, the shell and the flesh itself get.
    air: f32,
    shell: f32,
    flesh: f32,
}

fn stroke(touch: Touch) -> Stroke {
    let open = Stroke {
        fingers: 4,
        place: 0.74,
        fan: 0.5,
        wide: 0.10,
        press: 3.2e-3,
        apart: 0.9e-3,
        edge: 0.14,
        force: 1.0,
        stays: (0.006, 70.0),
        air: 0.10,
        shell: 0.4,
        flesh: 0.16,
    };
    match touch {
        Touch::Open => open,
        Touch::Slap => Stroke {
            place: 0.88,
            wide: 0.03,
            press: 0.70e-3,
            apart: 0.45e-3,
            edge: 0.40,
            force: 0.50,
            stays: (0.020, 130.0),
            air: 0.02,
            shell: 0.5,
            flesh: 1.6,
            ..open
        },
        Touch::Closed => Stroke {
            place: 0.85,
            wide: 0.035,
            press: 0.80e-3,
            apart: 0.5e-3,
            edge: 0.38,
            force: 0.46,
            stays: (0.16, 150.0),
            air: 0.02,
            shell: 0.6,
            flesh: 1.6,
            ..open
        },
        Touch::Bass => Stroke {
            fingers: 2,
            place: 0.12,
            fan: 1.5,
            wide: 0.30,
            press: 7.5e-3,
            apart: 1.5e-3,
            edge: 0.03,
            force: 0.8,
            stays: (0.012, 40.0),
            air: 1.3,
            shell: 0.3,
            flesh: 0.05,
        },
        Touch::Heel => Stroke {
            fingers: 2,
            place: 0.35,
            fan: 0.8,
            wide: 0.24,
            press: 5.5e-3,
            apart: 2.0e-3,
            edge: 0.05,
            force: 0.42,
            stays: (0.11, 75.0),
            air: 0.5,
            shell: 0.4,
            flesh: 0.12,
        },
        Touch::Tip => Stroke {
            place: 0.5,
            wide: 0.09,
            press: 2.4e-3,
            apart: 1.6e-3,
            edge: 0.10,
            force: 0.30,
            stays: (0.09, 85.0),
            air: 0.1,
            shell: 0.5,
            flesh: 0.35,
            ..open
        },
        Touch::Stick => Stroke {
            fingers: 1,
            place: 0.55,
            fan: 0.0,
            wide: 0.02,
            press: 0.9e-3,
            apart: 0.0,
            edge: 0.12,
            force: 0.6,
            stays: (0.0, 0.0),
            air: 0.2,
            shell: 1.0,
            flesh: 0.0,
        },
    }
}

/// What the parameters make of a drum.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Setting {
    pub tune: f32,
    pub ring: f32,
    pub tone: f32,
}

/// One blow.
#[derive(Clone, Copy, Debug)]
pub struct Blow {
    /// 0..=1.
    pub velocity: f32,
    pub vary: f32,
    pub seed: u32,
    /// 0 for the right hand, up to 1 for the left.
    pub left: f32,
}

pub struct Drum {
    which: usize,
    rate: f64,
    modes: Struck,
    setting: Option<Setting>,
    /// How loud each mode is heard.
    loud: [f32; MODES],
    /// Loudness of air, shell and flesh.
    body: [f32; LANES],
    /// Seconds the hand still stays, how fast it takes and how fast it is taking just now, per second.
    stays: f32,
    takes: f32,
    taking: f32,
    bend: f32,
}

/// Sharper by at most this much, however hard it is struck.
const BEND: f32 = 0.025;

impl Drum {
    pub fn new(which: usize, rate: f64) -> Self {
        let _ = shapes();
        let (modes, loud, body) = (Struck::new(HEAD + 1), [0.0; MODES], [0.0; LANES]);
        Self { which, rate, modes, setting: None, loud, body, stays: 0.0, takes: 0.0, taking: 0.0, bend: 0.0 }
    }

    pub fn rest(&mut self) {
        self.modes.rest();
        (self.setting, self.stays, self.takes, self.taking, self.bend) = (None, 0.0, 0.0, 0.0, 0.0);
    }

    fn build(&mut self, to: Setting) {
        if self.setting == Some(to) {
            return;
        }
        self.setting = Some(to);
        let b = &DRUMS[self.which];
        let pitch = (f64::from(to.tune) / 12.0).exp2();
        let tilt = f64::from(to.tone) * 5.0 - 5.5;
        let (first, trim) = (f64::from(shapes()[0].j), 10f32.powf(b.trim / 20.0));
        for (k, shape) in shapes().iter().enumerate() {
            // The air it carries along makes the low ones heavier; hide is never the same in both directions.
            let j = f64::from(shape.j);
            let heavy = |j: f64| (1.0 + 0.16 * first / j).sqrt();
            let uneven = if shape.aside { 1.004 + 0.003 * f64::from(shape.m % 3) } else { 1.0 };
            let ratio = j / first * heavy(first) / heavy(j) * uneven;
            let seconds = b.ring * f64::from(to.ring) / (1.0 + b.dull * (1.6 - f64::from(to.tone)) * (ratio - 1.0));
            self.modes.groups[k / LANES].tune(k % LANES, b.hz * pitch * ratio, seconds, self.rate);
            // A microphone a hand above the skin; shapes with lines across send less.
            let sends = [1.0, 0.8, 0.65, 0.55][shape.m.min(3) as usize];
            let way = if scramble(k as u32 + 77) & 1 == 0 || k == 0 { 1.0 } else { -1.0 };
            self.loud[k] = trim * way * sends * (10f64.powf(tilt * ratio.log2() / 20.0) * f64::from(shape.many).sqrt()) as f32;
        }
        for (g, group) in self.modes.groups[..HEAD].iter_mut().enumerate() {
            let side = if g % 2 == 0 { 0.06 } else { -0.06 };
            group.pan = [1.0 - side, 1.0 + side];
        }
        let body = &mut self.modes.groups[HEAD];
        let bright = 10f32.powf((to.tone - 0.5) * 8.0 / 20.0);
        let [one, two, three] = b.shell;
        let hand = [(1550.0, 0.012, 0.30 * bright), (2800.0, 0.009, 0.30 * bright), (4700.0, 0.007, 0.22 * bright)];
        let parts = [b.air, one, two, three, hand[0], hand[1], hand[2]];
        self.body = [0.0; LANES];
        for (l, (hz, seconds, loud)) in parts.into_iter().enumerate() {
            body.tune(l, hz * if l < 4 { pitch.sqrt() } else { 1.0 }, seconds, self.rate);
            self.body[l] = trim * loud * if l % 2 == 0 { 1.0 } else { -1.0 };
        }
    }

    pub fn strike(&mut self, to: Setting, touch: Touch, blow: &Blow) {
        self.build(to);
        let s = stroke(touch);
        let mut rng = Rng::new(blow.seed);
        let vary = blow.vary;
        let v = blow.velocity.clamp(0.02, 1.0);
        // Both hands stand on their own side of the drum.
        let from = -0.35 + 1.1 * blow.left + 0.35 * vary * rng.both();
        let place = s.place + 0.05 * vary * rng.both() - 0.03 * blow.left;
        let press = s.press * DRUMS[self.which].press * v.powf(-0.38) * (1.0 + 0.2 * vary * rng.both());
        let edge = s.edge * (0.1 + 1.1 * v) * (1.0 + 0.3 * vary * rng.both());
        let force = s.force * v.powf(1.45) / s.fingers as f32;
        // Hard strokes with a stick also get the hoop.
        let shell = s.shell * if touch == Touch::Stick { 0.5 + 1.6 * v * v } else { 1.0 };
        let mut weights = [0.0f32; 8];
        weights[..s.fingers].iter_mut().for_each(|w| *w = 1.0 + 0.45 * vary * rng.both());
        let sum: f32 = weights.iter().sum::<f32>() / s.fingers as f32;
        for (i, weight) in weights[..s.fingers].iter().enumerate() {
            let along = if s.fingers > 1 { i as f32 / (s.fingers - 1) as f32 - 0.5 } else { 0.0 };
            let late = if i == 0 {
                0.0
            } else {
                let along = 0.35 + 0.65 * i as f32 / (s.fingers - 1) as f32;
                s.apart * v.powf(-0.3) * along * (1.0 + 0.7 * vary * rng.both())
            };
            let mut tap = Tap::new(late, press * (1.0 + 0.15 * vary * rng.both()), edge, self.rate);
            let (at, angle) = ((place + 0.03 * vary * rng.both()).clamp(0.0, 0.95), from + s.fan * along);
            let force = force * weight / sum;
            for (k, shape) in shapes().iter().enumerate() {
                let x = shape.j * s.wide;
                // A blunt finger does not move what is finer than itself.
                let blunt = 1.0 / (1.0 + 0.25 * x * x);
                tap.gains[k / LANES][k % LANES] = force * self.loud[k] * blunt * shape.moves(at, angle);
            }
            let share = [s.air, shell, shell, shell, s.flesh, s.flesh, s.flesh, 0.0];
            for l in 0..LANES {
                tap.gains[HEAD][l] = force * self.body[l] * share[l];
            }
            self.modes.tap(tap);
        }
        (self.stays, self.takes) = s.stays;
    }

    /// A hand lies down on it.
    pub fn hold(&mut self) {
        (self.stays, self.takes) = (1.0, 90.0);
    }

    /// Once every [`FRAMES`] frames.
    pub fn control(&mut self) {
        self.modes.look();
        if self.modes.awake() == 0 {
            (self.stays, self.taking, self.bend) = (0.0, 0.0, 0.0);
            return;
        }
        let seconds = FRAMES as f32 / self.rate as f32;
        let to = if self.stays > 0.0 { self.takes } else { 0.0 };
        self.stays -= seconds;
        self.taking += (to - self.taking) * (1.0 - (-seconds / 0.002).exp());
        // A skin that swings far is tighter.
        let swing: f32 = self.modes.groups[..2].iter().map(|g| g.swing()).sum();
        let to = BEND * (swing / (swing + 0.35));
        self.bend += (to - self.bend) * (1.0 - (-seconds / if to > self.bend { 0.003 } else { 0.008 }).exp());
        self.modes.steer(self.bend, self.taking / self.rate as f32);
    }

    pub fn struck(&mut self) -> &mut Struck {
        &mut self.modes
    }

    pub fn awake(&self) -> usize {
        self.modes.awake()
    }
}
