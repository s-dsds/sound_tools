//! What was heard before: a mix is measured again and again while little of it changes, and each machine by itself
//! takes a render.

use super::Report;
use hum_link::{Point, RunUp};
use hum_song::{ClipContent, ParamTarget, PatternId, SampleId, Song, MASTER_TEMPO};
use std::sync::Arc;

const MOST: usize = 96;

/// All that decides how a machine sounds alone. Files of sounds never change, so their names stand for them.
#[derive(Clone, PartialEq)]
pub struct Question {
    song: Song,
    point: Point,
    pattern: Option<PatternId>,
    from: f64,
    to: f64,
    tail: f64,
    run_up: RunUp,
}

#[derive(Default)]
pub struct Memory {
    /// The one that was needed last stands last.
    heard: Vec<(Question, Arc<Report>)>,
}

impl Question {
    /// Leaves out of the song what comes behind the point: how loud a machine is in the mix does not change it.
    pub fn new(song: &Song, point: Point, pattern: Option<PatternId>, (from, to, tail): (f64, f64, f64)) -> Self {
        let mut song = song.clone();
        for text in [&mut song.title, &mut song.author, &mut song.message] {
            text.clear();
        }
        song.markers.clear();
        (song.loop_on, song.loop_start, song.loop_end) = (false, 0.0, 0.0);
        // What no clip plays is not heard.
        let clips = || song.lanes.iter().flat_map(|lane| &lane.clips);
        let plays = |id: PatternId| clips().any(|clip| matches!(clip.content, ClipContent::Pattern { pattern, .. } if pattern == id));
        let patterns: Vec<_> = song.patterns.iter().filter(|own| pattern.map_or_else(|| plays(own.id), |only| only == own.id)).cloned().collect();
        let sounds = |id: SampleId| clips().any(|clip| matches!(&clip.content, ClipContent::Audio(audio) if audio.sample == id));
        let samples: Vec<_> = song.samples.iter().filter(|own| sounds(own.id)).cloned().collect();
        (song.patterns, song.samples) = (patterns, samples);
        let master = song.master_id();
        if let Point::Machine { machine, .. } = point {
            let behind: Vec<_> = song.cables_out_of(machine).filter(|cable| cable.to == master).map(|cable| cable.id).collect();
            behind.into_iter().for_each(|cable| _ = song.disconnect(cable));
        }
        let level = song.master().params.iter().filter(|param| param.id != MASTER_TEMPO).map(|param| (param.id, param.default));
        for (param, default) in level.collect::<Vec<_>>() {
            let _ = song.set_param(ParamTarget { machine: master, param }, default);
        }
        // Where the boxes stand and what they are called says nothing either, nor how many things the song ever had.
        let ids: Vec<_> = song.machines.iter().map(|machine| machine.id).collect();
        for id in ids {
            if let Some(machine) = song.machine_mut(id) {
                machine.place = (0, 0);
                machine.name.clear();
            }
        }
        song.next_id = 0;
        Self { song, point, pattern, from, to, tail, run_up: RunUp::None }
    }

    /// How the song gets to the start decides what sounds there.
    pub fn after(self, run_up: RunUp) -> Self {
        Self { run_up, ..self }
    }
}

impl Memory {
    pub fn recall(&mut self, question: &Question) -> Option<Arc<Report>> {
        let at = self.heard.iter().position(|(known, _)| known == question)?;
        let known = self.heard.remove(at);
        let report = known.1.clone();
        self.heard.push(known);
        Some(report)
    }

    /// Silence is not kept: its reason may be a plugin that is found the next time.
    pub fn keep(&mut self, question: Question, report: Arc<Report>) {
        if report.is_silent() {
            return;
        }
        if self.heard.len() >= MOST {
            self.heard.remove(0);
        }
        self.heard.push((question, report));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::sine;
    use hum_song::{Builder, MachineId, MASTER_VOLUME};

    fn ask(song: &Song, machine: MachineId) -> Question {
        Question::new(song, Point::Machine { machine, port: 0 }, None, (0.0, 4.0, 0.0))
    }

    #[test]
    fn a_change_of_the_mix_leaves_the_machines_as_they_were_and_a_change_of_a_machine_does_not() {
        let mut b = Builder::new("One", 125.0);
        let drums = b.synth("Drums", &["Tone"]);
        let report = Arc::new(Report::of(&sine(100.0, -20.0, 0.1)));
        let mut memory = Memory::default();
        assert!(memory.recall(&ask(&b.song, drums)).is_none());
        memory.keep(ask(&b.song, drums), report);

        b.song.title = "Two".into();
        b.volume(0.5);
        let cable = b.song.cables_out_of(drums).next().unwrap().id;
        b.song.set_cable_gain(cable, 0.3).unwrap();
        b.song.machine_mut(drums).unwrap().place = (9, 9);
        b.pattern("Never played", 16, &[], "");
        b.sample("Never played", "a.wav", 100);
        assert!(memory.recall(&ask(&b.song, drums)).is_some());

        let tone = b.param(drums, "Tone");
        b.song.set_param(tone, 0.123).unwrap();
        assert!(memory.recall(&ask(&b.song, drums)).is_none());
        let master = b.song.master_id();
        assert!(b.song.master().params.iter().any(|param| param.id == MASTER_VOLUME));
        b.song.set_param(tone, 0.5).unwrap();
        b.song.set_param(ParamTarget { machine: master, param: MASTER_TEMPO }, 126.0).unwrap();
        assert!(memory.recall(&ask(&b.song, drums)).is_none(), "another tempo");
    }

    #[test]
    fn it_forgets_the_oldest_and_never_keeps_silence() {
        let mut b = Builder::new("", 125.0);
        let drums = b.synth("Drums", &[]);
        let loud = Arc::new(Report::of(&sine(100.0, -20.0, 0.1)));
        let mut memory = Memory::default();
        let question = |to: usize| Question::new(&b.song, Point::Machine { machine: drums, port: 0 }, None, (0.0, to as f64, 0.0));
        memory.keep(question(0), Arc::new(Report::of(&sine(100.0, -200.0, 0.1))));
        assert!(memory.recall(&question(0)).is_none());
        for to in 0..MOST {
            memory.keep(question(to), loud.clone());
        }
        assert!(memory.recall(&question(0)).is_some());
        memory.keep(question(1000), loud);
        assert!(memory.recall(&question(1)).is_none() && memory.recall(&question(0)).is_some());
        assert_eq!(memory.heard.len(), MOST);
    }
}
