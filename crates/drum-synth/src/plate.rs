//! A cymbal's modes: a dense field of inharmonic partials at pseudo-random frequencies.
//!
//! A thin plate has about as many modes in every hertz, so per octave their number doubles as
//! the frequency doubles: a cymbal is sparse and tonal at the bottom and a thicket at the top.
//! The field here draws its frequencies from a seed (the same seed, the same cymbal) with a
//! density that rises with frequency, spreads them evenly so none clump, gives each a random
//! level and sign, and lets the higher ones die faster.

use crate::dsp::{decay_factor, noise_scale, Modes, Rng, BLOCK, SILENCE};
use dsp_kit::filter::{Svf, SvfCoefs};
use std::f64::consts::PI;

/// How a field of modes is laid out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Field {
    pub count: usize,
    /// Lowest and highest mode, Hz.
    pub low: f64,
    pub high: f64,
    /// Density: 1 = as many modes per hertz everywhere (a flat plate), towards 0 = as many per
    /// octave.
    pub density: f64,
    /// T60 of a mode at `t60_hz`; others ring for `t60 * (t60_hz / f)^t60_slope`, capped.
    pub t60: f64,
    pub t60_hz: f64,
    pub t60_slope: f64,
    pub t60_max: f64,
}

/// A mode of a field as it is laid out, before levels are chosen.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Partial {
    pub hz: f64,
    pub t60: f64,
    /// Random level around 1 (Rayleigh-like) and a random sign.
    pub level: f32,
    /// A second, independent random level, for the feed input.
    pub feed_level: f32,
}

/// Lays out the field. The same `rng` state gives the same cymbal.
pub(crate) fn partials<'a>(field: &Field, rng: &'a mut Rng) -> impl Iterator<Item = Partial> + 'a {
    let f = *field;
    let p = f.density.clamp(0.05, 1.0);
    let (lo, hi) = (f.low.powf(p), f.high.powf(p));
    (0..f.count).map(move |k| {
        let u = (k as f64 + f64::from(rng.unit())) / f.count as f64;
        let hz = (lo + u * (hi - lo)).powf(1.0 / p);
        let spread = 0.75 + 0.5 * f64::from(rng.unit());
        let t60 = (f.t60 * (f.t60_hz / hz).powf(f.t60_slope) * spread).min(f.t60_max);
        let sign = if rng.next() & 1 == 0 { 1.0 } else { -1.0 };
        Partial { hz, t60, level: sign * rayleigh(rng), feed_level: rayleigh(rng) }
    })
}

/// Random amplitude with a Rayleigh distribution, mean 1: what a sum of many random-phase
/// contributions gives.
fn rayleigh(rng: &mut Rng) -> f32 {
    let u = rng.unit().max(1e-6);
    ((-2.0 * u.ln()).sqrt() / 1.2533).min(2.5)
}

/// A band-shaped level: rises `rise` dB per octave up to `peak` Hz, falls `fall` dB per octave
/// above it.
pub(crate) fn band_level(hz: f64, peak: f64, rise: f64, fall: f64) -> f32 {
    let octaves = (hz / peak).log2();
    let db = if octaves < 0.0 { rise * octaves } else { -fall * octaves };
    10f64.powf(db / 20.0) as f32
}

/// Level that makes up for how few modes there are per octave low down, so that levels set by
/// [`band_level`] describe the energy per octave rather than per mode: the number of modes in an
/// octave grows as f^density.
pub(crate) fn sparse_boost(hz: f64, reference: f64, density: f64) -> f32 {
    (hz / reference).powf(-0.5 * density.clamp(0.05, 1.0)) as f32
}

/// Adds every partial with the given strike and feed levels.
pub(crate) fn add(
    modes: &mut Modes,
    partial: &Partial,
    strike: f32,
    feed: f32,
    sample_rate: f64,
) {
    modes.add(partial.hz, partial.t60, strike * partial.level, feed * partial.feed_level, sample_rate);
}

/// Level of a band of the [`Wash`] centred at `hz` for a spectrum shaped as by [`band_level`]:
/// the bands get wider with frequency, so per octave they need less.
pub(crate) fn wash_level(hz: f64, peak: f64, rise: f64, fall: f64) -> f32 {
    band_level(hz, peak, rise, fall) * (peak / hz).sqrt() as f32
}

/// Bands of the [`Wash`].
pub(crate) const WASH_BANDS: usize = 12;
/// Q of every band: half-octave bands overlapping a little, so that together they are smooth.
const WASH_Q: f64 = 1.6;

/// Centre of each band of the [`Wash`], Hz: half-octave steps from 350 Hz to 16 kHz.
pub(crate) fn wash_centre(k: usize) -> f64 {
    350.0 * 2f64.powf(0.5 * k as f64) * if k + 1 == WASH_BANDS { 0.97 } else { 1.0 }
}

/// How one band of a [`Wash`] moves: a hit that dies fast, a ring that dies slowly, and a bloom
/// that dies sooner than the ring. Ring and bloom swell up together, smoothly from nothing, over
/// about `swell` seconds (at once if 0) as they die. Levels are amplitudes, times are T60s.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WashBand {
    pub hit: f32,
    pub hit_t60: f64,
    pub ring: f32,
    pub ring_t60: f64,
    pub bloom: f32,
    pub bloom_t60: f64,
    pub swell: f64,
}

/// The continuum under a cymbal's modes: noise through a bank of half-octave band-passes, each
/// with its own envelope, so the time and frequency shape of the wash is set directly band by
/// band. A real cymbal has so many modes, so close together and so damped, that above the few
/// strongest they are a noise; a bank of resonators cannot be that, this can.
///
/// Envelopes move once per control block and glide sample by sample in between, counted from
/// the start of the hit, so the output does not depend on how frames are split into blocks.
pub(crate) struct Wash {
    filters: [Svf; WASH_BANDS],
    coefs: [SvfCoefs; WASH_BANDS],
    /// Per band: the three parts now, what each loses per control block, the swell (0 to 1) and
    /// what is left of its rise per block, the gain now and its step per frame.
    hit: [f32; WASH_BANDS],
    hit_fall: [f32; WASH_BANDS],
    ring: [f32; WASH_BANDS],
    ring_fall: [f32; WASH_BANDS],
    bloom: [f32; WASH_BANDS],
    bloom_fall: [f32; WASH_BANDS],
    swell: [f32; WASH_BANDS],
    swell_in: [f32; WASH_BANDS],
    swell_rise: [f32; WASH_BANDS],
    gain: [f32; WASH_BANDS],
    step: [f32; WASH_BANDS],
    /// RMS of each band's filter output for unit-gain noise, for the level bound.
    spread: [f32; WASH_BANDS],
    /// Share of crackle (sparse random clicks, plates touching) in the noise, and the chance of a
    /// click per frame and its size.
    crackle: f32,
    crackle_chance: f32,
    crackle_amp: f32,
    noise_gain: f32,
    sample_rate: f64,
    /// Control blocks left before the wash starts.
    wait: u32,
    /// Its own noise, so the draws do not depend on how frames are split into blocks.
    rng: Rng,
}

impl Wash {
    /// A silent wash with its noise drawn from `seed`; set its bands with [`Wash::set`].
    pub fn new(sample_rate: f64, seed: u32) -> Self {
        let centre = |k: usize| wash_centre(k).min(0.45 * sample_rate);
        let coefs = std::array::from_fn(|k| SvfCoefs::new(centre(k), WASH_Q, sample_rate));
        // A band-pass of unit peak gain passes white noise (variance 1/3, as drawn) over a
        // noise bandwidth of π/2 times its own.
        let spread = std::array::from_fn(|k| (PI / 3.0 * centre(k) / (WASH_Q * sample_rate)).sqrt() as f32);
        let crackle_chance = (900.0 / sample_rate) as f32;
        Self {
            filters: [Svf::default(); WASH_BANDS],
            coefs,
            hit: [0.0; WASH_BANDS],
            hit_fall: [0.0; WASH_BANDS],
            ring: [0.0; WASH_BANDS],
            ring_fall: [0.0; WASH_BANDS],
            bloom: [0.0; WASH_BANDS],
            bloom_fall: [0.0; WASH_BANDS],
            swell: [1.0; WASH_BANDS],
            swell_in: [1.0; WASH_BANDS],
            swell_rise: [0.0; WASH_BANDS],
            gain: [0.0; WASH_BANDS],
            step: [0.0; WASH_BANDS],
            spread,
            crackle: 0.0,
            crackle_chance,
            crackle_amp: 1.0 / (3.0 * crackle_chance).sqrt(),
            noise_gain: noise_scale(sample_rate),
            sample_rate,
            wait: 0,
            rng: Rng::new(seed),
        }
    }

    pub fn set(&mut self, k: usize, band: &WashBand) {
        let per_block = |t60: f64| decay_factor(t60.max(1e-3), self.sample_rate).powi(BLOCK as i32);
        self.hit[k] = band.hit.max(0.0);
        self.hit_fall[k] = per_block(band.hit_t60);
        self.ring[k] = band.ring.max(0.0);
        self.ring_fall[k] = per_block(band.ring_t60);
        self.bloom[k] = band.bloom.max(0.0);
        self.bloom_fall[k] = per_block(band.bloom_t60);
        // The swell rises as 1 - (1 + t/τ)·e^(-t/τ): from nothing, slowly at first, 90 % of
        // the way after `swell`.
        let swell = band.swell.max(0.0);
        self.swell[k] = if swell > 0.0 { 0.0 } else { 1.0 };
        self.swell_in[k] = self.swell[k];
        self.swell_rise[k] = if swell > 0.0 { (-3.9 * BLOCK as f64 / (swell * self.sample_rate)).exp() as f32 } else { 0.0 };
        self.gain[k] = if self.wait > 0 { 0.0 } else { self.hit[k] + (self.ring[k] + self.bloom[k]) * self.swell[k] };
    }

    /// Holds the whole wash silent for `seconds` (to the control block) before it starts.
    pub fn delay(&mut self, seconds: f64) {
        self.wait = (seconds.max(0.0) * self.sample_rate / BLOCK as f64).round() as u32;
        if self.wait > 0 {
            self.gain = [0.0; WASH_BANDS];
        }
    }

    /// Share (0 to 1) of crackle in the noise: the rattle of plates against each other.
    pub fn set_crackle(&mut self, share: f32) {
        self.crackle = share.clamp(0.0, 1.0);
    }

    /// Moves every envelope on by one control block; returns a bound of the level to come (four
    /// times the RMS: noise has no hard peak).
    pub fn control(&mut self) -> f32 {
        let mut power = 0.0;
        if self.wait > 0 {
            self.wait -= 1;
            for k in 0..WASH_BANDS {
                power += ((self.hit[k] + self.ring[k] + self.bloom[k]) * self.spread[k]).powi(2);
            }
            return 4.0 * power.sqrt() * self.noise_gain;
        }
        for k in 0..WASH_BANDS {
            self.filters[k].flush();
            self.hit[k] *= self.hit_fall[k];
            self.ring[k] *= self.ring_fall[k];
            self.bloom[k] *= self.bloom_fall[k];
            let rise = 1.0 - self.swell_rise[k];
            self.swell_in[k] += (1.0 - self.swell_in[k]) * rise;
            self.swell[k] += (self.swell_in[k] - self.swell[k]) * rise;
            for part in [&mut self.hit[k], &mut self.ring[k], &mut self.bloom[k]] {
                if *part < SILENCE * 1e-3 {
                    *part = 0.0;
                }
            }
            let target = self.hit[k] + (self.ring[k] + self.bloom[k]) * self.swell[k];
            self.step[k] = (target - self.gain[k]) / BLOCK as f32;
            // The swell is never above 1 and every part only dies away.
            power += (self.gain[k].max(self.hit[k] + self.ring[k] + self.bloom[k]) * self.spread[k]).powi(2);
        }
        4.0 * power.sqrt() * self.noise_gain
    }

    /// Adds the next `out.len()` frames (at most the rest of the control block).
    pub fn run(&mut self, out: &mut [f32]) {
        let g = self.noise_gain;
        let rng = &mut self.rng;
        for o in out.iter_mut() {
            let white = rng.noise();
            let x = if self.crackle > 0.0 {
                let click = if rng.unit() < self.crackle_chance { self.crackle_amp * rng.noise().signum() } else { 0.0 };
                white + self.crackle * (click - white)
            } else {
                white
            } * g;
            let mut sum = 0.0;
            for k in 0..WASH_BANDS {
                self.gain[k] += self.step[k];
                sum += self.filters[k].tick(&self.coefs[k], x).band_unity() * self.gain[k];
            }
            *o += sum;
        }
    }
}
