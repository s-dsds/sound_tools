//! What the parameters mean for the units of the rack.

use crate::kind::Kind;
use crate::params::{self, amp, comp, dub, echo, fuzz, master, phaser, pickup, room, spring, trem, wah, Block, Values};
use crate::params::{AMP, COMP, DUB, ECHO, FUZZ, MASTER, PHASER, PICKUP, ROOM, SPRING, TREM, WAH};
use amp_kit::{
    AmpModel, AmpSettings, CabKind, CabSettings, CompSettings, DeskSettings, EchoSettings, FuzzSettings, SpringSettings, TremSettings,
    WahModel, WahSettings, WeightSettings,
};
use bass_fx::{OutputSettings, PhaserKind, PhaserSettings, ReverbSettings};
use dsp_kit::rates::RATE_BEATS;

/// How loud the instrument goes into the pedals and the amp, and how loud all of it comes out, so
/// that the four are alike. Found by measuring: see `examples/instrument-probe`.
#[derive(Clone, Copy, Debug)]
pub struct Trim {
    pub cable: f32,
    pub out: f32,
}

pub const fn trim(kind: Kind) -> Trim {
    match kind {
        Kind::Upright => Trim { cable: 1.2, out: 1.3 },
        Kind::Offbeat => Trim { cable: 0.55, out: 1.25 },
        Kind::Wacka => Trim { cable: 0.45, out: 2.2 },
        Kind::Roots => Trim { cable: 1.6, out: 1.15 },
    }
}

/// Everything the rack is set to, with nothing in it that moves by itself.
#[derive(Clone, Copy, Debug)]
pub struct Sound {
    pub comp: (bool, CompSettings),
    pub wah: (bool, WahSettings),
    pub fuzz: (bool, FuzzSettings),
    /// Fuzz first, then the wah.
    pub after_fuzz: bool,
    pub phaser: (bool, PhaserSettings),
    pub amp: (bool, AmpSettings),
    pub cab: CabSettings,
    pub trem: (bool, TremSettings),
    /// Beats of one pulse when it follows the song.
    pub trem_beats: Option<f64>,
    pub echo: (bool, EchoSettings),
    pub echo_beats: Option<f64>,
    pub spring: (bool, SpringSettings),
    pub desk: DeskSettings,
    pub sends_only: bool,
    pub room: ReverbSettings,
    pub weight: f32,
    pub output: OutputSettings,
    pub hum: f32,
}

impl Sound {
    pub fn new(kind: Kind, values: &Values) -> Self {
        let table = params::table(kind);
        let get = |block: &Block, offset: usize| {
            let i = block.at(offset);
            table[i].spec.sanitize(values[i])
        };
        let on = |block: &Block, offset: usize| get(block, offset) >= 0.5;
        let beats = |block: &Block, offset: usize| RATE_BEATS[(get(block, offset) as usize).min(RATE_BEATS.len() - 1)];
        let bass = !kind.is_guitar();
        let size = get(&ROOM, room::SIZE);
        Self {
            comp: (
                on(&COMP, comp::ON),
                CompSettings { amount: get(&COMP, comp::AMOUNT), speed: get(&COMP, comp::SPEED), level: get(&COMP, comp::LEVEL) },
            ),
            wah: (
                on(&WAH, wah::ON),
                WahSettings {
                    model: WahModel::from_index(get(&WAH, wah::MODEL) as usize),
                    pedal: get(&WAH, wah::PEDAL),
                    heel: get(&WAH, wah::HEEL),
                    toe: get(&WAH, wah::TOE),
                    reso: get(&WAH, wah::RESO),
                    depth: get(&WAH, wah::DEPTH),
                    foot: get(&WAH, wah::FOOT),
                    mix: get(&WAH, wah::MIX),
                },
            ),
            fuzz: (
                on(&FUZZ, fuzz::ON),
                FuzzSettings {
                    gain: get(&FUZZ, fuzz::GAIN),
                    tone: get(&FUZZ, fuzz::TONE),
                    starve: get(&FUZZ, fuzz::STARVE),
                    level: get(&FUZZ, fuzz::LEVEL),
                },
            ),
            after_fuzz: on(&WAH, wah::AFTER_FUZZ),
            phaser: (
                on(&PHASER, phaser::ON),
                PhaserSettings {
                    kind: PhaserKind::Phaser,
                    rate: get(&PHASER, phaser::RATE),
                    depth: get(&PHASER, phaser::DEPTH),
                    // Where the old orange boxes sweep; lower, a bass has something to phase too.
                    center: if bass { 480.0 } else { 850.0 },
                    feedback: 0.85 * get(&PHASER, phaser::FEEDBACK),
                    mix: get(&PHASER, phaser::MIX),
                },
            ),
            amp: (
                on(&AMP, amp::ON),
                AmpSettings {
                    model: AmpModel::from_index(get(&AMP, amp::MODEL) as usize),
                    drive: get(&AMP, amp::DRIVE),
                    bass: get(&AMP, amp::BASS),
                    mid: get(&AMP, amp::MID),
                    treble: get(&AMP, amp::TREBLE),
                    sag: get(&AMP, amp::SAG),
                    level: get(&AMP, amp::LEVEL),
                },
            ),
            cab: CabSettings {
                kind: CabKind::from_index(get(&AMP, amp::CAB) as usize),
                mic: get(&AMP, amp::MIC),
                direct: get(&AMP, amp::DIRECT),
            },
            trem: (
                on(&TREM, trem::ON),
                TremSettings { hz: get(&TREM, trem::HZ), depth: get(&TREM, trem::DEPTH), shape: get(&TREM, trem::SHAPE) },
            ),
            trem_beats: on(&TREM, trem::SYNC).then(|| beats(&TREM, trem::RATE)),
            echo: (
                on(&ECHO, echo::ON),
                EchoSettings {
                    time: get(&ECHO, echo::MS) * 0.001,
                    feedback: get(&ECHO, echo::FEEDBACK),
                    tone: get(&ECHO, echo::TONE),
                    wear: get(&ECHO, echo::WEAR),
                    send: get(&ECHO, echo::SEND),
                    throw: on(&ECHO, echo::THROW),
                    duck: get(&ECHO, echo::DUCK),
                    width: get(&ECHO, echo::WIDTH),
                },
            ),
            echo_beats: on(&ECHO, echo::SYNC).then(|| beats(&ECHO, echo::TIME)),
            spring: (
                on(&SPRING, spring::ON),
                SpringSettings {
                    decay: get(&SPRING, spring::DECAY),
                    drip: get(&SPRING, spring::DRIP),
                    tone: get(&SPRING, spring::TONE),
                    mix: get(&SPRING, spring::MIX),
                },
            ),
            desk: DeskSettings {
                highpass: dub::HIGHPASS_HZ[(get(&DUB, dub::HIGHPASS) as usize).min(dub::HIGHPASS_HZ.len() - 1)],
                lowpass: get(&DUB, dub::LOWPASS),
            },
            sends_only: on(&DUB, dub::SENDS_ONLY),
            // From a booth with blankets to a hall. Lows stay out of it: a room full of bass is mud.
            room: ReverbSettings {
                size: 0.12 + 0.75 * size,
                decay: 0.28 * 11f32.powf(size),
                damp: 0.62 - 0.27 * size,
                lowcut: if bass { 140.0 } else { 220.0 },
                duck: 0.0,
                mix: get(&ROOM, room::MIX),
            },
            weight: get(&MASTER, master::WEIGHT),
            output: OutputSettings { volume: get(&MASTER, master::VOLUME), width: get(&MASTER, master::WIDTH), clip: get(&MASTER, master::CLIP) },
            hum: if kind == Kind::Upright { 0.0 } else { get(&PICKUP, pickup::HUM) },
        }
    }

    /// The echo as it runs now: at this tempo, and `wheel` further open.
    pub fn echo_now(&self, bpm: f64, wheel: f32, throw: bool) -> EchoSettings {
        let (on, s) = self.echo;
        let send = if on { s.send } else { 0.0 };
        EchoSettings {
            time: self.echo_beats.map_or(s.time, |b| (b * 60.0 / bpm) as f32),
            send: send + (1.0 - send) * wheel,
            throw: s.throw || throw,
            // Turned off, it only plays out what is in it, and that has to end.
            feedback: if on { s.feedback } else { s.feedback.min(LAST) },
            ..s
        }
    }

    pub fn trem_now(&self, bpm: f64, wheel: f32) -> TremSettings {
        let (on, s) = self.trem;
        let depth = if on { s.depth } else { 0.0 };
        TremSettings { hz: self.trem_beats.map_or(s.hz, |b| (bpm / 60.0 / b) as f32), depth: depth + (1.0 - depth) * wheel, ..s }
    }

    pub fn weight_now(&self, pitch: f32) -> WeightSettings {
        WeightSettings { amount: self.weight, pitch }
    }
}

/// Most feedback of an echo that is turned off.
const LAST: f32 = 0.6;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::Patch;

    #[test]
    fn synced_times_follow_the_tempo() {
        let patch = Patch::init(Kind::Roots).with("echo_on", 1.0).with("echo_time", dsp_kit::rates::RATE_1_4 as f32);
        let s = Sound::new(Kind::Roots, &patch.values);
        assert!((s.echo_now(120.0, 0.0, false).time - 0.5).abs() < 1e-6);
        assert!((s.echo_now(75.0, 0.0, false).time - 0.8).abs() < 1e-6);
        let s = Sound::new(Kind::Roots, &patch.with("echo_sync", 0.0).with("echo_ms", 250.0).values);
        assert!((s.echo_now(75.0, 0.0, false).time - 0.25).abs() < 1e-6);
    }

    #[test]
    fn an_echo_that_is_off_takes_nothing_in_but_what_is_thrown() {
        let s = Sound::new(Kind::Roots, &Patch::init(Kind::Roots).with("echo_on", 0.0).with("echo_feedback", 1.0).values);
        let rest = s.echo_now(120.0, 0.0, false);
        assert!(rest.send == 0.0 && !rest.throw && rest.feedback <= LAST, "and what is in it ends: {rest:?}");
        assert!(s.echo_now(120.0, 0.0, true).throw && s.echo_now(120.0, 0.5, false).send == 0.5);
    }

    #[test]
    fn nonsense_becomes_settings() {
        for kind in Kind::ALL {
            for v in [f32::NAN, f32::INFINITY, -1e30] {
                let s = Sound::new(kind, &[v; params::PARAMS]);
                assert!(s.room.decay.is_finite() && s.output.volume.is_finite() && s.echo_now(120.0, 0.0, false).time > 0.0);
            }
        }
    }
}
