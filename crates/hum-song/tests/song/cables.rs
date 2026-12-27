use crate::common::{small, target, Small};
use hum_song::*;

#[test]
fn all_three_kinds_of_cable_connect_what_exists() {
    let Small { mut song, bass, echo, .. } = small();
    let hub = song.add_machine("", MachineKind::NoteHub, (0, 0)).unwrap();
    let audio = song.connect_audio(bass, echo).unwrap();
    let notes = song.connect_notes(hub, bass, NoteRule { transpose: 12, ..NoteRule::default() }).unwrap();
    let control = song.connect_control(target(bass, 0), target(echo, 0), Transfer::range(1.0, 0.0)).unwrap();
    let kind = |id| &song.cable(id).unwrap().kind;
    assert_eq!(*kind(audio), CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: 0.0 });
    assert!(matches!(kind(notes), CableKind::Notes { rule, .. } if rule.transpose == 12));
    assert!(matches!(kind(control), CableKind::Control { knob: 0, param: 0, .. }));
    let into: Vec<_> = song.cables_into(echo).map(|cable| cable.id).collect();
    assert_eq!(into, [audio, control]);
    assert_eq!(song.cables_out_of(bass).count(), 3, "to the master, to the echo, and the control cable");
    assert_eq!(song.validate(), []);
}

#[test]
fn a_missing_port_is_named_with_those_that_exist() {
    let Small { mut song, bass, echo, .. } = small();
    let before = song.clone();
    let error = song.connect_audio(bass, (echo, 1)).unwrap_err();
    assert_eq!(error.to_string(), "\"Echo\" has no audio input 1; it has 0 \"In\"");
    let error = song.connect_audio(echo, bass).unwrap_err();
    assert_eq!(error.to_string(), "\"Bass\" has no audio input 0: it has no audio inputs");
    let error = song.connect_audio(song.master_id(), echo).unwrap_err();
    assert!(matches!(error, EditError::NoPort { side: PortSide::AudioOut, .. }));
    let error = song.connect_notes(bass, bass, NoteRule::default()).unwrap_err();
    assert!(matches!(error, EditError::NoPort { side: PortSide::NoteOut, .. }));
    let error = song.connect_control(target(bass, 5), target(echo, 0), Transfer::identity()).unwrap_err();
    assert_eq!(error, EditError::NoParam { machine: "Bass".into(), param: 5 });
    let error = song.connect_control(target(bass, 0), target(echo, 5), Transfer::identity()).unwrap_err();
    assert_eq!(error, EditError::NoParam { machine: "Echo".into(), param: 5 });
    assert_eq!(song.connect_audio(MachineId(77), echo), Err(EditError::NoMachine(MachineId(77))));
    assert_eq!(song, before);
}

#[test]
fn the_same_two_ends_are_connected_once() {
    let Small { mut song, bass, echo, .. } = small();
    let first = song.connect_audio(bass, echo).unwrap();
    assert_eq!(song.connect_audio(bass, echo), Err(EditError::AlreadyConnected(first)));
    let knob = song.connect_control(target(bass, 0), target(echo, 0), Transfer::identity()).unwrap();
    let again = song.connect_control(target(bass, 0), target(echo, 0), Transfer::range(0.5, 1.0));
    assert_eq!(again, Err(EditError::AlreadyConnected(knob)), "whatever its curve");
    song.connect_control(target(bass, 1), target(echo, 0), Transfer::identity()).unwrap();
    song.machine_mut(echo).unwrap().ports.audio_in.push("Side".into());
    song.connect_audio(bass, (echo, 1)).unwrap();
}

#[test]
fn a_loop_of_sound_and_notes_is_refused_and_the_machines_on_it_are_named() {
    let mut b = Builder::new("", 120.0);
    let machines = ["A", "B", "C"].map(|name| {
        let two = |name: &str| vec![name.to_owned()];
        let ports = Ports { audio_in: two("In"), audio_out: two("Out"), note_in: two("In"), note_out: two("Out") };
        b.plugin(name, name, ports, vec![Param::unit(0, "Knob")])
    });
    let [first, second, third] = machines;
    let mut song = b.build();
    song.connect_audio(first, second).unwrap();
    song.connect_notes(second, third, NoteRule::default()).unwrap();
    let before = song.clone();
    let names = |names: &[&str]| Err(EditError::Loop(names.iter().map(|name| name.to_string()).collect()));
    assert_eq!(song.connect_audio(third, first), names(&["C", "A", "B", "C"]));
    assert_eq!(song.connect_notes(second, first, NoteRule::default()), names(&["B", "A", "B"]));
    assert_eq!(song.connect_audio(first, first), names(&["A", "A"]));
    assert_eq!(song, before);
    let text = song.connect_audio(third, first).unwrap_err().to_string();
    assert_eq!(text, "that would close a loop: C -> A -> B -> C");
    song.connect_control(target(third, 0), target(first, 0), Transfer::identity()).expect("control may go back");
    song.connect_audio(first, third).expect("and does not count when the next cable is looked at");
    let own = song.connect_control(target(first, 0), target(first, 0), Transfer::identity());
    assert_eq!(own, names(&["A", "A"]), "a parameter cannot move itself");
}

#[test]
fn a_cable_that_is_cut_takes_the_envelopes_of_its_gain_along() {
    let Small { mut song, bass, echo, lane, .. } = small();
    let cable = song.connect_audio(bass, echo).unwrap();
    let other = song.cables[0].id;
    song.add_envelope(lane, EnvTarget::CableGain(cable)).unwrap();
    song.add_envelope(lane, EnvTarget::CableGain(other)).unwrap();
    assert_eq!(song.disconnect(cable).unwrap().id, cable);
    assert!(song.cable(cable).is_none());
    let left: Vec<_> = song.lane(lane).unwrap().envelopes.iter().map(|envelope| envelope.target).collect();
    assert_eq!(left, [EnvTarget::CableGain(other)]);
    assert_eq!(song.disconnect(cable), Err(EditError::NoCable(cable)));
}

#[test]
fn each_kind_of_cable_takes_its_own_rule_and_no_other() {
    let Small { mut song, bass, echo, .. } = small();
    let hub = song.add_machine("", MachineKind::NoteHub, (0, 0)).unwrap();
    let audio = song.connect_audio(bass, echo).unwrap();
    let notes = song.connect_notes(hub, bass, NoteRule::default()).unwrap();
    let control = song.connect_control(target(bass, 0), target(echo, 0), Transfer::identity()).unwrap();
    let rule = NoteRule { key_low: 10, key_high: 20, channel: Some(15), ..NoteRule::default() };
    song.set_cable_gain(audio, -0.5).unwrap();
    song.set_cable_pan(audio, 1.0).unwrap();
    song.set_note_rule(notes, rule.clone()).unwrap();
    song.set_transfer(control, Transfer::range(0.2, 0.4)).unwrap();
    song.mute_cable(audio, true).unwrap();
    assert_eq!(song.cable(audio).unwrap().kind, CableKind::Audio { from_port: 0, to_port: 0, gain: -0.5, pan: 1.0 });
    assert!(song.cable(audio).unwrap().muted);
    assert_eq!(song.cable(notes).unwrap().kind, CableKind::Notes { from_port: 0, to_port: 0, rule: rule.clone() });
    let transfer = Transfer::range(0.2, 0.4);
    assert_eq!(song.cable(control).unwrap().kind, CableKind::Control { knob: 0, param: 0, transfer });

    let before = song.clone();
    assert_eq!(song.set_cable_gain(notes, 1.0), Err(EditError::WrongCable { cable: notes, wanted: "audio" }));
    assert_eq!(song.set_cable_pan(control, 0.0), Err(EditError::WrongCable { cable: control, wanted: "audio" }));
    assert_eq!(song.set_note_rule(audio, rule), Err(EditError::WrongCable { cable: audio, wanted: "notes" }));
    assert_eq!(song.set_transfer(notes, Transfer::identity()), Err(EditError::WrongCable { cable: notes, wanted: "control" }));
    assert_eq!(song.set_cable_gain(CableId(99), 1.0), Err(EditError::NoCable(CableId(99))));
    assert_eq!(song, before);
}

#[test]
fn rules_that_make_no_sense_are_refused() {
    let Small { mut song, bass, echo, .. } = small();
    let audio = song.connect_audio(bass, echo).unwrap();
    let is_bad = |edit: Edit| matches!(edit, Err(EditError::BadValue(_)));
    assert!(is_bad(song.set_cable_gain(audio, f32::NAN)));
    assert!(is_bad(song.set_cable_pan(audio, 1.5)));
    let usual = NoteRule::default();
    assert!(is_bad(NoteRule { key_low: 61, key_high: 60, ..usual.clone() }.check()));
    assert!(is_bad(NoteRule { key_high: 128, ..usual.clone() }.check()));
    assert!(is_bad(NoteRule { channel: Some(16), ..usual.clone() }.check()));
    assert!(is_bad(NoteRule { velocity: Transfer::range(0.0, 2.0), ..usual }.check()));
    assert!(is_bad(Transfer { points: vec![(0.5, 0.0), (0.4, 1.0)] }.check()));
    assert!(is_bad(Transfer { points: vec![(f32::NAN, 0.0)] }.check()));
    Transfer { points: vec![(0.5, 0.0), (0.5, 1.0)] }.check().expect("a step");
}
