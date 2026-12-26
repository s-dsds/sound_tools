//! All devices with their knobs, for engines and windows that build racks out of them. Names and
//! ranges here, sound in the units.

use crate::device::{seconds, Below, Body, Boxed, Cabs, Pulse, Sent, Twin, Whole, TIMES};
use crate::*;
use dsp_kit::rates::{RATE_1_16, RATE_1_4, RATE_1_8};
use dsp_kit::spec::{Shape, Spec};

/// Most knobs a device has.
pub const KNOBS: usize = 8;

/// Where a device stands in the shop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Pedals,
    Amps,
    Speakers,
    Echoes,
    Spaces,
    Desk,
}

impl Category {
    pub const ALL: [Self; 6] = [Self::Pedals, Self::Amps, Self::Speakers, Self::Echoes, Self::Spaces, Self::Desk];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Pedals => "Pedals",
            Self::Amps => "Amps",
            Self::Speakers => "Speakers",
            Self::Echoes => "Echoes",
            Self::Spaces => "Spaces",
            Self::Desk => "Desk",
        }
    }
}

/// What can be done to a device besides turning its knobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// [`Device::kick`].
    Kick,
    /// It wants to know the note: [`Device::pitch`].
    Pitch,
    /// It follows the song: [`Device::tempo`].
    Tempo,
    /// Its knob `pedal` is what a foot moves, as fast as it likes: [`Device::turn`].
    Foot,
}

/// One device: what a window shows of it and how to make one.
pub struct DeviceSpec {
    /// Stable id for saved racks.
    pub key: &'static str,
    pub name: &'static str,
    pub category: Category,
    /// One sentence for a tooltip.
    pub hint: &'static str,
    /// At most [`KNOBS`].
    pub knobs: &'static [Spec],
    pub gestures: &'static [Gesture],
    pub(crate) make: fn(f64) -> Box<dyn Body>,
}

impl DeviceSpec {
    /// Place of a knob in the list.
    pub fn knob(&self, key: &str) -> Option<usize> {
        self.knobs.iter().position(|k| k.key == key)
    }
}

type Text = &'static str;

const fn pct(key: Text, name: Text, default: f32, hint: Text) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint }
}
const fn on(key: Text, name: Text, hint: Text) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default: 0.0, shape: Shape::Toggle, hint }
}
const fn pick(key: Text, name: Text, labels: &'static [Text], default: usize, hint: Text) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default: default as f32, shape: Shape::Choice(labels), hint }
}
const fn lin(key: Text, name: Text, [min, max, default]: [f32; 3], decimals: u8, unit: Text, hint: Text) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Linear { decimals, unit }, hint }
}
const fn dbs(key: Text, name: Text, most: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: -most, max: most, default: 0.0, shape: Shape::Linear { decimals: 1, unit: "dB" }, hint }
}
const fn log(key: Text, name: Text, [min, max, default]: [f32; 3], unit: Text, hint: Text) -> Spec {
    let decimals = if max < 100.0 { 2 } else { 0 };
    Spec { key, name, min, max, default, shape: Shape::Log { decimals, unit }, hint }
}

const LEVEL: Spec = dbs("level", "Level", 24.0, "Loudness after it.");
const MIX: Spec =
    pct("mix", "Mix", 0.25, "Up to the middle the effect joins the dry sound; from there on the dry sound goes away.");
const TIME: Spec =
    pick("time", "Time", &TIMES, RATE_1_4 + 1, "Length of an echo in the time of the song; Free: as long as Free Time says.");
const FREE: Spec = log("free", "Free Time", [20.0, 2000.0, 380.0], "ms", "Length of an echo when it does not follow the song.");
const AGE: Spec = pct("age", "Age", 0.0, "New, or played for decades: softer, darker and a little deeper.");

const AMP_KNOBS: [Spec; 7] = [
    pct("drive", "Drive", 0.3, "Clean, warm, breaking up, cooked."),
    pct("bass", "Bass", 0.5, "Tone control."),
    pct("mid", "Mid", 0.5, "Tone control."),
    pct("treble", "Treble", 0.5, "Tone control."),
    pct("sag", "Sag", 0.3, "How much hard notes make the power supply give way and swell back."),
    pct("age", "Age", 0.0, "New tubes, or tired ones: softer on top, sooner dirty, slower to recover."),
    LEVEL,
];

const CAB_KNOBS: [Spec; 3] =
    [pct("mic", "Mic Place", 0.35, "In front of the middle of the cone is bright, its edge is dark."), AGE, LEVEL];

/// An amp. `make` cannot know the model by itself, so each is written out by this.
macro_rules! amp {
    ($model:ident, $key:literal, $name:literal, $hint:literal) => {
        DeviceSpec {
            key: $key,
            name: $name,
            category: Amps,
            hint: $hint,
            knobs: &AMP_KNOBS,
            gestures: &[],
            make: |sr| {
                Twin::<Amp, ()>::boxed(sr, |u, v| {
                    let [drive, bass, mid, treble, sag, age, level, _] = *v;
                    u.set(&AmpSettings { model: AmpModel::$model, drive, bass, mid, treble, sag, level });
                    u.set_age(age);
                })
            },
        }
    };
}

/// Speakers in a box.
macro_rules! cab {
    ($kind:ident, $key:literal, $name:literal, $hint:literal) => {
        DeviceSpec {
            key: $key,
            name: $name,
            category: Speakers,
            hint: $hint,
            knobs: &CAB_KNOBS,
            gestures: &[],
            make: |sr| Cabs::boxed(CabKind::$kind, sr),
        }
    };
}

use Category::*;

/// Every device there is, by category. Racks are saved by key: names and order may change, keys not.
pub const DEVICES: &[DeviceSpec] = &[
    DeviceSpec {
        key: "squeeze",
        name: "Squeeze",
        category: Pedals,
        hint: "A compressor with a lamp inside: evens out hard and soft notes and lets them ring longer.",
        knobs: &[
            pct("amount", "Amount", 0.4, "How much it evens out."),
            pct("speed", "Speed", 0.5, "Slow lets the attack through; fast clamps it."),
            dbs("level", "Level", 12.0, "Loudness after it."),
        ],
        gestures: &[],
        make: |sr| Twin::<Comp, ()>::boxed(sr, |u, v| u.set(&CompSettings { amount: v[0], speed: v[1], level: v[2] })),
    },
    DeviceSpec {
        key: "wah",
        name: "Wah",
        category: Pedals,
        hint: "A wah pedal in four makes. A foot moves it, or the notes themselves.",
        knobs: &[
            pick("model", "Pedal", &["Weeper", "Prowler", "Velvet", "Envelope"], 0, "Vocal, wide, dark, or opened by the notes."),
            pct("pedal", "Position", 0.4, "Heel to toe."),
            log("heel", "Heel", [150.0, 1200.0, 420.0], "Hz", "How low it goes with the heel down."),
            log("toe", "Toe", [800.0, 5000.0, 2200.0], "Hz", "How high it goes with the toe down."),
            pct("reso", "Sharpness", 0.55, "How much it sings."),
            pct("depth", "Depth", 0.7, "How far loud notes open the Envelope."),
            log("foot", "Fall", [5.0, 400.0, 60.0], "ms", "How lazily the Envelope closes again."),
            pct("mix", "Mix", 1.0, "The pedal against the sound that goes past it."),
        ],
        gestures: &[Gesture::Foot],
        make: |sr| {
            Twin::<Wah, ()>::boxed(sr, |u, v| {
                let [model, pedal, heel, toe, reso, depth, foot, mix] = *v;
                u.set(&WahSettings { model: WahModel::from_index(model as usize), pedal, heel, toe, reso, depth, foot, mix })
            })
        },
    },
    DeviceSpec {
        key: "fuzz",
        name: "Fuzz",
        category: Pedals,
        hint: "Two old transistors that turn anything into wool, from soft to square; played softly they clean up.",
        knobs: &[
            pct("gain", "Fuzz", 0.6, "Soft to square."),
            pct("tone", "Tone", 0.5, "Woolly to thin."),
            pct("starve", "Battery", 0.0, "How flat the battery is: at the end it splutters."),
            Spec { max: 12.0, ..LEVEL },
        ],
        gestures: &[],
        make: |sr| Twin::<Fuzz, ()>::boxed(sr, |u, v| u.set(&FuzzSettings { gain: v[0], tone: v[1], starve: v[2], level: v[3] })),
    },
    DeviceSpec {
        key: "tremolo",
        name: "Tremolo",
        category: Pedals,
        hint: "The pulsing lamp of old amps, from a shimmer to a chopper.",
        knobs: &[
            pick("time", "Time", &TIMES, RATE_1_8, "Length of one pulse in the time of the song; Free: as fast as Speed says."),
            log("hz", "Speed", [0.5, 16.0, 5.5], "Hz", "Pulses per second when it does not follow the song."),
            pct("depth", "Depth", 0.5, "How deep it goes."),
            pct("shape", "Shape", 0.0, "Smooth to chopped."),
        ],
        gestures: &[Gesture::Tempo],
        make: Pulse::boxed,
    },
    DeviceSpec {
        key: "phaser",
        name: "Phaser",
        category: Pedals,
        hint: "Notches that wander through the sound: the four-stage pedal of funk, or two deep slow ones in a row.",
        knobs: &[
            pick("voice", "Kind", &["Four Stage", "Deep Twin"], 0, "A light sway for chords, or the slow deep one of dub."),
            log("rate", "Rate", [0.02, 10.0, 0.6], "Hz", "Sweeps per second."),
            pct("depth", "Depth", 0.7, "How far it sweeps."),
            log("center", "Middle", [100.0, 4000.0, 600.0], "Hz", "Around where it sweeps."),
            pct("feedback", "Singing", 0.25, "Soft, or sharp and vocal."),
            pct("width", "Width", 0.0, "Both sides alike, or one ahead of the other."),
            pct("mix", "Mix", 0.5, "Deepest in the middle."),
        ],
        gestures: &[],
        make: |sr| {
            Whole::<Phaser, ()>::boxed(sr, |u, v| {
                let [voice, rate, depth, center, feedback, width, mix, _] = *v;
                let voice = PhaserVoice::from_index(voice as usize);
                u.set(&PhaserSettings { voice, rate, depth, center, feedback, width, mix })
            })
        },
    },
    DeviceSpec {
        key: "swirl",
        name: "Swirl",
        category: Pedals,
        hint: "Two copies that drift apart and meet again: tape flanging of the seventies, or a British chorus of the eighties.",
        knobs: &[
            pick("voice", "Kind", &["Two Tapes", "Chorus"], 0, "One tape overtakes the other, or two dark copies sway."),
            log("rate", "Rate", [0.02, 8.0, 0.15], "Hz", "How fast they drift."),
            pct("depth", "Depth", 0.7, "How far they get away from each other."),
            pct("feedback", "Repeats", 0.1, "How much of it goes round again: hollow, then like a jet."),
            pct("width", "Width", 0.3, "Both sides alike, or against each other."),
            pct("mix", "Mix", 0.5, "Both copies are alike in the middle."),
        ],
        gestures: &[],
        make: |sr| {
            Whole::<Swirl, ()>::boxed(sr, |u, v| {
                let [voice, rate, depth, feedback, width, mix, ..] = *v;
                u.set(&SwirlSettings { voice: SwirlVoice::from_index(voice as usize), rate, depth, feedback, width, mix })
            })
        },
    },
    amp!(BlackPanel, "amp_black", "Black Panel", "American combo: clean, glassy, scooped; the tubes only give in when pushed."),
    amp!(Tweed, "amp_tweed", "Tweed", "Small old American combo: all middle, breaks up early and softly."),
    amp!(British, "amp_british", "British Crunch", "British guitar head: upper middle in front, a hard edge behind."),
    amp!(FlipTop, "amp_fliptop", "Flip-top", "Studio bass amp of the sixties: round, thick and warm."),
    amp!(SolidState, "amp_solid", "Solid State", "Transistor combo of the eighties: clean until it is not."),
    amp!(Chime, "amp_chime", "Chime", "Small British combo: rings at the top, soon gives in, jangles."),
    amp!(JazzCombo, "amp_jazz", "Jazz Combo", "One power tube and a dark little box: round and close."),
    amp!(BassTower, "amp_tower", "Bass Tower", "American bass head of three hundred watts: tight and firm, growls when pushed."),
    amp!(BassHouse, "amp_house", "Bass House", "British valve head as sound systems ran them: soft and heavy, never quite clean."),
    cab!(Open1x12, "cab_open12", "1x12 Open", "One speaker in a small open box: woody and honest."),
    cab!(Open2x12, "cab_open212", "2x12 Open", "Two speakers in an open combo: wide and glassy."),
    cab!(Open4x10, "cab_open410", "4x10 Open", "Four small speakers: quick and bright, chops like a knife."),
    cab!(Closed4x12, "cab_closed412", "4x12 Closed", "A closed wall of four: a chest and a snarl."),
    cab!(Bass1x15, "cab_bass15", "1x15 Bass", "One large bass speaker: round and deep, soft on top."),
    cab!(Bass8x10, "cab_bass810", "8x10 Bass", "Eight small ones in a sealed box: punches, and lets the very bottom go."),
    cab!(Scoop2x18, "cab_scoop18", "2x18 Scoop", "The sound system: a folded horn that pushes the bottom and hardly speaks."),
    cab!(Jazz1x12, "cab_jazz12", "1x12 Jazz", "A heavy cone in a small, nearly closed box: round and dark."),
    cab!(Chime2x12, "cab_chime212", "2x12 Chime", "Light cones and strong magnets: quick, with a soft ring at the top."),
    cab!(Wall4x15, "cab_wall415", "4x15 Wall", "A wardrobe of the sound systems: deep and broad, and still says the notes."),
    cab!(Folded1x18, "cab_folded18", "1x18 Folded", "A folded horn as tall as you: only weight, from 38 to 130 Hz."),
    DeviceSpec {
        key: "tape_echo",
        name: "Tape Echo",
        category: Echoes,
        hint: "One loop of tape. Turning the time bends what is on it; past 90 % the repeats feed themselves.",
        knobs: &[
            TIME,
            FREE,
            pct("feedback", "Repeats", 0.45, "How often it comes back; from 90 % on it holds and grows."),
            pct("tone", "Tone", 0.4, "Each repeat darker, or thinner."),
            pct("wear", "Wear", 0.35, "Wow, flutter and a tired tape."),
            pct("duck", "Duck", 0.2, "How far echoes step back while something plays."),
            pct("width", "Width", 0.4, "In the middle, or from side to side."),
            MIX,
        ],
        gestures: &[Gesture::Tempo],
        make: |sr| {
            Sent::boxed(Echo::new(sr), 7, sr, |u: &mut Echo, v, bpm| {
                let [time, free, feedback, tone, wear, duck, width, _] = *v;
                let time = seconds(time, free, bpm);
                u.set(&EchoSettings { time, feedback, tone, wear, send: 1.0, throw: false, duck, width });
            })
        },
    },
    DeviceSpec {
        key: "three_heads",
        name: "Three Heads",
        category: Echoes,
        hint: "The box on every dub record: three heads along one tape, alone or together, and springs behind them.",
        knobs: &[
            pick("heads", "Heads", &["1", "2", "3", "1 + 2", "2 + 3", "1 + 3", "All"], 6, "Which heads are heard and fed back."),
            Spec { default: RATE_1_16 as f32, hint: "Time to the first head; the others are two and three times as far.", ..TIME },
            Spec { default: 170.0, ..FREE },
            pct("feedback", "Repeats", 0.45, "How often it comes back; from 90 % on it holds and grows."),
            pct("tone", "Tone", 0.4, "Each repeat darker, or thinner."),
            pct("wear", "Wear", 0.4, "Wow, flutter and a tired tape."),
            pct("spring", "Springs", 0.3, "Loudness of the tank behind it, which hears the echoes too."),
            MIX,
        ],
        gestures: &[Gesture::Tempo, Gesture::Kick],
        make: Boxed::boxed,
    },
    DeviceSpec {
        key: "buckets",
        name: "Buckets",
        category: Echoes,
        hint: "An echo without tape: a chain of buckets hands the sound on, darker each time. Turning the time bends it at once.",
        knobs: &[
            TIME,
            FREE,
            pct("feedback", "Repeats", 0.4, "How often it comes back; from 90 % on it holds and grows."),
            pct("tone", "Tone", 0.45, "Dark, or a little less so."),
            pct("wear", "Sway", 0.25, "A slow chorus on the echoes, and some noise."),
            pct("duck", "Duck", 0.2, "How far echoes step back while something plays."),
            pct("width", "Width", 0.0, "In the middle, or from side to side."),
            MIX,
        ],
        gestures: &[Gesture::Tempo],
        make: |sr| {
            let mut echo = Echo::new(sr);
            echo.set_model(EchoModel::Buckets, Heads::First);
            Sent::boxed(echo, 7, sr, |u: &mut Echo, v, bpm| {
                let [time, free, feedback, tone, wear, duck, width, _] = *v;
                let time = seconds(time, free, bpm);
                u.set(&EchoSettings { time, feedback, tone, wear, send: 1.0, throw: false, duck, width });
            })
        },
    },
    DeviceSpec {
        key: "spring",
        name: "Spring Tank",
        category: Spaces,
        hint: "The springs at the bottom of an old amp: they drip, and they crash when somebody kicks them.",
        knobs: &[
            log("decay", "Decay", [0.3, 8.0, 2.2], "s", "How long the springs ring."),
            pct("drip", "Drip", 0.5, "Tight splashes, or long wet boings."),
            pct("tone", "Tone", 0.5, "Dark to bright."),
            MIX,
        ],
        gestures: &[Gesture::Kick],
        make: |sr| {
            Sent::boxed(Spring::new(sr), 3, sr, |u: &mut Spring, v, _| {
                // The mix is done outside, where the dry sound is.
                u.set(&SpringSettings { decay: v[0], drip: v[1], tone: v[2], mix: 1.0 })
            })
        },
    },
    DeviceSpec {
        key: "room",
        name: "Room",
        category: Spaces,
        hint: "A small real room around the instrument, from a dead booth over a tiled stairwell and a club to a hall.",
        knobs: &[
            pct("size", "Size", 0.35, "How far away the walls are."),
            log("decay", "Decay", [0.1, 4.0, 0.45], "s", "How long the room rings."),
            pct("tone", "Tone", 0.45, "Curtains and carpets, or bare tiles."),
            pct("distance", "Distance", 0.4, "Next to the instrument, or at the other end of the room."),
            Spec { default: 0.12, ..MIX },
        ],
        gestures: &[],
        make: |sr| {
            Whole::<Room, ()>::boxed(sr, |u, v| {
                let [size, decay, tone, distance, mix, ..] = *v;
                u.set(&RoomSettings { size, decay, tone, distance, mix })
            })
        },
    },
    DeviceSpec {
        key: "plate",
        name: "Steel Plate",
        category: Spaces,
        hint: "Two square metres of thin steel in a cellar: a bright, dense splash at once, then a long smooth wash.",
        knobs: &[
            log("decay", "Decay", [0.8, 4.0, 1.8], "s", "How long the plate rings."),
            pct("damper", "Damper", 0.4, "A felt held against the steel: the highs die sooner."),
            log("lowcut", "Low Cut", [20.0, 1000.0, 180.0], "Hz", "Keeps everything below out of the plate."),
            lin("predelay", "Pre-delay", [0.0, 200.0, 12.0], 0, "ms", "How long the plate waits after the dry sound."),
            Spec { default: 0.15, ..MIX },
        ],
        gestures: &[],
        make: |sr| {
            Whole::<Plate, ()>::boxed(sr, |u, v| {
                let [decay, damper, lowcut, predelay, mix, ..] = *v;
                u.set(&PlateSettings { decay, damper, lowcut, predelay, mix })
            })
        },
    },
    DeviceSpec {
        key: "tape",
        name: "Tape Machine",
        category: Desk,
        hint: "The machine everything used to be printed on: takes the edge off, holds together, adds a hump in the lows.",
        knobs: &[
            pick("speed", "Speed", &["7.5 ips", "15 ips", "30 ips"], 1, "Slow is round and deep, fast is clear and tight."),
            pct("drive", "Record", 0.35, "How loud it is recorded: a full tape rounds off the highs first."),
            pct("bump", "Bump", 0.5, "The hump of the playing head in the lows, 50 to 90 Hz by speed."),
            pct("age", "Age", 0.2, "New heads and tape, or tired ones: darker, sooner full."),
            pct("wow", "Wow", 0.2, "How unevenly the reels turn."),
            pct("hiss", "Hiss", 0.0, "The noise of the tape; it stops soon after the music."),
            LEVEL,
        ],
        gestures: &[],
        make: |sr| {
            Whole::<Tape, ()>::boxed(sr, |u, v| {
                let [speed, drive, bump, age, wow, hiss, level, _] = *v;
                u.set(&TapeSettings { speed: TapeSpeed::from_index(speed as usize), drive, bump, age, wow, hiss, level })
            })
        },
    },
    DeviceSpec {
        key: "console",
        name: "Console",
        category: Desk,
        hint: "One channel of a seventies desk, either forward and thick, or built at home: rough, narrow and heavy.",
        knobs: &[
            pick("voice", "Desk", &["British", "Jamaican"], 0, "Forward with thick middles, or rough and full of bass."),
            pct("drive", "Drive", 0.3, "How hard its transistors and transformer are pushed."),
            log("lowcut", "Low Cut", [20.0, 600.0, 20.0], "Hz", "Takes away everything below."),
            dbs("low", "Low", 15.0, "Bottom end."),
            log("mid_hz", "Mid At", [200.0, 6000.0, 1200.0], "Hz", "Where Mid works."),
            dbs("mid", "Mid", 15.0, "More or less of what lies around Mid At."),
            dbs("high", "High", 15.0, "Top end."),
            LEVEL,
        ],
        gestures: &[],
        make: |sr| {
            Whole::<Console, ()>::boxed(sr, |u, v| {
                let [voice, drive, lowcut, low, mid_hz, mid, high, level] = *v;
                let voice = ConsoleVoice::from_index(voice as usize);
                u.set(&ConsoleSettings { voice, drive, lowcut, low, mid_hz, mid, high, level })
            })
        },
    },
    DeviceSpec {
        key: "isolator",
        name: "Isolator",
        category: Desk,
        hint: "The preamp of a sound system: take the bass away, make them wait, throw it back in.",
        knobs: &[
            pct("low", "Bass", 0.5, "Everything under 150 Hz: gone at the left, level in the middle, louder at the right."),
            pct("mid", "Middle", 0.5, "150 Hz to 2.5 kHz."),
            pct("high", "Top", 0.5, "Everything over 2.5 kHz."),
            on("kill_low", "Kill Bass", "Takes the bass away at once, whatever its knob says."),
            on("kill_mid", "Kill Middle", "Takes the middle away at once."),
            on("kill_high", "Kill Top", "Takes the top away at once."),
            pick("highpass", "Big Knob", &HIGHPASS_LABELS, 0, "The stepped high-pass in front. Click it round in time."),
        ],
        gestures: &[],
        make: |sr| {
            Whole::<Isolator, ()>::boxed(sr, |u, v| {
                let [low, mid, high, a, b, c, knob, _] = *v;
                let [kill_low, kill_mid, kill_high] = [a, b, c].map(|v| v >= 0.5);
                let highpass = HIGHPASS_HZ[(knob as usize).min(HIGHPASS_HZ.len() - 1)];
                u.set(&IsolatorSettings { low, mid, high, kill_low, kill_mid, kill_high, highpass })
            })
        },
    },
    DeviceSpec {
        key: "big_knob",
        name: "Big Knob",
        category: Desk,
        hint: "The stepped high-pass of a dub desk, and a low-pass. Click it round in time.",
        knobs: &[
            pick("highpass", "Big Knob", &HIGHPASS_LABELS, 0, "Takes away everything below, with a small bump where it starts."),
            log("lowpass", "Low Pass", [60.0, 20_000.0, 20_000.0], "Hz", "Takes the top off."),
        ],
        gestures: &[],
        make: |sr| {
            Whole::<crate::Desk, ()>::boxed(sr, |u, v| {
                let highpass = HIGHPASS_HZ[(v[0] as usize).min(HIGHPASS_HZ.len() - 1)];
                u.set(&DeskSettings { highpass, lowpass: v[1] })
            })
        },
    },
    DeviceSpec {
        key: "weight",
        name: "Weight",
        category: Desk,
        hint: "Fills in the bottom octave under each note, in step with it, for big systems.",
        knobs: &[pct("amount", "Amount", 0.35, "How much it adds.")],
        gestures: &[Gesture::Pitch],
        make: Below::boxed,
    },
];

/// Contacts of the big knob; 0 is off.
pub const HIGHPASS_HZ: [f32; 11] = [0.0, 70.0, 100.0, 150.0, 250.0, 500.0, 1000.0, 2000.0, 3000.0, 5000.0, 7500.0];
const HIGHPASS_LABELS: [&str; 11] =
    ["Off", "70 Hz", "100 Hz", "150 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "3 kHz", "5 kHz", "7.5 kHz"];
