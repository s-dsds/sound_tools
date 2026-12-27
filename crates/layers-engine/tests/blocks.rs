//! What comes out does not depend on how the host cuts its blocks.

mod common;

use common::*;
use layers_engine::*;
use std::sync::Arc;

/// An instrument that uses everything at once.
fn busy() -> (State, Vec<Option<Arc<sample_kit::SampleData>>>) {
    let mut chopped = Layer { gain: 14.0, choke: 2, output: 1, ..Layer::default() };
    chopped.set_slices(&sample_kit::slice::grid(48_000, 16), 36);
    chopped.keys = [36, 51];
    let stretched = Layer {
        keys: [52, 90],
        stretch: Stretch { on: true, speed: 0.7, cycle: 23.0, crossfade: 0.3, keep_time: false },
        main_loop: Loop { crossfade: 10.0, ..Loop::forward(9000, 21_000) },
        sustain_loop: Loop::ping_pong(3000, 8000),
        quality: Quality::Cubic,
        pan: -0.4,
        ..Layer::default()
    };
    let folded = Layer { keys: [52, 90], gain: 20.0, clip: Clip::Fold, tune: 7.0, level: -8.0, output: 3, ..Layer::wave(Wave::Saw) };
    let envelopes = Envelopes {
        volume: Envelope::new(&[Point::new(0.0, 0.2), Point::curved(0.05, 1.0, -0.6), Point::new(0.3, 0.4), Point::new(1.0, 0.0)]).with_sustain(1, 2),
        pan: Envelope::new(&[Point::new(0.0, -0.5), Point::new(0.3, 0.5), Point::new(0.6, -0.5)]).with_loop(0, 2).in_beats(),
        pitch: Envelope::new(&[Point::new(0.0, 5.0), Point::new(0.08, 0.0)]),
        filter: Envelope::new(&[Point::new(0.0, -1.0), Point::new(0.5, 1.5)]),
        fade_out: 0.4,
        ..Envelopes::default()
    };
    let instrument = Instrument { layers: vec![chopped, stretched, folded], envelopes, ..Instrument::default() };
    let state = State::new(instrument)
        .with("filter", 2.0)
        .with("cutoff", 900.0)
        .with("resonance", 0.6)
        .with("filter_drive", 12.0)
        .with("filter_env", 2.0)
        .with("new_note", 3.0)
        .with("mod_pitch", 4.0)
        .with("release", 90.0);
    let breakish = mono((0..48_000).map(|i| ((i % 3000) as f32 / -400.0).exp() * (i as f32 * 0.13).sin()).collect());
    (state, vec![Some(Arc::new(breakish)), Some(Arc::new(sine(220.0, 24_000))), Some(Arc::new(Wave::Saw.make()))])
}

fn events() -> Vec<(usize, Do)> {
    vec![
        (3, Do::On(36, 1.0)),
        (1501, Do::On(41, 0.7)),
        (1502, Do::Set(params::OFFSET, 0.3)),
        (1777, Do::On(60, 0.9)),
        (2900, Do::Express(60, Expression::Tuning(3.0))),
        (3333, Do::Express(60, Expression::Volume(0.4))),
        (4100, Do::Set(params::CUTOFF, 3000.0)),
        (5000, Do::On(60, 0.5)),
        (6001, Do::Set(params::GAIN, 9.0)),
        (7007, Do::Off(60)),
        (7100, Do::Set(params::STRETCH, 1.4)),
        (8200, Do::On(67, 1.0)),
        (9100, Do::Bend(-1.0)),
        (9999, Do::Choke(67)),
        (11_000, Do::Set(params::REVERSE, 1.0)),
        (11_000, Do::On(39, 1.0)),
        (13_000, Do::Set(params::MONO, 2.0)),
        (13_000, Do::Set(params::GLIDE, 60.0)),
        (13_001, Do::On(55, 1.0)),
        (15_000, Do::On(62, 1.0)),
        (17_000, Do::Off(62)),
        (19_000, Do::Off(55)),
    ]
}

#[test]
fn blocks_of_any_size_give_the_same_samples() {
    let render = |block: usize| {
        let (state, sounds) = busy();
        Rig::with(state, sounds).outputs(24_000, &events(), block)
    };
    let whole = render(1024);
    for output in [0, 1, 3] {
        assert!(peak(&whole[output][0]) > 0.05, "output {output} plays");
    }
    for block in [1, 7, 64, 333] {
        assert!(render(block) == whole, "blocks of {block}");
    }
}

#[test]
fn after_a_reset_everything_plays_as_the_first_time() {
    let (state, sounds) = busy();
    let mut rig = Rig::with(state.clone(), sounds);
    let first = rig.outputs(24_000, &events(), 256);
    rig.engine.reset();
    rig.values = (0..params::COUNT).map(|i| state.value(i)).collect();
    rig.act(Do::Set(params::OFFSET, 0.0));
    assert!(rig.outputs(24_000, &events(), 256) == first);
}
