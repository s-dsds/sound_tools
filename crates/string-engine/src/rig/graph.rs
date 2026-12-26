//! Boxes and cables as plain data, and what follows from the way they are connected.
//!
//! Everything here is of fixed size, so a rig is copied to the audio thread without allocating, and
//! nothing can be wrong with one that has been [`Rig::sanitized`]: any graph is legal, loops too.

use super::shelf;
pub use amp_kit::KNOBS;

/// Places for boxes.
pub const BOXES: usize = 12;
pub const CABLES: usize = 24;
/// The cable of the instrument, and the microphone in front of it (Upright only; silent on others, and in an effect the
/// same sound again).
pub const INPUTS: usize = 2;
/// Things a player moves besides the strings: the wheel, and the pressure on the keys.
pub const HANDS: usize = 2;
/// Most gain of a cable.
pub const LOUDEST: f32 = 2.0;
/// Longest name of a rig, in bytes.
pub const NAME: usize = 24;

/// Where a cable is plugged in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Input(u8),
    /// A place, 0..[`BOXES`].
    Box(u8),
    Output,
}

/// From one end to the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cable {
    pub from: End,
    pub to: End,
    /// 0..=[`LOUDEST`]; 1 changes nothing.
    pub gain: f32,
}

/// What stands at a place. Its switch and its knobs are parameters of the patch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceBox {
    /// Number of the device in [`shelf`]. Files keep its key: numbers may change between versions.
    pub device: u8,
    /// Where it is drawn.
    pub x: f32,
    pub y: f32,
}

/// Something in the rig that a hand can take hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Knob { place: u8, knob: u8 },
    /// The gain of a cable, by its place in the list.
    Cable(u8),
}

/// The wheel or the pressure takes something from where it stands towards `to`: all the way when it is
/// all the way up. `to` is 0..=1 for a knob and 0..=[`LOUDEST`] for a cable; it may lie below.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub on: Handle,
    pub to: f32,
}

/// A short text without a heap.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name([u8; NAME]);

impl Name {
    pub const EMPTY: Name = Name([0; NAME]);

    /// Names too long are cut between characters.
    pub fn new(text: &str) -> Self {
        let (mut name, mut end) = ([0; NAME], 0);
        for c in text.chars().filter(|c| !c.is_control()) {
            if end + c.len_utf8() > NAME {
                break;
            }
            c.encode_utf8(&mut name[end..]);
            end += c.len_utf8();
        }
        Self(name)
    }

    pub fn as_str(&self) -> &str {
        let end = self.0.iter().position(|b| *b == 0).unwrap_or(NAME);
        std::str::from_utf8(&self.0[..end]).unwrap_or("")
    }
}

impl std::fmt::Debug for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

/// Boxes, cables, and what the wheel and the pressure move of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rig {
    pub name: Name,
    pub boxes: [Option<DeviceBox>; BOXES],
    pub cables: [Option<Cable>; CABLES],
    /// Wheel, pressure. Only heard when the parameter says that it moves the rig.
    pub hands: [Option<Grip>; HANDS],
}

impl Rig {
    /// Nothing at all: silence.
    pub const EMPTY: Rig = Rig { name: Name::EMPTY, boxes: [None; BOXES], cables: [None; CABLES], hands: [None; HANDS] };

    /// The instrument straight into the speakers.
    pub fn straight() -> Self {
        let mut rig = Self::EMPTY;
        rig.connect(End::Input(0), End::Output, 1.0);
        rig
    }

    /// Puts a device at the first free place; None if there is no such device or no place left.
    pub fn add(&mut self, device: &str, x: f32, y: f32) -> Option<u8> {
        let device = shelf::row(device)?;
        let place = self.boxes.iter().position(Option::is_none)?;
        self.boxes[place] = Some(DeviceBox { device, x, y });
        Some(place as u8)
    }

    /// Takes a box away, and every cable and hand on it. What went through it is cut.
    pub fn remove(&mut self, place: u8) {
        if let Some(b) = self.boxes.get_mut(usize::from(place)) {
            *b = None;
            *self = self.sanitized();
        }
    }

    /// Plugs a cable in and says where it is in the list. If there is one already between these ends, it
    /// gets the new gain. None: such a cable cannot be, or there is no room for it.
    pub fn connect(&mut self, from: End, to: End, gain: f32) -> Option<usize> {
        if !self.can(from, to) {
            return None;
        }
        let at = self.between(from, to).or_else(|| self.cables.iter().position(Option::is_none))?;
        self.cables[at] = Some(Cable { from, to, gain: tidy(gain, 1.0, LOUDEST) });
        Some(at)
    }

    /// Puts the box at `place` into the middle of a cable. It says whether it could.
    pub fn insert(&mut self, cable: usize, place: u8) -> bool {
        let Some(c) = self.cables.get(cable).copied().flatten() else { return false };
        let mut rig = *self;
        rig.cables[cable] = None;
        // What comes in keeps its level, and so does what the box hears.
        let done = rig.connect(c.from, End::Box(place), c.gain).is_some() && rig.connect(End::Box(place), c.to, 1.0).is_some();
        if done {
            *self = rig;
        }
        done
    }

    /// Whether the sound that goes into this box also gets to the output around it.
    pub fn around(&self, place: usize) -> bool {
        let late = self.plan().late;
        let cables = || self.cables.iter().zip(late).filter_map(|(c, late)| c.filter(|c| !late && c.gain > 0.0));
        let here = End::Box(place as u8);
        // Everything that gets there from one input, by hops; `past`: without this box.
        let gets = |input: u8, to: End, past: bool| {
            let mut there = [false; BOXES];
            let mut found = false;
            for _ in 0..=BOXES {
                for c in cables() {
                    let from = match c.from {
                        End::Input(i) => i == input,
                        End::Box(b) => there[usize::from(b)],
                        End::Output => false,
                    };
                    if from && !(past && c.to == here) {
                        found |= c.to == to;
                        if let End::Box(b) = c.to {
                            there[usize::from(b)] = true;
                        }
                    }
                }
            }
            found
        };
        (0..INPUTS as u8).any(|i| gets(i, here, false) && gets(i, End::Output, true))
    }

    pub fn between(&self, from: End, to: End) -> Option<usize> {
        self.cables.iter().position(|c| c.is_some_and(|c| c.from == from && c.to == to))
    }

    /// The device at a place.
    pub fn device(&self, place: usize) -> Option<shelf::Model> {
        self.boxes.get(place).copied().flatten().and_then(|b| shelf::model(b.device))
    }

    /// The first box that `is` one of these.
    pub fn find(&self, is: impl Fn(&shelf::Model) -> bool) -> Option<usize> {
        (0..BOXES).find(|i| self.device(*i).is_some_and(|m| is(&m)))
    }

    /// Whether a cable may go from here to there.
    fn can(&self, from: End, to: End) -> bool {
        let there = |i: u8| self.boxes.get(usize::from(i)).is_some_and(Option::is_some);
        let starts = match from {
            End::Input(i) => usize::from(i) < INPUTS,
            End::Box(i) => there(i),
            End::Output => false,
        };
        starts
            && match to {
                End::Input(_) => false,
                End::Box(i) => there(i),
                End::Output => true,
            }
    }

    /// Without what makes no sense: devices nobody knows, cables that hang in the air, hands that hold
    /// nothing. Two cables between the same ends become one, as loud as both. Everything that stays keeps
    /// its place in the lists.
    pub fn sanitized(mut self) -> Self {
        for b in &mut self.boxes {
            *b = b.filter(|b| shelf::model(b.device).is_some());
            if let Some(b) = b {
                (b.x, b.y) = (tidy_place(b.x), tidy_place(b.y));
            }
        }
        for i in 0..CABLES {
            let Some(mut c) = self.cables[i].take() else { continue };
            if !self.can(c.from, c.to) {
                continue;
            }
            c.gain = tidy(c.gain, 1.0, LOUDEST);
            // It has been taken out itself, so what is found came before it or is a double after it.
            for j in i + 1..CABLES {
                if let Some(twin) = self.cables[j].filter(|t| (t.from, t.to) == (c.from, c.to)) {
                    c.gain = (c.gain + tidy(twin.gain, 1.0, LOUDEST)).min(LOUDEST);
                    self.cables[j] = None;
                }
            }
            self.cables[i] = Some(c);
        }
        for hand in 0..HANDS {
            self.hands[hand] = self.hands[hand].and_then(|g| {
                let (there, most) = match g.on {
                    Handle::Knob { place, knob } => {
                        (self.device(usize::from(place)).is_some_and(|m| usize::from(knob) < m.knobs.len()), 1.0)
                    }
                    Handle::Cable(i) => (self.cables.get(usize::from(i)).is_some_and(Option::is_some), LOUDEST),
                };
                there.then_some(Grip { on: g.on, to: tidy(g.to, 1.0, most) })
            });
        }
        self
    }

    pub fn plan(&self) -> Plan {
        Plan::of(self)
    }
}

fn tidy(v: f32, or: f32, most: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, most) } else { or }
}

fn tidy_place(v: f32) -> f32 {
    if v.is_finite() { v.clamp(-10_000.0, 10_000.0) } else { 0.0 }
}

/// What the cables of a rig mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// All places, so that whatever feeds a box comes before it, loops apart.
    pub order: [u8; BOXES],
    /// Cables that close a loop: they deliver what was, not what is.
    pub late: [bool; CABLES],
    /// Whether anything of a box gets to the output.
    pub heard: [bool; BOXES],
}

impl Plan {
    /// A walk along the cables, from the inputs, in the order of the list. A cable that comes back to a box
    /// the walk is still in the middle of closes a loop: so it is the way back that is late, not the way in,
    /// and of two equal ways the one plugged in first is the way in.
    pub fn of(rig: &Rig) -> Self {
        let mut walk = Walk { rig, state: [State::New; BOXES], late: [false; CABLES] };
        for i in 0..INPUTS as u8 {
            walk.from(End::Input(i));
        }
        // Boxes nobody feeds: a spring that only gets kicked.
        for i in 0..BOXES {
            walk.enter(i);
        }
        let late = walk.late;
        let edges = || rig.cables.iter().enumerate().filter(|(i, _)| !late[*i]).filter_map(|(_, c)| *c).map(|c| (c.from, c.to));
        // Without the late ones there is no loop left, so there is an order.
        let order = sorted(edges()).unwrap_or(std::array::from_fn(|i| i as u8));
        let heard = heard(rig.cables.iter().flatten().map(|c| (c.from, c.to)));
        Self { order, late, heard }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    New,
    Open,
    Done,
}

struct Walk<'a> {
    rig: &'a Rig,
    state: [State; BOXES],
    late: [bool; CABLES],
}

impl Walk<'_> {
    fn enter(&mut self, place: usize) {
        if self.state[place] == State::New {
            self.state[place] = State::Open;
            self.from(End::Box(place as u8));
            self.state[place] = State::Done;
        }
    }

    /// Never deeper than there are boxes.
    fn from(&mut self, end: End) {
        for i in 0..CABLES {
            let Some(Cable { from, to: End::Box(to), .. }) = self.rig.cables[i] else { continue };
            let to = usize::from(to);
            if from == end && to < BOXES {
                match self.state[to] {
                    State::Open => self.late[i] = true,
                    _ => self.enter(to),
                }
            }
        }
    }
}

/// All places in an order that has the start of each cable before its end; None if there is a loop.
pub(super) fn sorted(edges: impl Iterator<Item = (End, End)>) -> Option<[u8; BOXES]> {
    // Bit j of `needs[i]`: j comes before i.
    let mut needs = [0u32; BOXES];
    for edge in edges {
        if let (End::Box(from), End::Box(to)) = edge {
            needs[usize::from(to)] |= 1 << from;
        }
    }
    let (mut order, mut done) = ([0; BOXES], 0u32);
    for next in &mut order {
        let ready = (0..BOXES).find(|&i| done & 1 << i == 0 && needs[i] & !done == 0)?;
        *next = ready as u8;
        done |= 1 << ready;
    }
    Some(order)
}

/// The boxes from which one gets to the output.
pub(super) fn heard(edges: impl Iterator<Item = (End, End)> + Clone) -> [bool; BOXES] {
    let mut heard = [false; BOXES];
    for _ in 0..BOXES {
        for edge in edges.clone() {
            match edge {
                (End::Box(from), End::Output) => heard[usize::from(from)] = true,
                (End::Box(from), End::Box(to)) => heard[usize::from(from)] |= heard[usize::from(to)],
                _ => {}
            }
        }
    }
    heard
}

#[cfg(test)]
mod tests {
    use super::*;
    use End::{Box as At, Input, Output};

    /// `n` boxes without cables.
    fn boxes(n: usize) -> Rig {
        let mut rig = Rig::EMPTY;
        for i in 0..n {
            assert_eq!(rig.add("squeeze", 0.0, 0.0), Some(i as u8));
        }
        rig
    }

    fn wired(n: usize, cables: &[(End, End)]) -> Rig {
        let mut rig = boxes(n);
        for (from, to) in cables {
            rig.connect(*from, *to, 1.0).unwrap();
        }
        rig
    }

    fn place(plan: &Plan, i: u8) -> usize {
        plan.order.iter().position(|o| *o == i).unwrap()
    }

    /// A small generator, so that a failure can be repeated.
    struct Dice(u32);
    impl Dice {
        fn below(&mut self, n: u32) -> u32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 16) % n
        }
        /// Also ends that do not exist.
        fn end(&mut self) -> End {
            match self.below(8) {
                0 | 1 => Input(self.below(3) as u8),
                2 => Output,
                _ => At(self.below(BOXES as u32 + 2) as u8),
            }
        }
    }

    fn any(dice: &mut Dice) -> Rig {
        let mut rig = Rig::EMPTY;
        for b in &mut rig.boxes {
            *b = (dice.below(4) > 0).then(|| DeviceBox { device: dice.below(60) as u8, x: f32::NAN, y: 0.0 });
        }
        for c in &mut rig.cables {
            let gain = [0.0, 0.5, 2.0, 9.0, -1.0, f32::NAN][dice.below(6) as usize];
            *c = (dice.below(5) > 0).then(|| Cable { from: dice.end(), to: dice.end(), gain });
        }
        rig.hands = [Some(Grip { on: Handle::Cable(dice.below(30) as u8), to: f32::INFINITY }), None];
        rig
    }

    #[test]
    fn a_row_of_boxes_runs_from_the_input_to_the_output() {
        let plan = wired(3, &[(At(0), Output), (At(2), At(1)), (Input(0), At(2)), (At(1), At(0))]).plan();
        assert!(place(&plan, 2) < place(&plan, 1) && place(&plan, 1) < place(&plan, 0), "{plan:?}");
        assert_eq!((plan.late, &plan.heard[..4]), ([false; CABLES], &[true, true, true, false][..]));
    }

    #[test]
    fn the_way_back_is_late_and_not_the_way_in() {
        // Dry, echo, springs, and from the springs back into the echo, in two orders of plugging in.
        let there = [(Input(0), At(0)), (At(0), Output), (At(0), At(1)), (At(1), At(2)), (At(2), Output), (At(2), At(1))];
        let plan = wired(3, &there).plan();
        assert_eq!(plan.late.iter().position(|l| *l), Some(5));
        assert_eq!(plan.late.iter().filter(|l| **l).count(), 1);
        let mut other = there;
        other.reverse();
        let plan = wired(3, &other).plan();
        assert_eq!((plan.late.iter().position(|l| *l), place(&plan, 1) < place(&plan, 2)), (Some(0), true));
    }

    #[test]
    fn a_box_may_feed_itself() {
        let plan = wired(1, &[(Input(0), At(0)), (At(0), At(0)), (At(0), Output)]).plan();
        assert_eq!(&plan.late[..3], &[false, true, false]);
    }

    #[test]
    fn what_does_not_get_out_is_not_heard() {
        let plan = wired(4, &[(Input(0), At(0)), (At(0), At(1)), (At(1), At(1)), (At(2), At(3)), (At(3), Output)]).plan();
        assert_eq!(&plan.heard[..4], &[false, false, true, true], "a box nobody feeds may still be kicked");
    }

    #[test]
    fn cables_in_the_air_and_unknown_devices_go_and_all_else_keeps_its_place() {
        let mut rig = boxes(3);
        rig.boxes[1] = Some(DeviceBox { device: 250, x: 0.0, y: f32::INFINITY });
        let ends = [
            (Input(0), At(1)),
            (Output, At(0)),
            (Input(0), At(0)),
            (At(0), Input(0)),
            (At(2), Output),
            (Input(7), At(0)),
            (At(40), At(0)),
        ];
        for (c, (from, to)) in rig.cables.iter_mut().zip(ends) {
            *c = Some(Cable { from, to, gain: 1.0 });
        }
        rig.hands = [Some(Grip { on: Handle::Cable(4), to: 5.0 }), Some(Grip { on: Handle::Knob { place: 1, knob: 0 }, to: 1.0 })];
        let clean = rig.sanitized();
        let left: Vec<usize> = (0..CABLES).filter(|i| clean.cables[*i].is_some()).collect();
        assert_eq!((left, clean.boxes[1]), (vec![2, 4], None));
        assert_eq!(clean.hands, [Some(Grip { on: Handle::Cable(4), to: LOUDEST }), None]);
    }

    #[test]
    fn two_cables_between_the_same_ends_are_one_as_loud_as_both() {
        let mut rig = boxes(1);
        for i in [3, 5, 9] {
            rig.cables[i] = Some(Cable { from: Input(0), to: At(0), gain: 0.75 });
        }
        let clean = rig.sanitized();
        assert_eq!(clean.cables.iter().flatten().count(), 1);
        assert_eq!(clean.cables[3].unwrap().gain, LOUDEST);
    }

    #[test]
    fn a_box_goes_into_the_middle_of_a_cable_and_out_again() {
        let mut rig = Rig::straight();
        let place = rig.add("wah", 1.0, 2.0).unwrap();
        assert!(rig.insert(0, place) && !rig.insert(7, place));
        assert_eq!((rig.between(Input(0), Output), rig.cables.iter().flatten().count()), (None, 2));
        rig.remove(place);
        assert_eq!((rig.cables.iter().flatten().count(), rig.boxes[0]), (0, None));
    }

    #[test]
    fn any_graph_has_an_order_once_the_late_cables_are_out_of_the_way() {
        let mut dice = Dice(7);
        let (mut loops, mut some) = (0, 0);
        for round in 0..20_000 {
            let rig = any(&mut dice).sanitized();
            assert_eq!(rig.sanitized(), rig, "round {round}");
            let plan = rig.plan();
            let mut all = plan.order;
            all.sort_unstable();
            assert_eq!(all, std::array::from_fn(|i| i as u8), "every place once");
            for (c, late) in rig.cables.iter().zip(plan.late) {
                let Some(c) = c else { continue };
                assert!((0.0..=LOUDEST).contains(&c.gain));
                loops += usize::from(late);
                some += 1;
                if let (At(from), At(to)) = (c.from, c.to) {
                    // And a late one goes back indeed: it is not late for nothing.
                    assert_eq!(late, place(&plan, from) >= place(&plan, to), "round {round}: {rig:?}");
                }
            }
        }
        assert!(loops > 1000 && some > 10 * loops, "{loops} loops in {some} cables");
    }
}
