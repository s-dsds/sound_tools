//! What the controls of the club models are called and how far they go. Times are in milliseconds.

use dsp_kit::spec::{Shape, Spec};

const fn spec(key: &'static str, name: &'static str, (min, max): (f32, f32), default: f32, shape: Shape, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape, hint }
}

const ST: Shape = Shape::Linear { decimals: 2, unit: "st" };
const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
const MS: Shape = Shape::Log { decimals: 0, unit: "ms" };
/// From nothing on, so not by ratios.
const MS0: Shape = Shape::Linear { decimals: 1, unit: "ms" };
const HZ: Shape = Shape::Log { decimals: 0, unit: "Hz" };
const PART: Shape = Shape::Percent;

/// Index of each control after Tune, by model, and which of them are times a kit's Decay may stretch.
pub(crate) mod kick {
    pub const DECAY: usize = 1;
    pub const HOLD: usize = 2;
    pub const LENGTH: usize = 3;
    pub const PUNCH: usize = 4;
    pub const PUNCH_TIME: usize = 5;
    pub const KNOCK: usize = 6;
    pub const CLICK: usize = 7;
    pub const CLICK_TONE: usize = 8;
    pub const BODY: usize = 9;
    pub const FINISH: usize = 10;
    pub const DECAY_TIMES: &[usize] = &[DECAY, HOLD, LENGTH];
}

pub(crate) mod snare {
    pub const BODY: usize = 1;
    pub const BODY_DECAY: usize = 2;
    pub const BEND: usize = 3;
    pub const CRACK: usize = 4;
    pub const NOISE: usize = 5;
    pub const NOISE_HOLD: usize = 6;
    pub const NOISE_DECAY: usize = 7;
    pub const NOISE_TONE: usize = 8;
    pub const TAIL: usize = 9;
    pub const TAIL_DECAY: usize = 10;
    pub const WIDTH: usize = 11;
    pub const FINISH: usize = 12;
    pub const DECAY_TIMES: &[usize] = &[BODY_DECAY, NOISE_HOLD, NOISE_DECAY, TAIL_DECAY];
}

pub(crate) mod hat {
    pub const DECAY: usize = 1;
    pub const HOLD: usize = 2;
    pub const SOFTEN: usize = 3;
    pub const METAL: usize = 4;
    pub const TONE: usize = 5;
    pub const LOW_CUT: usize = 6;
    pub const WIDTH: usize = 7;
    pub const FINISH: usize = 8;
    pub const SECOND: usize = 9;
    pub const DECAY_TIMES: &[usize] = &[DECAY, HOLD];
}

pub(crate) mod ride {
    pub const DECAY: usize = 1;
    pub const SOFTEN: usize = 2;
    pub const METAL: usize = 3;
    pub const PING: usize = 4;
    pub const AIR: usize = 5;
    pub const TONE: usize = 6;
    pub const LOW_CUT: usize = 7;
    pub const WIDTH: usize = 8;
    pub const FINISH: usize = 9;
    pub const DECAY_TIMES: &[usize] = &[DECAY];
}

pub(crate) mod clap {
    pub const DECAY: usize = 1;
    pub const HANDS: usize = 2;
    pub const SPREAD: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const TONE: usize = 5;
    pub const WIDTH: usize = 6;
    pub const FINISH: usize = 7;
    pub const DECAY_TIMES: &[usize] = &[DECAY];
}

const FINISH_HINT: &str = "Density: how far what is quiet comes up against the peak, which stays where it is.";
const WIDTH_HINT: &str = "How different left and right are. Under 300 Hz they are always the same.";

pub(crate) static KICK: [Spec; 11] = [
    spec("tune", "Tune", (-24.0, 48.0), 0.0, ST, "Of the note it falls onto: 0 is 49 Hz, the G two octaves and a half under middle C."),
    spec("decay", "Decay", (60.0, 1200.0), 295.0, MS, "How long the body takes to fall by 60 dB once it has been held."),
    spec("hold", "Hold", (0.0, 150.0), 35.0, MS0, "How long the body stays at its full level: weight without length."),
    spec("length", "Length", (60.0, 1500.0), 600.0, MS, "Where it is cut off, softly, so that the bass can have its place back."),
    spec("punch", "Punch", (0.0, 48.0), 28.0, ST, "From how far above its note it falls."),
    spec("punch_time", "Punch time", (10.0, 150.0), 60.0, MS, "How long the fall takes: short is a tick, long is a thud."),
    spec("knock", "Knock", (0.0, 24.0), 5.0, ST, "A second, much shorter fall on top: the hard front of it."),
    spec("click", "Click", (0.0, 2.0), 1.0, PART, "Three milliseconds of noise and a push: what is heard on small speakers."),
    spec("click_tone", "Click tone", (0.0, 1.0), 0.5, PART, "Where the click lies, from a dull tap to a sharp one."),
    spec("body", "Body", (-6.0, 9.0), 5.0, DB, "More or less around 110 Hz: the chest over the sub."),
    spec("finish", "Finish", (0.0, 18.0), 6.0, DB, FINISH_HINT),
];

pub(crate) static SNARE: [Spec; 13] = [
    spec("tune", "Tune", (-24.0, 24.0), 0.0, ST, "Of the body: 0 is 195 Hz. The noise stays where it is."),
    spec("body", "Body", (-24.0, 6.0), 0.0, DB, "The tuned drum under the noise."),
    spec("body_decay", "Body decay", (10.0, 250.0), 55.0, MS, "The time in which the body falls to a third."),
    spec("bend", "Bend", (0.0, 24.0), 9.0, ST, "From how far above its note the body falls, in 30 ms."),
    spec("crack", "Crack", (0.0, 2.0), 1.0, PART, "The few milliseconds in front."),
    spec("noise", "Noise", (0.0, 2.0), 1.0, PART, "The bright layer."),
    spec("noise_hold", "Noise hold", (0.0, 200.0), 45.0, MS0, "How long the noise stays before it falls: size without a room."),
    spec("noise_decay", "Noise decay", (10.0, 400.0), 50.0, MS, "The time in which the noise then falls to a third."),
    spec("noise_tone", "Noise tone", (0.0, 1.0), 0.5, PART, "The top of the noise, from soft to airy."),
    spec("tail", "Tail", (-48.0, 0.0), -16.0, DB, "The air behind it."),
    spec("tail_decay", "Tail decay", (20.0, 600.0), 90.0, MS, "The time in which the air falls to a third."),
    spec("width", "Width", (0.0, 1.0), 0.38, PART, WIDTH_HINT),
    spec("finish", "Finish", (0.0, 18.0), 4.0, DB, FINISH_HINT),
];

pub(crate) static HAT: [Spec; 10] = [
    spec("tune", "Tune", (-24.0, 24.0), 0.0, ST, "Of the metal. The low cut stays where it is."),
    spec("decay", "Decay", (4.0, 600.0), 18.0, MS, "The time in which it falls to a third."),
    spec("hold", "Hold", (0.0, 100.0), 4.0, MS0, "How long it stays at full level first."),
    spec("soften", "Soften", (0.0, 12.0), 0.0, MS0, "How slowly it begins: 0 is a tick, 3 ms a shake."),
    spec("metal", "Metal", (0.0, 1.0), 0.4, PART, "Two dozen sines that belong to no note, against noise."),
    spec("tone", "Tone", (0.0, 1.0), 0.5, PART, "Darker or brighter."),
    spec("low_cut", "Low cut", (1000.0, 12000.0), 6500.0, HZ, "Nothing under this: the place belongs to the snare."),
    spec("width", "Width", (0.0, 1.0), 0.43, PART, WIDTH_HINT),
    spec("finish", "Finish", (0.0, 18.0), 2.0, DB, FINISH_HINT),
    spec("second", "Second grain", (0.0, 60.0), 0.0, MS0, "A second one so much later, as in a shaker. 0 is none."),
];

pub(crate) static RIDE: [Spec; 10] = [
    spec("tune", "Tune", (-24.0, 24.0), 0.0, ST, "Of the metal. The low cut stays where it is."),
    spec("decay", "Decay", (20.0, 2500.0), 220.0, MS, "The time in which it falls to a third."),
    spec("soften", "Soften", (0.0, 40.0), 0.0, MS0, "How slowly it begins: a few milliseconds make a crash of it."),
    spec("metal", "Metal", (0.0, 1.0), 0.55, PART, "Forty sines that belong to no note."),
    spec("ping", "Ping", (0.0, 1.0), 0.35, PART, "The stick on it."),
    spec("air", "Air", (0.0, 1.5), 0.3, PART, "Noise over 7 kHz, in the whole width."),
    spec("tone", "Tone", (0.0, 1.0), 0.5, PART, "Darker or brighter."),
    spec("low_cut", "Low cut", (500.0, 10000.0), 2000.0, HZ, "Nothing under this."),
    spec("width", "Width", (0.0, 1.0), 0.45, PART, WIDTH_HINT),
    spec("finish", "Finish", (0.0, 18.0), 2.0, DB, FINISH_HINT),
];

pub(crate) static CLAP: [Spec; 8] = [
    spec("tune", "Tune", (-24.0, 24.0), 0.0, ST, "Moves the whole of it up or down."),
    spec("decay", "Decay", (15.0, 500.0), 70.0, MS, "The time in which the last clap falls to a third."),
    spec("hands", "Hands", (1.0, 6.0), 4.0, Shape::Steps, "How many claps there are."),
    spec("spread", "Spread", (4.0, 25.0), 10.0, MS0, "Between one clap and the next, give or take a little on each side."),
    spec("low_cut", "Low cut", (300.0, 4000.0), 900.0, HZ, "Nothing under this."),
    spec("tone", "Tone", (0.0, 1.0), 0.5, PART, "Darker or brighter."),
    spec("width", "Width", (0.0, 1.0), 0.4, PART, WIDTH_HINT),
    spec("finish", "Finish", (0.0, 18.0), 4.0, DB, FINISH_HINT),
];
