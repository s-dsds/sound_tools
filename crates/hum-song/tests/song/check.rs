use crate::common::{point, rich, small, target, Small};
use hum_song::*;
use std::sync::Arc;

/// Damages the small song and checks that exactly these kinds of problem are found, that a repair reports the same,
/// and that nothing is wrong afterwards. Gives the repaired song.
#[track_caller]
fn damaged(damage: impl FnOnce(&mut Small), expected: &[ProblemKind]) -> Small {
    let mut small = small();
    assert_eq!(small.song.validate(), []);
    damage(&mut small);
    let before = format!("{:?}", small.song);
    let found = small.song.validate();
    assert_eq!(format!("{:?}", small.song), before, "looking changes nothing");
    assert_eq!(found.iter().map(|problem| problem.kind).collect::<Vec<_>>(), expected, "{found:#?}");
    assert_eq!(small.song.repair(), found);
    assert_eq!(small.song.validate(), []);
    small
}

fn pattern(small: &mut Small) -> &mut Pattern {
    small.song.pattern_mut(small.pattern).unwrap()
}

fn lane(small: &mut Small) -> &mut Lane {
    small.song.lane_mut(small.lane).unwrap()
}

fn notes(small: &mut Small) -> &mut NoteColumn {
    match &mut pattern(small).tracks[0].columns[0] {
        Column::Notes(notes) => notes,
        Column::Param(_) => panic!("the first column holds notes"),
    }
}

#[test]
fn songs_that_were_made_with_the_functions_have_no_problems() {
    assert_eq!(Song::new().validate(), []);
    assert_eq!(rich().validate(), []);
}

#[test]
fn a_missing_master_is_added_and_a_second_one_removed() {
    let fixed = damaged(|s| _ = s.song.machines.remove(0), &[ProblemKind::Master]);
    assert_eq!(fixed.song.machines[0].kind, MachineKind::Master);
    let fixed = damaged(
        |s| {
            let mut second = s.song.master().clone();
            second.id = MachineId(s.song.fresh_id());
            s.song.machines.push(Arc::new(second));
        },
        &[ProblemKind::Master],
    );
    assert_eq!(fixed.song.machines.len(), 3);
}

#[test]
fn an_id_that_is_used_twice_is_changed_and_what_pointed_at_it_follows() {
    // The pattern takes the number of a machine: it gets another one, and its clip still plays it.
    let fixed = damaged(
        |s| {
            let taken = PatternId(s.bass.0);
            pattern(s).id = taken;
            lane(s).clips[0].content = ClipContent::Pattern { pattern: taken, first_row: 0 };
        },
        &[ProblemKind::Id],
    );
    let id = fixed.song.patterns[0].id;
    assert_ne!(id.0, fixed.bass.0);
    assert_eq!(fixed.song.lanes[0].clips[0].content, ClipContent::Pattern { pattern: id, first_row: 0 });

    // Two patterns with one number: the clip goes on playing the first.
    let fixed = damaged(
        |s| {
            let mut twin = s.song.patterns[0].as_ref().clone();
            twin.name = "Twin".into();
            s.song.patterns.push(Arc::new(twin));
        },
        &[ProblemKind::Id],
    );
    let first = fixed.pattern;
    assert_eq!(fixed.song.pattern(first).unwrap().name, "A");
    assert_ne!(fixed.song.patterns[1].id, first);
    assert_eq!(fixed.song.lanes[0].clips[0].content, ClipContent::Pattern { pattern: first, first_row: 0 });
}

#[test]
fn a_new_id_does_not_wake_what_pointed_at_nothing() {
    let fixed = damaged(
        |s| {
            let mut clip = s.song.clip(s.clip).unwrap().1.clone();
            clip.id = ClipId(s.song.fresh_id());
            clip.content = ClipContent::Pattern { pattern: PatternId(s.song.next_id), first_row: 0 };
            lane(s).clips.push(clip);
            let twin = s.song.patterns[0].as_ref().clone();
            s.song.patterns.push(Arc::new(twin));
        },
        &[ProblemKind::Id, ProblemKind::ClipContent],
    );
    assert_eq!(fixed.song.lanes[0].clips.len(), 1);
}

#[test]
fn an_impossible_id_of_a_machine_is_replaced_everywhere() {
    let fixed = damaged(
        |s| {
            let big = MachineId(u32::MAX);
            s.song.machine_mut(s.bass).unwrap().id = big;
            s.song.cables[0].from = big;
            s.song.instruments[0].machine = big;
            let Column::Param(param) = &mut pattern(s).tracks[0].columns[2] else { panic!() };
            param.target.machine = big;
        },
        &[ProblemKind::Id],
    );
    let new = fixed.song.machines[1].id;
    assert_eq!(new.0 + 1, fixed.song.next_id);
    assert_eq!((fixed.song.cables[0].from, fixed.song.instruments[0].machine), (new, new));
    let Column::Param(param) = &fixed.song.patterns[0].tracks[0].columns[2] else { panic!() };
    assert_eq!(param.target, target(new, 0));
}

#[test]
fn the_next_id_is_above_all_that_are_in_use() {
    let fixed = damaged(|s| s.song.next_id = 3, &[ProblemKind::NextId]);
    let highest = fixed.clip.0.max(fixed.lane.0);
    assert!(fixed.song.next_id > highest);
}

#[test]
fn a_built_in_machine_gets_back_its_ports_and_parameters() {
    let fixed = damaged(
        |s| {
            let knobs = s.song.add_machine("", MachineKind::Macro, (0, 0)).unwrap();
            s.song.machine_mut(knobs).unwrap().params.truncate(7);
            let hub = s.song.add_machine("", MachineKind::NoteHub, (0, 0)).unwrap();
            s.song.machine_mut(hub).unwrap().ports.note_out.clear();
        },
        &[ProblemKind::BuiltIn, ProblemKind::BuiltIn],
    );
    assert_eq!(fixed.song.machines[3].params.len(), 8);
    let master = damaged(|s| s.song.machine_mut(MachineId(0)).unwrap().params.clear(), &[ProblemKind::BuiltIn; 2]);
    assert_eq!(master.song.tempo(), 125.0);
}

#[test]
fn a_parameter_out_of_its_range_is_brought_back() {
    let fixed = damaged(
        |s| {
            let params = &mut s.song.machine_mut(s.bass).unwrap().params;
            params[0].value = 3.0;
            (params[1].min, params[1].value) = (f64::NAN, f64::NAN);
        },
        &[ProblemKind::Param, ProblemKind::Param],
    );
    let params = &fixed.song.machine(fixed.bass).unwrap().params;
    assert_eq!((params[0].value, params[1].min, params[1].value), (1.0, 0.0, 0.0));
}

#[test]
fn cables_into_nothing_twice_and_round_in_circles_are_removed() {
    let cable = |s: &mut Small, from, to, kind| {
        let id = CableId(s.song.fresh_id());
        s.song.cables.push(Cable { id, from, to, muted: false, kind });
    };
    let audio = |to_port| CableKind::Audio { from_port: 0, to_port, gain: 1.0, pan: 0.0 };
    damaged(|s| cable(s, s.bass, MachineId(99), audio(0)), &[ProblemKind::Cable]);
    damaged(|s| cable(s, s.bass, s.echo, audio(1)), &[ProblemKind::Cable]);
    damaged(|s| cable(s, s.bass, MachineId(0), audio(0)), &[ProblemKind::CableTwice]);
    let fixed = damaged(
        |s| {
            s.song.machine_mut(s.bass).unwrap().ports.audio_in.push("In".into());
            cable(s, s.bass, s.echo, audio(0));
            cable(s, s.echo, s.bass, audio(0));
        },
        &[ProblemKind::Loop],
    );
    assert_eq!(fixed.song.cables.len(), 3, "only the cable that closes the loop goes");
}

#[test]
fn a_rule_that_makes_no_sense_is_replaced_and_the_cable_stays() {
    let fixed = damaged(
        |s| {
            let CableKind::Audio { gain, pan, .. } = &mut s.song.cables[0].kind else { panic!() };
            (*gain, *pan) = (f32::NAN, -3.0);
            let hub = s.song.add_machine("", MachineKind::NoteHub, (0, 0)).unwrap();
            s.song.connect_notes(hub, s.bass, NoteRule::default()).unwrap();
            let CableKind::Notes { rule, .. } = &mut s.song.cables[2].kind else { panic!() };
            rule.key_low = 128;
            s.song.connect_control(target(s.bass, 0), target(s.echo, 0), Transfer::identity()).unwrap();
            let CableKind::Control { transfer, .. } = &mut s.song.cables[3].kind else { panic!() };
            transfer.points.reverse();
        },
        &[ProblemKind::Rule; 3],
    );
    assert_eq!(fixed.song.cables[0].kind, CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: -1.0 });
    assert_eq!(fixed.song.cables.len(), 4);
}

#[test]
fn instruments_of_nothing_go_and_numbers_are_sorted_out() {
    let instrument = |number, machine| Instrument {
        number,
        name: String::new(),
        machine,
        transpose: 0,
        offset_param: None,
        z_param: None,
    };
    damaged(|s| s.song.instruments.push(instrument(2, MachineId(99))), &[ProblemKind::Instrument]);
    let fixed = damaged(
        |s| s.song.instruments.extend([instrument(5, s.bass), instrument(1, s.bass), instrument(0, s.bass)]),
        &[ProblemKind::InstrumentNumber; 3],
    );
    assert_eq!(fixed.song.instruments.iter().map(|i| i.number).collect::<Vec<_>>(), [1, 2, 3, 5]);
    assert_eq!(fixed.song.instrument(1).unwrap().name, "Bass", "the first one keeps the number");
    let fixed = damaged(
        |s| {
            let instrument = s.song.instrument_mut(1).unwrap();
            (instrument.offset_param, instrument.z_param) = (Some(77), Some(target(MachineId(99), 0)));
        },
        &[ProblemKind::Instrument; 2],
    );
    assert_eq!(fixed.song.instrument(1).map(|i| (i.offset_param, i.z_param)), Some((None, None)));
}

#[test]
fn columns_curves_and_envelopes_of_machines_that_are_gone_are_removed() {
    let gone = target(MachineId(99), 0);
    let fixed = damaged(
        |s| {
            let Column::Param(param) = &mut pattern(s).tracks[0].columns[2] else { panic!() };
            param.target = gone;
            pattern(s).curves.push(Curve { target: gone, points: vec![] });
            for (id, target) in [(900, EnvTarget::Param(gone)), (901, EnvTarget::CableGain(CableId(99)))] {
                lane(s).envelopes.push(Envelope { id: EnvelopeId(id), target, points: vec![], shown: true });
            }
            s.song.next_id = 902;
        },
        &[ProblemKind::Target; 4],
    );
    let left = fixed.song.pattern(fixed.pattern).unwrap();
    assert_eq!((left.tracks[0].columns.len(), left.curves.len(), fixed.song.lanes[0].envelopes.len()), (2, 0, 0));
}

#[test]
fn a_parameter_that_its_machine_does_not_list_is_added_so_that_no_work_is_lost() {
    let fixed = damaged(
        |s| {
            s.song.machine_mut(s.bass).unwrap().params.clear();
            s.song.instrument_mut(1).unwrap().offset_param = None;
            let echo = target(s.echo, 7);
            pattern(s).curves.push(Curve { target: echo, points: vec![] });
        },
        &[ProblemKind::UnknownParam; 2],
    );
    assert_eq!(fixed.song.machine(fixed.bass).unwrap().params, [Param::unit(0, "Parameter 0")]);
    assert_eq!(fixed.song.pattern(fixed.pattern).unwrap().tracks[0].columns.len(), 3);
}

#[test]
fn columns_get_one_cell_for_each_row() {
    let fixed = damaged(
        |s| {
            notes(s).cells.truncate(3);
            let Column::Param(param) = &mut pattern(s).tracks[1].columns[0] else { panic!() };
            param.cells.push(ParamCell::default());
        },
        &[ProblemKind::CellCount; 2],
    );
    assert!(fixed.song.patterns[0].tracks.iter().flat_map(|track| &track.columns).all(|column| column.len() == 16));
    let fixed = damaged(|s| pattern(s).rows = 0, &[&[ProblemKind::Rows][..], &[ProblemKind::CellCount; 4]].concat());
    assert_eq!(fixed.song.patterns[0].rows, 1);
}

#[test]
fn cells_and_column_settings_that_do_not_exist_are_corrected() {
    let fixed = damaged(
        |s| {
            let fx = [Fx { command: b' ', value: 3 }, Fx { command: b'q', value: 4 }];
            let (volume, pan) = (Some(0xFF), Some(0xFF));
            notes(s).cells[2] = NoteCell { note: Note::Key(125), instrument: 9, volume, pan, delay: 5, fx };
            notes(s).shown.effects = 3;
            let Column::Param(param) = &mut pattern(s).tracks[1].columns[0] else { panic!() };
            param.digits = 3;
        },
        &[ProblemKind::Column, ProblemKind::Cell, ProblemKind::Column],
    );
    let text = fixed.song.patterns[0].row_text(2, TextForm::Sparse);
    assert_eq!(text, "02: ... 09 7F 80 05 ... Q04");
}

#[test]
fn points_are_sorted_and_those_without_a_value_removed() {
    let fixed = damaged(
        |s| {
            let points = vec![
                point(5.0, 0.5, Shape::Line),
                point(-1.0, 2.0, Shape::Line),
                point(f64::NAN, 0.5, Shape::Line),
                point(1.0, 0.1, Shape::Hold),
            ];
            let bass = target(s.bass, 0);
            pattern(s).curves.push(Curve { target: bass, points: points.clone() });
            let id = EnvelopeId(s.song.fresh_id());
            lane(s).envelopes.push(Envelope { id, target: EnvTarget::Param(bass), points, shown: true });
        },
        &[ProblemKind::Points; 6],
    );
    let expected = [point(0.0, 1.0, Shape::Line), point(1.0, 0.1, Shape::Hold), point(5.0, 0.5, Shape::Line)];
    assert_eq!(fixed.song.patterns[0].curves[0].points, expected);
    assert_eq!(fixed.song.lanes[0].envelopes[0].points, expected);
}

#[test]
fn clips_that_play_nothing_go_and_the_others_are_corrected() {
    let clip = |id, start, length, content| Clip { id: ClipId(id), start, length, muted: false, content };
    let fixed = damaged(
        |s| {
            let there = |first_row| ClipContent::Pattern { pattern: s.pattern, first_row };
            let clips = vec![
                clip(500, 0.0, 1.0, ClipContent::Pattern { pattern: PatternId(99), first_row: 0 }),
                clip(501, 0.0, 1.0, ClipContent::Audio(AudioClip::whole(SampleId(99)))),
                clip(502, 0.0, -1.0, there(0)),
                clip(503, f64::NEG_INFINITY, 1.0, there(16)),
            ];
            s.song.next_id = 504;
            lane(s).clips = clips;
        },
        &[ProblemKind::ClipContent, ProblemKind::ClipContent, ProblemKind::Clip, ProblemKind::Clip, ProblemKind::Clip],
    );
    let there = ClipContent::Pattern { pattern: fixed.pattern, first_row: 0 };
    assert_eq!(fixed.song.lanes[0].clips, [clip(503, 0.0, 1.0, there)]);
}

#[test]
fn a_lane_with_audio_clips_has_a_tape_that_is_one() {
    let fixed = damaged(
        |s| {
            let sample = s.song.add_sample("a", "/a.wav", 48_000, 48_000, 1).unwrap();
            let clip = s.song.add_audio_clip(s.lane, sample, 0.0).unwrap();
            let ClipContent::Audio(audio) = &mut s.song.clip_mut(clip).unwrap().content else { panic!() };
            (audio.gain, audio.fade_in) = (f32::INFINITY, -2.0);
            lane(s).tape = Some(s.bass);
        },
        &[ProblemKind::Tape, ProblemKind::Clip, ProblemKind::Tape],
    );
    let tape = fixed.song.lanes[0].tape.unwrap();
    assert_eq!(fixed.song.machine(tape).unwrap().kind, MachineKind::Tape);
    assert_eq!(fixed.song.cables_out_of(tape).count(), 1);
}

#[test]
fn samples_markers_and_the_settings_of_the_song_are_corrected() {
    let fixed = damaged(
        |s| {
            let id = s.song.add_sample("a", "/a.wav", 48_000, 48_000, 1).unwrap();
            let sample = s.song.sample_mut(id).unwrap();
            (sample.rate, sample.root, sample.slices) = (0, 200, vec![5, 3]);
            sample.looping = Some(Loop { start: 9, end: 9, mode: LoopMode::Forward });
            s.song.markers = vec![Marker { at: 2.0, name: "b".into() }, Marker { at: f64::NAN, name: "a".into() }];
            (s.song.lpb, s.song.tpl, s.song.beats_per_bar) = (0, 0, 0);
            s.song.loop_end = -1.0;
        },
        &[&[ProblemKind::Song; 4][..], &[ProblemKind::Sample; 4], &[ProblemKind::Marker; 2]].concat(),
    );
    assert_eq!((fixed.song.lpb, fixed.song.tpl, fixed.song.beats_per_bar), (4, 6, 4));
    assert_eq!(fixed.song.samples[0].slices, [3, 5]);
    assert_eq!(fixed.song.markers.iter().map(|m| m.at).collect::<Vec<_>>(), [0.0, 2.0]);
}

#[test]
fn a_repair_leaves_the_parts_that_are_in_order_shared() {
    let mut song = rich();
    let before = song.clone();
    assert_eq!(song.repair(), []);
    let shared = |song: &Song| {
        let patterns = song.patterns.iter().zip(&before.patterns).all(|(a, b)| Arc::ptr_eq(a, b));
        let lanes = song.lanes.iter().zip(&before.lanes).all(|(a, b)| Arc::ptr_eq(a, b));
        let machines = song.machines.iter().zip(&before.machines).all(|(a, b)| Arc::ptr_eq(a, b));
        (machines, patterns, lanes, song.samples.iter().zip(&before.samples).all(|(a, b)| Arc::ptr_eq(a, b)))
    };
    assert_eq!(shared(&song), (true, true, true, true));
    song.patterns[0] = Arc::new(Pattern { rows: 8, ..before.patterns[0].as_ref().clone() });
    assert!(!song.repair().is_empty());
    assert_eq!(shared(&song), (true, false, true, true));
}

#[test]
fn a_problem_says_what_it_is_and_what_is_done_about_it() {
    let mut song = small().song;
    song.instruments[0].machine = MachineId(99);
    assert_eq!(song.validate()[0].to_string(), "instrument 01 \"Bass\" is of machine 99, which does not exist; removed");
}

#[test]
fn places_and_lengths_beyond_all_music_are_cut_and_said_and_long_ones_stay() {
    let mut song = rich();
    let long = 6.5e9;
    let lane = Arc::make_mut(&mut song.lanes[0]);
    lane.clips[0].length = long;
    assert_eq!(song.repair(), [], "the tools make clips of that length");
    let lane = Arc::make_mut(&mut song.lanes[0]);
    (lane.clips[0].start, lane.clips[0].length) = (1e15, 1e300);
    song.loop_end = 1e15;
    let repairs = song.repair();
    let clip = &song.lanes[0].clips[0];
    assert_eq!((clip.start, clip.length, song.loop_end), (1e10, 1e10, 16.0));
    assert!(repairs.iter().any(|repair| repair.what.contains("beats long") && repair.fix.contains("shortened")), "{repairs:?}");
    assert_eq!(repairs.len(), 3, "{repairs:?}");
    assert_eq!(song.repair(), []);
}
