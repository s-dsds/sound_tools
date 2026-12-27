use super::*;

const SR: f64 = 96_000.0;
const N: usize = 1 << 16;

/// Runs `render` in spans over whole test lengths and returns the left side after a little lead.
fn long(mut render: impl FnMut(usize, &mut Bus)) -> Vec<f64> {
    let mut bus = Bus::default();
    let mut out = Vec::new();
    while out.len() < N + 1024 {
        render(SPAN, &mut bus);
        out.extend(bus.left[..SPAN].iter().map(|v| f64::from(*v)));
        bus.shift(SPAN);
    }
    out[1024..1024 + N].to_vec()
}

fn wave(wave: Wave, hz: f64, width: f64) -> Vec<f64> {
    let mut m = Member::start(0.1, width, hz / SR);
    long(|n, bus| m.render(wave, width, n, (1.0, 1.0), bus))
}

/// Magnitudes of the first half of the spectrum; a sine of amplitude 1 on a bin reads 1.
fn spectrum(x: &[f64]) -> Vec<f64> {
    let n = x.len();
    let bits = n.trailing_zeros();
    // Four-term window: its skirts are under -90 dB four bins away.
    let window = |i: usize| {
        let t = TAU * i as f64 / n as f64;
        0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
    };
    let mut re: Vec<f64> = (0..n).map(|i| { let j = i.reverse_bits() >> (usize::BITS - bits); x[j] * window(j) }).collect();
    let mut im = vec![0.0; n];
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (-TAU * k as f64 / len as f64).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (r, i) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - r, im[a] - i);
                (re[a], im[a]) = (re[a] + r, im[a] + i);
            }
        }
        len *= 2;
    }
    (0..n / 2).map(|i| re[i].hypot(im[i]) * 2.0 / (0.35875 * n as f64)).collect()
}

/// Frequency of the strongest partial, to a small part of a bin.
fn pitch(x: &[f64]) -> f64 {
    let s = spectrum(x);
    let top = (1..s.len() - 1).max_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap();
    let (a, b, c) = (s[top - 1].ln(), s[top].ln(), s[top + 1].ln());
    (top as f64 + 0.5 * (a - c) / (a - 2.0 * b + c)) * SR / x.len() as f64
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

/// The loudest thing under 20 kHz that is not a multiple of `hz`, against the loudest partial.
fn dirt(x: &[f64], hz: f64) -> f64 {
    let s = spectrum(x);
    let bin = SR / x.len() as f64;
    let top = s.iter().copied().fold(0.0, f64::max);
    let worst = (8..(20_000.0 / bin) as usize)
        .filter(|i| {
            let f = *i as f64 * bin;
            (f - (f / hz).round() * hz).abs() > 6.0 * bin
        })
        .map(|i| s[i])
        .fold(0.0, f64::max);
    db(worst / top)
}

#[test]
fn every_wave_plays_its_pitch_to_a_cent_over_the_whole_range() {
    for key in [21, 33, 48, 60, 72, 84, 96, 108] {
        let hz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        for w in [Wave::Saw, Wave::Pulse, Wave::Triangle, Wave::Sine, Wave::CutSaw] {
            let off = cents(pitch(&wave(w, hz, 0.4)), hz);
            assert!(off.abs() < 1.0, "{w:?} at {hz:.1} Hz is {off:.2} cents off");
        }
    }
}

#[test]
fn high_notes_stay_clean() {
    for hz in [1661.2, 2637.0, 4186.0, 5919.9] {
        for w in [Wave::Saw, Wave::Pulse, Wave::Triangle, Wave::Sine, Wave::CutSaw] {
            let level = dirt(&wave(w, hz, 0.3), hz);
            assert!(level < -75.0, "{w:?} at {hz} Hz: {level:.1} dB of aliasing");
        }
    }
}

#[test]
fn the_partials_of_a_saw_are_those_of_a_saw() {
    let hz = 440.0;
    let s = spectrum(&wave(Wave::Saw, hz, 0.5));
    let bin = SR / N as f64;
    for k in [1usize, 2, 5, 10, 40] {
        let at = (k as f64 * hz / bin).round() as usize;
        let level = db(s[at - 1..=at + 1].iter().copied().fold(0.0, f64::max));
        let want = db(2.0 / PI / k as f64);
        // The window loses up to 0.8 dB between bins.
        assert!((level - want).abs() < 1.0, "partial {k}: {level:.1} dB, not {want:.1}");
    }
}

#[test]
fn waves_have_no_dc() {
    for w in [Wave::Saw, Wave::Pulse, Wave::Triangle, Wave::Sine, Wave::CutSaw] {
        let x = wave(w, 375.0, 0.2);
        let mean = x[..SR as usize / 375 * 128].iter().sum::<f64>() / (SR / 375.0 * 128.0);
        assert!(mean.abs() < 2e-3, "{w:?}: {mean}");
    }
}

fn pair(waves: (Wave, Wave), hz: (f64, f64), sync: bool, bend: f64) -> [Vec<f64>; 2] {
    [0, 1].map(|which| {
        let (mut one, mut two) = (Member::start(0.0, 0.5, hz.0 / SR), Member::start(0.0, 0.5, hz.1 / SR));
        let mut spare = Bus::default();
        long(|n, bus| {
            let cross = Cross { sync, bend: Line::jump(bend) };
            let (a, b) = if which == 0 { (bus, &mut spare) } else { (&mut spare, bus) };
            render_pair((&mut one, &mut two), waves, (0.5, 0.5), cross, n, (1.0, 1.0), a, b);
            spare = Bus::default();
        })
    })
}

#[test]
fn a_synced_oscillator_takes_the_pitch_of_the_other_and_stays_clean() {
    for w in [Wave::Saw, Wave::Pulse, Wave::Triangle, Wave::Sine] {
        let [_, two] = pair((Wave::Saw, w), (1000.0, 2731.0), true, 0.0);
        let level = dirt(&two, 1000.0);
        assert!(level < -70.0, "{w:?}: {level:.1} dB beside the partials of 1000 Hz");
        let [_, free] = pair((Wave::Saw, w), (1000.0, 2731.0), false, 0.0);
        assert!(dirt(&free, 2731.0) < -70.0 && dirt(&free, 1000.0) > -10.0, "{w:?}: without sync it keeps its own pitch");
    }
}

#[test]
fn bending_a_sine_by_a_sine_gives_the_sidebands_of_phase_modulation() {
    let depth = 0.1;
    let [one, _] = pair((Wave::Sine, Wave::Sine), (3000.0, 750.0), false, depth);
    let s = spectrum(&one);
    let at = |hz: f64| {
        let i = (hz * N as f64 / SR).round() as usize;
        s[i - 1..=i + 1].iter().copied().fold(0.0, f64::max)
    };
    // Bessel functions J0 and J1 at an index of 2 pi / 10.
    assert!((at(3000.0) - 0.9037).abs() < 0.02, "carrier {}", at(3000.0));
    assert!((at(3750.0) - 0.2987).abs() < 0.02 && (at(2250.0) - 0.2987).abs() < 0.02, "sides {} {}", at(3750.0), at(2250.0));
}

#[test]
fn a_deep_bend_keeps_the_pitch_of_a_saw() {
    let [one, _] = pair((Wave::Saw, Wave::Sine), (1500.0, 3000.0), false, 0.6);
    assert!(dirt(&one, 1500.0) < -55.0, "{:.1} dB", dirt(&one, 1500.0));
}

#[test]
fn copies_are_detuned_as_far_down_as_up_and_balanced_left_and_right() {
    for n in 1..=9 {
        let places: Vec<f64> = (0..n).map(|i| place(i, n)).collect();
        for i in 0..n {
            assert!((places[i] + places[n - 1 - i]).abs() < 1e-12, "{n} copies: {places:?}");
        }
        assert!(places.windows(2).all(|w| w[0] < w[1]));
        assert!((0..n).map(|i| side(i, n)).sum::<f64>().abs() < 1e-12);
        if n > 1 {
            assert_eq!((places[0], places[n - 1]), (-1.0, 1.0));
        }
    }
    let lean: f64 = (0..7).map(|i| side(i, 7) * place(i, 7)).sum();
    assert!(lean.abs() < 1.5, "the right side is not simply the sharp one: {lean}");
}

#[test]
fn a_width_that_moves_makes_no_clicks() {
    let hz = 220.0;
    let mut m = Member::start(0.0, 0.5, hz / SR);
    let mut t = 0.0f64;
    let x = long(|n, bus| {
        t += n as f64 / SR;
        m.render(Wave::Pulse, 0.5 + 0.4 * (TAU * 5.0 * t).sin(), n, (1.0, 1.0), bus);
    });
    let s = spectrum(&x);
    let bin = SR / N as f64;
    let high: f64 = s[(21_000.0 / bin) as usize..(24_000.0 / bin) as usize].iter().map(|v| v * v).sum::<f64>().sqrt();
    let mid: f64 = s[(18_000.0 / bin) as usize..(21_000.0 / bin) as usize].iter().map(|v| v * v).sum::<f64>().sqrt();
    assert!(high < 1.2 * mid, "the top is that of the wave, not of clicks");
}
