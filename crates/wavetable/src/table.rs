pub const FRAME: usize = 2048;
pub const MAX_FRAMES: usize = 256;
pub struct Wavetable { name: String, frames: usize, data: Vec<f32> }
impl Wavetable {
    pub fn new(name: &str, samples: &[f32]) -> Self {
        let frames = samples.len().div_ceil(FRAME).clamp(1, MAX_FRAMES);
        let mut data = samples[..samples.len().min(frames * FRAME)].to_vec();
        data.resize(frames * FRAME, 0.0);
        Self { name: name.into(), frames, data }
    }
    pub fn name(&self) -> &str { &self.name }
    pub fn frames(&self) -> usize { self.frames }
    pub fn draw(&self, pos: f32, out: &mut [f32]) {
        let f = (pos.clamp(0.0, 1.0) * (self.frames - 1) as f32) as usize;
        let n = out.len();
        for (i, o) in out.iter_mut().enumerate() { *o = self.data[f * FRAME + i * FRAME / n]; }
    }
}
