//! Notes in, sound out.
//!
//! ```text
//! notes, wheels, song ─ Player ─┬─ strings ─ Voices ─ cable ─ Rig ─ Master ─ out
//!                               └─ foot, splash, throw ───────┘
//! ```
//!
//! Sound is made in steps of [`STEP`] frames on a grid counted from the engine's own first frame.
//! What comes in between two grid lines counts from the next one, 0.7 ms later at most; what the
//! player does because of it then happens at its exact frame. So the size of the host's blocks
//! changes nothing. While nothing sounds only the time is counted.
//!
//! Nothing here allocates, locks or panics after [`Engine::new`]. Another rig is made elsewhere and
//! handed in: see [`RigChange`].

use crate::kind::Kind;
use crate::master::{Master, Settings};
use crate::params::{self, play, Values, PLAY};
use crate::patch::{Grooves, Patch};
use crate::player::{Action, Player};
use crate::rig::shelf::Now;
use crate::rig::{self, quiet, Moment, Mono, Rig, RigChange, Runner, Unit, HANDS, SILENCE, STEP};
use crate::scope::Scope;
use crate::telemetry::Telemetry;
use crate::voices::{Setup, Voices};

/// Positions in `params::play::TARGETS` that move something here and not in the player.
const TONE: usize = 4;
const RIG: f32 = 6.0;

/// Silent for this long, in seconds, the engine goes to sleep.
const SLEEP: f64 = 0.03;
/// Fade of `all_off`.
const OFF: f64 = 0.004;
/// Time constant of the wheels, which come in coarse steps.
const WHEELS: f64 = 0.012;
/// The peaks shown fall this fast.
const PEAK: f64 = 0.01;

pub struct Engine {
    kind: Kind,
    sample_rate: f64,
    values: Values,
    settings: Settings,
    player: Player,
    voices: Voices,
    rig: Runner,
    master: Master,
    bpm: f64,
    /// Song position at the start of the next step, and whether the song runs.
    beat: f64,
    runs: bool,
    /// Beats of one step at one beat a minute.
    beats: f64,
    /// The wheel and the pressure as they are held.
    hands: [f32; HANDS],
    /// How far they have moved the tone, and what the rig has in their hands.
    wheels: [f32; 1 + HANDS],
    wheel_coef: f32,
    /// The step being handed out, and how much of it is gone.
    out: [Mono; 2],
    used: usize,
    asleep: bool,
    /// Parameters changed while it slept: the rig starts afresh.
    stale: bool,
    /// Steps of silence so far, and how many make it sleep.
    silent: usize,
    enough: usize,
    /// Less than 1 only after `all_off`: on its way to 0, where everything is cleared.
    gate: f32,
    closing: bool,
    gate_step: f32,
    peak: [f32; 2],
    peak_fall: f32,
    scope: Scope,
}

impl Engine {
    /// Allocates everything; nothing after this allocates. Blocks longer than `max_block` work too.
    pub fn new(kind: Kind, sample_rate: f64, _max_block: usize) -> Self {
        let sr = if sample_rate.is_finite() { sample_rate.clamp(8000.0, 768_000.0) } else { 48_000.0 };
        let step = STEP as f64 / sr;
        let values = params::defaults(kind);
        // What the player looks up as it goes is made on first use: now.
        let _ = params::exposed(kind);
        let mut player = Player::new(kind, sr);
        // Keys count from the next step on. So do the beats of patterns, or the step on a beat would
        // be struck before the chord that comes with it is known.
        player.lag(STEP as u64);
        let board = rig::words::start(kind, 0);
        let mut rig = Runner::new(sr);
        rig.change(&mut RigChange::whole(&board.rig, &values, sr), true);
        player.stand_on(rig::wah(&board.rig, &board.knobs));
        Self {
            kind,
            sample_rate: sr,
            values,
            settings: Settings::new(kind, &values),
            player,
            voices: Voices::new(kind, sr, &Setup::new(kind, &values)),
            rig,
            master: Master::new(kind, sr),
            bpm: 120.0,
            beat: 0.0,
            runs: false,
            beats: step / 60.0,
            hands: [0.0; HANDS],
            wheels: [0.0; 1 + HANDS],
            wheel_coef: (1.0 - (-step / WHEELS).exp()) as f32,
            out: [SILENCE; 2],
            used: STEP,
            asleep: true,
            stale: false,
            silent: 0,
            enough: (SLEEP / step).ceil() as usize,
            gate: 1.0,
            closing: false,
            gate_step: (step / OFF).min(1.0) as f32,
            peak: [0.0; 2],
            peak_fall: (-step / PEAK).exp() as f32,
            scope: Scope::new(sr),
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Plain values of all parameters. Cheap when they are the ones it has.
    pub fn set_values(&mut self, values: &Values) {
        // Compared as bits: a NaN is not a change each time.
        if values.iter().zip(&self.values).all(|(a, b)| a.to_bits() == b.to_bits()) {
            return;
        }
        self.values = *values;
        self.settings = Settings::new(self.kind, values);
        let knobs = params::knobs(values);
        self.rig.set_knobs(&knobs);
        self.player.set_values(values);
        self.player.stand_on(rig::wah(self.rig.rig(), &knobs));
        self.voices.set(&Setup::new(self.kind, values));
        self.stale |= self.asleep;
    }

    /// Another rig, and the values that go with it. False: the last one is still coming in, which takes
    /// about 10 ms. Then nothing has been taken: ask again with the next block, and until then do not
    /// [set](Self::set_values) values that belong to the new one. What `change` holds afterwards is to be
    /// dropped on another thread.
    pub fn set_rig(&mut self, change: &mut RigChange) -> bool {
        if !self.rig.change(change, self.asleep) {
            return false;
        }
        self.set_values(&change.values);
        self.player.stand_on(rig::wah(self.rig.rig(), &params::knobs(&self.values)));
        true
    }

    /// The rig it has, or is changing to.
    pub fn rig(&self) -> &Rig {
        self.rig.rig()
    }

    /// A device of the last rig, once nobody hears it any more: to be dropped on another thread. Ask
    /// until there is none; what is not fetched goes out with the next [`RigChange`].
    pub fn retired(&mut self) -> Option<Unit> {
        self.rig.retired()
    }

    /// Everything of a patch at once. Allocates: not for the audio thread.
    pub fn load(&mut self, patch: &Patch) {
        self.set_grooves(&patch.grooves);
        let mut change = RigChange::new(self.rig(), &patch.rig, &patch.values, self.sample_rate);
        if !self.set_rig(&mut change) {
            // It was in the middle of another one.
            self.clear();
            self.set_rig(&mut change);
        }
    }

    pub fn set_grooves(&mut self, grooves: &Grooves) {
        self.player.set_grooves(grooves);
    }

    /// Whether this key, pressed now, is a note of the left hand: not one that picks a style, a stroke or a
    /// pattern. The top of a high chord that is being pressed is one.
    pub fn is_note(&self, key: u8) -> bool {
        self.player.is_note(key)
    }

    pub fn note_on(&mut self, key: u8, velocity: f32) {
        self.wake();
        self.player.note_on(key, velocity);
    }
    /// The same on this string, 0 the lowest, if one note is meant and it can be played there; otherwise just
    /// the note. See [`Player::note_on_string`]. It ends with [`note_off`](Self::note_off) as any other.
    pub fn note_on_string(&mut self, key: u8, velocity: f32, string: u8) {
        self.wake();
        self.player.note_on_string(key, velocity, string);
    }
    pub fn note_off(&mut self, key: u8) {
        self.player.note_off(key);
    }
    /// Ends a note at once, without its release.
    pub fn choke(&mut self, key: u8) {
        self.player.choke(key);
    }
    pub fn all_notes_off(&mut self) {
        self.player.all_notes_off();
    }
    /// Silence at once, tails too.
    pub fn all_off(&mut self) {
        self.player.all_off();
        self.closing = !self.asleep;
    }

    /// Kicks the box at this place of the rig, 0..12, if it has springs (`Gesture::Kick`): as hard as the
    /// player does at a `strength` of 1, which is the most. It wakes the engine up. For an empty place, any
    /// other box, one that is off or not heard, and a strength that is no number nothing happens.
    pub fn kick(&mut self, place: u8, strength: f32) {
        let strength = held(strength);
        if strength > 0.0 && self.rig.takes_kick(place.into()) {
            // First: after a change of the values the rig starts afresh, and the kick would be gone.
            self.wake();
            self.rig.kick(place.into(), strength);
        }
    }

    /// -1..=1 of the bend range.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.player.pitch_bend(bend);
    }
    pub fn mod_wheel(&mut self, value: f32) {
        self.hands[0] = held(value);
        self.player.mod_wheel(value);
    }
    pub fn pressure(&mut self, value: f32) {
        self.hands[1] = held(value);
        self.player.pressure(value);
    }

    /// Tempo, and the song position in beats at the start of the next block; None: not running.
    pub fn transport(&mut self, bpm: f64, beat: Option<f64>) {
        if bpm.is_finite() {
            let bpm = bpm.clamp(5.0, 999.0);
            // The first echo after a rest is to be on the new beat, not on its way there.
            self.stale |= self.asleep && bpm != self.bpm;
            self.bpm = bpm;
        }
        let beat = beat.filter(|b| b.is_finite());
        self.runs = beat.is_some();
        if let Some(beat) = beat {
            // What is made of the step it is in is done.
            self.beat = beat + (STEP - self.used) as f64 / self.sample_rate * self.bpm / 60.0;
        }
        self.player.transport(self.bpm, beat.map(|_| self.beat));
    }

    /// Replaces what is in `left` and `right`.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        left[frames..].fill(0.0);
        right[frames..].fill(0.0);
        let mut done = 0;
        while done < frames {
            if self.used == STEP {
                self.step();
            }
            let n = (STEP - self.used).min(frames - done);
            left[done..done + n].copy_from_slice(&self.out[0][self.used..self.used + n]);
            right[done..done + n].copy_from_slice(&self.out[1][self.used..self.used + n]);
            self.used += n;
            done += n;
        }
    }

    /// Nothing sounds and nothing will until the next event.
    pub fn is_idle(&self) -> bool {
        self.asleep
    }

    /// As new, with the same values and patterns.
    pub fn reset(&mut self) {
        self.player.reset();
        self.clear();
        self.rig.tidy();
        self.voices.act(&Action::Bend { semitones: 0.0 });
        (self.hands, self.wheels) = ([0.0; HANDS], [0.0; 1 + HANDS]);
        (self.beat, self.runs) = (0.0, false);
        self.used = STEP;
        self.fall_asleep();
    }

    fn clear(&mut self) {
        self.voices.reset();
        self.rig.reset();
        self.master.reset();
        (self.gate, self.closing) = (1.0, false);
    }

    fn fall_asleep(&mut self) {
        (self.asleep, self.stale, self.silent) = (true, false, 0);
        (self.out, self.peak) = ([SILENCE; 2], [0.0; 2]);
        self.scope.clear();
    }

    fn wake(&mut self) {
        if !self.asleep {
            return;
        }
        (self.asleep, self.silent) = (false, 0);
        if std::mem::take(&mut self.stale) {
            // Nothing sounds, so nothing has to glide: least of all the tape to its new speed.
            self.rig.reset();
            self.master.reset();
            self.voices.settle();
        }
        self.player.wake();
    }

    fn step(&mut self) {
        self.used = 0;
        if self.asleep {
            self.beat += self.bpm * self.beats;
            self.player.pass(STEP);
            return;
        }
        let on_rig = |hand: usize| if self.values[PLAY.at([play::WHEEL, play::PRESS][hand])] == RIG { self.hands[hand] } else { 0.0 };
        let goals = [self.player.target(TONE), on_rig(0), on_rig(1)];
        for (now, goal) in self.wheels.iter_mut().zip(goals) {
            *now += (goal - *now) * self.wheel_coef;
            if (goal - *now).abs() < 1e-3 {
                *now = goal;
            }
        }
        let [tone, hands @ ..] = self.wheels;
        let (player, voices, rig) = (&mut self.player, &mut self.voices, &mut self.rig);
        let plays = !player.is_idle();
        voices.begin(tone, plays);
        // Between all_off and silence the player waits: what it does next is not to be cut off.
        if self.closing {
            player.pass(STEP);
        } else {
            player.advance(STEP, |at, action| match action {
                Action::Foot { to, seconds } => rig.foot(to, seconds),
                Action::Splash { strength } => rig.splash(strength),
                Action::Throw { on } => rig.throw(on),
                _ => {
                    voices.run(at);
                    voices.act(&action);
                }
            });
        }
        let heard = voices.end(self.settings.hum, player.holds());
        let pitch = voices.lowest();
        let now = Moment { now: Now { bpm: self.bpm, beat: self.beat, pitch }, hands, throw: self.settings.throw };
        rig.process(&now, &self.master.inputs(&heard), &mut self.out);
        self.master.process(&self.settings, pitch, &mut self.out);
        self.beat += self.bpm * self.beats;
        if self.closing {
            self.close();
        }
        self.look();
    }

    /// Fades out, clears everything and opens again.
    fn close(&mut self) {
        let from = self.gate;
        self.gate = (from - self.gate_step).max(0.0);
        let slope = (self.gate - from) / STEP as f32;
        for side in &mut self.out {
            for (i, x) in side.iter_mut().enumerate() {
                *x *= from + slope * (i + 1) as f32;
            }
        }
        if self.gate == 0.0 {
            self.clear();
        }
    }

    /// Is there anything left to hear? And what is there to see?
    fn look(&mut self) {
        for (peak, side) in self.peak.iter_mut().zip(&self.out) {
            *peak = side.iter().fold(*peak * self.peak_fall, |p, x| p.max(x.abs()));
        }
        self.scope.write(self.voices.lead(), &self.out);
        let over = self.out.iter().all(quiet) && self.player.is_idle() && self.voices.idle() && self.rig.idle() && self.master.idle();
        self.silent = if over { self.silent + 1 } else { 0 };
        if self.silent >= self.enough {
            self.fall_asleep();
        }
    }

    /// A snapshot for the editor, for at most about 100 times a second.
    pub fn telemetry(&self) -> Telemetry {
        let mut t = Telemetry { peak: self.peak, rig: self.rig.view(), scope: *self.scope.picture(), ..Telemetry::default() };
        self.player.show(&mut t);
        self.voices.show(&mut t);
        t.wah = self.rig.pedal();
        t.squeeze = t.rig.boxes.iter().fold(0.0, |s, b| b.held.min(s));
        t
    }
}

/// How far a wheel is up.
fn held(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 }
}
