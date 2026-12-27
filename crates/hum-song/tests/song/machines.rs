use crate::common::{place, small, target, Small};
use hum_song::*;

fn plugin(name: &str) -> PluginRef {
    PluginRef { format: "clap".into(), id: format!("test.{name}"), name: name.into(), path: "/p.clap".into() }
}

#[test]
fn built_in_machines_come_with_their_ports_and_parameters() {
    let mut song = Song::new();
    let mut ports = |kind| {
        let id = song.add_machine("", kind, (0, 0)).unwrap();
        let p = &song.machine(id).unwrap().ports;
        [p.audio_in.len(), p.audio_out.len(), p.note_in.len(), p.note_out.len()]
    };
    assert_eq!(ports(MachineKind::Tape), [0, 1, 0, 0]);
    assert_eq!(ports(MachineKind::Macro), [0, 0, 0, 0]);
    assert_eq!(ports(MachineKind::NoteHub), [0, 0, 1, 1]);
    assert_eq!(ports(MachineKind::MidiIn(MidiSource::All)), [0, 0, 0, 1]);
    let knobs = &song.machines.iter().find(|machine| machine.kind == MachineKind::Macro).unwrap().params;
    let seen: Vec<_> = knobs.iter().map(|knob| (knob.id, knob.name.as_str(), knob.min, knob.max)).collect();
    assert_eq!(seen.len(), 8);
    assert_eq!((seen[0], seen[7]), ((0, "Knob 1", 0.0, 1.0), (7, "Knob 8", 0.0, 1.0)));
}

#[test]
fn a_plugin_keeps_what_it_brings_and_gets_a_name_of_its_own() {
    let mut song = Song::new();
    let ports = Ports { note_in: vec!["Notes".into()], ..Ports::default() };
    let params = vec![Param { value: 7.0, max: f64::INFINITY, ..Param::unit(33, "Cutoff") }];
    let first = song.add_plugin("", plugin("Growl"), ports.clone(), params.clone(), (3, 4)).unwrap();
    let second = song.add_plugin("", plugin("Growl"), ports.clone(), params, (0, 0)).unwrap();
    let third = song.add_plugin("Growl", plugin("Growl"), ports.clone(), vec![], (0, 0)).unwrap();
    let machine = song.machine(first).unwrap();
    assert_eq!((machine.name.as_str(), machine.place, &machine.ports), ("Growl", (3, 4), &ports));
    assert_eq!(machine.kind, MachineKind::Plugin(plugin("Growl")));
    let param = machine.param(33).unwrap();
    assert_eq!((param.max, param.value), (1.0, 1.0), "an endless range would be lost in the file");
    assert_eq!(song.machine(second).unwrap().name, "Growl 2");
    assert_eq!(song.machine(third).unwrap().name, "Growl", "a name that is asked for is taken as it is");
    let nameless = PluginRef { id: String::new(), ..plugin("x") };
    assert!(matches!(song.add_plugin("", nameless, ports, vec![], (0, 0)), Err(EditError::BadValue(_))));
}

#[test]
fn names_count_on_from_a_number_that_is_there() {
    let mut song = Song::new();
    for expected in ["Tape", "Tape 2", "Tape 3"] {
        let id = song.add_machine("", MachineKind::Tape, (0, 0)).unwrap();
        assert_eq!(song.machine(id).unwrap().name, expected);
    }
    assert_eq!(song.free_machine_name("Tape 2"), "Tape 4");
    song.add_machine("808", MachineKind::Tape, (0, 0)).unwrap();
    assert_eq!(song.free_machine_name("808"), "808 2");
}

#[test]
fn there_is_one_master_and_it_stays() {
    let mut song = small().song;
    let before = song.clone();
    assert_eq!(song.add_machine("", MachineKind::Master, (0, 0)), Err(EditError::MasterStays));
    assert_eq!(song.remove_machine(song.master_id()), Err(EditError::MasterStays));
    assert_eq!(song.add_machine("", MachineKind::Plugin(plugin("x")), (0, 0)), Err(EditError::NeedsPlugin));
    assert_eq!(song, before);
}

#[test]
fn a_machine_can_be_renamed_and_moved_and_a_missing_one_cannot() {
    let Small { mut song, bass, .. } = small();
    song.rename_machine(bass, "Sub").unwrap();
    song.move_machine(bass, (-7, 9)).unwrap();
    let machine = song.machine(bass).unwrap();
    assert_eq!((machine.name.as_str(), machine.place), ("Sub", (-7, 9)));
    let gone = MachineId(999);
    assert_eq!(song.rename_machine(gone, "x"), Err(EditError::NoMachine(gone)));
    assert_eq!(song.move_machine(gone, (0, 0)), Err(EditError::NoMachine(gone)));
    assert_eq!(song.remove_machine(gone), Err(EditError::NoMachine(gone)));
}

#[test]
fn a_parameter_keeps_a_value_in_its_range_and_whole_if_it_must() {
    let Small { mut song, bass, .. } = small();
    let master = song.master_id();
    assert_eq!(song.set_param(target(master, MASTER_TEMPO), 5_000.0), Ok(999.0));
    assert_eq!(song.tempo(), 999.0);
    song.machine_mut(bass).unwrap().params[0] = Param { max: 10.0, stepped: true, ..Param::unit(0, "Steps") };
    assert_eq!(song.set_param(target(bass, 0), 3.6), Ok(4.0));
    assert_eq!(song.machine(bass).unwrap().params[0].value, 4.0);
    assert!(matches!(song.set_param(target(bass, 0), f64::NAN), Err(EditError::BadValue(_))));
    let missing = song.set_param(target(bass, 9), 0.0).unwrap_err();
    assert_eq!(missing, EditError::NoParam { machine: "Bass".into(), param: 9 });
}

#[test]
fn removing_a_machine_removes_all_that_would_point_at_nothing() {
    let Small { mut song, bass, echo, pattern, lane, .. } = small();
    let send = song.connect_audio(bass, echo).unwrap();
    song.add_envelope(lane, EnvTarget::CableGain(send)).unwrap();
    song.add_envelope(lane, EnvTarget::Param(target(bass, 0))).unwrap();
    let kept = song.add_envelope(lane, EnvTarget::Param(target(echo, 0))).unwrap();
    song.add_curve(pattern, target(bass, 1)).unwrap();
    let hub = song.add_machine("", MachineKind::NoteHub, (0, 0)).unwrap();
    let number = song.add_instrument(hub, None, "").unwrap();
    song.instrument_mut(number).unwrap().z_param = Some(target(bass, 0));

    song.remove_machine(bass).unwrap();
    assert!(song.machine(bass).is_none());
    assert_eq!(song.cables.len(), 1, "only the echo's cable to the master is left");
    assert_eq!(song.instruments.iter().map(|i| (i.machine, i.z_param)).collect::<Vec<_>>(), [(hub, None)]);
    let left = song.pattern(pattern).unwrap();
    assert_eq!((left.tracks[0].columns.len(), left.tracks[1].columns.len(), left.curves.len()), (2, 1, 0));
    assert_eq!(left.note(place(0, 0, 0)).unwrap().note, Note::Key(36), "notes stay");
    assert_eq!(song.lane(lane).unwrap().envelopes.iter().map(|e| e.id).collect::<Vec<_>>(), [kept]);
    assert_eq!(song.validate(), []);
}

#[test]
fn a_tape_can_be_removed_when_its_lane_has_no_audio_clips_any_more() {
    let mut song = Song::new();
    let lane = song.add_lane("Vocal");
    let sample = song.add_sample("a", "/a.wav", 48_000, 48_000, 1).unwrap();
    let clip = song.add_audio_clip(lane, sample, 0.0).unwrap();
    let tape = song.lane(lane).unwrap().tape.unwrap();
    let before = song.clone();
    assert_eq!(song.remove_machine(tape), Err(EditError::TapeInUse { lane: "Vocal".into() }));
    assert_eq!(song, before);
    song.remove_clip(clip).unwrap();
    song.remove_machine(tape).unwrap();
    assert_eq!(song.lane(lane).unwrap().tape, None);
}

#[test]
fn an_instrument_takes_the_lowest_free_number_and_finds_its_offset_parameter() {
    let Small { mut song, bass, .. } = small();
    assert_eq!(song.instrument(1).unwrap().offset_param, Some(1));
    assert_eq!(song.add_instrument(bass, Some(3), "Third"), Ok(3));
    assert_eq!(song.add_instrument(bass, None, ""), Ok(2));
    assert_eq!(song.instruments.iter().map(|i| i.number).collect::<Vec<_>>(), [1, 2, 3], "the list stays in order");
    assert_eq!((song.instrument(2).unwrap().name.as_str(), song.instrument(3).unwrap().name.as_str()), ("Bass", "Third"));
    song.machine_mut(bass).unwrap().params[1].name = "OFFSET".into();
    let number = song.add_instrument(bass, None, "").unwrap();
    assert_eq!(song.instrument(number).unwrap().offset_param, Some(1));
    song.machine_mut(bass).unwrap().params[1].name = "Offset time".into();
    let number = song.add_instrument(bass, None, "").unwrap();
    assert_eq!(song.instrument(number).unwrap().offset_param, None);
}

#[test]
fn an_instrument_needs_a_free_number_and_a_machine_that_takes_notes() {
    let Small { mut song, bass, echo, .. } = small();
    let before = song.clone();
    let taken = EditError::InstrumentTaken { number: 1, name: "Bass".into() };
    assert_eq!(song.add_instrument(bass, Some(1), ""), Err(taken));
    assert!(matches!(song.add_instrument(bass, Some(0), ""), Err(EditError::BadValue(_))));
    assert_eq!(song.add_instrument(echo, None, ""), Err(EditError::TakesNoNotes("Echo".into())));
    assert_eq!(song.add_instrument(MachineId(99), None, ""), Err(EditError::NoMachine(MachineId(99))));
    assert_eq!(song, before);
    for _ in 2..=255 {
        song.add_instrument(bass, None, "").unwrap();
    }
    assert_eq!(song.instruments.last().unwrap().number, 255);
    assert_eq!(song.add_instrument(bass, None, ""), Err(EditError::NoFreeInstrument));
}

#[test]
fn an_instrument_moves_to_another_number_and_takes_its_cells_along_when_asked() {
    let Small { song, pattern, .. } = small();
    let mut plain = song.clone();
    plain.renumber_instrument(1, 7, false).unwrap();
    assert!(plain.instrument(1).is_none() && plain.instrument(7).is_some());
    assert_eq!(plain.pattern(pattern).unwrap().instruments(), [1]);

    let mut followed = song.clone();
    followed.renumber_instrument(1, 7, true).unwrap();
    let rewritten = followed.pattern(pattern).unwrap();
    assert_eq!(rewritten.instruments(), [7]);
    assert_eq!(rewritten.tracks[0].instrument, 7);
    assert_eq!(rewritten.note(place(0, 0, 0)).unwrap().instrument, 7);
    assert_eq!(rewritten.note(place(0, 0, 4)).unwrap().instrument, 0, "a cell that names none goes on naming none");
}

#[test]
fn an_instrument_cannot_move_onto_another_one() {
    let Small { mut song, bass, .. } = small();
    song.add_instrument(bass, Some(2), "Other").unwrap();
    let before = song.clone();
    let taken = EditError::InstrumentTaken { number: 2, name: "Other".into() };
    assert_eq!(song.renumber_instrument(1, 2, true), Err(taken));
    assert_eq!(song.renumber_instrument(9, 2, true), Err(EditError::NoInstrument(9)));
    assert_eq!(song.renumber_instrument(1, 1, true), Ok(()));
    assert_eq!(song, before);
    song.rename_instrument(2, "New").unwrap();
    assert_eq!(song.remove_instrument(2).unwrap().name, "New");
    assert_eq!(song.remove_instrument(2), Err(EditError::NoInstrument(2)));
}
