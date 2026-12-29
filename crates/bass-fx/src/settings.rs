//! What every unit can be set to. Fields carry the names, units and meaning of the parameters in
//! `bass-engine/src/params.rs`. Units clamp whatever they are given, so any value is safe.

/// Enums whose variants are in the order of the parameter's labels; the first is the default.
#[macro_export]
macro_rules! kinds {
    ($(#[$doc:meta])* $name:ident { $($variant:ident),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }
        impl $name {
            /// Every kind, in label order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// The kind at `index` of the parameter's labels; past the end, the last one.
            pub fn from_index(index: usize) -> Self {
                Self::ALL[index.min(Self::ALL.len() - 1)]
            }
        }
        impl Default for $name {
            fn default() -> Self {
                Self::ALL[0]
            }
        }
    };
}

kinds! {
    /// `params::FILTERS`.
    FilterKind { Ladder24, Ladder12, Acid, Low12, Low24, Band12, Band24, High12, High24, Notch, Peak, CombPlus, CombMinus, Phaser, Vowel, Scream, Zap, NotchRow }
}
kinds! {
    /// `params::dist::KINDS`.
    DistKind { Tube, SoftClip, HardClip, Diode, Foldback, SineFold, Rectify, Bitcrush, Downsample }
}
kinds! {
    /// `params::phaser::KINDS`.
    PhaserKind { Phaser, Flanger, BarberPole }
}

/// A [`crate::Filter`]. `on` and key tracking are the caller's job.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterSettings {
    /// What kind of filter.
    pub kind: FilterKind,
    /// Hz, key tracking already applied.
    pub cutoff: f32,
    /// 0..=1.
    pub reso: f32,
    /// 0..=1.
    pub drive: f32,
    /// 0..=1. Vowel: A E I O U. Phaser, notch row: spacing. Comb: damping. Zap: sections. Others: how much low end survives resonance.
    pub morph: f32,
    /// 0..=1.
    pub mix: f32,
    /// dB, -24..=24, on the mixed output.
    pub level: f32,
}

impl Default for FilterSettings {
    fn default() -> Self {
        Self { kind: FilterKind::Ladder24, cutoff: 800.0, reso: 0.2, drive: 0.0, morph: 0.0, mix: 1.0, level: 0.0 }
    }
}

/// A [`crate::Dist`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistSettings {
    /// How it breaks up.
    pub kind: DistKind,
    /// 0..=1 is 0 to 48 dB.
    pub drive: f32,
    /// -1..=1.
    pub bias: f32,
    /// -1..=1.
    pub tone: f32,
    /// 0..=1.
    pub mix: f32,
    /// Lows under this, in Hz, stay out of the distortion. 20 is off.
    pub lowcut: f32,
}

impl Default for DistSettings {
    fn default() -> Self {
        Self { kind: DistKind::Tube, drive: 0.3, bias: 0.0, tone: 0.0, mix: 1.0, lowcut: 20.0 }
    }
}

/// A [`crate::Squash`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SquashSettings {
    /// 0..=1.
    pub depth: f32,
    /// 0..=1.
    pub up: f32,
    /// 0..=1.
    pub down: f32,
    /// 0.1..=10, multiplies attack and release: higher is slower.
    pub time: f32,
    /// dB, -24..=24.
    pub low: f32,
    /// dB, -24..=24.
    pub mid: f32,
    /// dB, -24..=24.
    pub high: f32,
}

impl Default for SquashSettings {
    fn default() -> Self {
        Self { depth: 0.5, up: 1.0, down: 1.0, time: 1.0, low: 0.0, mid: 0.0, high: 0.0 }
    }
}

/// A [`crate::Hyper`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HyperSettings {
    /// Hz.
    pub rate: f32,
    /// 0..=1.
    pub detune: f32,
    /// 0..=1.
    pub size: f32,
    /// 0..=1.
    pub mix: f32,
}

impl Default for HyperSettings {
    fn default() -> Self {
        Self { rate: 0.6, detune: 0.3, size: 0.3, mix: 0.4 }
    }
}

/// A [`crate::Phaser`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaserSettings {
    /// What sweeps.
    pub kind: PhaserKind,
    /// Hz.
    pub rate: f32,
    /// 0..=1.
    pub depth: f32,
    /// Hz.
    pub center: f32,
    /// -1..=1.
    pub feedback: f32,
    /// 0..=1.
    pub mix: f32,
}

impl Default for PhaserSettings {
    fn default() -> Self {
        Self { kind: PhaserKind::Phaser, rate: 0.3, depth: 0.5, center: 700.0, feedback: 0.4, mix: 0.5 }
    }
}

/// A [`crate::Shifter`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShifterSettings {
    /// Hz, -1000..=1000.
    pub shift: f32,
    /// 0..=1.
    pub feedback: f32,
    /// 0..=1.
    pub mix: f32,
}

impl Default for ShifterSettings {
    fn default() -> Self {
        Self { shift: 0.0, feedback: 0.0, mix: 0.5 }
    }
}

/// An [`crate::Eq`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    /// Hz.
    pub low_freq: f32,
    /// dB, -18..=18.
    pub low: f32,
    /// Hz.
    pub mid_freq: f32,
    /// dB, -18..=18.
    pub mid: f32,
    /// 0.3..=12.
    pub mid_q: f32,
    /// Hz.
    pub high_freq: f32,
    /// dB, -18..=18.
    pub high: f32,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self { low_freq: 120.0, low: 0.0, mid_freq: 900.0, mid: 0.0, mid_q: 1.0, high_freq: 5000.0, high: 0.0 }
    }
}

/// A [`crate::Delay`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DelaySettings {
    /// Seconds. Longer than [`crate::Delay::MAX_SECONDS`] is halved until it fits, so it stays in time.
    pub time: f32,
    /// 0..=1.
    pub feedback: f32,
    /// 0..=1.
    pub pingpong: f32,
    /// -1..=1.
    pub tone: f32,
    /// 0..=1.
    pub duck: f32,
    /// 0..=1, loudness of the echoes; the dry sound stays as it is.
    pub mix: f32,
}

impl Default for DelaySettings {
    fn default() -> Self {
        Self { time: 0.35, feedback: 0.35, pingpong: 0.5, tone: 0.0, duck: 0.5, mix: 0.25 }
    }
}

/// A [`crate::Reverb`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbSettings {
    /// 0..=1.
    pub size: f32,
    /// Seconds, 0.1..=20.
    pub decay: f32,
    /// 0..=1.
    pub damp: f32,
    /// Hz.
    pub lowcut: f32,
    /// 0..=1.
    pub duck: f32,
    /// 0..=1, loudness of the space; the dry sound stays as it is.
    pub mix: f32,
}

impl Default for ReverbSettings {
    fn default() -> Self {
        Self { size: 0.5, decay: 1.5, damp: 0.4, lowcut: 250.0, duck: 0.3, mix: 0.2 }
    }
}

/// A [`crate::Split`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitSettings {
    /// Hz, 40..=400.
    pub freq: f32,
}

impl Default for SplitSettings {
    fn default() -> Self {
        Self { freq: 90.0 }
    }
}

/// An [`crate::Output`]. The pump is the caller's gain, applied before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutputSettings {
    /// dB, -60..=12; -60 is silence. Applied here, before the clip.
    pub volume: f32,
    /// 0..=1: mono, as it is, extra wide. Acts on the difference of the sides, so a mono low end stays put.
    pub width: f32,
    /// 0..=1.
    pub clip: f32,
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self { volume: -6.0, width: 0.5, clip: 0.3 }
    }
}
