//! A patch compiled for the audio thread.

use crate::curve::Compiled;
use crate::matrix::Matrix;
use crate::params::RATE_BEATS;
use crate::patch::*;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use wavetable::Wavetable;

/// Everything the audio thread needs besides the parameter values. Make it off the audio thread.
pub struct Program {
    pub(crate) tables: [Arc<Wavetable>; OSCS],
    pub(crate) lfos: [Compiled; LFOS],
    pub(crate) lane: Lane,
    pub(crate) steps: [f32; SEQ_STEPS],
    pub(crate) step_count: usize,
    pub(crate) matrix: Matrix,
    pub(crate) order: [Fx; Fx::COUNT],
}

impl Program {
    pub fn new(patch: &Patch) -> Self {
        let mut patch = patch.clone();
        patch.sanitize();
        // Built here, not when the audio thread first asks for one.
        let _ = crate::lanes::built(1);
        let mut steps = [0.0; SEQ_STEPS];
        steps[..patch.steps.0.len()].copy_from_slice(&patch.steps.0);
        Self {
            tables: std::array::from_fn(|i| table(&patch.tables[i])),
            lfos: std::array::from_fn(|i| Compiled::new(&patch.lfos[i])),
            lane: Lane::new(&patch.wobble),
            steps,
            step_count: patch.steps.0.len(),
            matrix: Matrix::new(&patch.slots),
            order: patch.fx_order,
        }
    }

    /// The wavetable an oscillator plays, for drawing.
    pub fn table(&self, osc: usize) -> &Arc<Wavetable> {
        &self.tables[osc]
    }
}

/// The wobble lane, ready to be read at any beat.
pub(crate) struct Lane {
    pub steps: [WobbleStep; WOBBLE_STEPS],
    /// Beat at which each step starts.
    pub starts: [f64; WOBBLE_STEPS],
    pub len: usize,
    /// Beats of the whole pattern.
    pub beats: f64,
    /// By `WobbleShape as usize`.
    pub shapes: [Compiled; 8],
}

impl Lane {
    pub fn new(wobble: &Wobble) -> Self {
        let len = wobble.0.len();
        let mut steps = [wobble.0[0]; WOBBLE_STEPS];
        steps[..len].copy_from_slice(&wobble.0);
        let mut starts = [0.0; WOBBLE_STEPS];
        let mut beats = 0.0;
        for (start, step) in starts.iter_mut().zip(&wobble.0) {
            *start = beats;
            beats += RATE_BEATS[usize::from(step.length)];
        }
        Self { steps, starts, len, beats, shapes: std::array::from_fn(|i| Compiled::new(&WobbleShape::ALL[i].curve())) }
    }
}

type Built = (Weak<UserTable>, Weak<Wavetable>);

/// Tables of the user already compiled. A program is made anew for every edit of a curve; without
/// this each would filter a whole wavetable again.
static USER_TABLES: Mutex<Vec<Built>> = Mutex::new(Vec::new());

/// The playable form of a table. Not for the audio thread.
pub fn table(table: &TableRef) -> Arc<Wavetable> {
    match table {
        TableRef::Factory(key) => wavetable::factory(key)
            .or_else(|| wavetable::factory(FIRST_TABLE))
            .unwrap_or_else(|| Arc::new(Wavetable::new("Sine", &sine()))),
        TableRef::User(user) => {
            let mut built = USER_TABLES.lock().unwrap_or_else(PoisonError::into_inner);
            built.retain(|(u, w)| u.strong_count() > 0 && w.strong_count() > 0);
            let key = Arc::downgrade(user);
            if let Some(w) = built.iter().find(|(u, _)| u.ptr_eq(&key)).and_then(|(_, w)| w.upgrade()) {
                return w;
            }
            let w = Arc::new(Wavetable::new(&user.name, &user.samples));
            built.push((key, Arc::downgrade(&w)));
            w
        }
    }
}

fn sine() -> Vec<f32> {
    (0..wavetable::FRAME).map(|i| (i as f32 / wavetable::FRAME as f32 * std::f32::consts::TAU).sin()).collect()
}
