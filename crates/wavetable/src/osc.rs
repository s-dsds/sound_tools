use crate::table::Wavetable;
pub const MAX_BLOCK: usize = 64;
pub const MAX_UNISON: usize = 9;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Warp { #[default] Off, Sync, SoftSync, BendPlus, BendMinus, BendBoth, Pwm, Asym, Mirror, Squeeze, Fold, Quantize, Feedback, Formant }
impl Warp {
    pub const ALL: [Warp; 14] = [Warp::Off, Warp::Sync, Warp::SoftSync, Warp::BendPlus, Warp::BendMinus, Warp::BendBoth, Warp::Pwm,
        Warp::Asym, Warp::Mirror, Warp::Squeeze, Warp::Fold, Warp::Quantize, Warp::Feedback, Warp::Formant];
    pub fn from_index(i: usize) -> Self { Self::ALL.get(i).copied().unwrap_or(Warp::Off) }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FmMode { #[default] Phase, Ring, Am }
impl FmMode {
    pub fn from_index(i: usize) -> Self { match i { 1 => FmMode::Ring, 2 => FmMode::Am, _ => FmMode::Phase } }
}
#[derive(Clone, Copy, Debug)]
pub struct OscTarget { pub hz: f32, pub pos: f32, pub warp: Warp, pub warp_amount: f32,
    pub fm_mode: FmMode, pub fm: f32, pub unison: u8, pub detune: f32, pub spread: f32, pub gain: [f32; 2] }
#[derive(Clone)]
pub struct Osc { rate: f64, phase: f64 }
impl Osc {
    pub fn new(sample_rate: f64) -> Self { Self { rate: sample_rate, phase: 0.0 } }
    pub fn start(&mut self, _target: &OscTarget, phase: f32, _random: f32, _seed: u32) { self.phase = phase as f64; }
    pub fn render(&mut self, _table: &Wavetable, target: &OscTarget, _fm: Option<&[f32]>, out: [&mut [f32]; 2], mono: &mut [f32]) {
        let [l, r] = out;
        for ((l, r), m) in l.iter_mut().zip(r).zip(mono) {
            let v = (self.phase * std::f64::consts::TAU).sin() as f32;
            self.phase = (self.phase + target.hz as f64 / self.rate).fract();
            *m = v; *l += v * target.gain[0]; *r += v * target.gain[1];
        }
    }
}
