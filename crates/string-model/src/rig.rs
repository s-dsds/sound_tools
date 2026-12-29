//! All strings of an instrument on one bridge, and what is heard of them.

use crate::bridge::{Bridge, Support};
use crate::clank::Clank;
use crate::half::Down;
use crate::pair::Pair;
use crate::pickup::{Electrics, PickupSettings};
use crate::spec::StringSpec;
use crate::string::StringVoice;

/// Most strings.
pub const STRINGS: usize = 6;
/// Frames between two looks at what glides on the outside.
const BLOCK: usize = 32;
/// Seconds of both parts of the fade of what a string at rest leaves: slow against the lowest thing a
/// box answers to, or it would be a thump.
const LEFT: f64 = 0.05;

/// The strings of an instrument.
pub struct Rig {
    strings: Vec<StringVoice>,
    bridge: Bridge,
    /// How much of a pull in each direction is heard, and the direction that gives way.
    along: Pair,
    gives: usize,
    /// Samples of the strings to a frame of the host.
    over: usize,
    rate: f64,
    electrics: Electrics,
    force: Down,
    /// Knocks on the board reach the bridge through the wood: how much of them, and dulled.
    wood: f64,
    dull: f64,
    /// What strings that were put to rest still pulled with: on its way out, and following that.
    left: [Pair; 2],
    left_fall: f64,
    /// The same of their pickup, which has to be quicker.
    left_heard: f64,
    heard_fall: f64,
    count: usize,
    sympathy: f64,
    clank: Clank,
}

impl Rig {
    /// Strings as given (at least one), the lowest first, all of them in tune and at rest. Allocates; nothing else
    /// here does.
    pub fn new(specs: &[StringSpec], support: &Support, sample_rate: f64) -> Self {
        let sample_rate = crate::clean(sample_rate, 8_000.0, 768_000.0, 48_000.0);
        // Strings need room above what is heard for what the fingerboard does to them.
        let over = if sample_rate < 80_000.0 { 2 } else { 1 };
        let rate = sample_rate * over as f64;
        let numbered = specs.iter().take(STRINGS).enumerate();
        let mut rig = Self {
            strings: numbered.map(|(i, s)| StringVoice::new(s, support, rate, i as u32 + 1)).collect(),
            bridge: Bridge::new(support, rate),
            along: Pair::towards(support.angle),
            gives: support.gives,
            over,
            rate,
            electrics: Electrics::new(rate),
            force: Down::new(),
            wood: 0.03,
            dull: 0.0,
            left: [Pair::ZERO; 2],
            left_fall: (-1.0 / (LEFT * rate)).exp(),
            left_heard: 0.0,
            heard_fall: (-1.0 / (0.0018 * rate)).exp(),
            count: 0,
            sympathy: 0.3,
            clank: Clank::new(rate),
        };
        rig.set_pickup(&PickupSettings::default());
        rig
    }

    pub fn strings(&self) -> usize {
        self.strings.len()
    }

    /// The string `i`, 0 the lowest; the highest there is if there are not so many.
    pub fn string(&mut self, i: usize) -> &mut StringVoice {
        let last = self.strings.len() - 1;
        &mut self.strings[i.min(last)]
    }

    pub fn set_pickup(&mut self, settings: &PickupSettings) {
        let s = settings.clean();
        self.electrics.set(&s);
        if self.is_idle() {
            self.electrics.jump();
        }
        for string in &mut self.strings {
            string.sense.set(&s);
            string.sense.place(&mut string.waves, string.cells, string.free);
        }
    }

    /// How much strings at rest ring along with the others, 0..=1. At 0 they stay out of it, and
    /// cost nothing; so do strings under a hand ([`StringVoice::damp`], [`StringVoice::touch`]).
    pub fn set_sympathy(&mut self, amount: f64) {
        self.sympathy = crate::clean(amount, 0.0, 1.0, 0.3);
    }

    /// How much of the string's blows on the frets gets into the pickup, 0..=1. 0, as it is made: nothing, and
    /// what comes out is the same to the last bit as if there were no such thing. It takes effect at once.
    pub fn set_clank(&mut self, amount: f64) {
        self.clank.set(crate::clean(amount, 0.0, 1.0, 0.0));
    }

    /// A string is thrown on the last frets, by a thumb or because it was let go high over them: a blow and the few
    /// bounces after it, in metres per second of string. Heard as far as [`Rig::set_clank`] lets it; the string
    /// itself does not feel it.
    pub fn clack(&mut self, speed: f64) {
        self.clank.blow(crate::clean(speed, 0.0, 20.0, 0.0));
    }

    /// Renders the next frames, replacing what is in the buffers (as long as the shorter one).
    /// `pickup`: the magnetic pickup, a firm note at about a third of full scale. `bridge`: the
    /// pull of the strings on the bridge in newtons, for [`crate::Body`]. Changes made to the
    /// strings take effect from the first frame: split blocks where something happens.
    pub fn process(&mut self, pickup: &mut [f32], bridge: &mut [f32]) {
        let n = pickup.len().min(bridge.len());
        for s in 0..self.strings.len() {
            self.take_left(s);
        }
        for i in 0..n {
            if self.count == 0 {
                self.count = BLOCK;
                self.electrics.glide();
                self.stir();
            }
            self.count -= 1;
            if self.is_idle() {
                self.bridge.clear();
                pickup[i..n].fill(0.0);
                bridge[i..n].fill(0.0);
                return;
            }
            let (mut heard, mut force) = ([0.0; 2], [0.0; 2]);
            for o in 0..self.over {
                (heard[o], force[o]) = self.sample();
            }
            let (p, f) = if self.over == 2 {
                (self.electrics.down.tick(heard[0], heard[1]), self.force.tick(force[0], force[1]))
            } else {
                (heard[0], force[0])
            };
            pickup[i] = p as f32;
            bridge[i] = f as f32;
        }
    }

    #[inline(always)]
    fn sample(&mut self) -> (f64, f64) {
        // First what every string brings, then where the bridge goes, then the strings again.
        let (mut force, mut resistance, mut heard, mut fell) = (0.0, 0.0, 0.0, false);
        for s in &mut self.strings {
            if s.awake {
                let step = s.arrive();
                let pull = s.heard_pull(step) * (s.resistance * s.tie);
                force += pull.0[self.gives];
                resistance += s.resistance * s.tie * s.tie;
                heard += pull.dot(self.along);
                fell |= !s.awake;
            }
        }
        if fell {
            // Only now, with what it still pulled with in this sample already counted.
            (0..self.strings.len()).for_each(|s| self.take_left(s));
        }
        let [from, left] = &mut self.left;
        *from = *from * self.left_fall;
        *left = *from + (*left - *from) * self.left_fall;
        force += left.0[self.gives];
        heard += left.dot(self.along);
        let share = self.along.0[self.gives];
        let moved = self.bridge.tick(force * self.rate + self.dull, resistance);
        let mut lift = Pair::ZERO;
        lift.0[self.gives] = moved;
        let bridge = (heard - resistance * moved * share) * self.rate + self.dull;
        let (mut pickup, mut wood) = (self.left_heard, 0.0);
        self.left_heard = if self.left_heard.abs() < 1e-15 { 0.0 } else { self.left_heard * self.heard_fall };
        for s in &mut self.strings {
            if s.awake {
                let h = s.step(lift * s.tie);
                pickup += h.pickup;
                wood += h.wood;
            }
        }
        self.dull += (wood * self.wood - self.dull) * 0.25;
        if self.clank.on() {
            pickup += self.clank.tick(wood);
        }
        (self.electrics.tick(pickup), bridge)
    }

    /// Goes on, for as long as it takes to fade, with what a string that was put to rest still pulled with.
    fn take_left(&mut self, string: usize) {
        let s = &mut self.strings[string];
        let left = std::mem::replace(&mut s.left, Pair::ZERO);
        self.left = self.left.map(|l| l + left);
        self.left_heard += std::mem::take(&mut s.left_heard);
    }

    /// Strings at rest that nobody holds start to ring when the bridge moves enough.
    fn stir(&mut self) {
        let moves = self.bridge.motion() > 2e-4;
        let tie = if moves { self.sympathy.sqrt() } else { 0.0 };
        self.strings.iter_mut().for_each(|s| s.stir(tie));
        if self.left.iter().all(|l| l.0.iter().all(|v| v.abs() * self.rate < 1e-5)) {
            self.left = [Pair::ZERO; 2];
        }
        // What fades by a share of itself never gets to nothing, but to numbers that are slow to work with.
        if self.electrics.quiet() && self.strings.iter().all(|s| !s.awake) {
            self.electrics.clear();
        }
        if self.dull.abs() < 1e-12 {
            self.dull = 0.0;
        }
        self.clank.settle();
    }

    /// Nothing sounds and nothing will until something is done to a string.
    pub fn is_idle(&self) -> bool {
        let still = self.strings.iter().all(|s| !s.awake) && self.left[1] == Pair::ZERO;
        still && !self.clank.busy() && self.electrics.quiet() && self.bridge.motion() < 1e-6
    }

    /// Silence at once, and from here on as if it were new: see [`StringVoice::reset`].
    pub fn reset(&mut self) {
        for i in 0..self.strings.len() {
            self.strings[i].reset();
            self.take_left(i);
        }
        self.bridge.clear();
        self.electrics.clear();
        self.force.clear();
        self.dull = 0.0;
        self.clank.clear();
        self.left = [Pair::ZERO; 2];
        self.left_heard = 0.0;
        self.count = 0;
    }
}
