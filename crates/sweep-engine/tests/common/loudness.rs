//! Loudness as heard: shared by the preset tests and the examples.

pub type Sound = [Vec<f32>; 2];

fn biquad([b0, b1, b2, a1, a2]: [f64; 5], x: &[f32]) -> Vec<f32> {
    let (mut z1, mut z2) = (0.0f64, 0.0f64);
    x.iter()
        .map(|&x| {
            let x = f64::from(x);
            let y = b0 * x + z1;
            z1 = b1 * x - a1 * y + z2;
            z2 = b2 * x - a2 * y;
            y as f32
        })
        .collect()
}

/// Loudness of the body of a sound at 48 kHz, in LUFS: weighted as broadcasters do (ITU-R
/// BS.1770), averaged over the stretches of 0.4 s at most 8 dB under the loudest. A riser is
/// judged by its top and a hit by its first moment.
pub fn loudness(sound: &Sound) -> f32 {
    const SHELF: [f64; 5] = [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85, -1.690_659_293_182_41, 0.732_480_774_215_85];
    const HIGH: [f64; 5] = [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21];
    let sides: Vec<Vec<f32>> = sound.iter().map(|x| biquad(HIGH, &biquad(SHELF, x))).collect();
    let (block, hop) = (19_200, 4_800);
    let power = |x: &[f32]| x.iter().map(|v| f64::from(v * v)).sum::<f64>() / x.len().max(1) as f64;
    let blocks: Vec<f64> = (0..=sides[0].len().saturating_sub(block) / hop)
        .map(|i| sides.iter().map(|x| power(&x[i * hop..(i * hop + block).min(x.len())])).sum())
        .collect();
    let gate = 10f64.powf(-0.8) * blocks.iter().copied().fold(0.0, f64::max);
    let loud: Vec<f64> = blocks.into_iter().filter(|b| *b >= gate).collect();
    (-0.691 + 10.0 * (loud.iter().sum::<f64>() / loud.len().max(1) as f64).max(1e-12).log10()) as f32
}

pub fn peak(sound: &Sound) -> f32 {
    sound.iter().flatten().fold(0.0, |m, x| m.max(x.abs()))
}
