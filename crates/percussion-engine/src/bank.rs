//! What rings: modes in groups of eight that fall asleep when nothing is left of them, and the blows that set them
//! off. A mode stays where it is when it is struck again: the new blow adds to what still rings.
//!
//! The state of a mode is in units of the output, so what a blow does to it holds both how easily it is moved there
//! and how loud it is heard.

use std::f32::consts::TAU;

pub const LANES: usize = 8;
/// Frames between two looks at what changes slowly.
pub const FRAMES: usize = 32;
/// A group whose modes are all under this (-114 dB) sleeps.
const NOTHING: f32 = 2.0e-6;
/// No mode above this, whatever the rate.
const TOP: f64 = 19_500.0;

pub type Lanes = [f32; LANES];
/// Left and right.
pub type Sound = [[f32; FRAMES]; 2];

#[derive(Clone, Copy, Debug)]
pub struct Group {
    re: Lanes,
    im: Lanes,
    /// The turn per frame, as it is just now.
    cr: Lanes,
    ci: Lanes,
    /// The same at rest without the loss: angle, cosine, sine; and what is left after a frame.
    w: Lanes,
    c: Lanes,
    s: Lanes,
    r: Lanes,
    /// Left and right.
    pub pan: [f32; 2],
    awake: bool,
}

impl Group {
    pub const SILENT: Self = Self {
        re: [0.0; LANES],
        im: [0.0; LANES],
        cr: [0.0; LANES],
        ci: [0.0; LANES],
        w: [0.0; LANES],
        c: [0.0; LANES],
        s: [0.0; LANES],
        r: [0.0; LANES],
        pan: [1.0; 2],
        awake: false,
    };

    /// Sets the pitch of a mode and the seconds in which it falls by 60 dB; what rings in it goes on at that.
    pub fn tune(&mut self, l: usize, hz: f64, t60: f64, rate: f64) {
        if !(hz > 1.0 && hz < TOP.min(0.45 * rate)) {
            (self.w[l], self.r[l], self.c[l], self.s[l], self.cr[l], self.ci[l]) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            return;
        }
        let w = std::f64::consts::TAU * hz / rate;
        let r = (-6.907_755 / (t60.max(1e-4) * rate)).exp();
        (self.w[l], self.r[l]) = (w as f32, r as f32);
        (self.c[l], self.s[l]) = (w.cos() as f32, w.sin() as f32);
        (self.cr[l], self.ci[l]) = ((r * w.cos()) as f32, (r * w.sin()) as f32);
    }

    /// The pitch times `1 + bend`, a few percent at most, and `loss` more per frame.
    pub fn steer(&mut self, bend: f32, loss: f32) {
        let less = 1.0 / (1.0 + loss + 0.5 * loss * loss);
        for l in 0..LANES {
            let d = self.w[l] * bend;
            let (c, s) = (1.0 - 0.5 * d * d, d - d * d * d * (1.0 / 6.0));
            let r = self.r[l] * less;
            self.cr[l] = r * (self.c[l] * c - self.s[l] * s);
            self.ci[l] = r * (self.s[l] * c + self.c[l] * s);
        }
    }

    pub fn wake(&mut self) {
        self.awake = true;
    }

    pub fn awake(&self) -> bool {
        self.awake
    }

    pub fn rest(&mut self) {
        (self.re, self.im, self.awake) = ([0.0; LANES], [0.0; LANES], false);
    }

    /// Sum of the squares of what swings.
    pub fn swing(&self) -> f32 {
        if self.awake { self.re.iter().chain(&self.im).map(|x| x * x).sum() } else { 0.0 }
    }

    /// Once every [`FRAMES`] frames: goes to sleep if nothing is left and nothing is `coming`.
    pub fn look(&mut self, coming: bool) {
        if self.awake && !coming {
            let most = self.re.iter().chain(&self.im).fold(0.0f32, |m, x| m.max(x.abs()));
            // What is not a number ends here too.
            if !(most > NOTHING) || !most.is_finite() {
                self.rest();
            }
        }
    }

    /// Adds the next `n` frames to `out`. `drive` is what is added to each mode at each frame: a change of its speed, and
    /// speed is what is heard, so nothing of a slow push is left below the lowest note.
    pub fn run(&mut self, n: usize, drive: Option<&[Lanes; FRAMES]>, out: &mut Sound) {
        if !self.awake {
            return;
        }
        let (mut re, mut im) = (self.re, self.im);
        let mut sum = [0.0f32; FRAMES];
        for (i, sum) in sum[..n].iter_mut().enumerate() {
            for l in 0..LANES {
                let r = re[l] * self.cr[l] - im[l] * self.ci[l];
                im[l] = re[l] * self.ci[l] + im[l] * self.cr[l];
                re[l] = r;
            }
            if let Some(drive) = drive {
                for l in 0..LANES {
                    im[l] += drive[i][l];
                }
            }
            *sum = (im[0] + im[4]) + (im[1] + im[5]) + ((im[2] + im[6]) + (im[3] + im[7]));
        }
        (self.re, self.im) = (re, im);
        for (out, pan) in out.iter_mut().zip(self.pan) {
            for (o, x) in out[..n].iter_mut().zip(&sum) {
                *o += pan * x;
            }
        }
    }
}

/// Most groups that one blow moves.
pub const REACH: usize = 7;

/// A soft thing pressing on a hard one for a moment: a smooth hump of a given area, and how much each mode gets of it.
#[derive(Clone, Copy, Debug)]
pub struct Tap {
    /// Frames until it begins, and since.
    wait: u32,
    at: u32,
    long: f32,
    /// A second, sharper hump at its beginning, and its part of the whole.
    edge: f32,
    share: f32,
    pub gains: [Lanes; REACH],
}

/// Seconds of the sharpest hump, so that a stroke is the same at every rate.
const SHARPEST: f32 = 46.0e-6;

/// The area under it is one, whatever its length in frames.
fn hump(at: f32, long: f32) -> f32 {
    if at < long { (1.0 - (TAU * at / long).cos()) / long } else { 0.0 }
}

impl Tap {
    /// Begins `late` seconds from now and presses for `seconds`; `edge` of it comes in an eighth of the time.
    pub fn new(late: f32, seconds: f32, edge: f32, rate: f64) -> Self {
        let long = (seconds * rate as f32).max(2.0);
        let wait = (late.max(0.0) * rate as f32) as u32;
        let short = (long / 8.0).max(SHARPEST * rate as f32).max(2.0);
        Self { wait, at: 0, long, edge: short, share: edge, gains: [[0.0; LANES]; REACH] }
    }

    fn next(&mut self) -> f32 {
        if self.wait > 0 {
            self.wait -= 1;
            return 0.0;
        }
        let at = self.at as f32 + 0.5;
        self.at += 1;
        (1.0 - self.share) * hump(at, self.long) + self.share * hump(at, self.edge)
    }

    fn over(&self) -> bool {
        self.at as f32 + 0.5 >= self.long
    }
}

/// Blows most at once on one thing.
const TAPS: usize = 10;

/// Things that ring together and are struck.
pub struct Struck {
    pub groups: [Group; REACH],
    used: usize,
    taps: [Option<Tap>; TAPS],
}

impl Struck {
    pub fn new(groups: usize) -> Self {
        Self { groups: [Group::SILENT; REACH], used: groups.min(REACH), taps: [None; TAPS] }
    }

    pub fn rest(&mut self) {
        self.groups.iter_mut().for_each(Group::rest);
        self.taps = [None; TAPS];
    }

    pub fn tap(&mut self, tap: Tap) {
        // If there are more than anybody has fingers, the last one waits no longer than the others do.
        if let Some(free) = self.taps.iter_mut().find(|t| t.is_none()) {
            *free = Some(tap);
            self.groups[..self.used].iter_mut().for_each(Group::wake);
        }
    }

    pub fn look(&mut self) {
        let coming = self.taps.iter().any(Option::is_some);
        self.groups[..self.used].iter_mut().for_each(|g| g.look(coming));
    }

    pub fn steer(&mut self, bend: f32, loss: f32) {
        self.groups[..self.used].iter_mut().filter(|g| g.awake).for_each(|g| g.steer(bend, loss));
    }

    pub fn awake(&self) -> usize {
        self.groups[..self.used].iter().filter(|g| g.awake).count()
    }

    pub fn run(&mut self, n: usize, out: &mut Sound) {
        let mut force = [[0.0f32; FRAMES]; TAPS];
        for (tap, force) in self.taps.iter_mut().zip(&mut force) {
            if let Some(tap) = tap {
                force[..n].iter_mut().for_each(|f| *f = tap.next());
            }
        }
        for (g, group) in self.groups[..self.used].iter_mut().enumerate() {
            let mut drive = None;
            for (tap, force) in self.taps.iter().zip(&force) {
                if let Some(tap) = tap {
                    let drive = drive.get_or_insert([[0.0; LANES]; FRAMES]);
                    for (d, f) in drive[..n].iter_mut().zip(force) {
                        for l in 0..LANES {
                            d[l] += tap.gains[g][l] * f;
                        }
                    }
                }
            }
            group.run(n, drive.as_ref(), out);
        }
        for tap in self.taps.iter_mut().filter(|t| t.is_some_and(|t| t.over())) {
            *tap = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_rings_at_its_pitch_dies_in_its_time_and_then_sleeps() {
        let mut s = Struck::new(1);
        s.groups[0].tune(0, 1000.0, 0.5, 48_000.0);
        let mut tap = Tap::new(0.0, 0.0002, 0.0, 48_000.0);
        tap.gains[0][0] = 1.0;
        s.tap(tap);
        let mut all = vec![];
        for _ in 0..1500 {
            s.look();
            let mut out = [[0.0; FRAMES]; 2];
            s.run(FRAMES, &mut out);
            all.extend(out[0]);
        }
        let crossings = all[..4800].windows(2).filter(|w| (w[0] <= 0.0) != (w[1] <= 0.0)).count();
        assert!((199..=201).contains(&crossings), "{crossings}");
        let top = |a: usize| all[a..a + 480].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((20.0 * (top(24_000) / top(0)).log10() + 60.0).abs() < 1.0);
        assert!((top(0) - 1.0).abs() < 0.05, "{}", top(0));
        assert_eq!((s.awake(), all[47_999]), (0, 0.0));
    }

    #[test]
    fn a_hump_has_an_area_of_one_whatever_its_length() {
        for seconds in [1e-6, 0.0003, 0.004] {
            let mut tap = Tap::new(0.0, seconds, 0.3, 44_100.0);
            let mut sum = 0.0;
            while !tap.over() {
                sum += tap.next();
            }
            assert!((sum - 1.0).abs() < 0.04, "{seconds}: {sum}");
        }
    }

    #[test]
    fn steering_bends_the_pitch_and_shortens_the_ring() {
        let mut g = Group::SILENT;
        g.tune(0, 1000.0, 1.0, 48_000.0);
        g.steer(0.02, 0.001);
        let hz = f64::from(g.ci[0].atan2(g.cr[0])) * 48_000.0 / std::f64::consts::TAU;
        assert!((hz - 1020.0).abs() < 0.01, "{hz}");
        let size = g.ci[0].hypot(g.cr[0]) / g.r[0];
        assert!((size - (-0.001f32).exp()).abs() < 1e-5);
    }
}
