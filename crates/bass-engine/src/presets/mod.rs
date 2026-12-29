//! The factory patches.
//!
//! One file per category. All are built from [`base`] with the helpers below; `named.level(-6.0)`
//! at the end of each is measured, not guessed: `growl-demo --measure` prints how far a patch is
//! from the common loudness, and the tests in `tests/presets.rs` hold them all to it.

mod brostep;
mod dubstep;
mod fx;
mod jump;
mod lead;
mod modern;
mod modern_growl;
mod modern_melodic;
mod modern_neuro;
mod neuro;
mod reese;
mod sub;

use crate::patch::{Curve, Patch, Point, Slot, Source, Steps};
use std::sync::LazyLock;

static PATCHES: LazyLock<Vec<Patch>> = LazyLock::new(|| {
    let banks = [
        sub::all(), reese::all(), neuro::all(), jump::all(), dubstep::all(), brostep::all(), lead::all(), fx::all(),
        modern_neuro::all(), modern_growl::all(), modern_melodic::all(),
    ];
    std::iter::once(Patch::init()).chain(banks.into_iter().flatten()).collect()
});

/// Every factory patch, the init patch first. Built on first use, not for the audio thread.
pub fn factory_patches() -> &'static [Patch] {
    &PATCHES
}

/// What every sound here starts from: a sub on the played note, going past the effects, and an
/// output ceiling about 1.2 dB under full scale.
fn base(name: &str, category: &str) -> Patch {
    Patch::named(name, category).with("sub_octave", 0.0).with("sub_level", 0.72).with("master_clip", 0.4).with("env1_release", 45.0)
}

/// A curve from (x, y, bend).
fn shape(points: &[(f32, f32, f32)]) -> Curve {
    Curve(points.iter().map(|&(x, y, bend)| Point { x, y, bend }).collect())
}

/// Shorthand. Oscillators, filters, envelopes, LFOs and macros are counted from 1 here, like on
/// the panel and in the parameter keys.
impl Patch {
    /// Plain values by key.
    fn all(self, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self, |p, &(key, v)| p.with(key, v))
    }
    /// Turns a block on and sets some of its values by the second half of their keys.
    fn unit(self, block: &str, values: &[(&str, f32)]) -> Self {
        values.iter().fold(self.on(&[block]), |p, (key, v)| p.with(&format!("{block}_{key}"), *v))
    }
    fn osc(self, n: usize, table: &str, values: &[(&str, f32)]) -> Self {
        self.table(n - 1, table).unit(&format!("osc{n}"), values)
    }
    fn warp(self, n: usize, kind: &str, amount: f32) -> Self {
        self.pick(&format!("osc{n}_warp_mode"), kind).with(&format!("osc{n}_warp"), amount)
    }
    fn fm(self, n: usize, mode: &str, source: &str, amount: f32) -> Self {
        self.pick(&format!("osc{n}_fm_mode"), mode).pick(&format!("osc{n}_fm_source"), source).with(&format!("osc{n}_fm"), amount)
    }
    fn send(self, source: &str, route: &str) -> Self {
        self.pick(&format!("{source}_route"), route)
    }
    fn filter(self, n: usize, kind: &str, cutoff: f32, reso: f32, values: &[(&str, f32)]) -> Self {
        self.unit(&format!("filter{n}"), values)
            .pick(&format!("filter{n}_kind"), kind)
            .with(&format!("filter{n}_cutoff"), cutoff)
            .with(&format!("filter{n}_reso"), reso)
    }
    /// The filter among the effects.
    fn fx_filter(self, kind: &str, cutoff: f32, reso: f32, values: &[(&str, f32)]) -> Self {
        self.unit("fxfilter", values).pick("fxfilter_kind", kind).with("fxfilter_cutoff", cutoff).with("fxfilter_reso", reso)
    }
    /// Filter 1 into filter 2.
    fn serial(self) -> Self {
        self.with("voice_routing", 1.0)
    }
    /// Takes the fundamental out of the oscillators with filter `n`, the last one: where the sub
    /// is, detuned waves would only beat against it.
    fn thin(self, n: usize) -> Self {
        self.filter(n, "High 24", 112.0, 0.0, &[("key", 1.0)]).serial()
    }
    /// The same with both filters left for the sound: the split throws away what is under the sub.
    fn sub_owns_lows(self) -> Self {
        self.with("master_sub_only", 1.0).with("master_split_freq", 112.0)
    }
    /// Two layers, as a drum'n'bass bass is built: up to `hz` there is nothing but the sub with
    /// `harmonics` of its own, in the middle and still, and the rest starts above it. The shelf
    /// takes out what the distortions make down there: driven, detuned waves grow a fundamental
    /// again, and it beats against the sub.
    fn layered(self, harmonics: f32, hz: f32) -> Self {
        self.sub_owns_lows()
            .with("master_split_freq", hz)
            .with("sub_harmonics", harmonics)
            .unit("eq", &[("low_freq", 0.9 * hz), ("low", -18.0)])
    }
    /// Macro `n` moves the whole lane through the speeds, up to four times as fast.
    fn lane_speed(self, n: usize) -> Self {
        self.knob(n, "Speed", 0.0, &[("wobble_shift", 0.375)])
    }
    fn dist(self, n: usize, kind: &str, drive: f32, values: &[(&str, f32)]) -> Self {
        self.unit(&format!("dist{n}"), values).pick(&format!("dist{n}_kind"), kind).with(&format!("dist{n}_drive"), drive)
    }
    fn phaser(self, kind: &str, values: &[(&str, f32)]) -> Self {
        self.unit("phaser", values).pick("phaser_kind", kind)
    }
    fn noise(self, kind: &str, route: &str, values: &[(&str, f32)]) -> Self {
        self.unit("noise", values).pick("noise_kind", kind).send("noise", route)
    }
    /// Attack, decay, sustain, release.
    fn env(self, n: usize, attack: f32, decay: f32, sustain: f32, release: f32) -> Self {
        let key = |s: &str| format!("env{n}_{s}");
        self.with(&key("attack"), attack).with(&key("decay"), decay).with(&key("sustain"), sustain).with(&key("release"), release)
    }
    /// An LFO locked to the song.
    fn song_lfo(self, n: usize, rate: &str, curve: Curve) -> Self {
        self.lfo(n - 1, curve).pick(&format!("lfo{n}_mode"), "Song").pick(&format!("lfo{n}_rate"), rate)
    }
    /// An LFO that starts with each note.
    fn note_lfo(self, n: usize, rate: &str, curve: Curve) -> Self {
        self.song_lfo(n, rate, curve).pick(&format!("lfo{n}_mode"), "Retrig")
    }
    /// An LFO in Hz.
    fn free_lfo(self, n: usize, hz: f32, curve: Curve) -> Self {
        self.note_lfo(n, "1/4", curve).with(&format!("lfo{n}_sync"), 0.0).with(&format!("lfo{n}_hz"), hz)
    }
    /// The step sequencer.
    fn steps(mut self, rate: &str, smooth: f32, levels: &[f32]) -> Self {
        self.steps = Steps(levels.to_vec());
        self.pick("seq_rate", rate).with("seq_smooth", smooth)
    }
    /// Connections.
    fn mods(self, routes: &[(Source, &str, f32)]) -> Self {
        routes.iter().fold(self, |p, &(source, target, amount)| p.route(source, target, amount))
    }
    /// A connection moving both ways from the knob.
    fn centered(self, source: Source, target: &str, amount: f32) -> Self {
        self.slot(Slot { source, target: target.into(), amount, centered: true, bend: 0.0, via: None, off: false })
    }
    /// Connections of one source that a second one scales: usually a macro called "Wobble".
    fn scaled(self, by: Source, source: Source, routes: &[(&str, f32)]) -> Self {
        routes.iter().fold(self, |p, &(target, amount)| {
            p.slot(Slot { source, target: target.into(), amount, centered: false, bend: 0.0, via: Some(by), off: false })
        })
    }
    /// A macro with what it moves.
    fn knob(self, n: usize, name: &str, value: f32, routes: &[(&str, f32)]) -> Self {
        let source = Source::ALL[Source::Macro1.index() + n - 1];
        routes.iter().fold(self.macro_knob(n - 1, name, value), |p, &(target, amount)| p.route(source, target, amount))
    }
    fn wheel(self, routes: &[(&str, f32)]) -> Self {
        routes.iter().fold(self, |p, &(target, amount)| p.route(Source::ModWheel, target, amount))
    }
    /// One voice that slides between tied notes in `ms`.
    fn legato(self, ms: f32) -> Self {
        self.pick("voice_mode", "Legato").with("voice_glide", ms)
    }
    /// Restarts on every note, but slides between tied ones.
    fn glide(self, ms: f32) -> Self {
        self.with("voice_glide", ms)
    }
    fn level(self, db: f32) -> Self {
        self.with("master_volume", db)
    }
}
