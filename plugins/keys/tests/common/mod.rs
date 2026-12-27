//! The plugin inside a host.
#![allow(dead_code)]

use keys_engine::params::{index_of, table};
use keys_engine::Patch;
use plugin_host::*;
use std::path::Path;

pub const RATE: f64 = 48_000.0;
/// Largest block.
pub const LARGEST: usize = 1_024;

pub fn load() -> Plugin {
    // Instances look for the user's presets as they start: send them to a folder that does not exist,
    // before the first one, so these tests never meet the real ones.
    static ELSEWHERE: std::sync::Once = std::sync::Once::new();
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("keys-host-tests-no-presets")));
    // SAFETY: the entry is the plugin's own, made by clack.
    let file = unsafe { PluginFile::linked(&keys::clap_entry, Path::new("/tests/keys.clap")) }.unwrap();
    let host = Host { name: "tests".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    file.load(keys::PLUGIN_ID, &host).unwrap()
}

pub fn with(patch: &Patch) -> Plugin {
    let mut plugin = load();
    plugin.load_state(patch.to_json().as_bytes()).unwrap();
    plugin
}

/// Host id of a parameter.
pub fn id(key: &str) -> u32 {
    table()[index_of(key).expect(key)].id
}

/// Plays a processor.
pub struct Rig {
    pub processor: Processor,
    inputs: AudioBuffers,
    outputs: AudioBuffers,
    pub said: EventList,
    time: usize,
}

impl Rig {
    pub fn new(plugin: &mut Plugin) -> Self {
        Self {
            processor: plugin.activate(RATE, LARGEST).unwrap(),
            inputs: AudioBuffers::new(&[], LARGEST),
            outputs: AudioBuffers::new(&[2], LARGEST),
            said: EventList::with_capacity(512),
            time: 0,
        }
    }

    /// One block.
    pub fn block(&mut self, sound: [&mut [f32]; 2], events: &[Event]) {
        let frames = sound[0].len();
        self.said.clear();
        self.processor.process(&mut Block {
            frames,
            steady_time: self.time as u64,
            transport: &Transport::default(),
            inputs: self.inputs.ports(),
            outputs: self.outputs.ports_mut(),
            events,
            events_out: &mut self.said,
        });
        for (channel, sound) in sound.into_iter().enumerate() {
            sound.copy_from_slice(&self.outputs.channel(0, channel)[..frames]);
        }
        self.time += frames;
    }

    /// So many frames in blocks of these sizes, over and over; the events lie at frames of the whole.
    pub fn play(&mut self, frames: usize, events: &[Event], blocks: &[usize]) -> [Vec<f32>; 2] {
        let (mut left, mut right) = (vec![9.0; frames], vec![9.0; frames]);
        let mut at = 0;
        for size in blocks.iter().copied().cycle() {
            let end = (at + size).min(frames);
            if at == end {
                break;
            }
            let now: Vec<Event> =
                events.iter().filter(|e| (at..end).contains(&(e.frame as usize))).map(|e| Event { frame: e.frame - at as u32, ..*e }).collect();
            self.block([&mut left[at..end], &mut right[at..end]], &now);
            at = end;
        }
        [left, right]
    }
}

/// A fresh plugin with this sound.
pub fn play(patch: &Patch, frames: usize, events: &[Event], blocks: &[usize]) -> [Vec<f32>; 2] {
    let mut plugin = with(patch);
    let mut rig = Rig::new(&mut plugin);
    rig.play(frames, events, blocks)
}

pub fn rms(sound: &[f32]) -> f32 {
    (sound.iter().map(|x| x * x).sum::<f32>() / sound.len().max(1) as f32).sqrt()
}
