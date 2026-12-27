//! Songs for the tests of the texts.

use hum_song::{Builder, ClipContent, Column, Curve, EnvTarget, Loop, LoopMode, MachineKind, Marker, MidiSource, NoteRule};
use hum_song::{ParamTarget, Point, Shape, Song, TrackSpec, Transfer};
use std::sync::Arc;

/// A song that uses everything a song can hold.
pub fn rich() -> Song {
    let mut b = Builder::new("Rich; \"and\" odd", 172.5);
    b.song.author = "Some = one".into();
    b.song.message = "Two\nlines; and a semicolon".into();
    (b.song.lpb, b.song.tpl, b.song.beats_per_bar) = (4, 5, 4);
    let drums = b.synth("Drums", &["Level", "Tone", "Offset"]);
    let bass = b.synth("Low Bass", &["Cutoff", "Osc 1 Level"]);
    let twin = b.synth("Drums", &["Level"]);
    let room = b.effect("Room", &["Mix", "Size"]);
    let knobs = b.song.add_machine("Heat", MachineKind::Macro, (-3, 7)).unwrap();
    let hub = b.song.add_machine("Hub", MachineKind::NoteHub, (1, 2)).unwrap();
    let keys = b.song.add_machine("Keyboard", MachineKind::MidiIn(MidiSource::Device("My Keys".into())), (0, 0)).unwrap();
    b.song.add_machine("Any", MachineKind::MidiIn(MidiSource::All), (0, 1)).unwrap();
    // Somebody has put them there.
    b.song.move_machine(knobs, (-3, 8)).unwrap();
    b.song.machine_mut(knobs).unwrap().params[0].name = "Filter & Co".into();
    b.song.machine_mut(knobs).unwrap().params[0].value = 0.3;
    b.song.machine_mut(room).unwrap().bypassed = true;
    b.song.machine_mut(twin).unwrap().muted = true;
    b.set(bass, "Cutoff", 0.123_456_789).set(drums, "Tone", 0.25).volume(0.8);
    let one = b.instrument(drums);
    let two = b.instrument(bass);
    let three = b.song.add_instrument(bass, Some(0x1A), "Bass up").unwrap();
    b.instrument(hub);
    let up = b.song.instrument_mut(three).unwrap();
    (up.transpose, up.z_param) = (12, Some(ParamTarget { machine: room, param: 0 }));
    let send = b.song.connect_audio(drums, room).unwrap();
    b.song.set_cable_gain(send, 0.123_45).unwrap();
    b.song.set_cable_pan(send, -0.3).unwrap();
    b.song.set_cable_gain(b.song.cables[1].id, -0.5).unwrap();
    b.song.mute_cable(b.song.cables[2].id, true).unwrap();
    let rule = NoteRule { key_low: 36, key_high: 59, transpose: -12, velocity: Transfer { points: vec![(0.0, 0.2), (0.5, 0.9), (1.0, 1.0)] }, channel: Some(9) };
    b.song.connect_notes(hub, bass, rule).unwrap();
    b.song.connect_notes(keys, hub, NoteRule::default()).unwrap();
    let knob = |param| ParamTarget { machine: knobs, param };
    let cutoff = ParamTarget { machine: bass, param: 0 };
    b.song.connect_control(knob(0), cutoff, Transfer { points: vec![(0.0, 0.1), (0.75, 1.0 / 3.0), (1.0, 0.9)] }).unwrap();
    b.song.connect_control(knob(0), ParamTarget { machine: room, param: 0 }, Transfer::range(1.0, 0.0)).unwrap();
    b.song.connect_control(knob(1), knob(2), Transfer::identity()).unwrap();

    let tracks = [
        TrackSpec::notes("Drums", one, 2).value(drums, 1),
        TrackSpec::notes("Low Bass", two, 1).fine_value(bass, 0).value(room, 0),
        TrackSpec::values("Room").value(room, 1),
    ];
    let text = "00: C-3 .. 7F  D-3  80~ | D-3 1A 60 40 80 G10 O40  8123~ FF | 40
                02: ... .. .. .. .. H48  ...  ..~
                04: C-3 .. 50  ===  00 | ^^^
                10: C-3 .. 7F  D-3  80~ | D-3 1A 60 40 80 G10 O40  8123~ FF | 40
                12: ... .. .. .. .. H48  ...  ..~
                14: C-3 .. 50  ===  00 | ~~~
                20: C-3 .. 7F  D-3  80~ | D-3 1A 60 40 80 G10 O40  8123~ FF | 40
                22: ... .. .. .. .. H48  ...  ..~
                24: C-3 .. 50  ===  00 | ~~~";
    let beat = b.pattern("Beat", 64, &tracks, text);
    let odd = [TrackSpec::notes("Perc", one, 1), TrackSpec::notes("Perc", 0, 1), TrackSpec::values("Loose").value(bass, 1), TrackSpec::values("")];
    let fill = b.pattern("rest", 12, &odd, "00: C-4 | C-4 1A | 12\n0B: E-4 .. .. 00 .. SD3");
    let twin_pattern = b.pattern("Beat", 16, &[TrackSpec::notes("Low Bass", two, 1)], "00: D-3\n08: F-3 .. 40");
    let empty = b.pattern("Nothing yet", 32, &[], "");
    let point = |at, value, shape| Point { at, value, shape };
    let edit = b.song.pattern_mut(fill).unwrap();
    edit.lpb = 3;
    (edit.tracks[0].muted, edit.tracks[2].collapsed) = (true, true);
    let curve = vec![point(0.0, 0.2, Shape::Line), point(4.5, 0.333_33, Shape::Hold), point(12.0, 1.0, Shape::Smooth)];
    edit.curves.push(Curve { target: cutoff, points: curve });
    let Column::Notes(notes) = &mut b.song.pattern_mut(beat).unwrap().tracks[1].columns[0] else { panic!("notes") };
    (notes.shown.pan, notes.shown.effects, notes.shown.instrument) = (false, 0, false);

    let vocals = b.sample("Vocals (take 2)", "samples/vocals.wav", 480_000);
    let hit = b.sample("Hit", "/abs/hit.wav", 1000);
    let sample = b.song.sample_mut(hit).unwrap();
    (sample.rate, sample.channels, sample.root, sample.cents) = (44_100, 1, 57, -12.5);
    sample.looping = Some(Loop { start: 10, end: 900, mode: LoopMode::PingPong });
    sample.slices = vec![100, 400, 700];

    let lane = b.lane("Drums");
    b.clip(lane, beat, 0.0);
    b.song.add_clip(lane, 16.0, 64.0, ClipContent::Pattern { pattern: beat, first_row: 0 }).unwrap();
    b.song.add_clip(lane, 90.0, 7.3, ClipContent::Pattern { pattern: fill, first_row: 5 }).unwrap();
    b.clip(lane, twin_pattern, 82.0);
    let muted = b.clip(lane, empty, 100.0);
    b.song.clip_mut(muted).unwrap().muted = true;
    let other = b.song.add_lane("Low Bass");
    b.clip(other, twin_pattern, 4.0);
    let tape = b.song.add_lane("Drums");
    b.audio(tape, vocals, 8.0);
    let cut = b.audio(tape, hit, 40.0);
    let clip = b.song.clip_mut(cut).unwrap();
    clip.length = 1.7;
    if let ClipContent::Audio(audio) = &mut clip.content {
        (audio.offset, audio.gain, audio.fade_in, audio.fade_out, audio.pitch, audio.reverse) = (0.01, 0.3, 0.002, 0.1, -2.5, true);
    }
    (Arc::make_mut(&mut b.song.lanes[1]).muted, Arc::make_mut(&mut b.song.lanes[2]).solo) = (true, true);
    let tempo = EnvTarget::Param(ParamTarget { machine: b.song.master_id(), param: 1 });
    let mut draw = |lane, target, points: &[Point]| {
        let id = b.song.add_envelope(lane, target).unwrap();
        points.iter().for_each(|&point| _ = b.song.add_envelope_point(id, point).unwrap());
        id
    };
    draw(lane, EnvTarget::Param(knob(0)), &[point(0.0, 0.0, Shape::Smooth), point(63.3, 0.777, Shape::Line), point(64.0, 0.0, Shape::Hold)]);
    let hidden = draw(other, EnvTarget::CableGain(send), &[point(0.0, 0.0, Shape::Line), point(16.0, 0.5, Shape::Line), point(16.0, 0.31, Shape::Line)]);
    draw(other, tempo, &[point(0.0, 0.155_771_19, Shape::Hold)]);
    draw(tape, EnvTarget::Param(cutoff), &[]);
    let lane = b.song.envelope(hidden).unwrap().0;
    b.song.lane_mut(lane).unwrap().envelopes[0].shown = false;
    b.song.markers = vec![Marker { at: 0.0, name: "Intro".into() }, Marker { at: 64.0, name: "The Drop".into() }, Marker { at: 65.5, name: String::new() }];
    (b.song.loop_on, b.song.loop_start, b.song.loop_end) = (true, 16.0, 80.5);
    b.build()
}

/// The song with its parts numbered by their order, so that two songs can be compared that are the same but were
/// made one after the other.
pub fn renumbered(song: &Song) -> Song {
    use hum_song::{CableId, ClipId, EnvelopeId, LaneId, MachineId, PatternId, SampleId};
    let mut song = song.clone();
    let place = |ids: Vec<u32>| move |id: u32| ids.iter().position(|&other| other == id).map_or(9999, |at| at as u32);
    let machine = place(song.machines.iter().map(|part| part.id.0).collect());
    let cable = place(song.cables.iter().map(|part| part.id.0).collect());
    let pattern = place(song.patterns.iter().map(|part| part.id.0).collect());
    let sample = place(song.samples.iter().map(|part| part.id.0).collect());
    let target = |target: &mut ParamTarget| target.machine = MachineId(machine(target.machine.0));
    song.machines.iter_mut().map(Arc::make_mut).for_each(|part| part.id = MachineId(machine(part.id.0)));
    for part in &mut song.cables {
        (part.id, part.from, part.to) = (CableId(cable(part.id.0)), MachineId(machine(part.from.0)), MachineId(machine(part.to.0)));
    }
    for part in &mut song.instruments {
        part.machine = MachineId(machine(part.machine.0));
        part.z_param.iter_mut().for_each(target);
    }
    for part in song.patterns.iter_mut().map(Arc::make_mut) {
        part.id = PatternId(pattern(part.id.0));
        part.curves.iter_mut().for_each(|curve| target(&mut curve.target));
        for column in part.tracks.iter_mut().flat_map(|track| &mut track.columns) {
            if let Column::Param(param) = column {
                target(&mut param.target);
            }
        }
    }
    song.samples.iter_mut().map(Arc::make_mut).for_each(|part| part.id = SampleId(sample(part.id.0)));
    let mut next = 0;
    let mut fresh = || {
        next += 1;
        next
    };
    for (index, part) in song.lanes.iter_mut().map(Arc::make_mut).enumerate() {
        part.id = LaneId(index as u32);
        part.tape = part.tape.map(|tape| MachineId(machine(tape.0)));
        for clip in &mut part.clips {
            clip.id = ClipId(fresh());
            match &mut clip.content {
                ClipContent::Pattern { pattern: id, .. } => *id = PatternId(pattern(id.0)),
                ClipContent::Audio(audio) => audio.sample = SampleId(sample(audio.sample.0)),
            }
        }
        for envelope in &mut part.envelopes {
            envelope.id = EnvelopeId(fresh());
            match &mut envelope.target {
                EnvTarget::Param(param) => target(param),
                EnvTarget::CableGain(id) => *id = CableId(cable(id.0)),
            }
        }
    }
    song.next_id = 0;
    song
}
