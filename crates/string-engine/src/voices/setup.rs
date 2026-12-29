//! How the instrument is set up: its strings, pickups and box, from the parameters.

use crate::kind::Kind;
use crate::params::{self, body, hand, pickup, play, strings, Block, Values};
use crate::params::{BODY, HAND, PICKUP, PLAY, STRINGS};
use string_model::{BodySettings, Coil, PickupSettings, StringSettings, StringSpec, Support};

/// What the parameters say about the instrument itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// Position in `Kind::string_names`.
    pub strings: usize,
    pub string: StringSettings,
    pub sympathy: f64,
    pub drift: f32,
    /// Hz of A4.
    pub tune: f64,
    /// 0..=1, loudness of the hands.
    pub noise: f32,
    pub body: BodySettings,
    /// Microphone 0, pickup 1.
    pub blend: f32,
    pub select: usize,
    pub tone: f32,
    pub height: f32,
    pub cable: f32,
    /// A piece of foam under the strings.
    pub mute: f32,
    /// How much of the frets the pickups hear: only under a hand that slaps.
    pub clank: f64,
}

impl Setup {
    pub fn new(kind: Kind, values: &Values) -> Self {
        let table = params::table(kind);
        let get = |block: &Block, offset: usize| {
            let i = block.at(offset);
            table[i].spec.sanitize(values[i])
        };
        let wide = |block: &Block, offset: usize| f64::from(get(block, offset));
        Self {
            strings: get(&STRINGS, strings::KIND) as usize,
            string: StringSettings {
                bright: wide(&STRINGS, strings::BRIGHT),
                sustain: wide(&STRINGS, strings::SUSTAIN),
                growl: wide(&STRINGS, strings::ACTION),
                fretless: get(&STRINGS, strings::FRETLESS) >= 0.5,
                // Old flat strings under a bass say little.
                noise: wide(&PLAY, play::NOISE) * if kind == Kind::Roots { 0.4 } else { 1.0 },
            },
            sympathy: wide(&STRINGS, strings::SYMPATHY),
            drift: get(&STRINGS, strings::DRIFT),
            tune: wide(&PLAY, play::TUNE),
            noise: get(&PLAY, play::NOISE),
            body: BodySettings {
                size: wide(&BODY, body::SIZE),
                wood: wide(&BODY, body::WOOD),
                air: wide(&BODY, body::AIR),
                distance: wide(&BODY, body::DISTANCE),
                near: wide(&BODY, body::NEAR),
            },
            blend: get(&BODY, body::BLEND),
            select: get(&PICKUP, pickup::SELECT) as usize,
            tone: get(&PICKUP, pickup::TONE),
            height: get(&PICKUP, pickup::HEIGHT),
            cable: get(&PICKUP, pickup::CABLE),
            mute: get(&HAND, hand::MUTE),
            clank: match (kind == Kind::Roots && get(&PLAY, play::HAND) >= 0.5, get(&STRINGS, strings::FRETLESS) >= 0.5) {
                (false, _) => 0.0,
                (true, false) => 1.0,
                // Wood says less than steel.
                (true, true) => 0.35,
            },
        }
    }
}

pub fn spec(kind: Kind, strings: usize, string: usize) -> StringSpec {
    match kind {
        Kind::Upright => StringSpec::for_upright(strings, string),
        Kind::Roots => StringSpec::for_bass(strings, string),
        _ => {
            // The same strings on a shorter neck, tuned to the same notes, are slacker. Off the test
            // bench, with a hand holding the neck, they do not ring for as long.
            let long = StringSpec::for_guitar(strings, string);
            StringSpec { length: kind.scale_length(), sustain: 0.6 * long.sustain, ..long }
        }
    }
}

pub const fn support(kind: Kind) -> &'static Support {
    match kind {
        Kind::Upright => &Support::UPRIGHT,
        Kind::Roots => &Support::SOLID_BASS,
        _ => &Support::SOLID_GUITAR,
    }
}

/// Whether this pickup sits in a hollow box that is heard too.
pub fn is_hollow(kind: Kind, select: usize) -> bool {
    kind == Kind::Roots && select == 4
}

/// The pickups, in the order of `Kind::pickup_names`. `tone`: the knob. They ring somewhere between where they
/// do at the far end of a long old cable, which is lower than on paper and hardly a peak, and where they do
/// behind a short one.
pub fn pickup(kind: Kind, select: usize, tone: f32, height: f32, cable: f32) -> PickupSettings {
    let coil = |place: f64, width: f64, gain: f64| Coil { place, width, gain };
    let one = |c: Coil| [c, Coil::NONE];
    let (coils, long, short) = match (kind, select) {
        // The split coil of the first electric basses; a fat one under the end of the neck; two thin
        // ones; the one by the bridge; a wide one on a hollow body, nearly half way up the string.
        (Kind::Roots, 0) => (one(coil(0.140, 0.030, 1.0)), (2400.0, 1.0), (3000.0, 1.4)),
        (Kind::Roots, 1) => (one(coil(0.235, 0.045, 0.9)), (1500.0, 0.8), (2000.0, 1.0)),
        (Kind::Roots, 2) => ([coil(0.155, 0.022, 0.65), coil(0.062, 0.022, 0.65)], (3200.0, 1.15), (4200.0, 1.6)),
        (Kind::Roots, 3) => (one(coil(0.062, 0.022, 1.25)), (3300.0, 1.2), (4300.0, 1.7)),
        (Kind::Roots, _) => (one(coil(0.300, 0.050, 0.85)), (1900.0, 0.8), (2600.0, 1.0)),
        (_, 0) => (one(coil(0.158, 0.022, 1.0)), (3200.0, 1.25), (4100.0, 2.0)),
        (_, 1) => ([coil(0.158, 0.022, 0.62), coil(0.098, 0.022, 0.62)], (3500.0, 1.2), (4400.0, 1.9)),
        (_, 2) => (one(coil(0.098, 0.022, 1.05)), (3200.0, 1.25), (4100.0, 2.0)),
        (_, 3) => ([coil(0.098, 0.022, 0.68), coil(0.045, 0.022, 0.72)], (3600.0, 1.2), (4600.0, 1.9)),
        (_, 4) => (one(coil(0.045, 0.022, 1.35)), (3400.0, 1.3), (4300.0, 2.1)),
        (_, _) => ([coil(0.048, 0.020, 0.85), coil(0.066, 0.020, 0.85)], (2300.0, 1.05), (2700.0, 1.4)),
    };
    let between = |a: f64, b: f64| a * (b / a).powf(cable.into());
    let (resonance, peak) = (between(long.0, short.0), between(long.1, short.1));
    PickupSettings { coils, height: height.into(), resonance, peak, tone: tone.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pickup_in_the_list_is_somewhere_on_the_string() {
        for kind in Kind::INSTRUMENTS {
            for i in 0..kind.pickup_names().len() {
                let p = pickup(kind, i, 0.5, 0.5, 0.0);
                for c in p.coils.iter().filter(|c| c.gain != 0.0) {
                    assert!(c.place > 0.02 && c.place < 0.5 * kind.scale_length(), "{kind:?} {i}");
                }
            }
        }
    }

    #[test]
    fn strings_are_tuned_as_the_player_thinks() {
        for kind in Kind::INSTRUMENTS {
            for kinds in 0..kind.string_names().len() {
                for (i, key) in kind.tuning().iter().enumerate() {
                    let hz = 440.0 * 2f64.powf((f64::from(*key) - 69.0) / 12.0);
                    let spec = spec(kind, kinds, i);
                    assert!((spec.open_hz / hz - 1.0).abs() < 1e-3, "{kind:?} {i}: {}", spec.open_hz);
                    assert!((spec.length / kind.scale_length() - 1.0).abs() < 0.01, "{kind:?}: {}", spec.length);
                }
            }
        }
    }
}
