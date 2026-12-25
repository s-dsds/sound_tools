//! A spring tank.
//!
//! Sound runs along a coiled wire at a speed that depends on its pitch: lows first, then slower
//! and slower up to a limit (about 4.6 kHz here) where nothing moves on at all. So a click comes
//! out as a chirp, "pew", again a round trip later, twice as long, and again: that is the drip.
//! Parker and Bilbao ("Spring Reverberation: A Physical Perspective", DAFx-09) give both numbers
//! for real tanks from the size of their coils: a limit of 4 to 4.6 kHz, 50 ms and more for a
//! round trip in a small tank; the long ones of the big amps take 33 to 41 ms one way. Välimäki,
//! Parker and Abel ("Parametric Spring Reverberation Effect", JAES 2010) make the chirp from a
//! hundred equal allpasses.
//!
//! Each side has a tank of two springs. The whole thing runs at twice the limit, where one plain
//! allpass per link does what takes a stretched one at the full rate, and where it is the same
//! tank at any sample rate. Forth and back are separate, so the first echo has passed the coil
//! once, the second three times, the third five times.
//!
//! What keeps it from sounding like a machine: the two springs of a tank pull at each other, and
//! small kinks along the wire throw a little back at every pass, so that later echoes smear.

use crate::mono::rate;
use crate::resample::Inner;
use crate::SpringSettings;
use bass_fx::parts::{clamp, guard, out, peak_of, pieces, unit, Lin, Tail};
use std::f64::consts::PI;

/// The rate it runs at: twice the highest frequency a spring carries.
const RATE: u32 = 9200;
/// Links per pass.
const LINKS: usize = 96;
/// Parts of the chain that run side by side.
const PARTS: usize = 4;
/// Springs forth, then springs back.
const LANES: usize = 8;
const SPRINGS: usize = 4;
type Lanes = [f32; LANES];
/// Seconds one way: two springs left, two right, chosen so that no two share a rhythm.
const ONE_WAY: [f64; SPRINGS] = [0.0331, 0.0409, 0.0352, 0.0437];
/// Not all wire is bent alike.
const UNLIKE: [f64; SPRINGS] = [1.0, 0.94, 0.97, 1.05];
/// Milliseconds between kinks, forth and back, and how much they throw back.
const KINKS: [[f64; LANES]; 2] = [[2.3, 3.1, 2.7, 3.7, 4.9, 6.1, 5.3, 4.3], [7.9, 9.7, 8.9, 11.3, 13.1, 10.7, 12.1, 14.3]];
const THROWN: [f32; 2] = [0.22, 0.15];
/// Samples (at `RATE`) between new settings.
const GRID: usize = 16;
/// Loudness of the springs at a Mix of 1 against the sound that goes in.
const LEVEL: f32 = 0.75;

/// What the settings come to, per lane or for all.
#[derive(Clone, Copy)]
struct Sound {
    /// Coefficient of the links.
    link: Lanes,
    /// Samples of plain delay, whole ones.
    delay: Lanes,
    /// Gain of a pass, and pole of its loss of highs.
    keep: Lanes,
    dull: f32,
    /// Highs added on the way in, and pole of the low-pass on the way out.
    bite: f32,
    end: f32,
}

/// A short loop per lane, all in one buffer.
struct Loops {
    buf: Vec<Lanes>,
    at: usize,
}

impl Loops {
    fn new(longest: usize) -> Self {
        Self { buf: vec![[0.0; LANES]; (longest + 2).next_power_of_two()], at: 0 }
    }

    #[inline(always)]
    fn push(&mut self, x: Lanes) {
        self.at = (self.at + 1) & (self.buf.len() - 1);
        self.buf[self.at] = x;
    }

    /// What each lane got `d` pushes ago; 1 is the newest.
    #[inline(always)]
    fn read(&self, d: &[usize; LANES]) -> Lanes {
        let mask = self.buf.len() - 1;
        std::array::from_fn(|i| self.buf[(self.at + 1).wrapping_sub(d[i]) & mask][i])
    }
}

/// The tank at its own rate.
struct Tank {
    now: Sound,
    to: Sound,
    left: usize,
    links: [[Lanes; LINKS / PARTS + 1]; PARTS],
    /// What each part of the chain hands to the next.
    handed: [Lanes; PARTS - 1],
    loops: Loops,
    kinks: [Loops; 2],
    /// Low-pass of each pass; the state of the high-pass in and out and the low-pass out.
    dull: Lanes,
    cut_in: [f32; 2],
    cut_out: [[f32; 2]; 2],
    end: [[f32; 2]; 2],
    tilt: [f32; 2],
    /// A kick dying away, its phase and its noise.
    kick: f32,
    thump: f32,
    noise: u32,
    /// Loudest value in the last while.
    peak: f32,
}

/// Milliseconds as frames of the tank.
fn frames(ms: f64) -> usize {
    (ms * 1e-3 * f64::from(RATE)) as usize
}

/// How long the links hold the lowest notes, in frames of the tank.
fn links_delay(a: f64) -> f64 {
    LINKS as f64 * (1.0 - a) / (1.0 + a)
}

fn sound(s: &SpringSettings, latency: f64) -> Sound {
    let (drip, tone) = (unit(s.drip), unit(s.tone));
    let decay = clamp(s.decay, 0.3, 8.0);
    let a = 0.36 + 0.40 * drip;
    let rate_ = f64::from(RATE);
    let back = |i: usize| if i < SPRINGS { 1.0 } else { 1.03 };
    let link: [f64; LANES] = std::array::from_fn(|i| 1.0 - (1.0 - a) * UNLIKE[i % SPRINGS] * back(i));
    let delay = std::array::from_fn(|i| {
        // The first pass also pays for the way down to this rate and up again.
        let late = if i < SPRINGS { latency } else { 0.0 };
        // Most of the sound comes out of a kink after its delay, not before.
        let kinks: usize = KINKS.iter().map(|ms| frames(ms[i])).sum();
        ((ONE_WAY[i % SPRINGS] - late) * rate_ - links_delay(link[i]) - (kinks + PARTS - 1) as f64).round().max(2.0) as f32
    });
    let keep = std::array::from_fn(|i| 10f64.powf(-3.0 * ONE_WAY[i % SPRINGS] / decay) as f32);
    let pole = |hz: f64| rate(1.0 / (2.0 * PI * hz), rate_) as f32;
    Sound {
        link: link.map(|v| v as f32),
        delay,
        keep,
        dull: pole(2600.0 + 5200.0 * tone),
        bite: (0.5 + 1.1 * drip + 1.2 * tone) as f32,
        end: pole(900.0 * 7.0f64.powf(tone)),
    }
}

impl Tank {
    fn new(latency: f64) -> Self {
        let now = sound(&SpringSettings::default(), latency);
        Self {
            now,
            to: now,
            left: 0,
            links: [[[0.0; LANES]; LINKS / PARTS + 1]; PARTS],
            handed: [[0.0; LANES]; PARTS - 1],
            loops: Loops::new(frames(50.0)),
            kinks: [Loops::new(frames(16.0)), Loops::new(frames(16.0))],
            dull: [0.0; LANES],
            cut_in: [0.0; 2],
            cut_out: [[0.0; 2]; 2],
            end: [[0.0; 2]; 2],
            tilt: [0.0; 2],
            kick: 0.0,
            thump: 0.0,
            noise: 0x2545_F491,
            peak: 0.0,
        }
    }

    fn random(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as i32 as f32 * (1.0 / 2_147_483_648.0)
    }

    /// Everything moves towards its setting, about 10 ms behind.
    fn steer(&mut self) {
        const SHARE: f32 = 0.16;
        let (now, to) = (&mut self.now, &self.to);
        for i in 0..LANES {
            now.link[i] += (to.link[i] - now.link[i]) * SHARE;
            // Comes to rest on whole samples: reading between two is a low-pass, once per pass.
            let off = to.delay[i] - now.delay[i];
            now.delay[i] = if off.abs() < 0.02 { to.delay[i] } else { now.delay[i] + off * SHARE };
            now.keep[i] += (to.keep[i] - now.keep[i]) * SHARE;
        }
        now.dull += (to.dull - now.dull) * SHARE;
        now.bite += (to.bite - now.bite) * SHARE;
        now.end += (to.end - now.end) * SHARE;
    }

    #[inline(always)]
    fn tick(&mut self, x: [f32; 2]) -> [f32; 2] {
        if self.left == 0 {
            self.left = GRID;
            self.steer();
        }
        self.left -= 1;
        // The coil that drives the springs is deaf to lows and grips the highs.
        const CUT: f32 = 0.13;
        const TILT: f32 = 0.62;
        let mut drive = [0.0f32; 2];
        for i in 0..2 {
            self.cut_in[i] += (x[i] - self.cut_in[i]) * CUT;
            let v = x[i] - self.cut_in[i];
            let v = v + self.now.bite * (v - self.tilt[i]);
            self.tilt[i] += (x[i] - self.cut_in[i] - self.tilt[i]) * TILT;
            drive[i] = v / (1.0 + 0.25 * v.abs());
        }

        // What comes out of the links forth and back, after its plain delay.
        let whole: [usize; LANES] = std::array::from_fn(|i| self.now.delay[i] as usize);
        let next: [usize; LANES] = whole.map(|w| w + 1);
        let (a, b) = (self.loops.read(&whole), self.loops.read(&next));
        let mut y: Lanes = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * (self.now.delay[i] - whole[i] as f32));
        for (kinks, (ms, thrown)) in self.kinks.iter_mut().zip(KINKS.iter().zip(THROWN)) {
            let held = kinks.read(&ms.map(frames));
            let w: Lanes = std::array::from_fn(|i| y[i] - held[i] * thrown);
            kinks.push(w);
            y = std::array::from_fn(|i| held[i] + w[i] * thrown);
        }
        for i in 0..LANES {
            self.dull[i] += (y[i] - self.dull[i]) * self.now.dull;
        }
        let pass: Lanes = std::array::from_fn(|i| self.dull[i] * self.now.keep[i]);

        // At both ends the two springs of a tank hang on the same piece: they trade a little.
        const SIN: f32 = 0.16;
        const COS: f32 = 0.987_116_99;
        let mut into = [0.0f32; LANES];
        for i in (0..LANES).step_by(2) {
            let other = (i + SPRINGS) % LANES;
            into[other] = -(pass[i] * COS + pass[i + 1] * SIN);
            into[other + 1] = -(pass[i + 1] * COS - pass[i] * SIN);
        }
        // Which way round each spring hangs.
        for (i, sign) in [1.0, -0.85, 1.0, -0.85].into_iter().enumerate() {
            into[i] += drive[i / 2] * sign;
        }
        if self.kick > 1e-5 {
            self.crash(&mut into);
        }

        // The links. Each keeps only what went in last; what came out is the next one's. The four
        // parts of the chain work at once, each on what the one before gave a frame ago: the
        // processor would otherwise wait for every single link. The plain delay is shorter by that.
        let a = self.now.link;
        let mut u = [into, self.handed[0], self.handed[1], self.handed[2]];
        for i in 0..LINKS / PARTS {
            for (links, u) in self.links.iter_mut().zip(&mut u) {
                let before = links[i];
                links[i] = *u;
                let after = &links[i + 1];
                for k in 0..LANES {
                    u[k] = a[k] * (u[k] - after[k]) + before[k];
                }
            }
        }
        for (links, u) in self.links.iter_mut().zip(&u) {
            links[LINKS / PARTS] = *u;
        }
        self.handed = [u[0], u[1], u[2]];
        let u = u[PARTS - 1];
        self.loops.push(u);
        self.peak = u.iter().fold(self.peak, |m, v| m.max(v.abs()));

        // The coil at the far end hears both springs of its side.
        let mut out = [0.0f32; 2];
        for (side, y) in out.iter_mut().enumerate() {
            let v = pass[2 * side] - pass[2 * side + 1] + self.thump;
            let mut v = v;
            for s in &mut self.cut_out[side] {
                *s += (v - *s) * 0.085;
                v -= *s;
            }
            for s in &mut self.end[side] {
                *s += (v - *s) * self.now.end;
                v = *s;
            }
            *y = v;
        }
        // A tank is not a wide thing: both sides hear a little of each other.
        [out[0] + 0.25 * out[1], out[1] + 0.25 * out[0]]
    }

    /// Somebody kicks the amp: the springs jump and hit each other and their pan.
    #[inline(never)]
    fn crash(&mut self, into: &mut Lanes) {
        let k = self.kick;
        // Hits come thick at first and thin out.
        let hits = 0.012 + 0.10 * k.min(1.0);
        for v in into.iter_mut() {
            let hit = self.random();
            let much = self.random();
            if hit.abs() < hits {
                *v += 3.2 * k * much;
            }
            *v += 0.35 * k * k * self.random();
        }
        self.thump = 0.6 * k * k * self.random() + self.thump * 0.6;
        self.kick *= 0.9975;
        if self.kick <= 1e-4 {
            (self.kick, self.thump) = (0.0, 0.0);
        }
    }

    /// Nothing smaller than this is worth a slow denormal.
    fn flush(&mut self) {
        let flush = |v: &mut f32| {
            if !(v.abs() > 1e-20 && v.is_finite()) {
                *v = 0.0;
            }
        };
        self.links.iter_mut().flatten().flatten().for_each(flush);
        self.handed.iter_mut().flatten().for_each(flush);
        self.dull.iter_mut().chain(&mut self.cut_in).chain(&mut self.tilt).for_each(flush);
        self.cut_out.iter_mut().chain(&mut self.end).flatten().for_each(flush);
    }
}

/// Stereo spring reverb. Gives only the springs.
pub struct Spring {
    sr: f64,
    target: SpringSettings,
    /// Mix at the end of the last block.
    now: Option<f64>,
    inner: Inner,
    tank: Tank,
    quiet: bool,
    tail: Tail,
}

impl Spring {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.clamp(8000.0, 768_000.0).round();
        // It cannot run above the host's rate; below 18.4 kHz nobody will miss the difference.
        let inner = Inner::new((sr as u32).max(RATE), RATE);
        let tank = Tank::new(inner.latency());
        Self { sr, target: SpringSettings::default(), now: None, inner, tank, quiet: true, tail: Tail::new() }
    }

    pub fn set(&mut self, settings: &SpringSettings) {
        self.target = *settings;
    }

    /// Kicks the tank. 1 is a good kick; at 0 nothing happens.
    pub fn kick(&mut self, strength: f32) {
        let strength = clamp(strength, 0.0, 2.0) as f32;
        self.tank.kick = self.tank.kick.max(strength);
        if strength > 0.0 {
            self.quiet = false;
            self.tail = Tail::busy();
        }
    }

    /// `input` goes in; `wet` is overwritten with the sound of the springs alone, as loud as Mix
    /// says. All are equally long.
    pub fn process(&mut self, input: [&[f32]; 2], wet: [&mut [f32]; 2]) {
        let [l, r] = wet;
        l.copy_from_slice(input[0]);
        r.copy_from_slice(input[1]);
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let to = unit(self.target.mix);
        let fresh = self.now.is_none();
        let from = self.now.replace(to).unwrap_or(to);
        self.tank.to = sound(&self.target, self.inner.latency());
        if fresh {
            self.tank.now = self.tank.to;
        }
        let input = peak_of(l, r);
        if self.quiet && input == 0.0 {
            // At rest: nothing in it, nothing going in. Only time passes, so that how the host cuts
            // its blocks makes no difference later.
            let ticks = self.inner.skip(n) % GRID;
            self.tank.left = (self.tank.left + GRID - ticks) % GRID;
            self.tank.now = self.tank.to;
            self.tail.feed(0.0, n);
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        self.quiet = false;
        self.tank.peak = 0.0;
        let mut mix = Lin::new(from, to, n);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let tank = &mut self.tank;
            let y = self.inner.tick([guard(*l), guard(*r)], |x| tank.tick(x));
            let gain = mix.next() * f64::from(LEVEL);
            (*l, *r) = (out(f64::from(y[0]) * gain), out(f64::from(y[1]) * gain));
        }
        self.tank.flush();
        self.tail.feed(input.max(f64::from(self.tank.peak)).max(f64::from(self.tank.kick)), n);
        if self.idle() {
            // What is left would sink into denormals.
            self.clear();
        }
    }

    /// Silence in the tank; settings and clocks stay.
    fn clear(&mut self) {
        self.inner.clear();
        let t = &mut self.tank;
        t.links = [[[0.0; LANES]; LINKS / PARTS + 1]; PARTS];
        t.handed = [[0.0; LANES]; PARTS - 1];
        t.loops.buf.fill([0.0; LANES]);
        t.kinks.iter_mut().for_each(|k| k.buf.fill([0.0; LANES]));
        t.dull = [0.0; LANES];
        (t.cut_in, t.tilt) = ([0.0; 2], [0.0; 2]);
        (t.cut_out, t.end) = ([[0.0; 2]; 2], [[0.0; 2]; 2]);
        (t.kick, t.thump) = (0.0, 0.0);
        self.quiet = true;
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.clear();
        self.inner.reset();
        self.tank.left = 0;
        self.tank.noise = 0x2545_F491;
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.12 * self.sr) as usize)
    }
}
