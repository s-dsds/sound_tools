//! One voice: a layer playing one note.
//!
//! ```text
//! sample ─ loops · stretch · pitch ─ × gain ─ clipper · drive ─ filter ─ × envelopes ─ × level · pan ─▶ output
//! ```
//!
//! Envelopes, pitch and filter are worked out every [`TICK`] frames counted from the note's start, and
//! at any frame where something was done to the voice; between those points levels and speed go in
//! straight lines. So what a voice plays does not depend on how the host cuts its blocks.

use crate::envelope::{Adsr, AdsrState, Envelopes, Unit};
use crate::filter::{Filter, FilterKind, VoiceFilter};
use crate::instrument::{Clip, Instrument, Layer, MAX_GAIN, MIN_GAIN, MIN_LEVEL};
use crate::params::Controls;
use crate::playhead::{Cycles, Player, Track};
use crate::reader::Reader;
use crate::shaper::{Shape, Shaper, LATENCY};
use sample_kit::SampleData;
use std::sync::Arc;

/// Frames between two looks at the envelopes.
pub const TICK: usize = 16;
/// Time constant with which levels follow what the host does to them.
const FOLLOW: f64 = 0.001;
/// The same for the cutoff, the resonance and the drive.
const FOLLOW_FILTER: f64 = 0.004;
/// Fade of a voice that is cut, stolen or choked.
pub const CUT_TIME: f64 = 0.003;
/// Fade after "Fade" on an instrument that has no fade-out.
const PLAIN_FADE: f64 = 0.25;
/// Longest a filter may ring on after the sample is over.
const RING: f64 = 1.0;
/// Quieter than this, a ringing filter is over.
const SILENT: f32 = 1e-5;

/// An instrument with the sound of its layers: what the engine plays.
#[derive(Clone, Default)]
pub struct Program {
    pub instrument: Instrument,
    /// By layer; None while a file is loading or cannot be read.
    pub samples: Vec<Option<Arc<SampleData>>>,
}

impl Program {
    pub fn new(instrument: Instrument, samples: Vec<Option<Arc<SampleData>>>) -> Self {
        Self { instrument, samples }
    }

    /// Layer `i` and its sound, if it has any.
    pub fn layer(&self, i: usize) -> Option<(&Layer, &Arc<SampleData>)> {
        let layer = self.instrument.layers.get(i)?;
        let data = self.samples.get(i)?.as_ref().filter(|d| d.frames() > 0)?;
        Some((layer, data))
    }
}

/// Which note a voice plays, as the host names it. -1 is "not said".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub key: u8,
    pub channel: i16,
    pub id: i32,
}

/// What a host does to a note that sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Expression {
    /// A factor, 0 to 4.
    Volume(f32),
    /// -1 to 1.
    Pan(f32),
    /// Semitones.
    Tuning(f32),
}

/// What is the same for every voice.
#[derive(Clone, Copy)]
pub(crate) struct Context<'a> {
    pub controls: &'a Controls,
    pub sample_rate: f64,
    pub bpm: f64,
    /// Semitones of the pitch wheel.
    pub bend: f32,
}

/// Where the envelopes are.
#[derive(Clone, Copy, Debug)]
struct Clock {
    held: bool,
    seconds: f64,
    volume: f64,
    pan: f64,
    pitch: f64,
    filter: f64,
    adsr: AdsrState,
    /// Keys the pitch is still away from where it slides to, and how many it gets closer in a second.
    glide: f64,
    glide_rate: f64,
}

impl Clock {
    fn advance(&mut self, frames: usize, envelopes: &Envelopes, adsr: &Adsr, cx: &Context) {
        if frames == 0 {
            return;
        }
        let seconds = frames as f64 / cx.sample_rate;
        self.seconds += seconds;
        for (time, e) in [
            (&mut self.volume, &envelopes.volume),
            (&mut self.pan, &envelopes.pan),
            (&mut self.pitch, &envelopes.pitch),
            (&mut self.filter, &envelopes.filter),
        ] {
            if e.is_on() {
                *time = e.advance(*time, in_unit(seconds, e.unit, cx.bpm), self.held);
            }
        }
        self.adsr.advance(adsr, seconds);
        let step = self.glide_rate * seconds;
        self.glide = if self.glide.abs() <= step { 0.0 } else { self.glide - step * self.glide.signum() };
    }

    /// The gain of the volume envelopes.
    fn level(&self, envelopes: &Envelopes) -> f64 {
        let own = if envelopes.volume.is_on() { envelopes.volume.value(self.volume) } else { 1.0 };
        own * self.adsr.level
    }
}

fn in_unit(seconds: f64, unit: Unit, bpm: f64) -> f64 {
    match unit {
        Unit::Seconds => seconds,
        Unit::Beats => seconds * bpm / 60.0,
    }
}

fn gain_of(db: f32, silence: f32) -> f32 {
    if db <= silence {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

pub(crate) struct Voice {
    pub active: bool,
    pub note: Note,
    pub layer: usize,
    slice: Option<usize>,
    /// Counts notes: voices of one note have the same number.
    pub stamp: u64,
    /// Its key is down, whatever the voice makes of that.
    pub key_down: bool,
    /// A newer note took its place: messages that only name a key are no longer meant for it.
    pub displaced: bool,
    /// It is being cut, choked or stolen.
    pub leaving: bool,
    pub peak: f32,
    program: Option<Arc<Program>>,
    player: Option<Player>,
    stereo: bool,
    velocity: f32,
    clock: Clock,
    tick_left: usize,
    elapsed: usize,
    fresh: bool,
    // Pitch: frames of the file per frame, and what it gains each frame until the next tick.
    speed: f64,
    speed_step: f64,
    /// Frames of the file that go by for each one heard, or in all where the time does not follow the key.
    pace: f64,
    pace_fixed: bool,
    cycles: Option<Cycles>,
    reader: Option<Reader>,
    // Levels.
    gain: f32,
    gain_target: f32,
    amp: f32,
    amp_step: f32,
    mix: [f32; 2],
    mix_target: [f32; 2],
    fade: f32,
    fade_step: f32,
    // Sound.
    shaper: Shaper,
    shape: Shape,
    drive: f32,
    filter: VoiceFilter,
    /// Octaves above 1 Hz.
    cutoff: f64,
    resonance: f32,
    /// Frames since the sample was over.
    over: usize,
    expression: (f32, f32, f32),
}

impl Voice {
    pub fn new() -> Self {
        Self {
            active: false,
            note: Note { key: 0, channel: -1, id: -1 },
            layer: 0,
            slice: None,
            stamp: 0,
            key_down: false,
            displaced: false,
            leaving: false,
            peak: 0.0,
            program: None,
            player: None,
            stereo: false,
            velocity: 1.0,
            clock: Clock {
                held: false,
                seconds: 0.0,
                volume: 0.0,
                pan: 0.0,
                pitch: 0.0,
                filter: 0.0,
                adsr: AdsrState::new(&Adsr::default()),
                glide: 0.0,
                glide_rate: 0.0,
            },
            tick_left: 0,
            elapsed: 0,
            fresh: true,
            speed: 1.0,
            speed_step: 0.0,
            pace: 1.0,
            pace_fixed: false,
            cycles: None,
            reader: None,
            gain: 1.0,
            gain_target: 1.0,
            amp: 1.0,
            amp_step: 0.0,
            mix: [0.0; 2],
            mix_target: [0.0; 2],
            fade: 1.0,
            fade_step: 0.0,
            shaper: Shaper::default(),
            shape: Shape { clip: Clip::Hard, drive: 1.0 },
            drive: 0.0,
            filter: VoiceFilter::default(),
            cutoff: 0.0,
            resonance: 0.0,
            over: 0,
            expression: (1.0, 0.0, 0.0),
        }
    }

    /// Starts `slice` or all of layer `layer` of `program`. `glide`: the keys it slides over to get to
    /// its own.
    pub fn start(&mut self, program: &Arc<Program>, layer: usize, slice: Option<usize>, note: Note, velocity: f32, stamp: u64, glide: f64, cx: &Context) {
        self.stop();
        let Some((l, data)) = program.layer(layer) else { return };
        let track = Track::new(l, slice, data, cx.controls.reverse);
        if track.is_empty() {
            return;
        }
        let adsr = l.adsr.unwrap_or(cx.controls.adsr);
        let glide = if cx.controls.glide > 0.0 { glide } else { 0.0 };
        self.active = true;
        self.note = note;
        (self.layer, self.slice) = (layer, slice);
        self.stamp = stamp;
        self.key_down = true;
        self.displaced = false;
        self.leaving = false;
        self.peak = 0.0;
        self.player = Some(Player::new(track, f64::from(cx.controls.offset), cx.sample_rate));
        self.stereo = data.channels().len() > 1;
        self.velocity = velocity;
        self.clock = Clock {
            held: true,
            seconds: 0.0,
            volume: 0.0,
            pan: 0.0,
            pitch: 0.0,
            filter: 0.0,
            adsr: AdsrState::new(&adsr),
            glide,
            glide_rate: glide_rate(glide, cx),
        };
        self.program = Some(Arc::clone(program));
        self.tick_left = 0;
        self.elapsed = 0;
        self.fresh = true;
        self.cycles = None;
        (self.fade, self.fade_step) = (1.0, 0.0);
        self.shaper.reset();
        self.filter.reset();
        self.over = 0;
        self.expression = (1.0, 0.0, 0.0);
    }

    /// Silence, now.
    pub fn stop(&mut self) {
        self.active = false;
        self.leaving = false;
        self.key_down = false;
        // Not the last one: see `Engine::set_program`.
        self.program = None;
        self.player = None;
    }

    /// Something was done to it: the next frame is looked at anew.
    fn touch(&mut self) {
        self.tick_left = 0;
    }

    /// The key comes up.
    pub fn release(&mut self, cx: &Context) {
        self.key_down = false;
        let Some(program) = &self.program else { return };
        let Some((layer, _)) = program.layer(self.layer) else { return };
        if !self.clock.held || !layer.is_gated() {
            return;
        }
        self.settle(cx);
        self.clock.held = false;
        self.clock.adsr.release();
        self.touch();
        if let Some(seconds) = self.fade_out(cx) {
            self.fade_over(seconds, cx);
        }
    }

    /// The instrument's fade-out in seconds, if it has one.
    fn fade_out(&self, cx: &Context) -> Option<f64> {
        let program = self.program.as_ref()?;
        let (layer, _) = program.layer(self.layer)?;
        let e = layer.envelopes.as_ref().unwrap_or(&program.instrument.envelopes);
        let time = f64::from(e.fade_out);
        (time > 0.0).then(|| time / in_unit(1.0, e.fade_unit, cx.bpm))
    }

    /// "Fade" of a new note.
    pub fn fade_away(&mut self, cx: &Context) {
        let seconds = self.fade_out(cx).unwrap_or(PLAIN_FADE);
        self.fade_over(seconds, cx);
    }

    /// Stops it, quickly but without a click.
    pub fn cut(&mut self, cx: &Context) {
        self.key_down = false;
        self.leaving = true;
        self.fade_over(CUT_TIME, cx);
    }

    /// Fades it out over `seconds`, unless it is on its way out sooner.
    fn fade_over(&mut self, seconds: f64, cx: &Context) {
        self.fade_step = self.fade_step.max((1.0 / (seconds * cx.sample_rate).max(1.0)) as f32);
    }

    pub fn express(&mut self, expression: Expression) {
        match expression {
            Expression::Volume(v) => self.expression.0 = v,
            Expression::Pan(v) => self.expression.1 = v,
            Expression::Tuning(v) => self.expression.2 = v,
        }
        self.touch();
    }

    /// The key whose pitch is heard now, a slide included.
    pub fn sounding_key(&self) -> f64 {
        f64::from(self.note.key) + self.clock.glide
    }

    /// Goes on as `note`, sliding there.
    pub fn slide_to(&mut self, note: Note, stamp: u64, cx: &Context) {
        self.settle(cx);
        let glide = if cx.controls.glide > 0.0 { self.sounding_key() - f64::from(note.key) } else { 0.0 };
        self.note = note;
        self.stamp = stamp;
        self.key_down = true;
        self.clock.glide = glide;
        self.clock.glide_rate = glide_rate(glide, cx);
        self.touch();
    }

    /// The output it is heard on.
    pub fn output(&self) -> usize {
        self.program.as_ref().and_then(|p| p.layer(self.layer)).map_or(0, |(l, _)| usize::from(l.output))
    }

    pub fn slice(&self) -> Option<usize> {
        self.slice
    }

    /// The frame of its file it has got to.
    pub fn position(&self) -> f64 {
        self.player.as_ref().map_or(0.0, Player::position)
    }

    /// Goes on with `program` if its layer still plays the same sound, so that an edit is heard on notes
    /// that sound. A voice whose layer has something else now plays out as it was.
    pub fn adopt(&mut self, program: &Arc<Program>, cx: &Context) {
        let (Some(old), Some((layer, data))) = (&self.program, program.layer(self.layer)) else { return };
        if !old.layer(self.layer).is_some_and(|(_, was)| Arc::ptr_eq(was, data)) {
            return;
        }
        // The direction it started in stays.
        let flip = self.player.as_ref().is_some_and(|p| p.is_reversed() != layer.reverse);
        let track = Track::new(layer, self.slice, data, flip);
        if layer.mute || track.is_empty() || (self.slice.is_some() && !layer.slices.on) {
            self.cut(cx);
            return;
        }
        if let Some(player) = &mut self.player {
            player.retrack(track, self.clock.held);
        }
        self.settle(cx);
        self.program = Some(Arc::clone(program));
        self.touch();
    }

    /// Brings the envelopes to the present frame.
    fn settle(&mut self, cx: &Context) {
        if let Some(program) = &self.program {
            if let Some((layer, _)) = program.layer(self.layer) {
                let envelopes = layer.envelopes.as_ref().unwrap_or(&program.instrument.envelopes);
                let adsr = layer.adsr.unwrap_or(cx.controls.adsr);
                self.clock.advance(self.elapsed, envelopes, &adsr, cx);
            }
        }
        self.elapsed = 0;
    }

    /// Adds its next frames to `out`.
    pub fn render(&mut self, out: [&mut [f32]; 2], cx: &Context) {
        let Some(program) = self.program.take() else { return };
        if let Some((layer, data)) = program.layer(self.layer) {
            self.play(out, &program.instrument, layer, data, cx);
        } else {
            self.active = false;
        }
        if self.active {
            self.program = Some(program);
        } else {
            self.stop();
        }
    }

    fn play(&mut self, [out_l, out_r]: [&mut [f32]; 2], instrument: &Instrument, layer: &Layer, data: &SampleData, cx: &Context) {
        let envelopes = layer.envelopes.as_ref().unwrap_or(&instrument.envelopes);
        let follow = dsp_kit::smooth::coef(FOLLOW, cx.sample_rate) as f32;
        let count = out_l.len();
        let mut done = 0;
        while done < count {
            if self.tick_left == 0 {
                self.tick(envelopes, layer, data, cx, follow);
                if !self.active {
                    return;
                }
            }
            let n = self.tick_left.min(count - done);
            let mut buffer = [[0.0f32; TICK]; 2];
            let [l, r] = &mut buffer;
            for (l, r) in l[..n].iter_mut().zip(&mut r[..n]) {
                [*l, *r] = self.shaped(data, follow);
            }
            if !self.stereo {
                self.filter.run(0, &mut l[..n]);
                *r = *l;
            } else {
                self.filter.run(0, &mut l[..n]);
                self.filter.run(1, &mut r[..n]);
            }
            let outs = out_l[done..done + n].iter_mut().zip(&mut out_r[done..done + n]);
            for ((out_l, out_r), (l, r)) in outs.zip(l.iter().zip(r.iter())) {
                for (mix, target) in self.mix.iter_mut().zip(self.mix_target) {
                    *mix += (target - *mix) * follow;
                }
                let gain = self.amp * self.fade;
                self.amp += self.amp_step;
                self.fade -= self.fade_step;
                if self.fade <= 0.0 {
                    self.active = false;
                    return;
                }
                let (l, r) = (l * gain * self.mix[0], r * gain * self.mix[1]);
                *out_l += l;
                *out_r += r;
                self.peak = self.peak.max(l.abs()).max(r.abs());
            }
            self.tick_left -= n;
            self.elapsed += n;
            done += n;
        }
    }

    /// The next frame after the gain stage.
    #[inline]
    fn shaped(&mut self, data: &SampleData, follow: f32) -> [f32; 2] {
        let x = self.source(data, follow);
        if !self.shaper.is_on() {
            self.shaper.note(0, x[0]);
            if self.stereo {
                self.shaper.note(1, x[1]);
            }
            return x;
        }
        let l = self.shaper.run(0, x[0], &self.shape);
        [l, if self.stereo { self.shaper.run(1, x[1], &self.shape) } else { l }]
    }

    /// The next frame of the sample, times the gain.
    #[inline]
    fn source(&mut self, data: &SampleData, follow: f32) -> [f32; 2] {
        let (Some(player), Some(reader)) = (&mut self.player, &self.reader) else { return [0.0; 2] };
        let pace = if self.pace_fixed { self.pace } else { self.speed * self.pace };
        let [l, r] = player.next(data, reader, self.speed, pace, self.cycles.as_ref(), self.clock.held);
        self.over += usize::from(player.is_over());
        self.speed += self.speed_step;
        self.gain += (self.gain_target - self.gain) * follow;
        [l * self.gain, r * self.gain]
    }

    /// Works out what holds for the next [`TICK`] frames, or ends the voice.
    fn tick(&mut self, envelopes: &Envelopes, layer: &Layer, data: &SampleData, cx: &Context, follow: f32) {
        let c = cx.controls;
        let trim = c.trims[self.layer];
        let adsr = layer.adsr.unwrap_or(c.adsr);
        let elapsed = std::mem::take(&mut self.elapsed);
        self.clock.advance(elapsed, envelopes, &adsr, cx);
        self.tick_left = TICK;
        let now = self.clock;
        let mut next = now;
        next.advance(TICK, envelopes, &adsr, cx);

        // The end of the note.
        let faded = now.adsr.is_over(&adsr) || (envelopes.volume.is_on() && envelopes.volume.is_over(now.volume, now.held));
        let late = if self.shaper.is_on() { LATENCY } else { 0 };
        let rings = self.filter.is_on() && self.peak > SILENT && self.over < (RING * cx.sample_rate) as usize;
        if faded || (self.over > late && !rings) {
            self.active = false;
            return;
        }
        self.peak = 0.0;

        // Pitch.
        let native = data.sample_rate() / cx.sample_rate;
        let (tracking, keys) = match self.slice {
            Some(_) => (0.0, 0.0),
            None => (f64::from(layer.key_tracking), f64::from(self.note.key) - f64::from(layer.root)),
        };
        let fixed = f64::from(layer.tune + layer.cents * 0.01 + trim.tune + c.tune + self.expression.2 + cx.bend);
        let speed_at = |clock: &Clock| {
            let mut semitones = fixed + (keys + clock.glide) * tracking;
            if envelopes.pitch.is_on() {
                semitones += envelopes.pitch.value(clock.pitch);
            }
            if c.mod_pitch != 0.0 {
                semitones += f64::from(c.mod_pitch) * c.short_envelope(clock.seconds);
            }
            (native * (semitones / 12.0).exp2()).min(256.0)
        };
        self.speed = speed_at(&now);
        self.speed_step = (speed_at(&next) - self.speed) / TICK as f64;
        self.reader = Some(Reader::new(layer.quality, self.speed));
        let stretch = &layer.stretch;
        if stretch.on || c.stretch != 1.0 || self.cycles.is_some() {
            let pace = f64::from(c.stretch * if stretch.on { stretch.speed } else { 1.0 });
            self.pace_fixed = stretch.on && stretch.keep_time;
            self.pace = if self.pace_fixed { pace * native } else { pace };
            let length = (f64::from(stretch.cycle * c.cycle) * 1e-3 * cx.sample_rate).max(16.0);
            self.cycles = Some(Cycles { length, crossfade: f64::from(stretch.crossfade) });
        }

        // Levels.
        self.gain_target = gain_of((layer.gain + trim.gain + c.gain).min(MAX_GAIN), MIN_GAIN);
        if layer.gain <= MIN_GAIN {
            self.gain_target = 0.0;
        }
        let amp = now.level(envelopes) as f32;
        // From where it is, so that nothing done to the voice makes a step.
        if self.fresh {
            self.amp = amp;
        }
        self.amp_step = (next.level(envelopes) as f32 - self.amp) / TICK as f32;
        let velocity = if c.velocity > 0.0 { self.velocity.powf(2.0 * c.velocity) } else { 1.0 };
        let level = gain_of(layer.level, MIN_LEVEL) * gain_of(trim.level, MIN_LEVEL) * gain_of(c.volume, MIN_LEVEL);
        let level = level * velocity * self.expression.0;
        let moved = if envelopes.pan.is_on() { envelopes.pan.value(now.pan) as f32 } else { 0.0 };
        let pan = (layer.pan + trim.pan + c.pan + self.expression.1 + moved).clamp(-1.0, 1.0);
        self.mix_target = [level * (1.0 - pan).min(1.0), level * (1.0 + pan).min(1.0)];

        // The filter, and its drive in the gain stage.
        let filter = layer.filter.unwrap_or(c.filter);
        let cutoff = self.cutoff_target(&filter, envelopes, &now, c);
        let near = if self.fresh { 1.0 } else { 1.0 - (-(elapsed as f64) / (FOLLOW_FILTER * cx.sample_rate)).exp() };
        self.drive += (filter.driven() - self.drive) * near as f32;
        self.cutoff += (f64::from(filter.cutoff).log2() - self.cutoff) * near;
        self.resonance += (filter.resonance - self.resonance) * near as f32;
        self.filter.set(filter.kind, (self.cutoff + cutoff).exp2(), self.resonance, cx.sample_rate);
        let drive = if self.drive > 0.01 { 10f32.powf(self.drive / 20.0) } else { 1.0 };
        self.shape = Shape { clip: layer.clip, drive };
        if self.fresh {
            self.fresh = false;
            self.gain = self.gain_target;
            self.mix = self.mix_target;
        }
        if !self.shaper.is_on() && self.shape.is_needed(self.gain_target) {
            self.shaper.begin(&self.shape);
            for _ in 0..LATENCY {
                self.shaped(data, follow);
            }
        }
    }

    /// Octaves the envelopes, the velocity and the key move the cutoff.
    fn cutoff_target(&self, filter: &Filter, envelopes: &Envelopes, now: &Clock, c: &Controls) -> f64 {
        if filter.kind == FilterKind::Off {
            return 0.0;
        }
        let mut octaves = f64::from(filter.velocity) * (f64::from(self.velocity) - 1.0);
        octaves += f64::from(filter.key) * (self.sounding_key() + f64::from(self.expression.2) - 60.0) / 12.0;
        if filter.envelope != 0.0 {
            octaves += f64::from(filter.envelope) * c.short_envelope(now.seconds);
        }
        if envelopes.filter.is_on() {
            octaves += envelopes.filter.value(now.filter);
        }
        octaves
    }
}

/// Keys per second that take a slide of `glide` keys to its end in the time set.
fn glide_rate(glide: f64, cx: &Context) -> f64 {
    if cx.controls.glide > 0.0 {
        glide.abs() / f64::from(cx.controls.glide)
    } else {
        f64::INFINITY
    }
}
