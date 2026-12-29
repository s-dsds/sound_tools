//! The plugin through the host that Hum uses.

use plugin_host::*;
use std::path::Path;
use duck::{PLUGIN_ID, PLUGIN_NAME};
use duck_engine::params::*;
use duck_engine::{presets, Duck, Settings, Song};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;

type Stereo = [Vec<f32>; 2];

fn load() -> Plugin {
    let host = Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    // SAFETY: the descriptor is the plugin's own static entry point.
    let file = unsafe { PluginFile::linked(&duck::clap_entry, Path::new("/tests/duck.clap")) }.unwrap();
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

/// Plays `x` with `key` on the second port, and events at their frames.
fn play(processor: &mut Processor, x: &Stereo, key: Option<&Stereo>, events: &[Event], block: usize) -> Stereo {
    let ports: &[usize] = if key.is_some() { &[2, 2] } else { &[2] };
    let (mut inputs, mut outputs) = (AudioBuffers::new(ports, block), AudioBuffers::new(&[2], block));
    let (mut said, transport) = (EventList::with_capacity(256), Transport::default().playing());
    let (mut out, mut at): (Stereo, usize) = (Default::default(), 0);
    while at < x[0].len() {
        let frames = block.min(x[0].len() - at);
        for ch in 0..2 {
            inputs.channel_mut(0, ch)[..frames].copy_from_slice(&x[ch][at..at + frames]);
            if let Some(key) = key {
                inputs.channel_mut(1, ch)[..frames].copy_from_slice(&key[ch][at..at + frames]);
            }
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
fn it_describes_itself_with_a_main_input_and_a_key() {
    let plugin = load();
    assert_eq!((plugin.info().id.as_str(), plugin.info().name.as_str()), (PLUGIN_ID, PLUGIN_NAME));
    let ports: Vec<_> = plugin.audio_inputs().iter().map(|p| (p.name.as_str(), p.channels, p.main)).collect();
    assert_eq!(ports, [("Input", 2, true), ("Key", 2, false)]);
    assert_eq!(plugin.audio_outputs().len(), 1);
    let notes: Vec<_> = plugin.note_inputs().iter().map(|p| (p.name.as_str(), p.supports(NoteDialect::Clap), p.supports(NoteDialect::Midi))).collect();
    assert_eq!((notes, plugin.note_outputs().len()), (vec![("Hits", true, true)], 0));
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
        assert_eq!(late, Duck::new(rate).latency());
        // Before that it said what it would be at 48 kHz.
        let news = plugin.poll().iter().any(|n| matches!(n, Notice::LatencyChanged(_)));
        assert_eq!(news, rate != 48_000.0, "{rate}");
        let x = [sine(440.0, -6.0, 9000), sine(660.0, -9.0, 9000)];
        let y = play(&mut processor, &x, None, &[], BLOCK);
        for ch in 0..2 {
            assert!(y[ch][..late].iter().all(|v| *v == 0.0));
            assert_eq!(y[ch][late..], x[ch][..9000 - late]);
        }
    }
}

/// A tone that falls from 220 to 50 Hz, as a kick does.
fn kick(level: f64) -> Vec<f32> {
    let mut phase = 0.0;
    let a = 10f64.powf(level / 20.0);
    (0..4800)
        .map(|i| {
            let t = f64::from(i) / RATE;
            phase += std::f64::consts::TAU * (50.0 + 170.0 * (-t / 0.018).exp()) / RATE;
            (a * phase.sin() * (1.0 - t / 0.1)) as f32
        })
        .collect()
}

#[test]
fn a_kick_in_the_key_ducks_the_input_and_no_key_does_not() {
    let mut plugin = load();
    let mut processor = plugin.activate(RATE, BLOCK).unwrap();
    let late = plugin.latency() as usize;
    let x = [sine(1000.0, -12.0, 48_000), sine(1000.0, -12.0, 48_000)];
    let mut key = [vec![0.0; 48_000], vec![0.0; 48_000]];
    key[1][24_000..28_800].copy_from_slice(&kick(-10.0));
    let y = play(&mut processor, &x, Some(&key), &[Event::param(0, id(HIGH.depth), 24.0)], BLOCK);
    let level = |x: &[f32]| 20.0 * f64::from(peak(x)).log10();
    assert!(y[0][late..23_700 + late] == x[0][..23_700], "untouched until just before the kick");
    // At its first sample, and for the 5 ms that it stays.
    assert!((level(&y[0][24_000 + late..24_200 + late]) + 36.0).abs() < 0.3, "{}", level(&y[0][24_000 + late..24_200 + late]));
    assert!(y[0][32_000 + late..] == x[0][32_000..48_000 - late], "and again after it");
    let y = play(&mut processor, &x, None, &[], BLOCK);
    assert!(y[0][late..] == x[0][..48_000 - late]);
}

#[test]
fn on_the_beat_it_follows_the_song_of_the_host_also_when_its_tempo_changes_inside_a_block() {
    let mut plugin = load();
    let mut processor = plugin.activate(RATE, 512).unwrap();
    let late = plugin.latency() as usize;
    let x = [vec![1.0; 96_000], vec![1.0; 96_000]];
    // The song of `play` begins at beat 0 in every block; events tell where it really is: 120 to the first
    // second, from there on 160.
    let place = |frame: usize| if frame < 48_000 { frame as f64 / 24_000.0 } else { 2.0 + (frame - 48_000) as f64 / 18_000.0 };
    let tempo = |frame: usize| if frame < 48_000 { 120.0 } else { 160.0 };
    let song = |frame: usize| Event::new(frame as u32, EventKind::Transport(Transport::at(place(frame), tempo(frame), (4, 4)).playing()));
    let mut events: Vec<Event> = (0..96_000).step_by(512).map(song).chain([song(48_000)]).collect();
    events.sort_by_key(|e| e.frame);
    let set = [(TRIGGER, 1.0), (SPLIT_ON, 0.0), (LOW.back, 60.0)];
    events.splice(0..0, set.map(|(i, v)| Event::param(0, id(i), v)));
    let y = play(&mut processor, &x, None, &events, 512);
    let down: Vec<usize> = (late + 1..96_000).filter(|i| y[0][*i] == 0.0 && y[0][i - 1] > 0.0).map(|i| i - late).collect();
    assert_eq!(down, [24_000, 48_000, 66_000, 84_000]);
}

#[test]
fn every_note_ducks_from_its_very_frame_without_a_key() {
    let x = [vec![1.0; 48_000], vec![1.0; 48_000]];
    let note = |key| NoteAddress { port: 0, channel: 0, key, id: -1 };
    let (at, midi) = ([5000u32, 12_200, 19_400, 30_001], [0x93, 36, 1]);
    let mut events: Vec<Event> = at[..3].iter().map(|at| Event::new(*at, EventKind::NoteOn { note: note(31), velocity: 0.01 })).collect();
    // The ends of notes are no hits, in either tongue.
    events.push(Event::new(24_000, EventKind::NoteOff { note: note(31), velocity: 0.0 }));
    events.push(Event::new(25_000, EventKind::Midi { port: 0, data: [0x93, 36, 0] }));
    events.push(Event::new(at[3], EventKind::Midi { port: 0, data: midi }));
    let render = |trigger: f64, block: usize| {
        let mut plugin = load();
        let mut processor = plugin.activate(RATE, 512).unwrap();
        let set = [(TRIGGER, trigger), (SPLIT_ON, 0.0), (LOW.back, 60.0)].map(|(i, v)| Event::param(0, id(i), v));
        let all: Vec<Event> = set.into_iter().chain(events.iter().copied()).collect();
        (play(&mut processor, &x, None, &all, block), plugin.latency() as usize)
    };
    let (whole, late) = render(3.0, 512);
    let down: Vec<u32> = (late + 1..48_000).filter(|i| whole[0][*i] == 0.0 && whole[0][i - 1] > 0.0).map(|i| (i - late) as u32).collect();
    assert_eq!(down, at);
    assert!(render(3.0, 64).0 == whole && render(3.0, 37).0 == whole && render(3.0, 1).0 == whole);
    assert!(render(0.0, 512).0[0][late..].iter().all(|v| *v == 1.0), "with Trigger on Key a note is nothing");
}

#[test]
fn events_land_on_their_frames_whatever_the_blocks() {
    let x = [sine(200.0, -10.0, 24_000), sine(300.0, -10.0, 24_000)];
    let mut key = [vec![0.0; 24_000], vec![0.0; 24_000]];
    for at in [1000, 9000, 17_000] {
        key[0][at..at + 4800].copy_from_slice(&kick(-3.0));
    }
    let events: Vec<Event> = (0..24u32)
        .flat_map(|i| [Event::param(i * 997, id(HIGH.depth), f64::from(i % 5) * 5.0), Event::param(i * 997, id(SPLIT), f64::from(100 + 50 * (i % 3)))])
        .collect();
    let render = |block: usize| {
        let mut plugin = load();
        let mut processor = plugin.activate(RATE, 512).unwrap();
        play(&mut processor, &x, Some(&key), &events, block)
    };
    let whole = render(512);
    assert!(render(64) == whole && render(37) == whole && whole != x);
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
    assert_eq!(plugin.current_sound(), Some(0), "the first");
    for (i, p) in presets().iter().enumerate() {
        // Something else was there before.
        plugin.set_param(id(SPLIT), 333.0).unwrap();
        plugin.set_param(id(THRESHOLD), -7.0).unwrap();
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
        plugin.set_param(id(MIX), 0.3).unwrap();
        other.load_state(&plugin.save_state().unwrap()).unwrap();
        assert_eq!((other.current_sound(), other.param_value(id(MIX))), (Some(i), plugin.param_value(id(MIX))));
    }
    let count = presets().len();
    assert_eq!(plugin.load_sound(count), Err(Error::UnknownSound(count)));
}

#[test]
fn a_state_with_a_presets_values_sounds_like_the_preset() {
    // How a song file sets it up: only what differs, by key.
    let preset = duck_engine::presets::find("House Swell").unwrap().settings();
    let values: Vec<String> = PARAMS
        .iter()
        .enumerate()
        .filter(|(i, p)| preset.values()[*i] != p.spec.default)
        .map(|(i, p)| format!("\"{}\":{}", p.spec.key, preset.values()[i]))
        .collect();
    let state = format!("{{\"format\":\"dsds.duck\",\"version\":1,\"params\":{{{}}}}}", values.join(","));
    let mut plugin = load();
    plugin.load_state(state.as_bytes()).unwrap();
    let mut processor = plugin.activate(RATE, BLOCK).unwrap();
    let x = [sine(110.0, -6.0, 24_000), sine(220.0, -6.0, 24_000)];
    let mut key = vec![0.0; 24_000];
    key[8000..12_800].copy_from_slice(&kick(0.0));
    let y = play(&mut processor, &x, Some(&[key.clone(), key.clone()]), &[], BLOCK);
    let mut duck = Duck::new(RATE);
    duck.set(&preset);
    let mut want = x.clone();
    let [l, r] = &mut want;
    duck.process(l, r, Some([&key, &key]), &Song::default());
    assert!(y == want && want[0][9000..] != x[0][9000 - duck.latency()..]);
    assert_ne!(preset, Settings::default());
}
