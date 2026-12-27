//! The tape machines of a song: which clips each of them plays.

use crate::rack::{How, MAX_FRAMES};
use crate::world::World;
use hum_graph::NodeDevice;
use hum_link::Happened;
use hum_song::{ClipContent, MachineId, Song};
use hum_tape::{silent, tape, Clip, Tape, TapeHandle};
use plugin_host::{AudioBuffers, Block, Device, Status, Transport};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

pub(crate) struct Tapes {
    how: How,
    /// Set by the playback while a pattern plays by itself.
    alone: Arc<AtomicBool>,
    handles: BTreeMap<MachineId, TapeHandle>,
    /// Tapes that were not given their clips yet.
    blank: HashSet<MachineId>,
    /// Samples whose files could not be read, as reported.
    broken: BTreeMap<hum_song::SampleId, String>,
}

/// A tape that keeps still while a pattern plays by itself: the beats then count from the pattern's top and mean nothing
/// to the clips of the song.
struct Machine {
    tape: Tape,
    alone: Arc<AtomicBool>,
    out: AudioBuffers,
}

impl Device for Machine {
    fn process(&mut self, block: &mut Block) -> Status {
        if !self.alone.load(Relaxed) {
            return self.tape.process(block);
        }
        let frames = block.frames;
        let status = self.tape.process(&mut Block {
            frames,
            steady_time: block.steady_time,
            transport: &Transport { playing: false, ..*block.transport },
            inputs: &[],
            outputs: self.out.ports_mut(),
            // There may be one that says that the song plays, and nothing else that a tape heeds.
            events: &[],
            events_out: &mut *block.events_out,
        });
        for (to, from) in block.outputs.iter_mut().flat_map(|port| port.iter_mut()).zip(self.out.ports().iter().copied().flatten()) {
            to[..frames].copy_from_slice(&from[..frames]);
        }
        status
    }

    fn reset(&mut self) {
        self.tape.reset();
    }
}

impl NodeDevice for Machine {}

impl Tapes {
    pub fn new(how: How, alone: Arc<AtomicBool>) -> Self {
        Self { how, alone, handles: BTreeMap::new(), blank: HashSet::new(), broken: BTreeMap::new() }
    }

    pub fn add(&mut self, machine: MachineId) -> Box<dyn NodeDevice> {
        let (handle, tape) = tape(self.how.sample_rate, self.how.reading);
        self.handles.insert(machine, handle);
        self.blank.insert(machine);
        Box::new(Machine { tape, alone: self.alone.clone(), out: AudioBuffers::new(&[2], MAX_FRAMES) })
    }

    pub fn remove(&mut self, machine: MachineId) {
        self.handles.remove(&machine);
        self.blank.remove(&machine);
    }

    /// Has all tapes be given their clips once more, and what cannot be read be reported again.
    pub fn start_over(&mut self) {
        self.blank.extend(self.handles.keys());
        self.broken.clear();
    }

    /// The file of a sample could not be read, and the program was told why.
    pub fn is_broken(&mut self, sample: hum_song::SampleId, why: String) {
        self.broken.insert(sample, why);
    }

    /// Gives all tapes their clips once more, now that there is more to hear.
    pub fn refresh(&mut self, song: &Song, world: &mut World) {
        self.blank.extend(self.handles.keys());
        self.follow(Some(song), song, world);
    }

    /// Frees what the audio thread is done with.
    pub fn tend(&mut self) {
        self.handles.values_mut().for_each(|handle| _ = handle.collect());
    }

    pub fn follow(&mut self, old: Option<&Song>, song: &Song, world: &mut World) {
        let same_lanes = old.is_some_and(|old| {
            old.lanes.len() == song.lanes.len() && old.lanes.iter().zip(&song.lanes).all(|(old, new)| Arc::ptr_eq(old, new))
        });
        let same_samples = old.is_some_and(|old| {
            old.samples.len() == song.samples.len() && old.samples.iter().zip(&song.samples).all(|(old, new)| Arc::ptr_eq(old, new))
        });
        if !same_samples {
            world.pool.tidy(song);
        }
        let all = !same_lanes || !same_samples;
        let which: Vec<MachineId> = self.handles.keys().filter(|id| all || self.blank.contains(id)).copied().collect();
        for machine in which {
            let clips = self.clips(machine, song, world);
            if let Some(handle) = self.handles.get_mut(&machine) {
                handle.set_clips(clips);
            }
            self.blank.remove(&machine);
        }
    }

    /// The audio clips of the lanes that name this machine.
    fn clips(&mut self, machine: MachineId, song: &Song, world: &mut World) -> Vec<Clip> {
        let wait = self.how.reading == hum_tape::Reading::Waiting;
        let any_solo = song.lanes.iter().any(|lane| lane.solo);
        let mut clips = Vec::new();
        for lane in song.lanes.iter().filter(|lane| lane.tape == Some(machine)) {
            let heard = !lane.muted && (lane.solo || !any_solo);
            for clip in lane.clips.iter().filter(|clip| heard && !clip.muted) {
                let ClipContent::Audio(audio) = &clip.content else { continue };
                let sample = song.sample(audio.sample).ok_or("the song has no such sample".to_owned());
                let sound = match sample.and_then(|sample| world.pool.sound(sample, wait)) {
                    Ok(Some(sound)) => sound,
                    // It is still being read.
                    Ok(None) => silent(),
                    Err(why) => {
                        if self.broken.get(&audio.sample) != Some(&why) {
                            self.broken.insert(audio.sample, why.clone());
                            world.news.push(Happened::SampleFailed { sample: audio.sample, why });
                        }
                        silent()
                    }
                };
                clips.push(Clip {
                    start: clip.start,
                    length: clip.length,
                    sound,
                    offset: audio.offset,
                    gain: audio.gain,
                    fade_in: audio.fade_in,
                    fade_out: audio.fade_out,
                    pitch: audio.pitch,
                    reverse: audio.reverse,
                    muted: false,
                });
            }
        }
        clips
    }
}
