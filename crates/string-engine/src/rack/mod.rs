//! Everything after the strings: pedals, amp, cabinet, echo, springs, desk, room, output.
//!
//! ```text
//! cable ─ comp ─ wah ⇄ fuzz ─ phaser ─┬─ amp ─ cab ─ tremolo ─┬──────────────┬─ desk ─ room ─ weight ─ output
//!                                     └──── Direct ───┘       ├─ echo ─┐     │
//!                                                             └─ springs ────┘
//! ```
//!
//! It works in steps of [`STEP`] frames on a grid of the engine's own: its units glide from one
//! step to the next, so steps cut anywhere else would sound different. Nothing allocates after
//! [`Rack::new`].

mod pedal;
mod sound;

pub use pedal::Pedal;
pub use sound::{trim, Sound, Trim};

use crate::kind::Kind;
use amp_kit::{Amp, Cab, CabKind, Comp, Desk, Echo, Fuzz, Spring, Switch, Trem, Wah, Weight};
use bass_fx::{Output, Phaser, Reverb, ReverbSettings};

/// Frames made at once.
pub const STEP: usize = 32;
/// One channel of a step.
pub type Mono = [f32; STEP];
pub const SILENCE: Mono = [0.0; STEP];
/// Below this a step is silence (-120 dB).
const QUIET: f32 = 1e-6;
/// Seconds a change of the order, of the way through the desk or into the springs takes.
const TURN: f64 = 0.006;
/// How much of the echoes goes on into the springs.
const ECHO_TO_SPRING: f32 = 0.35;

/// What moves by itself, at the start of a step.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub bpm: f64,
    /// Song position.
    pub beat: f64,
    /// Lowest string that sounds, in Hz; 0: none yet.
    pub pitch: f32,
    /// How far the wheels open the echo and the tremolo.
    pub echo: f32,
    pub trem: f32,
}

/// Goes from 0 to 1 and back in [`TURN`].
#[derive(Clone, Copy, Debug)]
struct Turn {
    at: f32,
    step: f32,
}

impl Turn {
    fn new(sample_rate: f64) -> Self {
        Self { at: 0.0, step: (STEP as f64 / (TURN * sample_rate)).min(1.0) as f32 }
    }
    /// Where it was and where it is after this step; at once if it is `fresh`.
    fn go(&mut self, on: bool, fresh: bool) -> (f32, f32) {
        let goal = f32::from(u8::from(on));
        let from = if fresh { goal } else { self.at };
        self.at = from + (goal - from).clamp(-self.step, self.step);
        (from, self.at)
    }
}

/// Values from `from` to `to` over a step.
fn line((from, to): (f32, f32)) -> impl Iterator<Item = f32> {
    let step = (to - from) / STEP as f32;
    (1..=STEP).map(move |i| from + step * i as f32)
}

pub fn quiet(x: &Mono) -> bool {
    x.iter().all(|x| x.abs() < QUIET)
}

pub struct Rack {
    trim: Trim,
    seconds: f32,
    comp: (Switch, Comp),
    wah: (Switch, Wah),
    fuzz: (Switch, Fuzz),
    /// Which of the two is first, and the fade around changing that.
    after_fuzz: bool,
    order: Turn,
    phaser: (Switch, Phaser),
    amp: (Switch, Amp),
    cab: Cab,
    /// How much of the width of the microphones is heard: an amp has none.
    wide: Turn,
    trem: (Switch, Trem),
    echo: Echo,
    spring: Spring,
    into_spring: Turn,
    desk: Desk,
    /// How much of the dry sound goes around the desk.
    around: Turn,
    room: Reverb,
    /// The walls as they are by now; None: nothing of the room is heard, and it is not worked out.
    walls: Option<ReverbSettings>,
    /// How far its door is open for what goes in.
    door: Turn,
    weight: Weight,
    output: Output,
    pedal: Pedal,
    throw: bool,
    /// The next step starts with everything where it should be.
    fresh: bool,
    squeeze: f32,
}

/// Seconds a room takes to grow from nothing to its largest.
const WALLS: f32 = 0.8;
/// Where the wah pedal is before a foot has been on it.
const PEDAL: f32 = 0.4;

impl Rack {
    pub fn new(kind: Kind, sample_rate: f64) -> Self {
        let sr = sample_rate;
        let switch = Switch::new(sr);
        Self {
            trim: trim(kind),
            seconds: (STEP as f64 / sr) as f32,
            comp: (switch, Comp::new(sr)),
            wah: (switch, Wah::new(sr)),
            fuzz: (switch, Fuzz::new(sr)),
            after_fuzz: false,
            order: Turn::new(sr),
            phaser: (switch, Phaser::new(sr)),
            amp: (switch, Amp::new(sr)),
            cab: Cab::new(sr),
            wide: Turn::new(sr),
            trem: (switch, Trem::new(sr)),
            echo: Echo::new(sr),
            spring: Spring::new(sr),
            into_spring: Turn::new(sr),
            desk: Desk::new(sr),
            around: Turn::new(sr),
            room: Reverb::new(sr),
            walls: None,
            door: Turn::new(sr),
            weight: Weight::new(sr),
            output: Output::new(sr),
            pedal: Pedal::at(PEDAL),
            throw: false,
            fresh: true,
            squeeze: 0.0,
        }
    }

    /// Silence at once. The pedal stays where it is.
    pub fn reset(&mut self) {
        self.comp.1.reset();
        self.wah.1.reset();
        self.fuzz.1.reset();
        self.phaser.1.reset();
        self.amp.1.reset();
        self.cab.reset();
        self.trem.1.reset();
        self.echo.reset();
        self.spring.reset();
        self.desk.reset();
        self.room.reset();
        self.weight.reset();
        self.output.reset();
        for switch in [&mut self.comp.0, &mut self.wah.0, &mut self.fuzz.0, &mut self.phaser.0, &mut self.amp.0, &mut self.trem.0] {
            switch.reset();
        }
        self.throw = false;
        self.fresh = true;
        self.squeeze = 0.0;
    }

    /// Puts the pedal where it is in a new one.
    pub fn tidy(&mut self) {
        self.pedal = Pedal::at(PEDAL);
    }

    /// The foot takes the wah pedal somewhere.
    pub fn foot(&mut self, to: f32, seconds: f32) {
        self.pedal.go(to, seconds);
    }
    /// Where the pedal is, 0..=1.
    pub fn pedal(&self) -> f32 {
        self.pedal.place()
    }
    pub fn splash(&mut self, strength: f32) {
        // A good kick is hardly heard behind a chord that comes with it.
        self.spring.kick(2.2 * strength);
    }
    pub fn throw(&mut self, on: bool) {
        self.throw = on;
    }
    /// What the compressor takes away now, in dB.
    pub fn squeeze(&self) -> f32 {
        self.squeeze
    }

    /// Nothing left to ring.
    pub fn idle(&self) -> bool {
        let off = |(switch, idle): (&Switch, bool)| idle || !switch.is_on();
        off((&self.comp.0, self.comp.1.idle()))
            && off((&self.wah.0, self.wah.1.idle()))
            && off((&self.fuzz.0, self.fuzz.1.idle()))
            && off((&self.phaser.0, self.phaser.1.idle()))
            && off((&self.amp.0, self.amp.1.idle()))
            && self.cab.idle()
            && self.echo.idle()
            && self.spring.idle()
            && self.desk.idle()
            && (self.walls.is_none() || self.room.idle())
            && self.weight.idle()
            && self.output.idle()
    }

    /// One step: `cable` is the instrument in one channel, `side` what two microphones hear
    /// differently of it (half of left less right). `out` is overwritten.
    pub fn process(&mut self, s: &Sound, now: &Moment, cable: &mut Mono, side: &Mono, out: &mut [Mono; 2]) {
        let fresh = std::mem::take(&mut self.fresh);
        cable.iter_mut().for_each(|x| *x *= self.trim.cable);
        self.pedals(s, fresh, cable);

        let mut amp = *cable;
        {
            let (switch, unit) = &mut self.amp;
            if s.amp.0 && !switch.is_on() {
                unit.reset();
            }
            switch.mono(s.amp.0, &mut amp, |x| {
                unit.set(&s.amp.1);
                unit.process(x);
            });
        }
        let [l, r] = out;
        self.cab.set(&s.cab);
        self.cab.process(&amp, cable, l, r);
        let wide = self.wide.go(!s.amp.0 && s.cab.kind == CabKind::Off, fresh);
        if wide != (0.0, 0.0) {
            for (((l, r), side), wide) in l.iter_mut().zip(r.iter_mut()).zip(side).zip(line(wide)) {
                let side = side * wide * self.trim.cable;
                (*l, *r) = (*l + side, *r - side);
            }
        }

        let on = s.trem.0 || now.trem > 0.0;
        let (switch, unit) = &mut self.trem;
        if on && !switch.is_on() {
            unit.reset();
        }
        if let Some(beats) = s.trem_beats {
            unit.align((now.beat / beats).rem_euclid(1.0));
        }
        switch.stereo(on, l, r, |l, r| {
            unit.set(&s.trem_now(now.bpm, now.trem));
            unit.process(l, r);
        });

        self.sends(s, now, fresh, out);

        let [l, r] = out;
        if fresh {
            self.walls = None;
        }
        self.room(&s.room, fresh, l, r);
        self.weight.set(&s.weight_now(now.pitch));
        self.weight.process(l, r);
        l.iter_mut().chain(r.iter_mut()).for_each(|x| *x *= self.trim.out);
        self.output.set(&s.output);
        self.output.process(l, r);
    }

    fn room(&mut self, s: &ReverbSettings, fresh: bool, l: &mut Mono, r: &mut Mono) {
        if self.walls.is_none() && s.mix <= 0.0 {
            return;
        }
        // Its first echoes jump along when its size changes in a hurry.
        let most = self.seconds / WALLS;
        let go = |now: f32, to: f32| now + (to - now).clamp(-most, most);
        let walls = match self.walls {
            Some(now) => ReverbSettings {
                size: go(now.size, s.size),
                decay: 3.0 * go(now.decay / 3.0, s.decay / 3.0),
                damp: go(now.damp, s.damp),
                ..*s
            },
            None => {
                self.room.reset();
                self.door.at = 0.0;
                *s
            }
        };
        // Closed, it has faded out within this step.
        self.walls = Some(walls).filter(|w| w.mix > 0.0);
        self.room.set(&walls);
        let door = self.door.go(true, fresh);
        if door == (1.0, 1.0) {
            self.room.process(l, r);
            return;
        }
        // It opens while something sounds: a note cut in the middle would crack in every echo.
        let part = |x: &Mono| {
            let mut x = *x;
            x.iter_mut().zip(line(door)).for_each(|(x, open)| *x *= open);
            x
        };
        let (dry, mut wet) = ([part(l), part(r)], [part(l), part(r)]);
        let [a, b] = &mut wet;
        self.room.process(a, b);
        for ((x, wet), dry) in [l, r].into_iter().zip(&wet).zip(&dry) {
            x.iter_mut().zip(wet).zip(dry).for_each(|((x, wet), dry)| *x += wet - dry);
        }
    }

    /// What lies on the floor.
    fn pedals(&mut self, s: &Sound, fresh: bool, x: &mut Mono) {
        let (switch, unit) = &mut self.comp;
        if s.comp.0 && !switch.is_on() {
            unit.reset();
        }
        switch.mono(s.comp.0, x, |x| {
            unit.set(&s.comp.1);
            unit.process(x);
        });
        self.squeeze = if switch.is_on() { unit.reduction().min(0.0) } else { 0.0 };

        let pedal = self.pedal.step(self.seconds);
        // Out, turned round, and in again.
        if fresh || self.order.at == 0.0 && self.after_fuzz != s.after_fuzz {
            self.after_fuzz = s.after_fuzz;
        }
        let order = self.order.go(self.after_fuzz == s.after_fuzz, fresh);
        for wah in [!self.after_fuzz, self.after_fuzz] {
            if wah {
                let (switch, unit) = &mut self.wah;
                if s.wah.0 && !switch.is_on() {
                    unit.reset();
                }
                switch.mono(s.wah.0, x, |x| {
                    unit.set(&amp_kit::WahSettings { pedal, ..s.wah.1 });
                    unit.process(x);
                });
            } else {
                let (switch, unit) = &mut self.fuzz;
                if s.fuzz.0 && !switch.is_on() {
                    unit.reset();
                }
                switch.mono(s.fuzz.0, x, |x| {
                    unit.set(&s.fuzz.1);
                    unit.process(x);
                });
            }
        }
        if order != (1.0, 1.0) {
            x.iter_mut().zip(line(order)).for_each(|(x, gain)| *x *= gain);
        }

        let (switch, unit) = &mut self.phaser;
        if s.phaser.0 && !switch.is_on() {
            unit.reset();
        }
        switch.mono(s.phaser.0, x, |x| {
            let mut other = SILENCE;
            let other = &mut other[..x.len()];
            other.copy_from_slice(x);
            unit.set(&s.phaser.1);
            unit.process(x, other);
        });
    }

    /// Echo, springs and the desk.
    fn sends(&mut self, s: &Sound, now: &Moment, fresh: bool, bus: &mut [Mono; 2]) {
        let mut wet = [SILENCE; 2];
        let fed = s.echo.0 || s.echo.1.throw || self.throw || now.echo > 0.0;
        if fed || !self.echo.idle() {
            let [l, r] = &mut wet;
            self.echo.set(&s.echo_now(now.bpm, now.echo, self.throw));
            self.echo.process([&bus[0], &bus[1]], [l, r]);
        }
        let gate = self.into_spring.go(s.spring.0, fresh);
        if gate != (0.0, 0.0) || !self.spring.idle() {
            let mut input = [SILENCE; 2];
            for ((input, dry), echo) in input.iter_mut().zip(bus.iter()).zip(&wet) {
                for (((x, dry), echo), gate) in input.iter_mut().zip(dry).zip(echo).zip(line(gate)) {
                    *x = gate * (dry + ECHO_TO_SPRING * echo);
                }
            }
            let mut springs = [SILENCE; 2];
            let [l, r] = &mut springs;
            self.spring.set(&s.spring.1);
            self.spring.process([&input[0], &input[1]], [l, r]);
            wet.iter_mut().flatten().zip(springs.iter().flatten()).for_each(|(y, x)| *y += x);
        }
        // The desk gets the echoes, and what does not go around it of the rest.
        let around = self.around.go(s.sends_only, fresh);
        for (wet, dry) in wet.iter_mut().zip(bus.iter()) {
            for ((y, dry), around) in wet.iter_mut().zip(dry).zip(line(around)) {
                *y += dry * (1.0 - around);
            }
        }
        let [l, r] = &mut wet;
        self.desk.set(&s.desk);
        self.desk.process(l, r);
        for (dry, wet) in bus.iter_mut().zip(&wet) {
            for ((dry, wet), around) in dry.iter_mut().zip(wet).zip(line(around)) {
                *dry = *dry * around + wet;
            }
        }
    }
}

#[cfg(test)]
mod tests;
