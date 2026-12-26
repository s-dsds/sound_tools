//! What every unit can be set to. Fields carry the names, units and meaning of the parameters in
//! `string-engine/src/params.rs`, and their defaults. Units clamp whatever they are given, so any
//! value is safe. On and off is the caller's job: see [`crate::Switch`].

use bass_fx::kinds;

kinds! {
    /// `params::wah::MODELS`.
    WahModel { Weeper, Prowler, Velvet, Envelope }
}
kinds! {
    /// The first five are `params::amp::MODELS`.
    AmpModel { BlackPanel, Tweed, British, FlipTop, SolidState, BassTower, BassHouse, JazzCombo, Chime }
}
kinds! {
    /// The first eight are `params::amp::CABS`.
    CabKind {
        Off, Open1x12, Open2x12, Open4x10, Closed4x12, Bass1x15, Bass8x10, Scoop2x18, Jazz1x12, Chime2x12, Wall4x15,
        Folded1x18
    }
}

kinds! {
    /// One head and a loop of tape, three heads in a row, or a chain of buckets.
    EchoModel { Tape, ThreeHeads, Buckets }
}
kinds! {
    /// Which of three heads are listened to.
    Heads { First, Second, Third, FirstSecond, SecondThird, FirstThird, All }
}

impl Heads {
    /// Loudness of each: more of them are a little softer each.
    pub(crate) fn gains(self) -> [f64; 3] {
        match self {
            Self::First => [1.0, 0.0, 0.0],
            Self::Second => [0.0, 1.0, 0.0],
            Self::Third => [0.0, 0.0, 1.0],
            Self::FirstSecond => [0.78, 0.72, 0.0],
            Self::SecondThird => [0.0, 0.78, 0.72],
            Self::FirstThird => [0.78, 0.0, 0.72],
            Self::All => [0.68, 0.62, 0.58],
        }
    }
}
kinds! {
    /// Inches a second: 7.5, 15, 30.
    TapeSpeed { Slow, Middle, Fast }
}
kinds! {
    /// Two desks: forward and thick, or rough, narrow and heavy.
    ConsoleVoice { British, Jamaican }
}

kinds! {
    /// The four-stage pedal of funk, or two slow phasers in a row.
    PhaserVoice { FourStage, DeepTwin }
}
kinds! {
    /// Tape flanging, or a chorus.
    SwirlVoice { TwoTapes, Chorus }
}

/// A [`crate::Comp`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompSettings {
    /// 0..=1: threshold, ratio and make-up in one.
    pub amount: f32,
    /// 0..=1: slow lets the attack through, fast clamps it.
    pub speed: f32,
    /// dB, -12..=12, after it.
    pub level: f32,
}

impl Default for CompSettings {
    fn default() -> Self {
        Self { amount: 0.4, speed: 0.5, level: 0.0 }
    }
}

/// A [`crate::Wah`]. What moves the pedal is the caller's job, but for the Envelope, which listens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WahSettings {
    /// Which pedal.
    pub model: WahModel,
    /// 0..=1, heel to toe, all motion already in it. Envelope: where it rests.
    pub pedal: f32,
    /// Hz, 150..=1200.
    pub heel: f32,
    /// Hz, 800..=5000.
    pub toe: f32,
    /// 0..=1, how sharp the peak is.
    pub reso: f32,
    /// 0..=1, Envelope only: how far a loud note opens it.
    pub depth: f32,
    /// ms, 5..=400, Envelope only: how lazily it closes again.
    pub foot: f32,
    /// 0..=1, pedal against bypass.
    pub mix: f32,
}

impl Default for WahSettings {
    fn default() -> Self {
        Self { model: WahModel::Weeper, pedal: 0.4, heel: 420.0, toe: 2200.0, reso: 0.55, depth: 0.7, foot: 60.0, mix: 1.0 }
    }
}

/// A [`crate::Fuzz`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuzzSettings {
    /// 0..=1.
    pub gain: f32,
    /// 0..=1, woolly to thin.
    pub tone: f32,
    /// 0..=1, how flat the battery is.
    pub starve: f32,
    /// dB, -24..=12, after it.
    pub level: f32,
}

impl Default for FuzzSettings {
    fn default() -> Self {
        Self { gain: 0.6, tone: 0.5, starve: 0.0, level: 0.0 }
    }
}

/// An [`crate::Amp`]. Its Direct and Mic Place belong to the [`crate::Cab`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmpSettings {
    /// Which amp.
    pub model: AmpModel,
    /// 0..=1.
    pub drive: f32,
    /// 0..=1.
    pub bass: f32,
    /// 0..=1.
    pub mid: f32,
    /// 0..=1.
    pub treble: f32,
    /// 0..=1.
    pub sag: f32,
    /// dB, -24..=24, after it.
    pub level: f32,
}

impl Default for AmpSettings {
    fn default() -> Self {
        Self { model: AmpModel::BlackPanel, drive: 0.3, bass: 0.5, mid: 0.5, treble: 0.5, sag: 0.3, level: 0.0 }
    }
}

/// A [`crate::Cab`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CabSettings {
    /// Which speakers.
    pub kind: CabKind,
    /// 0..=1, from the middle of the cone to its edge.
    pub mic: f32,
    /// 0..=1, the sound of the cable against that of the microphones.
    pub direct: f32,
}

impl Default for CabSettings {
    fn default() -> Self {
        Self { kind: CabKind::Open2x12, mic: 0.35, direct: 0.0 }
    }
}

/// A [`crate::Trem`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TremSettings {
    /// Pulses per second, tempo already applied.
    pub hz: f32,
    /// 0..=1.
    pub depth: f32,
    /// 0..=1, smooth to chopped.
    pub shape: f32,
}

impl Default for TremSettings {
    fn default() -> Self {
        Self { hz: 5.5, depth: 0.5, shape: 0.0 }
    }
}

/// An [`crate::Echo`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EchoSettings {
    /// Seconds. Longer than [`crate::Echo::MAX_SECONDS`] is halved until it fits, so it stays in time.
    pub time: f32,
    /// 0..=1. From 0.9 on it feeds itself.
    pub feedback: f32,
    /// 0..=1, each round darker, or thinner.
    pub tone: f32,
    /// 0..=1, wow, flutter and a tired tape.
    pub wear: f32,
    /// 0..=1, how much goes in.
    pub send: f32,
    /// While true everything goes in, whatever `send` says.
    pub throw: bool,
    /// 0..=1, how far echoes step back while something plays.
    pub duck: f32,
    /// 0..=1, in the middle, or from side to side.
    pub width: f32,
}

impl Default for EchoSettings {
    fn default() -> Self {
        Self { time: 0.38, feedback: 0.45, tone: 0.4, wear: 0.35, send: 0.3, throw: false, duck: 0.2, width: 0.4 }
    }
}

/// A [`crate::Spring`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringSettings {
    /// Seconds, 0.3..=8, to lose 60 dB.
    pub decay: f32,
    /// 0..=1, tight splashes to long wet boings.
    pub drip: f32,
    /// 0..=1, dark to bright.
    pub tone: f32,
    /// 0..=1, loudness of the springs.
    pub mix: f32,
}

impl Default for SpringSettings {
    fn default() -> Self {
        Self { decay: 2.2, drip: 0.5, tone: 0.5, mix: 0.25 }
    }
}

/// A [`crate::Desk`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeskSettings {
    /// Hz, as in `params::dub::HIGHPASS_HZ`; 0 is off.
    pub highpass: f32,
    /// Hz; 20000 is off.
    pub lowpass: f32,
}

impl Default for DeskSettings {
    fn default() -> Self {
        Self { highpass: 0.0, lowpass: 20_000.0 }
    }
}

/// A [`crate::Weight`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightSettings {
    /// 0..=1.
    pub amount: f32,
    /// Hz, the pitch of the note sounding now; keep the last one while it rings out. 0: none yet.
    pub pitch: f32,
}

impl Default for WeightSettings {
    fn default() -> Self {
        Self { amount: 0.0, pitch: 0.0 }
    }
}

/// A [`crate::Room`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoomSettings {
    /// 0..=1: a booth, a stairwell, a club, a small hall.
    pub size: f32,
    /// Seconds, 0.1..=4, to lose 60 dB.
    pub decay: f32,
    /// 0..=1, curtains to tiles.
    pub tone: f32,
    /// 0..=1, close to the instrument, or at the other end of the room.
    pub distance: f32,
    /// 0..=1. Up to the middle the room comes in, from there on the dry sound goes away.
    pub mix: f32,
}

impl Default for RoomSettings {
    fn default() -> Self {
        Self { size: 0.35, decay: 0.45, tone: 0.45, distance: 0.4, mix: 0.12 }
    }
}

/// A [`crate::Plate`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateSettings {
    /// Seconds, 0.8..=4, to lose 60 dB in the middle.
    pub decay: f32,
    /// 0..=1: a felt held against the steel, which takes the highs first.
    pub damper: f32,
    /// Hz, 20..=1000: nothing below goes in.
    pub lowcut: f32,
    /// ms, 0..=200, before it starts.
    pub predelay: f32,
    /// 0..=1. Up to the middle the plate comes in, from there on the dry sound goes away.
    pub mix: f32,
}

impl Default for PlateSettings {
    fn default() -> Self {
        Self { decay: 1.8, damper: 0.4, lowcut: 180.0, predelay: 12.0, mix: 0.15 }
    }
}

/// A [`crate::Tape`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeSettings {
    /// How fast it runs.
    pub speed: TapeSpeed,
    /// 0..=1, how loud it is recorded; what comes back stays about as loud.
    pub drive: f32,
    /// 0..=1, the hump of the playing head in the lows; the usual one in the middle.
    pub bump: f32,
    /// 0..=1, a new machine or a tired one.
    pub age: f32,
    /// 0..=1, wow and flutter.
    pub wow: f32,
    /// 0..=1. Only while something plays.
    pub hiss: f32,
    /// dB, -24..=24, after it.
    pub level: f32,
}

impl Default for TapeSettings {
    fn default() -> Self {
        Self { speed: TapeSpeed::Middle, drive: 0.35, bump: 0.5, age: 0.2, wow: 0.2, hiss: 0.0, level: 0.0 }
    }
}

/// A [`crate::Console`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConsoleSettings {
    /// Which desk.
    pub voice: ConsoleVoice,
    /// 0..=1, how hard its first transistors are pushed.
    pub drive: f32,
    /// Hz, 20..=600.
    pub lowcut: f32,
    /// dB, -15..=15.
    pub low: f32,
    /// Hz, 200..=6000, of the next one.
    pub mid_hz: f32,
    /// dB, -15..=15.
    pub mid: f32,
    /// dB, -15..=15.
    pub high: f32,
    /// dB, -24..=24, after it.
    pub level: f32,
}

impl Default for ConsoleSettings {
    fn default() -> Self {
        Self { voice: ConsoleVoice::British, drive: 0.3, lowcut: 20.0, low: 0.0, mid_hz: 1200.0, mid: 0.0, high: 0.0, level: 0.0 }
    }
}

/// An [`crate::Isolator`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsolatorSettings {
    /// 0..=1 each: gone, level in the middle, 9 dB louder at the end.
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    /// Takes the band away whatever its knob says.
    pub kill_low: bool,
    pub kill_mid: bool,
    pub kill_high: bool,
    /// Hz, one of [`crate::HIGHPASS_HZ`]; 0 is off.
    pub highpass: f32,
}

impl Default for IsolatorSettings {
    fn default() -> Self {
        Self { low: 0.5, mid: 0.5, high: 0.5, kill_low: false, kill_mid: false, kill_high: false, highpass: 0.0 }
    }
}

/// A [`crate::Phaser`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaserSettings {
    /// Which one.
    pub voice: PhaserVoice,
    /// Hz, 0.02..=10: sweeps per second.
    pub rate: f32,
    /// 0..=1.
    pub depth: f32,
    /// Hz, 100..=4000: middle of the sweep.
    pub center: f32,
    /// 0..=1, soft or singing.
    pub feedback: f32,
    /// 0..=1, both sides alike or a quarter of a sweep apart.
    pub width: f32,
    /// 0..=1; deepest in the middle.
    pub mix: f32,
}

impl Default for PhaserSettings {
    fn default() -> Self {
        Self { voice: PhaserVoice::FourStage, rate: 0.6, depth: 0.7, center: 600.0, feedback: 0.25, width: 0.0, mix: 0.5 }
    }
}

/// A [`crate::Swirl`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwirlSettings {
    /// Which one.
    pub voice: SwirlVoice,
    /// Hz, 0.02..=8.
    pub rate: f32,
    /// 0..=1.
    pub depth: f32,
    /// 0..=1.
    pub feedback: f32,
    /// 0..=1, both sides alike or against each other.
    pub width: f32,
    /// 0..=1; both copies alike in the middle.
    pub mix: f32,
}

impl Default for SwirlSettings {
    fn default() -> Self {
        Self { voice: SwirlVoice::TwoTapes, rate: 0.15, depth: 0.7, feedback: 0.1, width: 0.3, mix: 0.5 }
    }
}

/// A [`crate::TapeBox`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeBoxSettings {
    /// Which heads are heard and fed back.
    pub heads: Heads,
    /// Seconds to the first head; the others are twice and three times as far.
    pub time: f32,
    /// 0..=1. From 0.9 on it feeds itself.
    pub feedback: f32,
    /// 0..=1, each round darker, or thinner.
    pub tone: f32,
    /// 0..=1, wow, flutter and a tired tape.
    pub wear: f32,
    /// 0..=1, loudness of the springs behind it.
    pub spring: f32,
    /// 0..=1. Up to the middle the box comes in, from there on the dry sound goes away.
    pub mix: f32,
}

impl Default for TapeBoxSettings {
    fn default() -> Self {
        Self { heads: Heads::All, time: 0.17, feedback: 0.45, tone: 0.4, wear: 0.4, spring: 0.3, mix: 0.25 }
    }
}
