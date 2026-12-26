//! What the factory kits play in the demo. One character per step and pad: `9` as hard as can be,
//! `1` a ghost, `.` nothing.

pub const KICK: usize = 0;
pub const SIDE: usize = 1;
pub const SNARE: usize = 2;
pub const SECOND: usize = 4;
pub const FLOOR: usize = 5;
pub const CLOSED: usize = 6;
pub const PEDAL: usize = 8;
pub const LOW: usize = 9;
pub const OPEN: usize = 10;
pub const MID: usize = 11;
pub const CRASH: usize = 13;
pub const HIGH: usize = 14;
pub const RIDE: usize = 15;

/// One hit: seconds from the start, which pad, how hard.
pub struct Event {
    pub at: f64,
    pub pad: usize,
    pub velocity: f32,
}

/// A bar: lines of steps, one per pad.
type Bar = &'static [(usize, &'static str)];

struct Groove {
    bpm: f64,
    /// Steps in a beat, and how much later every second one comes (0 even, 0.33 a triplet).
    per_beat: usize,
    swing: f64,
    bars: &'static [Bar],
}

const BREAK_A: Bar = &[(KICK, "9.7.......78...."), (SNARE, "....9..2.3..9..2"), (CLOSED, "7.4.7.4.7.5.7.4.")];
const BREAK_B: Bar = &[(KICK, "9.7.......7..8.."), (SNARE, ".2..9..2.3..9.24"), (CLOSED, "7.4.7.4.7.53...."), (OPEN, "..............8.")];
const BREAK_RIDE: Bar = &[(KICK, "9.7.......78...."), (SNARE, "....9..2.3..9..2"), (RIDE, "7.547.547.547.54"), (PEDAL, "....6.......6...")];
const FILL: Bar = &[(KICK, "9.............8."), (SNARE, "....9.35........"), (HIGH, "........96......"), (MID, "..........86...."), (LOW, "............96.."), (FLOOR, "..............98"), (CLOSED, "7.4.7...........")];
const LAST: Bar = &[(KICK, "9"), (CRASH, "9")];

const BREAK: Groove = Groove { bpm: 116.0, per_beat: 4, swing: 0.04, bars: &[BREAK_A, BREAK_B, BREAK_A, BREAK_B, BREAK_RIDE, BREAK_RIDE, BREAK_RIDE, FILL, LAST] };
const QUICK: Groove = Groove { bpm: 168.0, ..BREAK };

const DROP: Bar = &[(KICK, "........9......."), (SIDE, "........8......."), (CLOSED, "5.2.7.2.5.2.7.24"), (PEDAL, "................")];
const DROP_LOW: Bar = &[(KICK, "........9.....3."), (SIDE, "...4....8..3...."), (CLOSED, "5.2.7.2.5.2.6..."), (OPEN, "..............6.")];
const DROP_SNARE: Bar = &[(KICK, "........9......."), (SNARE, "........8......4"), (CLOSED, "5.2.7.2.5.2.7.2.")];
const DROP_FILL: Bar = &[(KICK, "........9......."), (SECOND, "9..8..7.8......."), (SNARE, "...........6.8.."), (FLOOR, "..............9.")];
const ONE_DROP: Groove = Groove { bpm: 76.0, per_beat: 4, swing: 0.16, bars: &[DROP, DROP_LOW, DROP, DROP_FILL, DROP_SNARE, DROP_LOW, LAST] };

const SWING: Bar = &[(RIDE, "7..6.47..6.4"), (PEDAL, "...7.....7.."), (KICK, "3..2..3..2.."), (SECOND, "6..5..6..5..")];
const SWING_TALK: Bar = &[(RIDE, "7..6.47..6.4"), (PEDAL, "...7.....7.."), (KICK, "3..2..3....5"), (SECOND, "6..5..6..5.."), (SNARE, "..4.....6..3")];
const BRUSHES: Groove = Groove { bpm: 128.0, per_beat: 3, swing: 0.0, bars: &[SWING_TALK, SWING, SWING_TALK, SWING, SWING_TALK, SWING_TALK, LAST] };

const OFF_BEAT: Bar = &[(KICK, "9.......8......."), (SNARE, "....8.......8..."), (CLOSED, "3.7.3.7.3.7.3.7.")];
const OFF_BEAT_B: Bar = &[(KICK, "9.......8.7....."), (SNARE, "....8..3....8.46"), (CLOSED, "3.7.3.7.3.7.3..."), (OPEN, "..............7.")];
const TWO_TONE: Groove = Groove { bpm: 148.0, per_beat: 4, swing: 0.0, bars: &[OFF_BEAT, OFF_BEAT_B, OFF_BEAT, OFF_BEAT_B, OFF_BEAT, FILL, LAST] };

pub fn for_kit(name: &str) -> Vec<Event> {
    let groove = match name {
        "One Drop" => ONE_DROP,
        "Walking Brushes" => BRUSHES,
        "Two-Tone" => TWO_TONE,
        "Break Room" => QUICK,
        _ => BREAK,
    };
    let step = 60.0 / groove.bpm / groove.per_beat as f64;
    let mut events = vec![];
    for (b, bar) in groove.bars.iter().enumerate() {
        for (pad, line) in bar.iter() {
            for (i, c) in line.chars().enumerate() {
                let Some(hard) = c.to_digit(10) else { continue };
                let late = if i % 2 == 1 { groove.swing } else { 0.0 };
                let at = (b * 4 * groove.per_beat + i) as f64 + late;
                events.push(Event { at: at * step, pad: *pad, velocity: hard as f32 / 9.0 });
            }
        }
    }
    events.sort_by(|a, b| a.at.total_cmp(&b.at));
    events
}
