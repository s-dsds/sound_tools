//! The plugin through the host that Hum uses.

use plugin_host::*;
use std::path::Path;
use finish::{PLUGIN_ID, PLUGIN_NAME};
use finish_engine::params::*;
use finish_engine::{presets, Finish, Settings};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;

type Stereo = [Vec<f32>; 2];

fn load() -> Plugin {
    let host = Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    // SAFETY: the descriptor is the plugin's own static entry point.
    let file = unsafe { PluginFile::linked(&finish::clap_entry, Path::new("/tests/finish.clap")) }.unwrap();
    file.load(PLUGIN_ID, &host).unwrap()
}

fn id(index: usize) -> u32 {
    PARAMS[index].id
}

fn sine(freq: f64, level: f64, frames: usize) -> Vec<f32> {
    let a = 10f64.powf(level / 20.0);
    (0..frames).map(|i| (a * (std::f64::consts::TAU * freq * i as f64 / RATE).sin()) as f32).collect()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// Plays `x`, and events at their frames.
fn play(processor: &mut Processor, x: &Stereo, events: &[Event], block: usize) -> Stereo {
    let (mut inputs, mut outputs) = (AudioBuffers::new(&[2], block), AudioBuffers::new(&[2], block));
    let (mut said, transport) = (EventList::with_capacity(256), Transport::default().playing());
    let (mut out, mut at): (Stereo, usize) = (Default::default(), 0);
    while at < x[0].len() {
        let frames = block.min(x[0].len() - at);
        for ch in 0..2 {
            inputs.channel_mut(0, ch)[..frames].copy_from_slice(&x[ch][at..at + frames]);
        }
        let inside = events.iter().filter(|e| (at..at + frames).contains(&(e.frame as usize)));
        let now: Vec<Event> = inside.map(|e| Event { frame: e.frame - at as u32, ..*e }).collect();
        said.clear();
        let status = processor.process(&mut Block {
            frames,
            steady_time: at as u64,
            transport: &transport,
            inputs: inputs.ports(),
            outputs: outputs.ports_mut(),
            events: &now,
            events_out: &mut said,
        });
        assert_ne!(status, Status::Failed);
        (0..2).for_each(|ch| out[ch].extend_from_slice(&outputs.channel(0, ch)[..frames]));
        at += frames;
    }
    out
}

#[test]
fn it_describes_itself() {
    let plugin = load();
    assert_eq!((plugin.info().id.as_str(), plugin.info().name.as_str()), (PLUGIN_ID, PLUGIN_NAME));
    let ports: Vec<_> = plugin.audio_inputs().iter().map(|p| (p.name.as_str(), p.channels, p.main)).collect();
    assert_eq!(ports, [("Input", 2, true)]);
    assert_eq!(plugin.audio_outputs().len(), 1);
    assert!(plugin.note_inputs().is_empty());
    assert_eq!(plugin.params().len(), COUNT);
    for (info, p) in plugin.params().iter().zip(&PARAMS) {
        assert_eq!((info.id, info.name.as_str()), (p.id, p.spec.name));
        assert_eq!(plugin.param_value(p.id), Some(f64::from(p.spec.default)));
        let text = plugin.param_text(p.id, info.default).unwrap();
        assert_eq!(text, p.spec.text(p.spec.default), "{}", p.spec.name);
        assert!(plugin.param_from_text(p.id, &text).is_some(), "{text}");
    }
}

#[test]
fn its_latency_is_what_it_says_and_untouched_sound_passes_bit_by_bit() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let mut plugin = load();
        let mut processor = plugin.activate(rate, BLOCK).unwrap();
        let late = plugin.latency() as usize;
        assert_eq!(late, Finish::new(rate).latency());
        // Before that it said what it would be at 48 kHz.
        let news = plugin.poll().iter().any(|n| matches!(n, Notice::LatencyChanged(_)));
        assert_eq!(news, rate != 48_000.0, "{rate}");
        let x = [sine(440.0, -6.0, 9000), sine(660.0, -9.0, 9000)];
        let y = play(&mut processor, &x, &[], BLOCK);
        for ch in 0..2 {
            assert!(y[ch][..late].iter().all(|v| *v == 0.0));
            assert_eq!(y[ch][late..], x[ch][..9000 - late]);
        }
    }
}

#[test]
fn events_land_on_their_frames_whatever_the_blocks() {
    let x = [sine(200.0, -10.0, 12_000), sine(300.0, -10.0, 12_000)];
    let events: Vec<Event> = (0..12u32)
        .flat_map(|i| {
            [Event::param(i * 997, id(DRIVE), f64::from(i % 5) * 3.0), Event::param(i * 997, id(BANDS_ON), f64::from(i % 2))]
        })
        .collect();
    let render = |block: usize| {
        let mut plugin = load();
        let mut processor = plugin.activate(RATE, 512).unwrap();
        play(&mut processor, &x, &events, block)
    };
    let whole = render(512);
    assert!(render(64) == whole && render(37) == whole);
}

#[test]
fn a_state_brings_everything_back() {
    let mut plugin = load();
    for (i, p) in PARAMS.iter().enumerate() {
        plugin.set_param(p.id, f64::from(p.spec.from_normalized(0.2 + 0.6 * (i as f32 * 0.37).fract()))).unwrap();
    }
    let state = plugin.save_state().unwrap();
    let mut other = load();
    other.load_state(&state).unwrap();
    for p in &PARAMS {
        assert_eq!(plugin.param_value(p.id), other.param_value(p.id), "{}", p.spec.name);
    }
    assert_eq!(other.save_state().unwrap(), state);
    assert!(other.load_state(b"{}").is_err());
    assert_eq!(other.save_state().unwrap(), state, "a damaged state changes nothing");
}

#[test]
fn the_host_lists_the_presets_of_the_menu_and_each_loads_as_the_engine_has_it() {
    let mut plugin = load();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.as_str(), s.group.as_str(), s.user)).collect();
    assert_eq!(listed, presets().iter().map(|p| (p.name, p.group, false)).collect::<Vec<_>>());
    assert_eq!(plugin.current_sound(), Some(0), "as it is by itself");
    for (i, p) in presets().iter().enumerate() {
        // Something else was there before.
        plugin.set_param(id(WIDTH[1]), 1.7).unwrap();
        plugin.set_param(id(HOLD_AT[0]), -7.0).unwrap();
        plugin.poll();
        plugin.load_sound(i).unwrap();
        for (k, def) in PARAMS.iter().enumerate() {
            assert_eq!(plugin.param_value(def.id), Some(p.settings().get(k)), "{}: {}", p.name, def.spec.name);
        }
        assert_eq!(plugin.current_sound(), Some(i), "{}", p.name);
        let notices = plugin.poll();
        assert!(notices.contains(&Notice::StateDirty) && !notices.contains(&Notice::SoundsChanged), "{notices:?}");
        // A project knows it too, and an edited one is still the one it was.
        let mut other = load();
        plugin.set_param(id(OUT_GAIN), 0.3).unwrap();
        other.load_state(&plugin.save_state().unwrap()).unwrap();
        assert_eq!((other.current_sound(), other.param_value(id(OUT_GAIN))), (Some(i), plugin.param_value(id(OUT_GAIN))));
    }
    let count = presets().len();
    assert_eq!(plugin.load_sound(count), Err(Error::UnknownSound(count)));
}

#[test]
fn a_preset_chosen_while_it_plays_is_heard_from_the_next_block() {
    let mut plugin = load();
    let mut processor = plugin.activate(RATE, BLOCK).unwrap();
    let x = [sine(1000.0, -12.0, 24_000), sine(1000.0, -12.0, 24_000)];
    assert!((peak(&play(&mut processor, &x, &[], BLOCK)[0]) - 0.251).abs() < 0.001);
    let place = plugin.sounds().iter().position(|s| s.name == "Clean and Loud").unwrap();
    plugin.load_sound(place).unwrap();
    let y = play(&mut processor, &x, &[], BLOCK);
    let gained = 20.0 * f64::from(peak(&y[0][4000..]) / 0.2512).log10();
    assert!((gained - 5.0).abs() < 0.05, "{gained}");
}

#[test]
fn a_state_with_a_presets_values_sounds_like_the_preset() {
    // How a song file sets it up: only what differs, by key.
    let preset = finish_engine::presets::find("Bass Music").unwrap().settings();
    let values: Vec<String> = PARAMS
        .iter()
        .enumerate()
        .filter(|(i, p)| preset.values()[*i] != p.spec.default)
        .map(|(i, p)| format!("\"{}\":{}", p.spec.key, preset.values()[i]))
        .collect();
    let state = format!("{{\"format\":\"dsds.finish\",\"version\":1,\"params\":{{{}}}}}", values.join(","));
    let mut plugin = load();
    plugin.load_state(state.as_bytes()).unwrap();
    let mut processor = plugin.activate(RATE, BLOCK).unwrap();
    let x = [sine(110.0, -6.0, 24_000), sine(220.0, -6.0, 24_000)];
    let y = play(&mut processor, &x, &[], BLOCK);
    let mut finish = Finish::new(RATE);
    finish.set(&preset);
    let mut want = x.clone();
    let [l, r] = &mut want;
    finish.process(l, r);
    let off = y[0].iter().zip(&want[0]).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(off < 1e-5, "{off}");
    assert_ne!(preset, Settings::default());
}
