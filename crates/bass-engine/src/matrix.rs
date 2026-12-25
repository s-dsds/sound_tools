//! The modulation matrix: sources in, moved parameter values out.
//!
//! Sources depend on parameters (an LFO's rate) that can be moved by sources (another LFO). There
//! is no solving of loops: everything is evaluated in the order of [`Stage`], and a source that
//! comes later contributes the value it had a control step ago.

use crate::curve::bend;
use crate::params::{self, Param, Values, PARAMS};
use crate::patch::{Slot, Source};
use dsp_kit::spec::Shape;

pub type Sources = [f32; Source::COUNT];

/// What the sources are worth right now.
#[derive(Clone, Copy, Debug)]
pub struct Signals {
    pub values: Sources,
    /// How far each has been faded in, by an LFO's Rise or the wobble's Depth: a centred
    /// connection rests in the middle of that much, not of the whole.
    pub depths: Sources,
}

impl Default for Signals {
    fn default() -> Self {
        Self { values: [0.0; Source::COUNT], depths: [1.0; Source::COUNT] }
    }
}

impl Signals {
    pub fn set(&mut self, source: Source, value: f32) {
        self.values[source.index()] = value;
    }
}

/// When a parameter is worked out: right before the source it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Macros, Chaos, Steps, Wobble,
    // From here each voice for itself.
    Env1, Env2, Env3, Lfo4, Lfo3, Lfo2, Lfo1, Voice,
    // Effects and output, moved by the newest voice.
    Global,
}

impl Stage {
    pub const COUNT: usize = 13;
    pub const ENVS: [Stage; 3] = [Stage::Env1, Stage::Env2, Stage::Env3];
    pub const LFOS: [Stage; 4] = [Stage::Lfo1, Stage::Lfo2, Stage::Lfo3, Stage::Lfo4];

    fn of(p: &Param) -> Self {
        match p.block.key {
            "macros" => Stage::Macros,
            "chaos" => Stage::Chaos,
            "seq" => Stage::Steps,
            "wobble" => Stage::Wobble,
            "env" => Stage::ENVS[p.copy],
            "lfo" => Stage::LFOS[p.copy],
            _ if p.per_voice() => Stage::Voice,
            _ => Stage::Global,
        }
    }
}

/// How a parameter's control position turns into its value, in single precision and without the
/// table's checks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Range {
    min: f32,
    max: f32,
    /// ln(max / min) of parameters that move by equal ratios, else 0.
    ratio: f32,
    pub stepped: bool,
}

impl Range {
    fn new(p: &Param) -> Self {
        let s = &p.spec;
        let ratio = if matches!(s.shape, Shape::Log { .. } | Shape::LogPercent) { (s.max / s.min).ln() } else { 0.0 };
        Self { min: s.min, max: s.max, ratio, stepped: s.is_stepped() }
    }
    pub fn all() -> [Range; PARAMS] {
        std::array::from_fn(|i| Self::new(&params::table()[i]))
    }
    pub fn clean(&self, v: f32, default: f32) -> f32 {
        if !v.is_finite() {
            return default;
        }
        let v = v.clamp(self.min, self.max);
        if self.stepped { v.round() } else { v }
    }
    /// 0..=1 from a value in range.
    pub fn position(&self, v: f32) -> f32 {
        let n = if self.ratio != 0.0 { (v / self.min).ln() / self.ratio } else { (v - self.min) / (self.max - self.min) };
        n.clamp(0.0, 1.0)
    }
    pub fn value(&self, position: f32) -> f32 {
        let n = position.clamp(0.0, 1.0);
        let v = if self.ratio != 0.0 { self.min * (n * self.ratio).exp() } else { self.min + (self.max - self.min) * n };
        let v = v.clamp(self.min, self.max);
        if self.stepped { v.round() } else { v }
    }
}

#[derive(Clone, Copy, Debug)]
struct Link {
    source: usize,
    amount: f32,
    bend: f32,
    bipolar: bool,
    centered: bool,
    via: Option<usize>,
}

impl Link {
    fn value(&self, sources: &Signals) -> f32 {
        let s = sources.values[self.source];
        let bent = |s: f32| if self.bend == 0.0 { s } else { bend(s.abs().min(1.0), self.bend).copysign(s) };
        let s = if self.centered && !self.bipolar {
            let depth = sources.depths[self.source];
            if depth > 0.0 { depth * (bent((s / depth).min(1.0)) - 0.5) } else { 0.0 }
        } else {
            bent(s)
        };
        let scale = self.via.map_or(1.0, |v| sources.values[v].abs());
        s * self.amount * scale
    }
}

/// A moved parameter and its connections.
#[derive(Clone, Copy, Debug)]
struct Target {
    param: usize,
    links: (usize, usize),
}

pub struct Matrix {
    targets: Vec<Target>,
    links: Vec<Link>,
    stages: [(usize, usize); Stage::COUNT],
}

impl Matrix {
    /// Slots that are off or go nowhere are left out.
    pub fn new(slots: &[Slot]) -> Self {
        let table = params::table();
        let mut found: Vec<(Stage, usize, Link)> = slots
            .iter()
            .filter(|s| !s.off && s.amount != 0.0)
            .filter_map(|s| {
                let param = params::index_of(&s.target).filter(|&i| table[i].modulatable())?;
                let link = Link {
                    source: s.source.index(),
                    amount: s.amount,
                    bend: s.bend,
                    bipolar: s.source.bipolar(),
                    centered: s.centered,
                    via: s.via.map(Source::index),
                };
                Some((Stage::of(&table[param]), param, link))
            })
            .collect();
        found.sort_by_key(|&(stage, param, _)| (stage, param));
        let mut matrix = Self { targets: Vec::new(), links: Vec::new(), stages: [(0, 0); Stage::COUNT] };
        for (stage, param, link) in found {
            let at = matrix.links.len();
            matrix.links.push(link);
            match matrix.targets.last_mut() {
                Some(t) if t.param == param => t.links.1 = at + 1,
                _ => {
                    matrix.targets.push(Target { param, links: (at, at + 1) });
                    let n = matrix.targets.len();
                    let range = &mut matrix.stages[stage as usize];
                    *range = (if range.1 == 0 { n - 1 } else { range.0 }, n);
                }
            }
        }
        matrix
    }

    /// Writes the moved values of a stage's parameters to `values`; the others stay.
    pub fn apply(&self, stage: Stage, ranges: &[Range; PARAMS], positions: &Values, sources: &Signals, values: &mut Values) {
        let (from, to) = self.stages[stage as usize];
        for t in &self.targets[from..to] {
            let moved: f32 = self.links[t.links.0..t.links.1].iter().map(|l| l.value(sources)).sum();
            values[t.param] = ranges[t.param].value(positions[t.param] + moved);
        }
    }

    /// Every stage at once, for the editor.
    pub fn apply_all(&self, ranges: &[Range; PARAMS], positions: &Values, sources: &Signals, values: &mut Values) {
        for t in &self.targets {
            let moved: f32 = self.links[t.links.0..t.links.1].iter().map(|l| l.value(sources)).sum();
            values[t.param] = ranges[t.param].value(positions[t.param] + moved);
        }
    }
}

/// The knobs as the engine sees them: checked, and gliding to where the caller moved them so that
/// automation in coarse steps does not crackle.
pub struct Knobs {
    ranges: [Range; PARAMS],
    defaults: Values,
    /// What the caller last wrote, unchecked, to notice changes.
    seen: Values,
    goals: Values,
    pub positions: Values,
    pub values: Values,
    moving: bool,
    jump: bool,
    coef: f32,
}

/// Time constant of a knob.
const KNOB_TIME: f64 = 0.004;

impl Knobs {
    pub fn new(step_seconds: f64) -> Self {
        let ranges = Range::all();
        let defaults = params::defaults();
        let positions = std::array::from_fn(|i| ranges[i].position(defaults[i]));
        Self {
            ranges,
            defaults,
            seen: defaults,
            goals: positions,
            positions,
            values: defaults,
            moving: false,
            jump: true,
            coef: (1.0 - (-step_seconds / KNOB_TIME).exp()) as f32,
        }
    }
    pub fn ranges(&self) -> &[Range; PARAMS] {
        &self.ranges
    }
    /// The next step lands on the caller's values at once.
    pub fn jump(&mut self) {
        self.jump = true;
    }
    pub fn step(&mut self, values: &Values) {
        let jump = std::mem::take(&mut self.jump);
        for i in 0..PARAMS {
            // Compared as bits: a NaN that stays must not look like a change for ever.
            if values[i].to_bits() != self.seen[i].to_bits() {
                self.seen[i] = values[i];
                let v = self.ranges[i].clean(values[i], self.defaults[i]);
                self.goals[i] = self.ranges[i].position(v);
                if jump || self.ranges[i].stepped {
                    self.positions[i] = self.goals[i];
                    self.values[i] = v;
                } else {
                    self.moving = true;
                }
            }
        }
        if !self.moving {
            return;
        }
        self.moving = false;
        for i in 0..PARAMS {
            let d = self.goals[i] - self.positions[i];
            if d == 0.0 {
                continue;
            }
            if jump || d.abs() < 1e-4 {
                self.positions[i] = self.goals[i];
                self.values[i] = self.ranges[i].clean(self.seen[i], self.defaults[i]);
            } else {
                self.positions[i] += d * self.coef;
                self.values[i] = self.ranges[i].value(self.positions[i]);
                self.moving = true;
            }
        }
    }
}
