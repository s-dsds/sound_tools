//! The plugin through the host that Hum uses.

use plugin_host::*;
use space::{PLUGIN_ID, PLUGIN_NAME};
use space_engine::params::*;
use space_engine::{presets, Settings, Space};
use std::path::Path;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 256;

type Stereo = [Vec<f32>; 2];

fn load() -> Plugin {
    let host = Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    // SAFETY: the descriptor is the plugin's own static entry point.
    let file = unsafe { PluginFile::linked(&space::clap_entry, Path::new("/tests/space.clap")) }.unwrap();
    file.load(PLUGIN_ID, &host).unwrap()
}

fn id(index: usize) -> u32 {
    PARAMS[index].id
}

fn click(frames: usize) -> Stereo {
    let mut x = vec![0.0; frames];
    x[0] = 0.5;
    [x.clone(), x]
}

fn play(processor: &mut Processor, x: &Stereo, events: &[Event], block: usize) -> Stereo {
    let (mut inputs, mut outputs) = (AudioBuffers::new(&[2], block), AudioBuffers::new(&[2], block));
    let (mut said, transport) = (EventList::with_capacity(256), Transport::default().playing());
    let (mut out, mut at): (Stereo, usize) = (Default::default(), 0);
    while at < x[0].len() {
        let frames = block.min(x[0].len() - at);
        (0..2).for_each(|ch| inputs.channel_mut(0, ch)[..frames].copy_from_slice(&x[ch][at..at + frames]));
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
    assert_eq!((plugin.audio_inputs().len(), plugin.audio_outputs().len()), (1, 1));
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
fn every_preset_gives_what_the_engine_gives() {
    let mut plugin = load();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.as_str(), s.group.as_str(), s.user)).collect();
    assert_eq!(listed, presets().iter().map(|p| (p.name, p.group, false)).collect::<Vec<_>>());
    let x = click(12_000);
    for (i, p) in presets().iter().enumerate() {
        plugin.set_param(id(WIDTH), 1.4).unwrap();
        plugin.load_sound(i).unwrap();
        assert_eq!(plugin.current_sound(), Some(i), "{}", p.name);
        for (k, def) in PARAMS.iter().enumerate() {
            assert_eq!(plugin.param_value(def.id), Some(p.settings().get(k)), "{}: {}", p.name, def.spec.name);
        }
        let y = {
            let mut fresh = load();
            fresh.load_sound(i).unwrap();
            let mut processor = fresh.activate(RATE, BLOCK).unwrap();
            play(&mut processor, &x, &[], BLOCK)
        };
        let mut want = x.clone();
        let mut space = Space::new(RATE);
        space.set(&p.settings());
        let [l, r] = &mut want;
        space.process(l, r);
        assert!(y == want, "{}", p.name);
    }
}

#[test]
fn events_land_on_their_frames_whatever_the_blocks() {
    let x = click(12_000);
    let events: Vec<Event> = (0..12u32)
        .flat_map(|i| [Event::param(i * 997, id(DECAY), 0.3 + f64::from(i % 5)), Event::param(i * 997, id(MIX), 0.2 * f64::from(i % 4))])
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
    assert_ne!(Settings::default(), Settings::from_fn(|i| other.param_value(id(i)).unwrap() as f32));
}
