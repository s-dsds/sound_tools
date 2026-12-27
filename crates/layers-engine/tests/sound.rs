//! Gain into the clipper, envelopes, the filter and the outputs.

mod common;

use common::*;
use layers_engine::*;

const HELD: [(usize, Do); 1] = [(0, Do::On(60, 1.0))];

#[test]
fn gain_goes_into_the_clipper_and_level_comes_after_it() {
    let heard = |layer: Layer, set: &[(usize, f32)]| {
        let mut rig = Rig::one(layer, sine(100.0, 48_000));
        set.iter().for_each(|(i, v)| rig.act(Do::Set(*i, *v)));
        let out = rig.left(24_000, &HELD);
        (peak(&out[2400..]), rms(&out[2400..21_600]))
    };
    let (clean, clean_rms) = heard(Layer::default(), &[]);
    assert!(near(clean, 0.5, 0.001) && near(clean_rms, 0.3535, 0.001), "a sine at half scale goes through");
    let (up, up_rms) = heard(Layer { gain: 5.0, ..Layer::default() }, &[]);
    assert!(near(up / clean, 1.778, 0.01) && near(up_rms / clean_rms, 1.778, 0.01), "below full scale gain is just gain: {up}");
    let (hot, hot_rms) = heard(Layer { gain: 36.0, ..Layer::default() }, &[]);
    assert!((1.0..1.25).contains(&hot) && hot_rms > 0.97, "36 dB make it a square at full scale: {hot} {hot_rms}");
    let (low, low_rms) = heard(Layer { gain: 36.0, level: -12.0, ..Layer::default() }, &[]);
    assert!(near(low / hot, 0.2512, 0.001) && near(low_rms / hot_rms, 0.2512, 0.001), "the level turns it down as it is");
    let by_param = heard(Layer { gain: 20.0, ..Layer::default() }, &[(params::GAIN, 10.0), (params::trim_index(0, params::TRIM_GAIN), 6.0)]);
    assert!(near(by_param.1, hot_rms, 0.001), "both parameters add to it, up to the same 36 dB: {}", by_param.1);
    let (free, _) = heard(Layer { gain: 12.0, clip: Clip::Off, ..Layer::default() }, &[]);
    assert!(near(free, 0.5 * 3.981, 0.01), "without a clipper there is no limit: {free}");
    assert_eq!(heard(Layer { gain: -60.0, ..Layer::default() }, &[]).0, 0.0, "the bottom is silence");
}

#[test]
fn the_volume_envelope_shapes_what_is_already_clipped() {
    let envelopes = Envelopes { volume: Envelope::new(&[Point::new(0.0, 1.0), Point::new(1.0, 0.0)]), ..Envelopes::default() };
    let layer = Layer { gain: 36.0, envelopes: Some(envelopes), ..Layer::default() };
    let out = Rig::one(layer, sine(100.0, 96_000)).left(50_000, &HELD);
    let shape = |at: usize| rms(&out[at..at + 960]) / peak(&out[at..at + 960]);
    assert!(near(peak(&out[23_500..24_460]), 0.55, 0.08), "half way down: {}", peak(&out[23_500..24_460]));
    assert!(shape(23_500) > 0.75, "and still square: {}", shape(23_500));
    assert_eq!(peak(&out[48_100..]), 0.0, "at the end of the envelope the note is over");
}

#[test]
fn a_kick_with_all_the_gain_stays_in_time_with_one_without() {
    // Two layers of one sample, one clipped: were one late, they would not add up.
    let kick = Wave::Kick.make();
    let find = |gain: f32| {
        let mut rig = Rig::one(Layer { gain, level: -gain.max(0.0) / 2.0, ..Layer::default() }, sample_kit::SampleData::new(kick.channels().to_vec(), SR));
        let out = rig.left(4000, &HELD);
        // The first crossing of zero after the beginning.
        (100..4000).find(|&i| out[i - 1] >= 0.0 && out[i] < 0.0).unwrap()
    };
    assert_eq!(find(0.0), find(24.0));
}

fn envelope(kind: &str, e: Envelope) -> Envelopes {
    let mut all = Envelopes::default();
    match kind {
        "volume" => all.volume = e,
        "pan" => all.pan = e,
        "pitch" => all.pitch = e,
        _ => all.filter = e,
    }
    all
}

fn steady(envelopes: Envelopes) -> Rig {
    let layer = Layer { main_loop: Loop::forward(0, 1000), ..Layer::default() };
    Rig::new(Instrument { envelopes, ..Instrument::of(layer) }, vec![level(0.5, 1000)])
}

#[test]
fn a_volume_envelope_is_followed_looped_while_held_and_left_on_release() {
    let points = [Point::new(0.0, 0.0), Point::new(0.1, 1.0), Point::new(0.2, 0.5), Point::new(0.3, 0.0)];
    let e = Envelope::new(&points).with_sustain(1, 2);
    let mut rig = steady(envelope("volume", e)).set(params::RELEASE, 20_000.0);
    let at = |ms: usize| ms * 48;
    let out = rig.left(at(1000), &[(0, Do::On(60, 1.0)), (at(550), Do::Off(60))]);
    for (ms, want) in [(50, 0.5), (100, 1.0), (150, 0.75), (250, 0.75), (450, 0.75), (549, 0.755)] {
        assert!(near(out[at(ms)] / 0.5, want, 0.012), "at {ms} ms: {}", out[at(ms)] / 0.5);
    }
    // Let go half way through the loop: 50 ms to its end, 100 ms to nothing.
    let after = |ms: usize| out[at(ms)] / 0.5;
    assert!(near(after(600), 0.5, 0.02) && near(after(650), 0.25, 0.02), "{} {}", after(600), after(650));
    assert_eq!(peak(&out[at(702)..]), 0.0);
}

#[test]
fn an_envelope_in_beats_follows_the_tempo() {
    let e = Envelope::new(&[Point::new(0.0, 1.0), Point::new(1.0, 0.0)]).in_beats();
    for (bpm, frames) in [(120.0, 24_000), (240.0, 12_000)] {
        let mut rig = steady(envelope("volume", e.clone()));
        rig.engine.set_tempo(bpm);
        let out = rig.left(30_000, &HELD);
        assert!(near(out[frames / 2] / 0.5, 0.5, 0.01) && peak(&out[frames + 40..]) == 0.0, "{bpm}");
    }
}

#[test]
fn pan_and_pitch_envelopes_move_what_they_say() {
    let mut rig = steady(envelope("pan", Envelope::new(&[Point::new(0.0, -1.0), Point::new(1.0, 1.0)])));
    let [l, r] = rig.play(48_000, &HELD);
    assert!(near(l[100], 0.5, 0.01) && near(r[100], 0.0, 0.01) && near(l[24_000], 0.5, 0.01) && near(r[24_000], 0.5, 0.01));
    assert!(near(l[47_000], 0.02, 0.01) && near(r[47_000], 0.5, 0.01));
    let e = Envelope::new(&[Point::new(0.0, 0.0), Point::new(0.2, 0.0), Point::new(0.2, 12.0)]);
    let i = Instrument { envelopes: envelope("pitch", e), ..Instrument::of(Layer::default()) };
    let out = Rig::new(i, vec![sine(300.0, 96_000)]).left(24_000, &HELD);
    assert!((hz(&out[500..9500]) - 300.0).abs() < 0.3 && (hz(&out[9700..]) - 600.0).abs() < 0.5);
}

#[test]
fn a_layer_with_its_own_envelopes_leaves_the_instruments_aside() {
    let own = envelope("volume", Envelope::new(&[Point::new(0.0, 0.25)]));
    let layer = Layer { main_loop: Loop::forward(0, 1000), envelopes: Some(own), ..Layer::default() };
    let all = envelope("volume", Envelope::new(&[Point::new(0.0, 0.0)]));
    let mut rig = Rig::new(Instrument { envelopes: all, ..Instrument::of(layer) }, vec![level(0.5, 1000)]);
    assert!(near(rig.left(1000, &HELD)[500], 0.125, 1e-3));
}

#[test]
fn the_fade_out_begins_when_the_key_comes_up() {
    let mut rig = steady(Envelopes { fade_out: 0.5, ..Envelopes::default() }).set(params::RELEASE, 20_000.0);
    let out = rig.left(48_000, &[(0, Do::On(60, 1.0)), (12_000, Do::Off(60))]);
    // Half the fade, a quarter of a second into a release of twenty.
    let release = (-6.9078f32 * 0.25 / 20.0).exp();
    assert!(near(out[11_999], 0.5, 1e-3) && near(out[24_000], 0.25 * release, 0.005), "{}", out[24_000]);
    assert_eq!(peak(&out[36_100..]), 0.0);
}

#[test]
fn attack_decay_sustain_release_come_from_the_parameters() {
    let mut rig = steady(Envelopes::default());
    for (i, v) in [(params::ATTACK, 100.0), (params::DECAY, 200.0), (params::SUSTAIN, 0.4), (params::RELEASE, 50.0)] {
        rig.act(Do::Set(i, v));
    }
    let out = rig.left(48_000, &[(0, Do::On(60, 1.0)), (36_000, Do::Off(60))]);
    assert!(near(out[2400], 0.25, 0.005) && near(out[4800], 0.5, 0.01) && near(out[30_000], 0.2, 0.002));
    assert!(out[36_600] < 0.1 && peak(&out[39_000..]) == 0.0, "{}", out[36_600]);
}

#[test]
fn the_filter_follows_its_cutoff_velocity_key_and_envelopes() {
    let noise = || sample_kit::SampleData::new(Wave::Noise.make().channels().to_vec(), SR);
    let bright = |key: u8, velocity: f32, set: &[(usize, f32)], envelopes: Envelopes| {
        let layer = Layer { key_tracking: 0.0, ..Layer::default() };
        let mut rig = Rig::new(Instrument { envelopes, ..Instrument::of(layer) }, vec![noise()]).set(params::VELOCITY, 0.0);
        rig.act(Do::Set(params::FILTER, 2.0));
        rig.act(Do::Set(params::CUTOFF, 1000.0));
        set.iter().for_each(|(i, v)| rig.act(Do::Set(*i, *v)));
        let out = rig.left(24_000, &[(0, Do::On(key, velocity))]);
        [rms(&out[..2400]), rms(&out[20_000..])]
    };
    let none = Envelopes::default;
    let [_, plain] = bright(60, 1.0, &[], none());
    assert!(bright(60, 1.0, &[(params::CUTOFF, 4000.0)], none())[1] > 1.7 * plain);
    assert!(bright(84, 1.0, &[(params::FILTER_KEY, 1.0)], none())[1] > 1.7 * plain, "two octaves up the keys");
    assert!(bright(60, 0.5, &[(params::FILTER_VELOCITY, 4.0)], none())[1] < 0.6 * plain, "soft notes are darker");
    let [early, late] = bright(60, 1.0, &[(params::FILTER_ENV, 4.0), (params::MOD_DECAY, 200.0)], none());
    assert!(early > 1.7 * plain && near(late, plain, 0.1 * plain), "opened by the short envelope: {early} {late} {plain}");
    let own = envelope("filter", Envelope::new(&[Point::new(0.0, 0.0), Point::new(0.4, 2.0)]));
    let [early, late] = bright(60, 1.0, &[], own);
    assert!(late > 1.7 * plain && early < 1.3 * plain, "and by its breakpoints");
}

#[test]
fn a_resonant_filter_rings_on_after_the_sample_and_then_the_voice_is_over() {
    let mut rig = Rig::one(Layer::default(), level(0.5, 200));
    rig.act(Do::Set(params::FILTER, 1.0));
    rig.act(Do::Set(params::RESONANCE, 1.0));
    rig.act(Do::Set(params::CUTOFF, 300.0));
    let out = rig.left(96_000, &HELD);
    assert!(peak(&out[600..1200]) > 0.02 && peak(&out[80_000..]) == 0.0);
    assert_eq!(rig.engine.telemetry().voices, 0);
}

#[test]
fn a_layer_is_heard_on_its_output_and_nowhere_else() {
    let layers = (0..8).map(|k| Layer { output: k, keys: [60 + k, 60 + k], key_tracking: 0.0, ..Layer::default() }).collect();
    let mut rig = Rig::new(Instrument { layers, ..Instrument::default() }, (0..8).map(|_| level(0.5, 48_000)).collect());
    let out = rig.outputs(1000, &[(0, Do::On(60, 1.0)), (0, Do::On(63, 1.0)), (0, Do::On(67, 1.0))], 128);
    let heard: Vec<bool> = out.iter().map(|[l, r]| peak(l) > 0.4 && peak(r) > 0.4).collect();
    assert_eq!(heard, [true, false, false, true, false, false, false, true]);
    assert!(out.iter().zip(&heard).all(|([l, _], h)| *h || peak(l) == 0.0));
}

#[test]
fn stereo_files_keep_their_sides_through_the_whole_chain() {
    let sides = |scale: [f32; 2]| {
        let file = sine(200.0, 24_000).channels()[0].clone();
        sample_kit::SampleData::new(scale.map(|s| file.iter().map(|v| v * s).collect()).to_vec(), SR)
    };
    let layer = Layer { gain: 12.0, filter: Some(Filter { kind: FilterKind::Low24, cutoff: 5000.0, ..Filter::default() }), ..Layer::default() };
    let [l, r] = Rig::one(layer.clone(), sides([1.0, 0.0])).play(9600, &HELD);
    assert!(peak(&l) > 0.9 && peak(&r) == 0.0);
    let [l, r] = Rig::one(layer.clone(), sides([1.0, 1.0])).play(9600, &HELD);
    let [m, _] = Rig::one(layer, sine(200.0, 24_000)).play(9600, &HELD);
    assert!(l == r && l == m, "a mono file is the same as two equal sides");
}

#[test]
fn every_preset_sounds_below_clipping_and_ends() {
    for preset in presets::presets() {
        let sounds = preset.state.instrument.layers.iter().map(|l| match l.source {
            Source::Wave(w) => Some(std::sync::Arc::new(w.make())),
            _ => panic!("{} needs a file", preset.name),
        });
        let mut rig = Rig::with(preset.state.clone(), sounds.collect());
        let [l, r] = rig.play(5 * 48_000, &[(0, Do::On(36, 1.0)), (48_000, Do::Off(36))]);
        let (loudest, body) = (peak(&l).max(peak(&r)), rms(&l[..9600]));
        let mean = l.iter().sum::<f32>() / l.len() as f32;
        println!("{}: peak {loudest:.2}, level {body:.2}, mean {mean:.4}, end {}", preset.name, peak(&l[4 * 48_000..]));
        assert!((0.2..1.0).contains(&loudest) && body > 0.03, "{}: {loudest} {body}", preset.name);
        assert!(peak(&l[4 * 48_000..]) < 1e-4, "{} never ends", preset.name);
        assert!(preset.state.params.keys().all(|k| params::index_of(k).is_some()), "{}", preset.name);
        assert!(mean.abs() < 0.02, "{}: {mean}", preset.name);
    }
}
