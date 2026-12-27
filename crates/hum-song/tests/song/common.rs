//! A song with something of everything in it.
#![allow(dead_code)]

use hum_song::*;

pub fn place(track: usize, column: usize, row: u32) -> Place {
    Place { track, column, row }
}

pub fn point(at: f64, value: f32, shape: Shape) -> Point {
    Point { at, value, shape }
}

pub fn target(machine: MachineId, param: u32) -> ParamTarget {
    ParamTarget { machine, param }
}

/// Two machines, one instrument, a pattern with notes and values, and a clip.
pub struct Small {
    pub song: Song,
    pub bass: MachineId,
    pub echo: MachineId,
    pub pattern: PatternId,
    pub lane: LaneId,
    pub clip: ClipId,
}

pub fn small() -> Small {
    let mut b = Builder::new("Small", 120.0);
    let bass = b.synth("Bass", &["Cutoff", "Offset"]);
    let echo = b.effect("Echo", &["Mix"]);
    let number = b.instrument(bass);
    let tracks = [TrackSpec::notes("Bass", number, 2).value(bass, 0), TrackSpec::values("Echo").fine_value(echo, 0)];
    let text = "00: C-3 01 7F  E-3  40~ | 8000\n04: G-3 .. .. .. .. O40\n08: ===  ===  80 | ....\n0F: ... | FFFF";
    let pattern = b.pattern("A", 16, &tracks, text);
    let clip = b.play(pattern, 0.0);
    let lane = b.lane("Song");
    Small { song: b.build(), bass, echo, pattern, lane, clip }
}

/// Every kind of part, with values that are not the usual ones.
pub fn rich() -> Song {
    let Small { mut song, bass, echo, pattern, lane, .. } = small();
    song.title = "Rich \"song\"\nof two lines".to_owned();
    song.author = "nobody".to_owned();
    song.message = "line one\nline two".to_owned();
    (song.lpb, song.tpl, song.beats_per_bar) = (8, 3, 7);
    (song.loop_on, song.loop_start, song.loop_end) = (true, 1.1, 12.7);
    let knobs = song.add_machine("Knobs", MachineKind::Macro, (-3, 40)).unwrap();
    let hub = song.add_machine("", MachineKind::NoteHub, (1, 2)).unwrap();
    let keys = song.add_machine("Keys", MachineKind::MidiIn(MidiSource::Device("My keyboard".to_owned())), (5, 5)).unwrap();
    song.add_machine("", MachineKind::MidiIn(MidiSource::All), (5, 9)).unwrap();
    let rule = NoteRule { key_low: 24, key_high: 60, transpose: -12, velocity: Transfer::range(0.3, 1.0), channel: Some(9) };
    song.connect_notes(keys, hub, NoteRule::default()).unwrap();
    song.connect_notes(hub, bass, rule).unwrap();
    let control = song.connect_control(target(knobs, 0), target(bass, 0), Transfer { points: vec![(0.1, 0.0), (0.75, 0.33)] });
    song.mute_cable(control.unwrap(), true).unwrap();
    let send = song.connect_audio(bass, echo).unwrap();
    song.set_cable_gain(send, 0.1).unwrap();
    song.set_cable_pan(send, -0.3).unwrap();
    let text = Blob::Text("{\"a\": 1}\nsecond \"line\"\n".to_owned());
    for (machine, state) in [(bass, text), (echo, Blob::Bytes((0..=255).collect()))] {
        song.machine_mut(machine).unwrap().state = Some(state);
    }
    let machine = song.machine_mut(echo).unwrap();
    (machine.muted, machine.bypassed, machine.solo) = (true, true, true);
    machine.params.push(Param {
        id: 4_000_000_000,
        name: "Time".to_owned(),
        module: "Left/Fine".to_owned(),
        min: -1.5,
        max: 1e-7,
        default: -0.1,
        value: -1.0 / 3.0,
        stepped: true,
        hidden: true,
        automatable: false,
    });
    let instrument = song.instrument_mut(1).unwrap();
    (instrument.transpose, instrument.z_param) = (-5, Some(target(echo, 0)));
    let curve = song.add_curve(pattern, target(bass, 1)).unwrap();
    song.edit_pattern(pattern, |pattern| {
        pattern.lpb = 5;
        pattern.tracks[0].muted = true;
        pattern.tracks[1].collapsed = true;
        if let Column::Notes(notes) = &mut pattern.tracks[0].columns[1] {
            notes.shown = Shown { instrument: false, volume: false, pan: true, delay: true, effects: 2 };
        }
        for (at, value, shape) in [(0.0, 0.1, Shape::Smooth), (2.5, 0.7, Shape::Hold), (15.9, 1.0 / 3.0, Shape::Line)] {
            add_point(&mut pattern.curves[curve].points, point(at, value, shape))?;
        }
        Ok(())
    })
    .unwrap();
    let envelope = song.add_envelope(lane, EnvTarget::CableGain(send)).unwrap();
    song.add_envelope_point(envelope, point(0.1, 0.9, Shape::Smooth)).unwrap();
    let envelope = song.add_envelope(lane, EnvTarget::Param(target(song.master_id(), MASTER_TEMPO))).unwrap();
    song.add_envelope_point(envelope, point(3.0, 0.123_456_79, Shape::Hold)).unwrap();
    let vocal = song.add_sample("Vocal", "/recordings/vocal.wav", 480_000, 44_100, 1).unwrap();
    let sample = song.sample_mut(vocal).unwrap();
    (sample.root, sample.cents, sample.slices) = (48, -12.5, vec![100, 2_000, 30_000]);
    sample.looping = Some(Loop { start: 10, end: 4_000_000_000_000, mode: LoopMode::PingPong });
    let tape = song.add_lane("Vocal");
    let clip = song.add_audio_clip(tape, vocal, 4.0).unwrap();
    let clip = song.clip_mut(clip).unwrap();
    clip.muted = true;
    clip.content = ClipContent::Audio(AudioClip {
        sample: vocal,
        offset: 0.1,
        gain: 0.7,
        fade_in: 0.01,
        fade_out: 0.02,
        pitch: -1.3,
        reverse: true,
    });
    let clip = ClipContent::Pattern { pattern, first_row: 3 };
    song.add_clip(lane, 1.0 / 3.0, 2.0, clip).unwrap();
    let lane = song.lane_mut(tape).unwrap();
    (lane.muted, lane.solo) = (true, true);
    song.add_marker(8.0, "Verse").unwrap();
    song.add_marker(0.0, "").unwrap();
    song
}
