//! A known song, and the arrangement on the stand-in engine.

mod across;
mod clips;
mod common;
mod down;
mod envelopes;
mod mouse;
mod render;

use crate::edit;
use crate::layout::Layout;
use crate::ArrangeView;
use hum_song::*;
use hum_ui::Harness;
use sample_kit::sample::SampleData;
use std::sync::Arc;

pub type Bench = Harness<ArrangeView>;

pub const DRUMS: LaneId = LaneId(101);
pub const BASS: LaneId = LaneId(102);
pub const VOICE: LaneId = LaneId(103);
pub const BEAT: PatternId = PatternId(1);
pub const FILL: PatternId = PatternId(2);
pub const LINE: PatternId = PatternId(3);
pub const TAKE: SampleId = SampleId(50);
pub const SYNTH: MachineId = MachineId(40);
pub const C1: ClipId = ClipId(201);
pub const C2: ClipId = ClipId(202);
pub const C3: ClipId = ClipId(203);
pub const SUNG: ClipId = ClipId(204);

pub fn pattern(id: PatternId, name: &str, rows: u32, keys: &[(usize, u8)]) -> Arc<Pattern> {
    let mut cells = vec![NoteCell::default(); rows as usize];
    for (row, key) in keys {
        cells[*row].note = Note::Key(*key);
    }
    let columns = vec![Column::Notes(NoteColumn { cells, shown: Shown::default() })];
    let track = Track { name: name.into(), instrument: 1, muted: false, collapsed: false, columns };
    Arc::new(Pattern { id, name: name.into(), rows, lpb: 0, tracks: vec![track], curves: Vec::new() })
}

pub fn clip(id: ClipId, pattern: PatternId, start: f64, length: f64) -> Clip {
    Clip { id, start, length, muted: false, content: ClipContent::Pattern { pattern, first_row: 0 } }
}

pub fn lane(id: LaneId, name: &str, clips: Vec<Clip>) -> Arc<Lane> {
    Arc::new(Lane { id, name: name.into(), muted: false, solo: false, tape: None, clips, envelopes: Vec::new() })
}

/// At 120 beats per minute, half a second to the beat: drums on the bars 1 to 4 and 5 to 6, a bass line on 3 and 4,
/// and four seconds of a voice from bar 2 on.
pub fn song() -> Song {
    let mut song = Song::new();
    song.next_id = 1000;
    song.machine_mut(MachineId(0)).unwrap().params[1].value = 120.0;
    let param = Param {
        id: 7, name: "Cutoff".into(), module: "Filter".into(), min: 0.0, max: 1.0, default: 0.5, value: 0.25,
        stepped: false, hidden: false, automatable: true,
    };
    let mut synth = song.master().clone();
    (synth.id, synth.name, synth.params) = (SYNTH, "Growl".into(), vec![param]);
    synth.kind = MachineKind::Macro;
    song.machines.push(Arc::new(synth));
    let kind = CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: 0.0 };
    song.cables.push(Cable { id: CableId(60), from: SYNTH, to: MachineId(0), muted: false, kind });
    song.instruments.push(Instrument {
        number: 1, name: "Growl".into(), machine: SYNTH, transpose: 0, offset_param: None, z_param: None,
    });
    song.patterns = vec![
        pattern(BEAT, "Beat", 64, &[(0, 36), (16, 38), (32, 36), (48, 38)]),
        pattern(FILL, "Fill", 32, &[(0, 38), (4, 40), (8, 43)]),
        pattern(LINE, "Line", 32, &[(0, 24), (6, 27)]),
    ];
    song.samples.push(Arc::new(Sample {
        id: TAKE, name: "voice take".into(), file: "take.wav".into(), frames: 4000, rate: 1000, channels: 1, root: 60,
        cents: 0.0, looping: None, slices: Vec::new(),
    }));
    let sound = AudioClip { sample: TAKE, offset: 0.0, gain: 1.0, fade_in: 0.0, fade_out: 0.0, pitch: 0.0, reverse: false };
    let sung = Clip { id: SUNG, start: 4.0, length: 8.0, muted: false, content: ClipContent::Audio(sound) };
    song.lanes = vec![
        lane(DRUMS, "Drums", vec![clip(C1, BEAT, 0.0, 16.0), clip(C2, FILL, 16.0, 8.0)]),
        lane(BASS, "Bass", vec![clip(C3, LINE, 8.0, 8.0)]),
        lane(VOICE, "Voice", vec![sung]),
    ];
    song
}

/// The known song, time running down.
pub fn down() -> Bench {
    let mut bench = Harness::new(ArrangeView::new()).with_song(song());
    // The voice is silent, loud, silent, loud, a second each.
    let wave = (0..4000).map(|i| if (i / 1000) % 2 == 1 { if i % 2 == 0 { 0.8 } else { -0.8 } } else { 0.0 }).collect();
    bench.fake().sounds.insert(TAKE, Arc::new(SampleData::new(vec![wave], 1000.0)));
    bench.draw();
    bench
}

/// The known song, time running right.
pub fn across() -> Bench {
    let mut bench = down();
    bench.session.horizontal = true;
    bench.draw();
    bench
}

pub fn both() -> [Bench; 2] {
    [down(), across()]
}

/// Start and length of every clip of a lane, in time.
pub fn clips(bench: &Bench, lane: LaneId) -> Vec<(f64, f64)> {
    let mut clips: Vec<_> = bench.song().lane(lane).unwrap().clips.iter().map(|clip| (clip.start, clip.length)).collect();
    clips.sort_by(|a, b| a.0.total_cmp(&b.0));
    clips
}

/// The number of the pattern of every clip of a lane, in time.
pub fn numbers(bench: &Bench, lane: LaneId) -> Vec<usize> {
    let song = bench.song();
    let mut clips: Vec<_> = song.lane(lane).unwrap().clips.iter().collect();
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    let number = |clip: &&Clip| match clip.content {
        ClipContent::Pattern { pattern, .. } => edit::pattern_number(song, pattern),
        _ => None,
    };
    clips.iter().filter_map(number).collect()
}

pub fn audio(bench: &Bench, id: ClipId) -> AudioClip {
    match &edit::find_clip(bench.song(), id).unwrap().1.content {
        ClipContent::Audio(audio) => audio.clone(),
        _ => panic!("no sound"),
    }
}

pub fn layout(bench: &Bench) -> Layout {
    bench.view.layout(bench.song(), bench.area())
}

/// Puts the cursor on a lane and a beat.
pub fn at(bench: &mut Bench, lane: LaneId, beat: f64) {
    (bench.session.lane, bench.session.beat) = (Some(lane), beat);
}
