//! An instrument in Hum's hosting layer.
#![allow(dead_code)]

use super::common::raw_entry;
use plugin_host::*;
use std::path::Path;
use string_engine::{Kind, Patch};

pub const FRAMES: usize = 512;

pub fn hosted(kind: Kind) -> Plugin {
    // SAFETY: a static entry point made by clack.
    let file = unsafe { PluginFile::linked(raw_entry(kind), Path::new("/test/strings.clap")) }.unwrap();
    let host = Host { name: "test host".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    file.load(&format!("test.{}", kind.key()), &host).unwrap()
}

pub fn sound(plugin: &Plugin) -> Patch {
    let kind = Kind::ALL.into_iter().find(|kind| plugin.info().id == format!("test.{}", kind.key())).unwrap();
    Patch::from_json(kind, &plugin.save_state().unwrap()).unwrap()
}

/// An instrument that plays, or an effect that something goes into.
pub struct Playing {
    pub processor: Processor,
    pub inputs: AudioBuffers,
    pub outputs: AudioBuffers,
    said: EventList,
    time: u64,
}

impl Playing {
    pub fn new(plugin: &mut Plugin) -> Self {
        let processor = plugin.activate(48_000.0, FRAMES).unwrap();
        let channels = |ports: &[AudioPort]| ports.iter().map(|port| port.channels).collect::<Vec<_>>();
        let (inputs, outputs) = (channels(plugin.audio_inputs()), channels(plugin.audio_outputs()));
        let mut inputs = AudioBuffers::new(&inputs, FRAMES);
        if plugin.audio_inputs().len() == 1 {
            for channel in 0..2 {
                let wave = inputs.channel_mut(0, channel).iter_mut().enumerate();
                wave.for_each(|(i, v)| *v = 0.3 * (std::f32::consts::TAU * 3.0 * i as f32 / FRAMES as f32).sin());
            }
        }
        Self { processor, inputs, outputs: AudioBuffers::new(&outputs, FRAMES), said: EventList::with_capacity(256), time: 0 }
    }

    pub fn block(&mut self, events: &[Event]) -> &[f32] {
        self.said.clear();
        let status = self.processor.process(&mut Block {
            frames: FRAMES,
            steady_time: self.time,
            transport: &Transport::default(),
            inputs: self.inputs.ports(),
            outputs: self.outputs.ports_mut(),
            events,
            events_out: &mut self.said,
        });
        assert_ne!(status, Status::Failed);
        self.time += FRAMES as u64;
        self.outputs.channel(0, 0)
    }
}

/// What a note in the middle of the neck makes, or the effect of what goes in.
pub fn heard(mut plugin: Plugin, blocks: usize) -> Vec<f32> {
    let kind = sound(&plugin).kind;
    let mut playing = Playing::new(&mut plugin);
    let notes = [Event::note_on(0, i16::from(kind.range().0) + 12, 0.9)];
    let notes = if kind.is_effect() { &[][..] } else { &notes };
    (0..blocks).flat_map(|i| playing.block(if i == 0 { notes } else { &[] }).to_vec()).collect()
}
