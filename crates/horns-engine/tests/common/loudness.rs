//! How loud a phrase is: shared by `tests/presets.rs` and the `horns-render` example.

/// Where all factory patches are, in LUFS.
#[allow(dead_code)]
pub const TARGET: f32 = -17.0;

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

#[allow(dead_code)]
pub fn peak(sound: &[Vec<f32>; 2]) -> f32 {
    sound.iter().flatten().fold(0.0, |m, x| m.max(x.abs()))
}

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
/// BS.1770), averaged over the stretches of 0.4 s that are at most 6 dB under the loudest one.
pub fn loudness(sound: &[Vec<f32>; 2]) -> f32 {
    const SHELF: [f64; 5] = [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85, -1.690_659_293_182_41, 0.732_480_774_215_85];
    const HIGH: [f64; 5] = [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21];
    let sides: Vec<Vec<f32>> = sound.iter().map(|x| biquad(HIGH, &biquad(SHELF, x))).collect();
    let (block, hop) = (19_200, 4_800);
    let power = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
    let blocks: Vec<f32> = (0..(sides[0].len().saturating_sub(block)) / hop + 1)
        .map(|i| sides.iter().map(|x| power(&x[i * hop..(i * hop + block).min(x.len())])).sum())
        .collect();
    let gate = 0.25 * blocks.iter().copied().fold(0.0, f32::max);
    let loud: Vec<f32> = blocks.into_iter().filter(|b| *b >= gate).collect();
    -0.691 + 10.0 * (loud.iter().sum::<f32>() / loud.len().max(1) as f32).max(1e-12).log10()
}
