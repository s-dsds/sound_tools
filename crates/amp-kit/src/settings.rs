//! What every unit can be set to. Fields carry the names, units and meaning of the parameters in
//! `string-engine/src/params.rs`, and their defaults. Units clamp whatever they are given, so any
//! value is safe. On and off is the caller's job: see [`crate::Switch`].

use bass_fx::kinds;

kinds! {
    /// `params::wah::MODELS`.
    WahModel { Weeper, Shaft, Clyde, AutoMu }
}
kinds! {
    /// `params::amp::MODELS`.
    AmpModel { BlackPanel, Tweed, British, FlipTop, SolidState }
}
kinds! {
    /// `params::amp::CABS`.
    CabKind { Off, Open1x12, Open2x12, Open4x10, Closed4x12, Bass1x15, Bass8x10, Scoop2x18 }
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

/// A [`crate::Wah`]. What moves the pedal is the caller's job, but for the Auto Mu, which listens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WahSettings {
    /// Which pedal.
    pub model: WahModel,
    /// 0..=1, heel to toe, all motion already in it. Auto Mu: where it rests.
    pub pedal: f32,
    /// Hz, 150..=1200.
    pub heel: f32,
    /// Hz, 800..=5000.
    pub toe: f32,
    /// 0..=1, how sharp the peak is.
    pub reso: f32,
    /// 0..=1, Auto Mu only: how far a loud note opens it.
    pub depth: f32,
    /// ms, 5..=400, Auto Mu only: how lazily it closes again.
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
