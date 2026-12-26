//! Measuring what a preset sounds like: shared by `tests/presets.rs` and the `growl-demo` example.

pub type Sound = [Vec<f32>; 2];

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

pub fn peak(sound: &Sound) -> f32 {
    sound.iter().flatten().fold(0.0, |m, x| m.max(x.abs()))
}

/// Level of both sides together, as an amplitude: everything, over 200 Hz, under 200 Hz.
#[allow(dead_code)] // Only the demo compares wet and dry.
pub fn power(sound: &Sound) -> f32 {
    rms(&sound[0]).hypot(rms(&sound[1]))
}
#[allow(dead_code)]
pub fn power_over_200(sound: &Sound) -> f32 {
    rms(&high(&sound[0])).hypot(rms(&high(&sound[1])))
}
#[allow(dead_code)]
pub fn power_under_200(sound: &Sound) -> f32 {
    let under = |x: &[f32]| Biquad::new('l', 200.0, 0.7, 48_000.0).run(&Biquad::new('l', 200.0, 0.7, 48_000.0).run(x));
    rms(&under(&sound[0])).hypot(rms(&under(&sound[1])))
}

/// The larger of the two sides' averages.
pub fn dc(sound: &Sound) -> f32 {
    sound.iter().map(|x| (x.iter().sum::<f32>() / x.len() as f32).abs()).fold(0.0, f32::max)
}

/// A second-order filter: b0 b1 b2 a1 a2.
pub struct Biquad([f64; 5]);

impl Biquad {
    /// Low-, high- or band-pass from the usual cookbook.
    pub fn new(kind: char, hz: f64, q: f64, sr: f64) -> Self {
        let w = std::f64::consts::TAU * hz / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        let (b0, b1, b2) = match kind {
            'l' => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0),
            'h' => ((1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0),
            _ => (alpha, 0.0, -alpha),
        };
        let a0 = 1.0 + alpha;
        Self([b0 / a0, b1 / a0, b2 / a0, -2.0 * c / a0, (1.0 - alpha) / a0])
    }
    pub fn run(&self, x: &[f32]) -> Vec<f32> {
        let [b0, b1, b2, a1, a2] = self.0;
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
}

/// Loudness of the body of a sound, in LUFS: weighted as broadcasters do (ITU-R BS.1770,
/// coefficients for 48 kHz: bass counts a little less, highs a little more), averaged over the
/// stretches of 0.4 s that are at most 6 dB under the loudest one. So a stab is judged by its hit,
/// a riser by its end and a held note by all of it.
pub fn loudness(sound: &Sound) -> f32 {
    const SHELF: [f64; 5] = [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85, -1.690_659_293_182_41, 0.732_480_774_215_85];
    const HIGH: [f64; 5] = [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21];
    let sides: Vec<Vec<f32>> = sound.iter().map(|x| Biquad(HIGH).run(&Biquad(SHELF).run(x))).collect();
    let (block, hop) = (19_200, 4_800);
    let blocks: Vec<f32> = (0..(sides[0].len().saturating_sub(block)) / hop + 1)
        .map(|i| sides.iter().map(|x| rms(&x[i * hop..(i * hop + block).min(x.len())]).powi(2)).sum())
        .collect();
    let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len().max(1) as f32;
    let gate = 0.25 * blocks.iter().copied().fold(0.0, f32::max);
    let loud: Vec<f32> = blocks.into_iter().filter(|b| *b >= gate).collect();
    -0.691 + 10.0 * mean(&loud).max(1e-12).log10()
}

fn mid(sound: &Sound) -> Vec<f32> {
    sound[0].iter().zip(&sound[1]).map(|(l, r)| 0.5 * (l + r)).collect()
}
fn side(sound: &Sound) -> Vec<f32> {
    sound[0].iter().zip(&sound[1]).map(|(l, r)| 0.5 * (l - r)).collect()
}

/// The part under about 90 Hz.
fn low(x: &[f32]) -> Vec<f32> {
    let f = Biquad::new('l', 90.0, 0.7, 48_000.0);
    f.run(&f.run(x))
}
/// The part over about 200 Hz.
fn high(x: &[f32]) -> Vec<f32> {
    let f = Biquad::new('h', 200.0, 0.7, 48_000.0);
    f.run(&f.run(x))
}

pub struct Low {
    /// Level under 90 Hz, dB.
    pub level: f32,
    /// How far the sides are under the middle there, dB (negative is good).
    pub side: f32,
    /// How much it goes up and down, dB: standard deviation over 60 ms pieces.
    pub sway: f32,
}

pub fn low_end(sound: &Sound) -> Low {
    let (m, s) = (low(&mid(sound)), low(&side(sound)));
    let pieces: Vec<f32> = m.chunks(2880).skip(2).map(|c| db(rms(c))).filter(|v| *v > -50.0).collect();
    let mean = pieces.iter().sum::<f32>() / pieces.len().max(1) as f32;
    let sway = (pieces.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / pieces.len().max(1) as f32).sqrt();
    Low { level: db(rms(&m)), side: db(rms(&s)) - db(rms(&m)), sway }
}

/// Sides against middle over 200 Hz, dB: 0 is as wide as it gets, under -20 is mono.
pub fn width(sound: &Sound) -> f32 {
    db(rms(&high(&side(sound)))) - db(rms(&high(&mid(sound))))
}

/// Level over 200 Hz, dB.
#[allow(dead_code)] // Only the demo prints it.
pub fn mids(sound: &Sound) -> f32 {
    db(rms(&high(&mid(sound))))
}

/// How much the colour moves: the average change of fourteen bands from 200 Hz to 4.5 kHz within
/// a tenth of a second, in dB, with changes of the whole level taken out.
pub fn movement(sound: &Sound) -> f32 {
    let m = mid(sound);
    let bands: Vec<Vec<f32>> = (0..14)
        .map(|k| {
            let y = Biquad::new('b', 200.0 * 1.27f64.powi(k), 4.0, 48_000.0).run(&m);
            y.chunks(1200).map(|c| db(rms(c)).max(-66.0)).collect()
        })
        .collect();
    let frames = bands[0].len();
    let mut total = 0.0;
    for t in 4..frames {
        let change: Vec<f32> = bands.iter().map(|b| b[t] - b[t - 4]).collect();
        let whole = change.iter().sum::<f32>() / 14.0;
        total += change.iter().map(|c| (c - whole).abs()).sum::<f32>() / 14.0;
    }
    total / frames.saturating_sub(4).max(1) as f32
}
