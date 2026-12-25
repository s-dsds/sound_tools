//! Recordings to frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cycle { Auto, Frames(usize), Hz(f64) }
pub fn from_audio(samples: &[f32], _sample_rate: f64, _cycle: Cycle) -> Vec<f32> { samples.to_vec() }
