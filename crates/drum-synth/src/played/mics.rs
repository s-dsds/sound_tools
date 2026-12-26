//! What hears a played drum: a microphone close to it, and a pair above the kit. The pair hears the
//! drum some milliseconds later, a little less of the lowest notes and of the very highest, and the
//! floor and the nearest wall a moment after that. The two are mixed by the Mic control.

use super::bank::Heard;
use crate::dsp::{OnePoleLow, BLOCK};

/// Longest way round, seconds.
const REACH: f64 = 0.03;
/// When the sound gets to the left and the right microphone of the pair.
const WAY: [f64; 2] = [0.0028, 0.0031];
/// What comes back: when (after the first sound), how loud, and whether from the other side.
const BOUNCES: [[(f64, f32, bool); 4]; 2] = [
    [(0.0047, 0.34, false), (0.0083, -0.2, true), (0.0129, 0.17, false), (0.0203, -0.12, true)],
    [(0.0052, 0.32, false), (0.0091, -0.21, true), (0.0141, 0.16, false), (0.0187, -0.13, true)],
];

pub struct Mics {
    /// The pair's sound on its way, left and right.
    line: [Vec<f32>; 2],
    mask: usize,
    pos: usize,
    way: [usize; 2],
    bounces: [[(usize, f32, bool); 4]; 2],
    air: [OnePoleLow; 2],
    low: [OnePoleLow; 2],
    walls: [OnePoleLow; 2],
    near: f32,
    far: f32,
    /// Frames for which the lines still hold something.
    after: usize,
    rate: f64,
}

impl Mics {
    pub fn new(sample_rate: f64) -> Self {
        let size = ((REACH * sample_rate) as usize + 2 * BLOCK).next_power_of_two();
        let frames = |s: f64| (s * sample_rate).round() as usize;
        Self {
            line: [vec![0.0; size], vec![0.0; size]],
            mask: size - 1,
            pos: 0,
            way: WAY.map(frames),
            bounces: std::array::from_fn(|c| BOUNCES[c].map(|(t, g, other)| (frames(WAY[c] + t), g, other))),
            air: [OnePoleLow::default(); 2],
            low: [OnePoleLow::default(); 2],
            walls: [OnePoleLow::default(); 2],
            near: 1.0,
            far: 0.0,
            after: 0,
            rate: sample_rate,
        }
    }

    /// Ready for a new hit, `mic` of the way from close to far.
    pub fn start(&mut self, mic: f32) {
        for l in &mut self.line {
            l.fill(0.0);
        }
        self.pos = 0;
        self.air = [OnePoleLow::new(13_000.0, self.rate); 2];
        self.low = [OnePoleLow::new(55.0, self.rate); 2];
        self.walls = [OnePoleLow::new(4200.0, self.rate); 2];
        let turn = mic.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
        (self.near, self.far) = (turn.cos(), turn.sin());
        self.after = (REACH * self.rate) as usize;
    }

    /// Mixes what was heard in the frames `from..to` into the two channels.
    pub fn mix(&mut self, heard: &Heard, from: usize, to: usize, left: &mut [f32], right: &mut [f32]) {
        let n = to - from;
        let out = [&mut left[..n], &mut right[..n]];
        if self.far <= 1e-4 {
            for o in out {
                o.copy_from_slice(&heard.near[from..to]);
            }
            return;
        }
        for (i, k) in (from..to).enumerate() {
            let at = self.pos & self.mask;
            for (c, x) in [heard.left[k], heard.right[k]].into_iter().enumerate() {
                let x = self.air[c].tick(x);
                self.line[c][at] = x - 0.7 * self.low[c].tick(x);
            }
            for c in 0..2 {
                let read = |line: &Vec<f32>, back: usize| line[self.pos.wrapping_sub(back) & self.mask];
                let mut back = 0.0;
                for &(t, g, other) in &self.bounces[c] {
                    back += g * read(&self.line[if other { 1 - c } else { c }], t);
                }
                let first = read(&self.line[c], self.way[c]);
                let y = first + self.walls[c].tick(back);
                let o = heard.near[k] * self.near + y * self.far;
                if c == 0 {
                    left[i] = o;
                } else {
                    right[i] = o;
                }
            }
            self.pos = self.pos.wrapping_add(1);
        }
    }

    /// Whether what is still in the lines matters, for the end of a hit: call once per control
    /// block with whether the drum itself still sounds.
    pub fn rings_on(&mut self, sounding: bool) -> bool {
        for f in self.air.iter_mut().chain(&mut self.low).chain(&mut self.walls) {
            f.flush();
        }
        if sounding || self.far <= 1e-4 {
            self.after = (REACH * self.rate) as usize;
            return sounding;
        }
        self.after = self.after.saturating_sub(BLOCK);
        self.after > 0
    }
}

/// Takes out what is under a drum's or a cymbal's lowest note, where there is only the slow push of
/// the blow, as everybody does who records them.
pub struct Thin([[OnePoleLow; 2]; 2]);

impl Thin {
    pub fn new(hz: f64, rate: f64) -> Self {
        Self([[OnePoleLow::new(hz, rate); 2]; 2])
    }

    pub fn run(&mut self, left: &mut [f32], right: &mut [f32]) {
        for ([a, b], x) in self.0.iter_mut().zip([left, right]) {
            for v in x {
                let y = *v - a.tick(*v);
                *v = y - b.tick(y);
            }
            a.flush();
            b.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(mic: f32) -> (Vec<f32>, Vec<f32>) {
        let mut m = Mics::new(48_000.0);
        m.start(mic);
        let (mut l, mut r) = (vec![], vec![]);
        for b in 0..50 {
            let mut h = Heard::SILENT;
            if b == 0 {
                (h.near[0], h.left[0], h.right[0]) = (1.0, 1.0, 1.0);
            }
            let (mut a, mut c) = ([0.0; BLOCK], [0.0; BLOCK]);
            m.mix(&h, 0, BLOCK, &mut a, &mut c);
            l.extend(a);
            r.extend(c);
        }
        (l, r)
    }

    #[test]
    fn close_up_there_is_no_room_and_from_afar_it_comes_late_with_the_floor_in_it() {
        let (l, r) = click(0.0);
        assert!(l[0] == 1.0 && l[1..].iter().all(|v| *v == 0.0) && l == r);
        let (l, r) = click(1.0);
        let first = l.iter().position(|v| v.abs() > 0.1).unwrap();
        assert!((120..150).contains(&first), "after {first} frames");
        assert!(l != r, "the pair hears two different things");
        let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        let after = energy(&l[first + 100..]) / energy(&l);
        assert!((0.01..0.4).contains(&after), "{after} of it comes back");
    }
}
