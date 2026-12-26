//! A rig at work.
//!
//! Boxes are worked out one after the other, so that whatever feeds a box comes before it. Cables that
//! close a loop bring what their box gave one step (0.7 ms) before, through a soft ceiling: a loop may
//! howl, but it cannot blow up.
//!
//! **Changes.** A cable that goes fades out, one that comes fades in, and a box works both at once: for
//! 10 ms the rig is the old and the new one in one. If that has a loop neither of them has, there is no
//! order for it; then the old cables fade out first and the new ones follow.
//!
//! Nothing allocates, frees or panics after [`Runner::new`] but [`RigChange::new`].

use super::change::RigChange;
use super::cut::{self, Cut};
use super::graph::{self, End, Grip, Handle, Plan, Rig, BOXES, CABLES, HANDS, INPUTS};
use super::pedal::Pedal;
use super::place::Place;
use super::shelf::{Now, Unit};
use super::view::RigView;
use super::{add, near, peak, quiet, Knobs, Stereo, FADE, KNOBS, SILENCE, STEP};
use bass_fx::parts::soft;
use dsp_kit::rates::RATE_BEATS;

/// Where the pedal is before a foot has been on it.
const PEDAL: f32 = 0.4;
/// Highest value a loop hands back.
const CEILING: f64 = 2.0;
/// What a device gets of a kick of 1: a good one alone is hardly heard behind a chord that comes with it.
const KICK: f32 = 2.2;
/// Seconds in which a compressor is believed to have been open once.
const OPEN: f32 = 2.0;

/// What moves by itself, at the start of a step.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub now: Now,
    /// How far the wheel and the pressure are up, 0..=1; 0 as well if they move something else.
    pub hands: [f32; HANDS],
    /// Every cable that leads into an echo is open.
    pub throw: bool,
    /// The dry sound is gone: see [`super::cut`].
    pub drop: bool,
    /// The echoes go round without fading and take in nothing.
    pub hold: bool,
}

impl Moment {
    /// Nobody touches anything.
    pub fn at(now: Now) -> Self {
        Self { now, hands: [0.0; HANDS], throw: false, drop: false, hold: false }
    }
}

/// One cable at work.
#[derive(Clone, Copy)]
struct Wire {
    from: End,
    to: End,
    /// It closes a loop.
    late: bool,
    /// Its place in the list; None: it is leaving.
    cable: Option<u8>,
    /// It leads into an echo, and not in a circle.
    throws: bool,
    /// It comes or goes at once: something else on its way does the fading.
    jumps: bool,
    /// Gain at the start and at the end of this step.
    was: f32,
    gain: f32,
}

impl Wire {
    fn ends(&self) -> (End, End) {
        (self.from, self.to)
    }
}

/// Another rig is on its way in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    None,
    /// Old and new cables cross over.
    Crossing,
    /// The new cables wait until the old ones are gone.
    Waiting,
}

pub struct Runner {
    rig: Rig,
    plan: Plan,
    knobs: Knobs,
    places: [Place; BOXES],
    /// The cables of the rig, and during a change those of the last one too.
    wires: [Option<Wire>; 2 * CABLES],
    order: [u8; BOXES],
    heard: [bool; BOXES],
    change: Change,
    /// Old devices, silent, waiting to be fetched.
    gone: [Option<Unit>; BOXES],
    pedal: Pedal,
    thrown: bool,
    /// What is closed while the dry sound is dropped.
    cut: Option<Cut>,
    /// How far the hands were in the last step; NaN: the knobs have been turned since.
    held: [f32; HANDS],
    /// The next step starts with everything where it should be.
    fresh: bool,
    seconds: f32,
    /// How far a fade gets in a step.
    most: f32,
    inputs: [f32; INPUTS],
    view: RigView,
    fall: f32,
    /// Most gain of each box lately: for [`super::BoxView::held`].
    open: [f32; BOXES],
}

impl Runner {
    /// Nothing is plugged in: it starts with a [`RigChange`].
    pub fn new(sample_rate: f64) -> Self {
        let step = STEP as f64 / sample_rate;
        Self {
            rig: Rig::EMPTY,
            plan: Rig::EMPTY.plan(),
            knobs: [[0.0; KNOBS + 1]; BOXES],
            places: std::array::from_fn(|_| Place::new()),
            wires: [None; 2 * CABLES],
            order: Rig::EMPTY.plan().order,
            heard: [false; BOXES],
            change: Change::None,
            gone: std::array::from_fn(|_| None),
            pedal: Pedal::at(PEDAL),
            thrown: false,
            cut: None,
            held: [f32::NAN; HANDS],
            fresh: true,
            seconds: step as f32,
            most: (step / FADE).min(1.0) as f32,
            inputs: [0.0; INPUTS],
            view: RigView::default(),
            fall: (-step / 0.03).exp() as f32,
            open: [0.0; BOXES],
        }
    }

    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    /// Takes another rig and hands back what it does not need. False: the last change is still coming in,
    /// nothing was taken, ask again with the next block. `asleep`: nothing sounds, so nothing has to fade.
    pub fn change(&mut self, c: &mut RigChange, asleep: bool) -> bool {
        if asleep {
            self.finish();
        }
        let room = |(gone, old): (&Option<Unit>, &Option<Unit>)| gone.is_none() || old.is_none();
        if self.change != Change::None || !self.gone.iter().zip(&c.old).all(room) {
            return false;
        }
        for (gone, old) in self.gone.iter_mut().zip(&mut c.old) {
            if gone.is_some() {
                *old = gone.take();
            }
        }
        self.rig = c.rig.sanitized();
        self.plan = self.rig.plan();
        let knobs = crate::params::knobs(&c.values);
        for (i, place) in self.places.iter_mut().enumerate() {
            let want = self.rig.boxes[i].map(|b| b.device);
            place.there = want.is_some();
            // Of a box that goes, what it was.
            if place.there {
                place.around = self.rig.around(i);
            }
            if place.unit.as_ref().map(Unit::row) != want {
                // The knobs change together with what they belong to: the old one keeps its own.
                let fits = c.units[i].as_ref().map(Unit::row) == want;
                let new = if fits { c.units[i].take() } else { None };
                self.knobs[i] = knobs[i];
                place.came = place.unit.is_none() && new.is_some();
                self.gone[i] = place.exchange(new, &knobs[i], asleep);
            }
        }
        self.set_knobs(&knobs);
        self.rewire();
        if asleep {
            self.finish();
            self.fresh = true;
        }
        true
    }

    /// One of the old devices, which nobody hears any more.
    pub fn retired(&mut self) -> Option<Unit> {
        self.gone.iter_mut().find_map(Option::take)
    }

    /// The new cables join the old ones.
    fn rewire(&mut self) {
        self.wires.iter_mut().flatten().for_each(|w| w.cable = None);
        let thrown = self.rig.thrown();
        for (i, cable) in self.rig.cables.iter().enumerate() {
            let Some(c) = cable else { continue };
            let late = self.plan.late[i];
            let same = |w: &&mut Wire| w.cable.is_none() && w.late == late && w.ends() == (c.from, c.to);
            let throws = thrown[i];
            if let Some(w) = self.wires.iter_mut().flatten().find(same) {
                (w.cable, w.throws, w.jumps) = (Some(i as u8), throws, false);
            } else if let Some(free) = self.wires.iter_mut().find(|w| w.is_none()) {
                *free = Some(Wire { from: c.from, to: c.to, late, cable: Some(i as u8), throws, jumps: false, was: 0.0, gain: 0.0 });
            }
        }
        let both = self.wires.iter().flatten().filter(|w| !w.late).map(Wire::ends);
        let order = graph::sorted(both);
        self.fade_once();
        self.change = match order {
            Some(order) => {
                self.order = order;
                Change::Crossing
            }
            None => Change::Waiting,
        };
        self.listen();
    }

    /// Two fades one after the other would be a dip. So on every way through new boxes only one cable
    /// fades: the last, or the first if something behind it keeps what it hears. On a way through boxes that
    /// go it is the last.
    fn fade_once(&mut self) {
        let new = self.wires.map(|w| w.filter(|w| w.cable.is_some() && w.gain == 0.0 && !w.late));
        let came = |e: End| matches!(e, End::Box(i) if self.places[usize::from(i)].came);
        let mut soft: [bool; BOXES] =
            std::array::from_fn(|i| self.places[i].came && self.places[i].unit.as_ref().is_some_and(Unit::keeps));
        for _ in 0..BOXES {
            for w in new.iter().flatten() {
                if let (End::Box(a), End::Box(b)) = w.ends() {
                    soft[usize::from(a)] |= came(w.from) && soft[usize::from(b)];
                }
            }
        }
        // Where nothing arrives but what has been faded on its way in, there is nothing left to fade.
        let mut done = soft;
        for _ in 0..BOXES {
            for i in (0..BOXES).filter(|i| self.places[*i].came) {
                let into = || new.iter().flatten().filter(|w| w.to == End::Box(i as u8));
                let faded = |w: &Wire| matches!(w.from, End::Box(a) if done[usize::from(a)]);
                done[i] |= into().next().is_some() && into().all(faded);
            }
        }
        let is = |list: [bool; BOXES], e: End| matches!(e, End::Box(i) if list[usize::from(i)]);
        let gone = |e: End| matches!(e, End::Box(i) if !self.places[usize::from(i)].there);
        let jumps = self.wires.map(|w| {
            w.is_some_and(|w| match w.cable {
                None => gone(w.to),
                // One that has been there all the time only gets another gain.
                Some(_) if w.gain > 0.0 || w.late => false,
                Some(_) => if came(w.from) { is(done, w.from) || came(w.to) } else { came(w.to) && !is(soft, w.to) },
            })
        });
        for (w, jumps) in self.wires.iter_mut().zip(jumps) {
            if let Some(w) = w {
                w.jumps = jumps;
            }
        }
        self.places.iter_mut().for_each(|p| p.came = false);
    }

    /// Which boxes are heard now, and whose last step is needed.
    fn listen(&mut self) {
        let wires = || self.wires.iter().flatten();
        self.heard = graph::heard(wires().map(Wire::ends));
        for (i, place) in self.places.iter_mut().enumerate() {
            place.looped = self.wires.iter().flatten().any(|w| w.late && w.from == End::Box(i as u8));
            if !place.looped {
                // Nobody reads it any more, and nobody would clear it.
                place.before = [SILENCE; 2];
            }
        }
        (self.held, self.open) = ([f32::NAN; HANDS], [0.0; BOXES]);
    }

    /// The new rig is alone.
    fn finish(&mut self) {
        for w in &mut self.wires {
            *w = w.filter(|w| w.cable.is_some());
        }
        for (place, gone) in self.places.iter_mut().zip(&mut self.gone) {
            if place.old.is_some() && gone.is_none() {
                *gone = place.old.take();
            }
        }
        self.order = self.plan.order;
        self.change = Change::None;
        self.listen();
    }

    /// Whether what is on its way in has got there.
    fn arrive(&mut self) {
        let leaving = self.wires.iter().flatten().any(|w| w.cable.is_none() && !w.jumps && w.gain > 0.0);
        match self.change {
            Change::Waiting if !leaving => {
                // Now there is an order for what is left, and the new ones may come.
                for w in &mut self.wires {
                    *w = w.filter(|w| w.cable.is_some());
                }
                self.order = self.plan.order;
                self.change = Change::Crossing;
                self.listen();
            }
            Change::Crossing if !leaving && self.places.iter().all(|p| p.over() || !p.there) => self.finish(),
            _ => {}
        }
    }

    /// The switches and knobs of all places. Cheap for those that stay.
    pub fn set_knobs(&mut self, new: &Knobs) {
        for ((place, now), new) in self.places.iter_mut().zip(&mut self.knobs).zip(new) {
            // As bits: a NaN is not a change each time.
            if now.iter().zip(new).any(|(a, b)| a.to_bits() != b.to_bits()) {
                *now = *new;
                place.dial(now);
                self.held = [f32::NAN; HANDS];
            }
        }
    }

    /// Silence at once. The pedal stays where it is.
    pub fn reset(&mut self) {
        self.finish();
        self.places.iter_mut().for_each(Place::reset);
        (self.thrown, self.fresh) = (false, true);
        (self.view, self.held, self.open) = (RigView::default(), [f32::NAN; HANDS], [0.0; BOXES]);
    }

    /// Puts the pedal where it is in a new one.
    pub fn tidy(&mut self) {
        self.pedal = Pedal::at(PEDAL);
    }

    /// The foot takes all wahs somewhere.
    pub fn foot(&mut self, to: f32, seconds: f32) {
        self.pedal.go(to, seconds);
    }
    /// Where it is, 0..=1.
    pub fn pedal(&self) -> f32 {
        self.pedal.place()
    }

    /// Kicks everything that has springs.
    pub fn splash(&mut self, strength: f32) {
        for (place, heard) in self.places.iter_mut().zip(self.heard) {
            if let (Some(unit), true, true) = (&mut place.unit, place.on, heard) {
                unit.kick(KICK * strength);
            }
        }
    }

    /// Whether the box at this place has springs to kick, and somebody would hear it.
    pub fn takes_kick(&self, place: usize) -> bool {
        self.heard.get(place) == Some(&true) && self.places[place].on && self.places[place].unit.as_ref().is_some_and(Unit::kicks)
    }

    /// Kicks this one box. Nothing happens if it does not [take](Self::takes_kick) it.
    pub fn kick(&mut self, place: usize, strength: f32) {
        if !self.takes_kick(place) {
            return;
        }
        let place = &mut self.places[place];
        if !place.awake {
            // It has not been worked out since it was plugged in, and would start anew after the kick.
            place.reset();
        }
        if let Some(unit) = &mut place.unit {
            unit.kick(KICK * strength);
        }
    }

    pub fn throw(&mut self, on: bool) {
        self.thrown = on;
    }

    /// Nothing sounds, and nothing is worked out until it does: the levels of the window go down.
    pub fn rest(&mut self) {
        self.view.cables = [0.0; CABLES];
        for v in &mut self.view.boxes {
            (v.input, v.output, v.held) = (0.0, 0.0, 0.0);
        }
    }

    /// Nothing left to ring.
    pub fn idle(&self) -> bool {
        self.places.iter().all(Place::idle)
    }

    /// One step from the inputs to the output.
    pub fn process(&mut self, m: &Moment, inputs: &[Stereo; INPUTS], out: &mut Stereo) {
        let fresh = std::mem::take(&mut self.fresh);
        self.hold(m);
        self.drop(m);
        self.gains(m, fresh);
        self.step(&m.now);
        self.inputs = std::array::from_fn(|i| peak(&inputs[i]));
        for place in &mut self.places {
            if place.looped {
                place.before = place.out;
            }
        }
        for i in self.order.map(usize::from) {
            let place = &self.places[i];
            // What stood here last has faded out, but its last step is still lying about.
            let empty = !place.there && place.old.is_none();
            if self.heard[i] && !empty {
                let x = self.sum(End::Box(i as u8), inputs);
                self.places[i].run(&x, &m.now, self.most);
            } else {
                self.places[i].rest();
            }
        }
        *out = self.sum(End::Output, inputs);
        self.look();
        if self.change != Change::None {
            self.arrive();
        }
    }

    /// Everything that is plugged in here.
    fn sum(&self, to: End, inputs: &[Stereo; INPUTS]) -> Stereo {
        let mut y = [SILENCE; 2];
        for w in self.wires.iter().flatten().filter(|w| w.to == to) {
            let gain = (w.was, w.gain);
            match w.from {
                End::Input(i) => add(&mut y, &inputs[usize::from(i)], gain),
                End::Box(i) if w.late => {
                    let x = &self.places[usize::from(i)].before;
                    if gain != (0.0, 0.0) && !x.iter().all(quiet) {
                        let bent = x.map(|x| x.map(|x| (CEILING * soft(f64::from(x) * (1.0 / CEILING))) as f32));
                        add(&mut y, &bent, gain);
                    }
                }
                End::Box(i) => add(&mut y, &self.places[usize::from(i)].out, gain),
                End::Output => {}
            }
        }
        y
    }

    /// Where a hand has taken a number that stands at `at`.
    fn taken(&self, at: f32, on: Handle, m: &Moment) -> f32 {
        let pull = |(grip, up): (&Option<Grip>, f32)| {
            grip.filter(|g| g.on == on).map_or(0.0, |g| (g.to - at) * up.clamp(0.0, 1.0))
        };
        at + self.rig.hands.iter().zip(m.hands).map(pull).sum::<f32>()
    }

    /// The knobs under the hands and the feet.
    fn hold(&mut self, m: &Moment) {
        if self.held != m.hands {
            for hand in 0..HANDS {
                let Some(Grip { on: on @ Handle::Knob { place, knob }, .. }) = self.rig.hands[hand] else { continue };
                let (i, k) = (usize::from(place), usize::from(knob));
                let v = self.taken(self.knobs[i][k + 1], on, m);
                self.places[i].turn(k, v.clamp(0.0, 1.0));
            }
            self.held = m.hands;
        }
        // The first wah is the one the foot has in mind; others keep their distance to it.
        let at = self.pedal.step(self.seconds);
        let mut rests = None;
        for (place, knobs) in self.places.iter_mut().zip(&self.knobs) {
            if let Some(k) = place.unit.as_ref().and_then(Unit::foot).filter(|_| place.on) {
                let own = knobs[k + 1];
                let apart = own - *rests.get_or_insert(own);
                place.turn(k, (at + apart).clamp(0.0, 1.0));
            }
        }
    }

    /// What the pads of a desk do to the boxes.
    fn drop(&mut self, m: &Moment) {
        // Looked up in every step of a drop: a switch, a Mix or a cable may change meanwhile.
        self.cut = m.drop.then(|| cut::of(&self.rig, &self.plan.late, &self.knobs));
        for (i, place) in self.places.iter_mut().enumerate() {
            place.held = m.hold;
            place.alone = self.cut.is_some_and(|cut| cut.alone >> i & 1 == 1);
        }
    }

    /// How open each cable is by the end of this step.
    fn gains(&mut self, m: &Moment, fresh: bool) {
        let thrown = m.throw || self.thrown;
        // With the inputs closed, what is thrown has to get in all the same.
        let shut = self.cut.is_some_and(|cut| cut.inputs) && !(thrown && self.wires.iter().flatten().any(|w| w.throws));
        for i in 0..self.wires.len() {
            let Some(w) = self.wires[i] else { continue };
            let waits = self.change == Change::Waiting && w.cable.is_some() && w.gain == 0.0;
            let goal = match w.cable {
                None => if w.jumps { w.gain } else { 0.0 },
                Some(_) if waits => 0.0,
                Some(c) if self.cut.is_some_and(|cut| cut.cables >> c & 1 == 1) || shut && matches!(w.from, End::Input(_)) => 0.0,
                Some(c) => {
                    let own = self.rig.cables[usize::from(c)].map_or(0.0, |c| c.gain);
                    let v = self.taken(own, Handle::Cable(c), m).clamp(0.0, graph::LOUDEST);
                    if w.throws && thrown { v.max(1.0) } else { v }
                }
            };
            let was = if fresh || w.jumps && !waits { goal } else { w.gain };
            let jumps = w.jumps && (waits || w.cable.is_none());
            self.wires[i] = Some(Wire { was, gain: near(was, goal, self.most), jumps, ..w });
        }
    }

    /// Time goes on in the pictures of the boxes.
    fn step(&mut self, now: &Now) {
        for (place, view) in self.places.iter().zip(&mut self.view.boxes) {
            let Some(unit) = &place.unit else { continue };
            view.seconds = round(unit, now.bpm);
            view.turn = match (unit.foot(), view.seconds) {
                (Some(k), _) => unit.value(k),
                (_, 0.0) => 0.0,
                (_, s) => (view.turn + self.seconds / s).fract(),
            };
        }
    }

    fn look(&mut self) {
        for w in self.wires.iter().flatten() {
            let Some(c) = w.cable else { continue };
            let from = match w.from {
                End::Input(i) => self.inputs[usize::from(i)],
                End::Box(i) => self.places[usize::from(i)].output,
                End::Output => 0.0,
            };
            let v = &mut self.view.cables[usize::from(c)];
            *v = (*v * self.fall).max(from * w.gain);
        }
        for ((place, view), open) in self.places.iter().zip(&mut self.view.boxes).zip(&mut self.open) {
            // Held, an echo hears nothing.
            let input = if place.holds() { 0.0 } else { place.input };
            view.input = (view.input * self.fall).max(input);
            view.output = (view.output * self.fall).max(place.output);
            let squeezes = place.unit.as_ref().is_some_and(|u| u.model().key == "squeeze");
            if squeezes && view.input > 1e-3 && place.on {
                let gain = (view.output / view.input).max(1e-3);
                *open = gain.max(*open * (1.0 - self.seconds / OPEN));
                view.held = 20.0 * (gain / *open).log10();
            } else {
                view.held *= self.fall;
            }
        }
    }

    /// For the window: levels of cables, and what the boxes do.
    pub fn view(&self) -> RigView {
        let mut view = self.view;
        for (v, cable) in view.cables.iter_mut().zip(&self.rig.cables) {
            *v = if cable.is_some() { *v } else { 0.0 };
        }
        for (v, place) in view.boxes.iter_mut().zip(&self.places) {
            *v = if place.there { *v } else { Default::default() };
        }
        view
    }
}

/// Seconds in which something in the box goes round once; 0: nothing does.
fn round(unit: &Unit, bpm: f64) -> f32 {
    let model = unit.model();
    let value = |key: &str| model.knob(key).map(|k| unit.value(k));
    // A length in the time of the song, or one of its own.
    if let Some(time) = value("time") {
        return match RATE_BEATS.get(time as usize) {
            Some(beats) => (60.0 * beats / bpm) as f32,
            None => value("free").map(|ms| 0.001 * ms).or(value("hz").map(|hz| 1.0 / hz)).unwrap_or(0.0),
        };
    }
    value("rate").map_or(0.0, |hz| 1.0 / hz.max(0.01))
}
