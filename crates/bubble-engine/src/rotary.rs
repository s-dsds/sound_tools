//! The rotary speaker: a horn and a drum that turn in front of two microphones.
//!
//! A filter at 800 Hz sends the highs to a horn that turns and the lows to a loudspeaker over which
//! a drum with a scoop turns. What moves towards a microphone sounds higher (the way gets shorter),
//! what points at it louder and brighter; the walls of the box throw the sound of the back side
//! forward, with a Doppler of its own. That is computed from the geometry, as in Smith, Serafin,
//! Abel and Berners, "Doppler Simulation and the Leslie", DAFx-02. Measured speeds, as commonly
//! published: horn 48 and 400 turns a minute, drum 40 and 342. The light horn is there in about a
//! second, the heavy drum takes several: the times here are for nine tenths of the way.

use crate::glide::Glide;
use crate::GRID;
use dsp_kit::delay::DelayLine;
use dsp_kit::filter::{one_pole_coef, OnePole, Svf, SvfCoefs};
use dsp_kit::smooth::coef;
use std::f64::consts::TAU;

/// Metres in a second.
const SOUND: f64 = 343.0;
/// How far from the axis the horn ends and the scoop is, in metres.
const HORN: f64 = 0.19;
const DRUM: f64 = 0.15;
/// Seconds to nine tenths of the way: up and down, for the horn and for the drum.
pub(crate) const UP: [f64; 2] = [1.1, 4.8];
pub(crate) const DOWN: [f64; 2] = [1.6, 3.6];
/// Echoes off the walls of the box: turned by how much, how much later in seconds, how loud.
const WALLS: [(f64, f64, f32); 2] = [(2.5, 0.0011, 0.55), (4.1, 0.0019, 0.42)];
/// Seconds the box takes to be switched on or off.
const FADE: f64 = 0.012;

/// What the knobs say, at a point of the grid.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub on: bool,
    /// 0 braked, 1 slow, 2 fast.
    pub speed: usize,
    /// Turns a minute of horn and drum, slow and fast.
    pub slow: [f32; 2],
    pub fast: [f32; 2],
    pub inertia: f32,
    pub crossover: f32,
    pub balance: f32,
    pub distance: f32,
    pub spread: f32,
}

/// One rotor.
#[derive(Clone, Copy, Default)]
pub(crate) struct Rotor {
    /// 0..1 of a turn, 0 with the opening straight ahead.
    pub place: f64,
    /// Turns a second.
    pub speed: f64,
    target: f64,
    pull: f64,
}

impl Rotor {
    #[inline(always)]
    fn tick(&mut self) {
        self.speed += (self.target - self.speed) * self.pull;
        self.place += self.speed;
        if self.place >= 1.0 {
            self.place -= 1.0;
        }
    }
}

/// The geometry is worked out every so many frames (a part of [`GRID`]), and gone through in
/// straight lines between: a horn at full speed turns by less than half a degree meanwhile.
const PIECE: usize = 8;
const _: () = assert!(GRID % PIECE == 0);

/// Ways the sound takes: from the horn directly and off the two walls, and from the drum, to each
/// microphone.
const WAYS: usize = 8;
/// Ways to one microphone: those of the left one come first, the drum's last.
const EACH: usize = 4;
const DRUMS: usize = 3;

/// What the geometry makes of the sound, for each way.
#[derive(Clone, Copy, Default)]
struct Shape {
    /// Frames it is late.
    late: [f32; WAYS],
    /// The horn: how loud, and the coefficient of its dullness. The drum: how loud all of it and
    /// its lower part are.
    loud: [f32; WAYS],
    warm: [f32; WAYS],
}

impl Shape {
    /// What to add in each frame to get to `to` from here.
    fn step_to(&self, to: &Self) -> Self {
        let step = |a: &[f32; WAYS], b: &[f32; WAYS]| std::array::from_fn(|i| (b[i] - a[i]) * (1.0 / PIECE as f32));
        Self { late: step(&self.late, &to.late), loud: step(&self.loud, &to.loud), warm: step(&self.warm, &to.warm) }
    }
}

pub(crate) struct Rotary {
    sr: f64,
    settings: Option<Settings>,
    rotors: [Rotor; 2],
    present: Glide,
    levels: [Glide; 2],
    /// Metres to the microphones, half the angle between them, and how much of the walls is heard.
    distance: Glide,
    half: Glide,
    walls: Glide,
    split: (Svf, SvfCoefs),
    /// The voices of the horn's driver and of the big loudspeaker.
    peak: (Svf, SvfCoefs),
    rolloff: (Svf, SvfCoefs),
    deep: OnePole,
    lines: [DelayLine; 2],
    dull: [OnePole; WAYS],
    /// Where the geometry is going to, and what is added on the way.
    shape: Shape,
    step: Shape,
    ahead: Shape,
    /// Coefficients: the horn from the front and from behind, the drum, its deepest part.
    k: [f32; 4],
    /// Sines and cosines of the turns of [`WALLS`].
    turns: [(f64, f64); 2],
}

impl Rotary {
    pub fn new(sr: f64) -> Self {
        let slow = Glide::new(0.05, sr);
        let longest = (0.006 * sr) as usize + 8;
        Self {
            sr,
            settings: None,
            rotors: [Rotor::default(); 2],
            present: Glide::new(FADE, sr),
            levels: [slow; 2],
            distance: slow,
            half: slow,
            walls: slow,
            split: (Svf::default(), SvfCoefs::new(800.0, 0.5, sr)),
            peak: (Svf::default(), SvfCoefs::new(2300.0, 0.9, sr)),
            rolloff: (Svf::default(), SvfCoefs::new(9000.0, 0.7, sr)),
            deep: OnePole::default(),
            lines: [DelayLine::new(longest), DelayLine::new(longest)],
            dull: Default::default(),
            shape: Shape::default(),
            step: Shape::default(),
            ahead: Shape::default(),
            k: [one_pole_coef(14_000.0, sr), one_pole_coef(2200.0, sr), one_pole_coef(500.0, sr), one_pole_coef(150.0, sr)],
            turns: WALLS.map(|w| w.0.sin_cos()),
        }
    }

    pub fn reset(&mut self) {
        self.settings = None;
        self.rotors = Default::default();
        self.split.0.reset();
        self.peak.0.reset();
        self.rolloff.0.reset();
        self.deep.reset();
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.dull = Default::default();
    }

    /// Horn and drum.
    pub fn rotors(&self) -> [Rotor; 2] {
        self.rotors
    }

    /// At a point of the grid.
    pub fn steer(&mut self, s: Settings) {
        let first = self.settings.is_none();
        for (i, r) in self.rotors.iter_mut().enumerate() {
            let rpm = [0.0, s.slow[i], s.fast[i]][s.speed.min(2)];
            r.target = f64::from(rpm) / 60.0 / self.sr;
            let seconds = if r.target > r.speed { UP[i] } else { DOWN[i] };
            r.pull = coef(seconds / std::f64::consts::LN_10 * f64::from(s.inertia), self.sr);
            if first {
                r.speed = r.target;
            }
        }
        // Far away the walls are heard as much as the horn.
        let far = ((s.distance / 0.25).ln() / 12f32.ln()).clamp(0.0, 1.0);
        let targets = [
            f32::from(u8::from(s.on)), (1.0 + s.balance).min(1.0), (1.0 - s.balance).min(1.0), s.distance,
            s.spread.to_radians() * 0.5, 0.5 + 0.7 * far,
        ];
        let [horn, drum] = &mut self.levels;
        let glides = [&mut self.present, horn, drum, &mut self.distance, &mut self.half, &mut self.walls];
        for (glide, to) in glides.into_iter().zip(targets) {
            if first {
                glide.jump(to);
            }
            glide.steer(to);
        }
        if self.settings.is_none_or(|was| was.crossover != s.crossover) {
            self.split.1 = SvfCoefs::new(f64::from(s.crossover), 0.5, self.sr);
        }
        self.settings = Some(s);
        self.split.0.flush();
        self.peak.0.flush();
        self.rolloff.0.flush();
        self.deep.flush();
        self.dull.iter_mut().for_each(OnePole::flush);
    }

    /// The rotors go on turning while nothing plays.
    pub fn skip(&mut self, frames: usize) {
        for _ in 0..frames {
            self.rotors.iter_mut().for_each(Rotor::tick);
        }
    }

    /// What the rotors make of the sound where they are now, `at` frames after the last point of
    /// the grid.
    fn geometry(&self, at: usize) -> Shape {
        let [front, behind, ..] = self.k;
        let late = self.sr / SOUND;
        let (far, half) = (f64::from(self.distance.at(at)), f64::from(self.half.at(at)));
        let walls = self.walls.at(at);
        let [horn_level, drum_level] = [self.levels[0].at(at), self.levels[1].at(at)];
        let (sin, cos) = (TAU * self.rotors[0].place).sin_cos();
        // The drum turns the other way.
        let (drum_sin, drum_cos) = (-TAU * self.rotors[1].place).sin_cos();
        let (mic_sin, mic_cos) = half.sin_cos();
        let away = |radius: f64, facing: f64| (far * far + radius * radius - 2.0 * far * radius * facing).max(1e-4).sqrt();
        let mut out = Shape::default();
        for side in 0..2 {
            let mic_sin = if side == 0 { -mic_sin } else { mic_sin };
            // The cosine of the angle between the opening and the microphone, and the sine.
            let facing = cos * mic_cos + sin * mic_sin;
            let aside = sin * mic_cos - cos * mic_sin;
            let mut horn = |way: usize, facing: f64, behind_by: f64, level: f32| {
                let metres = away(HORN, facing);
                let turned = 0.5 + 0.5 * facing as f32;
                let near = (far / metres) as f32;
                let way = side * EACH + way;
                out.late[way] = (2.0 + (metres - far + HORN) * late + behind_by * self.sr) as f32;
                out.loud[way] = 1.05 * horn_level * (0.3 + 0.7 * turned) * near.min(2.0) * level;
                out.warm[way] = behind + (front - behind) * turned * turned;
            };
            horn(0, facing, 0.0, 1.0);
            for (n, ((_, behind_by, level), (s, c))) in WALLS.iter().zip(&self.turns).enumerate() {
                // The same horn from another side.
                horn(1 + n, facing * c - aside * s, *behind_by, level * walls);
            }
            let facing = drum_cos * mic_cos + drum_sin * mic_sin;
            let turned = 0.5 + 0.5 * facing as f32;
            let way = side * EACH + DRUMS;
            let level = drum_level * (0.62 + 0.5 * turned);
            out.late[way] = (2.0 + (away(DRUM, facing) - far + DRUM) * late) as f32;
            // The deepest go round the scoop as if it were not there.
            out.loud[way] = level * (0.35 + 0.65 * turned);
            out.warm[way] = level * 0.65 * (1.0 - turned);
        }
        out
    }

    /// `at`: frames since the last point of the grid.
    pub fn process(&mut self, x: &[f32], l: &mut [f32], r: &mut [f32], at: usize) {
        if self.present.at(0) <= 0.0 && self.present.now() <= 0.0 {
            // The rotors turn all the same. (At the end of a piece they have always gone all of it.)
            let pieces = |at: usize| at.div_ceil(PIECE);
            self.skip((pieces(at + x.len()) - pieces(at)) * PIECE);
            l.copy_from_slice(x);
            r.copy_from_slice(x);
            return;
        }
        let [_, _, scoop, deepest] = self.k;
        for (i, x) in x.iter().enumerate() {
            let at = at + i;
            let within = at % PIECE;
            if within == 0 {
                self.shape = if at == 0 { self.geometry(0) } else { self.ahead };
                self.skip(PIECE);
                self.ahead = self.geometry(at + PIECE);
                self.step = self.shape.step_to(&self.ahead);
            }
            let present = self.present.at(at);
            // Low minus high: the two add up flat again.
            let bands = self.split.0.tick(&self.split.1, *x);
            let throat = self.peak.0.tick(&self.peak.1, -bands.high);
            let horn = -bands.high + 0.45 * throat.band_unity();
            self.lines[0].push(self.rolloff.0.tick(&self.rolloff.1, horn).low);
            let deep = self.deep.low(deepest, bands.low);
            self.lines[1].push(bands.low - deep);

            let deep = deep * self.levels[1].at(at);
            let mut out = [deep; 2];
            for (side, out) in out.iter_mut().enumerate() {
                let here = |of: &[f32; WAYS], step: &[f32; WAYS], way: usize| of[way] + step[way] * within as f32;
                for way in side * EACH..(side + 1) * EACH {
                    let late = here(&self.shape.late, &self.step.late, way);
                    let loud = here(&self.shape.loud, &self.step.loud, way);
                    let warm = here(&self.shape.warm, &self.step.warm, way);
                    if way % EACH == DRUMS {
                        let sound = self.lines[1].read_cubic(f64::from(late));
                        *out += sound * loud + self.dull[way].low(scoop, sound) * warm;
                    } else {
                        let sound = self.lines[0].read_cubic(f64::from(late));
                        *out += self.dull[way].low(warm, sound) * loud;
                    }
                }
            }
            l[i] = x + (out[0] - x) * present;
            r[i] = x + (out[1] - x) * present;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const USUAL: Settings = Settings {
        on: true, speed: 1, slow: [48.0, 40.0], fast: [400.0, 342.0], inertia: 1.0, crossover: 800.0, balance: 0.0, distance: 0.6, spread: 110.0,
    };

    fn turn(r: &mut Rotary, s: Settings, seconds: f64) {
        for _ in 0..(seconds * 48_000.0) as usize / GRID {
            r.steer(s);
            r.skip(GRID);
        }
    }

    fn rpm(r: &Rotary) -> [f64; 2] {
        r.rotors().map(|r| r.speed * 48_000.0 * 60.0)
    }

    #[test]
    fn the_rotors_turn_at_their_speeds_and_each_takes_its_own_time_between_them() {
        let mut r = Rotary::new(48_000.0);
        turn(&mut r, USUAL, 0.1);
        let [horn, drum] = rpm(&r);
        assert!((horn - 48.0).abs() < 0.1 && (drum - 40.0).abs() < 0.1);
        let fast = Settings { speed: 2, ..USUAL };
        // Seconds until nine tenths of the way are done.
        let mut until = |s: Settings, from: [f64; 2], to: [f64; 2]| {
            let mut times = [0.0f64; 2];
            for step in 1..200 {
                turn(&mut r, s, 0.05);
                for i in 0..2 {
                    if times[i] == 0.0 && (rpm(&r)[i] - from[i]) / (to[i] - from[i]) >= 0.9 {
                        times[i] = 0.05 * f64::from(step);
                    }
                }
            }
            (times, rpm(&r))
        };
        let (up, there) = until(fast, [48.0, 40.0], [400.0, 342.0]);
        assert!((up[0] - UP[0]).abs() < 0.1 && (up[1] - UP[1]).abs() < 0.15, "{up:?}");
        assert!((there[0] - 400.0).abs() < 1.0 && (there[1] - 342.0).abs() < 4.0, "{there:?}");
        let (down, _) = until(USUAL, [400.0, 342.0], [48.0, 40.0]);
        assert!((down[0] - DOWN[0]).abs() < 0.1 && (down[1] - DOWN[1]).abs() < 0.15, "{down:?}");
    }

    /// Plays a tone through it and gives the left side after a second.
    fn heard(s: Settings, hz: f64) -> [Vec<f32>; 2] {
        let mut r = Rotary::new(48_000.0);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let mut n = 0;
        for _ in 0..4 * 48_000 / GRID {
            r.steer(s);
            let x: [f32; GRID] = std::array::from_fn(|i| 0.5 * (TAU * hz * (n + i) as f64 / 48_000.0).sin() as f32);
            n += GRID;
            let (mut a, mut b) = ([0.0; GRID], [0.0; GRID]);
            r.process(&x, &mut a, &mut b, 0);
            left.extend(a);
            right.extend(b);
        }
        [left.split_off(48_000), right.split_off(48_000)]
    }

    #[test]
    fn the_loudness_goes_round_with_the_horn_and_less_from_far_away() {
        let swing = |s: Settings, hz: f64| {
            let x = &heard(s, hz)[0];
            let levels: Vec<f32> = x.chunks(480).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / 480.0).sqrt()).collect();
            let (low, high) = levels.iter().fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
            // How often it crosses its middle upwards, in a second.
            let middle = 0.5 * (low + high);
            (20.0 * (high / low).log10(), levels.windows(2).filter(|w| w[0] < middle && w[1] >= middle).count() as f64 / 3.0)
        };
        let (near, _) = swing(Settings { speed: 2, distance: 0.3, ..USUAL }, 3000.0);
        let (far, _) = swing(Settings { speed: 2, distance: 3.0, ..USUAL }, 3000.0);
        assert!(near > far + 2.0 && far > 2.0, "near {near} dB, far {far} dB");
        // The drum alone.
        let (drum, rate) = swing(Settings { speed: 2, balance: -1.0, ..USUAL }, 300.0);
        assert!((2.0..14.0).contains(&drum), "drum {drum} dB");
        assert!((rate - 5.7).abs() < 0.8, "the drum comes round {rate} times a second");
        assert!(swing(Settings { speed: 0, ..USUAL }, 3000.0).0 < 0.2, "braked it stands still");
    }

    #[test]
    fn what_comes_towards_a_microphone_sounds_higher_by_the_speed_of_the_rotor() {
        let mut r = Rotary::new(48_000.0);
        r.steer(Settings { speed: 2, distance: 3.0, ..USUAL });
        let turns = [400.0, 342.0].map(|rpm| rpm / 60.0 / 48_000.0);
        for (rotor, way, radius) in [(0, 0, HORN), (1, DRUMS, DRUM)] {
            // How late each side hears it, a frame apart, for a whole turn.
            let frames = (1.0 / turns[rotor]) as usize;
            let late: Vec<[f32; 2]> = (0..=frames)
                .map(|i| {
                    r.rotors[rotor].place = i as f64 * turns[rotor];
                    let shape = r.geometry(0);
                    [shape.late[way], shape.late[EACH + way]]
                })
                .collect();
            let nearest = |side: usize| (0..frames).min_by(|a, b| late[*a][side].total_cmp(&late[*b][side])).unwrap() as f64 / frames as f64;
            for side in 0..2 {
                // Over a few frames, for the lateness is not a double.
                let steepest = late.windows(65).fold(0.0f32, |m, w| m.max((w[0][side] - w[64][side]) / 64.0));
                let cents = 1200.0 * (1.0 + f64::from(steepest)).log2();
                let expected = 1200.0 * (1.0 + TAU * turns[rotor] * 48_000.0 * radius / SOUND).log2();
                assert!((cents / expected - 1.0).abs() < 0.03, "rotor {rotor}: {cents} cents for {expected}");
            }
            // The microphones stand 55 degrees to each side; the horn passes the right one first, the drum the left.
            let (left, right) = (nearest(0), nearest(1));
            let (first, last) = if rotor == 0 { (right, left) } else { (left, right) };
            assert!((first - 55.0 / 360.0).abs() < 0.01 && (last - 305.0 / 360.0).abs() < 0.01, "rotor {rotor}: {left} {right}");
        }
    }

    #[test]
    fn switched_off_it_is_a_wire() {
        let [l, r] = heard(Settings { on: false, ..USUAL }, 1000.0);
        assert_eq!(l, r);
        assert!((l.iter().fold(0.0f32, |m, v| m.max(*v)) - 0.5).abs() < 1e-4);
    }
}
