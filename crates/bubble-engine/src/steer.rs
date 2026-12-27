//! What the engine works out at every point of the grid: the knobs, the speeds of the wheels and of
//! the oscillators, the leakage, and how much the keys load the busbars.

use crate::combo::{self, OFF, TONES, TOP};
use crate::engine::Engine;
use crate::glide::from_db;
use crate::params::{self as p, BARS, TABS};
use crate::wheels::{self, WHEELS};
use crate::{preamp, rotary, GRID};
use dsp_kit::smooth::coef;

/// A drawbar all the way out, on the way to the valves.
const GAIN: f32 = 0.105;
/// The combo beside it.
const COMBO_GAIN: f32 = 0.15;
/// What is left between the valves and full scale, for many keys and a loud speaker.
const HEADROOM: f32 = 0.55;
/// The power (one drawbar all the way out is 1) that the busbars never quite carry: near it the
/// keys rob each other. The spikes of the combo's reeds need more room than the round wheels.
const ROBBING: [f32; 2] = [15.0, 6.0];
/// Percussion against one drawbar, normal and soft, and what normal takes off the drawbars.
const STRUCK: [f32; 2] = [1.5, 0.75];
const PUSHED_BACK: f32 = 0.71;
/// Seconds in which the percussion falls to a tenth, slow and fast.
pub(crate) const RINGS: [f64; 2] = [1.0, 0.28];
/// Contacts: seconds of their rise with the click all the way down and up.
const RISE: [f64; 2] = [0.003, 0.000_03];

impl Engine {
    /// Reads the parameters if they changed. `jump`: nothing sounds that would have to glide.
    pub(crate) fn read_values(&mut self, jump: bool) {
        if self.seen == Some(self.values) {
            return;
        }
        self.seen = Some(self.values);
        self.v = self.values;
        p::sanitize(&mut self.v);
        let (v, sr) = (&self.v, self.sr);
        let on = |i: usize| v[i] >= 0.5;
        let click = f64::from(v[p::CLICK]);
        let step = |ms: f32| 1.0 / (f64::from(ms) * 0.001 * sr);
        let fall = |to: f64, seconds: f64| to.powf(1.0 / (seconds * sr)) as f32;
        let t = &mut self.touch;
        t.sr = sr as f32;
        t.click = v[p::CLICK];
        t.contact = coef(RISE[0] * (RISE[1] / RISE[0]).powf(click), sr) as f32;
        t.attacks = v[p::ATTACK] > 1.01;
        t.attack = step(v[p::ATTACK].max(2.0)) as f32;
        // Decay and release: to a tenth in the time on the knob.
        t.decay = 1.0 - fall(0.1, f64::from(v[p::DECAY]) * 0.001);
        t.sustain = v[p::SUSTAIN];
        t.releases = v[p::RELEASE] > 5.05;
        t.release = fall(0.1, f64::from(v[p::RELEASE]) * 0.001);
        t.velocity = v[p::VELOCITY];
        t.every = on(p::PERC_EVERY);
        t.third = on(p::PERC_HARMONIC);
        t.percussion = fall(0.1, RINGS[usize::from(on(p::PERC_DECAY))]);
        let combo = on(p::MODEL);
        if jump {
            self.tones.combo = combo;
            self.gate.jump(1.0);
            let (levels, others) = self.targets();
            self.levels.iter_mut().zip(levels).for_each(|(g, to)| g.jump(to));
            self.reed.jump(others[0]);
            self.struck.jump(others[1]);
            self.volume.jump(others[2]);
            self.pitch.jump(others[3]);
            self.loading.jump(GAIN);
            self.leaks.iter_mut().for_each(|g| g.jump(0.0));
        }
    }

    /// Where the levels go; and reed, percussion, volume and pitch.
    fn targets(&self) -> ([f32; BARS], [f32; 4]) {
        let v = &self.v;
        let struck = !self.tones.combo && v[p::PERC_ON] >= 0.5;
        let soft = v[p::PERC_VOLUME] >= 0.5;
        let mut levels = [0.0; BARS];
        if self.tones.combo {
            for (level, step) in levels.iter_mut().zip(&v[p::TAB_16..p::TAB_16 + TABS]) {
                *level = wheels::bar_level(*step);
            }
        } else {
            let pushed = if struck && !soft { PUSHED_BACK } else { 1.0 };
            for (level, step) in levels.iter_mut().zip(&v[p::BAR_16..p::BAR_16 + BARS]) {
                *level = wheels::bar_level(*step) * pushed;
            }
            if struck {
                levels[BARS - 1] = 0.0;
            }
        }
        let percussion = if struck { STRUCK[usize::from(soft)] * v[p::PERC_AMOUNT] } else { 0.0 };
        let volume = if v[p::VOLUME] <= -59.9 { 0.0 } else { HEADROOM * from_db(v[p::VOLUME]) };
        (levels, [v[p::REED], percussion, volume, v[p::TUNE] + self.bend * v[p::BEND]])
    }

    pub(crate) fn steer(&mut self) {
        let first = self.seen.is_none();
        self.read_values(first);
        // Where the tones are now, at the speeds they had.
        for (base, speed) in self.tones.base.iter_mut().zip(&self.tones.speed) {
            *base = base.wrapping_add(speed.wrapping_mul(GRID as u32));
        }
        for (master, speed) in self.masters.iter_mut().zip(&self.master_speed) {
            *master = master.wrapping_add(speed.wrapping_mul(GRID as u64));
        }
        let combo = self.v[p::MODEL] >= 0.5;
        self.gate.steer(if combo == self.tones.combo { 1.0 } else { 0.0 });
        if combo != self.tones.combo && (self.gate.now() < 1e-3 || self.asleep) {
            self.tones.combo = combo;
            self.tuned = None;
            self.leaks.iter_mut().for_each(|g| g.jump(0.0));
            let tones = &self.tones;
            self.keys.iter_mut().enumerate().filter(|(_, k)| k.sounding).for_each(|(i, k)| k.rewire(i as u8, tones));
        }
        let (levels, [reed, struck, volume, pitch]) = self.targets();
        self.levels.iter_mut().zip(levels).for_each(|(g, to)| g.steer(to));
        self.reed.steer(reed);
        self.struck.steer(struck);
        self.volume.steer(volume);
        self.pitch.steer(pitch);
        if self.tones.combo {
            self.tune_combo();
        } else {
            self.tune_wheels();
        }
        self.load();
        let v = &self.v;
        self.scanner.steer(if self.tones.combo { 0.0 } else { v[p::VIBRATO] });
        self.preamp.steer(preamp::Settings {
            on: v[p::DRIVE_ON] >= 0.5,
            drive: v[p::DRIVE],
            tone: v[p::TONE],
            swell: v[p::SWELL],
            low_cut: v[p::LOW_CUT],
            high_cut: v[p::HIGH_CUT],
        });
        self.rotary.steer(rotary::Settings {
            on: v[p::ROTARY_ON] >= 0.5,
            speed: v[p::ROTARY_SPEED] as usize,
            slow: [v[p::HORN_SLOW], v[p::DRUM_SLOW]],
            fast: [v[p::HORN_FAST], v[p::DRUM_FAST]],
            inertia: v[p::INERTIA],
            crossover: v[p::CROSSOVER],
            balance: v[p::BALANCE],
            distance: v[p::DISTANCE],
            spread: v[p::SPREAD],
        });
        self.doze();
    }

    /// The wheels all hang on one motor.
    fn tune_wheels(&mut self) {
        let pitch = self.pitch.now();
        if self.tuned == Some(pitch) {
            return;
        }
        self.tuned = Some(pitch);
        let turn = (f64::from(pitch) / 12.0).exp2() / self.sr * 4_294_967_296.0;
        for (wheel, speed) in self.tones.speed.iter_mut().enumerate().take(WHEELS) {
            // Bent past half the sample rate a wheel would fold back; it stands still instead.
            let wanted = wheels::frequency(wheel) * turn;
            *speed = if wanted < 0.48 * 4_294_967_296.0 { wanted as u32 } else { 0 };
        }
    }

    /// Twelve oscillators, each a little off, and all shaken together; the rest is divided.
    fn tune_combo(&mut self) {
        let v = &self.v;
        let seconds = GRID as f64 / self.sr;
        self.shake = (self.shake + f64::from(v[p::COMBO_RATE]) * seconds).fract();
        let depth = if v[p::COMBO_VIB] >= 0.5 { f64::from(v[p::COMBO_DEPTH]) } else { 0.0 };
        let shaken = depth * (std::f64::consts::TAU * self.shake).sin();
        let pitch = f64::from(self.pitch.now());
        let drift = f64::from(v[p::COMBO_DRIFT]);
        for (note, speed) in self.master_speed.iter_mut().enumerate() {
            let slow = &mut self.wander[note];
            *slow = (*slow + seconds * (0.05 + 0.011 * note as f64)).fract();
            let cents = shaken + drift * (OFF[note] + 1.6 * (std::f64::consts::TAU * *slow).sin());
            let wanted = combo::frequency(TOP + note) * ((pitch + 0.01 * cents) / 12.0).exp2() / self.sr;
            *speed = (wanted.min(64.0) * 4_294_967_296.0) as u64;
        }
        for tone in 0..TONES {
            let (note, halved) = (tone % 12, (TONES - 1 - tone) / 12);
            self.tones.base[tone] = (self.masters[note] >> halved) as u32;
            let speed = self.master_speed[note] >> halved;
            self.tones.speed[tone] = if speed < (0.48 * 4_294_967_296.0) as u64 { speed as u32 } else { 0 };
        }
        if self.tuned != Some(pitch as f32) {
            self.tuned = Some(pitch as f32);
            let ratio = (pitch / 12.0).exp2();
            for (tone, group) in self.tones.group.iter_mut().enumerate() {
                *group = combo::group_of(combo::frequency(tone) * ratio) as u8;
            }
        }
    }

    /// Keys, leakage, and the busbars under the load of many keys.
    fn load(&mut self) {
        let leak = if self.tones.combo { 0.0 } else { self.v[p::LEAK] };
        self.leaking.fill(0.0);
        self.carried.fill(0.0);
        for key in self.keys.iter_mut().filter(|k| k.sounding) {
            key.steer(&self.tones);
            let (leaking, carried) = (&mut self.leaking, &mut self.carried);
            key.load(&self.levels, |tone, level| {
                carried[tone] += level;
                if leak > 0.0 {
                    for (wheel, part) in wheels::neighbours(tone) {
                        leaking[wheel] += level * part * leak;
                    }
                }
            });
        }
        for (glide, to) in self.leaks.iter_mut().zip(&self.leaking) {
            glide.steer(*to);
        }
        let (gain, most) = if self.tones.combo { (COMBO_GAIN, ROBBING[1]) } else { (GAIN, ROBBING[0]) };
        // Keys on the same tone add up in step, so it is the tones that count and not the keys.
        let power: f32 = self.carried.iter().map(|level| level * level).sum();
        self.loading.steer(gain / (1.0 + (power / most).powi(2)).sqrt().sqrt());
    }
}
