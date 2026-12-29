//! Percussion in Hum's hosting layer.
#![allow(dead_code)]

use plugin_host::*;
use std::path::Path;

pub const FRAMES: usize = 512;

pub fn hosted() -> Plugin {
    // SAFETY: the plugin's own static entry point.
    let file = unsafe { PluginFile::linked(&percussion::clap_entry, Path::new("/test/percussion.clap")) }.unwrap();
    let host = Host { name: "test host".into(), vendor: "dsds".into(), url: String::new(), version: "0".into() };
    file.load(percussion::PLUGIN_ID, &host).unwrap()
}

pub struct Playing {
    pub processor: Processor,
    outputs: AudioBuffers,
    said: EventList,
    time: u64,
}

impl Playing {
    pub fn new(plugin: &mut Plugin) -> Self {
        let processor = plugin.activate(48_000.0, FRAMES).unwrap();
        let channels: Vec<_> = plugin.audio_outputs().iter().map(|port| port.channels).collect();
        Self { processor, outputs: AudioBuffers::new(&channels, FRAMES), said: EventList::with_capacity(256), time: 0 }
    }

    pub fn block(&mut self, events: &[Event]) -> &[f32] {
        self.said.clear();
        let status = self.processor.process(&mut Block {
            frames: FRAMES,
            steady_time: self.time,
            transport: &Transport::default(),
            inputs: &[],
            outputs: self.outputs.ports_mut(),
            events,
            events_out: &mut self.said,
        });
        assert_ne!(status, Status::Failed);
        self.time += FRAMES as u64;
        self.outputs.channel(0, 0)
    }
}
