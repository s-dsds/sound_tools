//! machine_types, machine_read, machine_add, machine_set, machine_remove, cable_set, cable_remove, modulation_set.

use super::Bench;
use crate::text::find;
use hum_link::Fake;
use hum_song::{CableKind, MachineKind, Song};
use serde_json::json;

fn cable(song: &Song, from: &str, to: &str) -> Option<(f32, bool)> {
    let (from, to) = (find::machine(song, from).ok()?, find::machine(song, to).ok()?);
    song.cables.iter().filter(|cable| cable.from == from && cable.to == to).find_map(|cable| match cable.kind {
        CableKind::Audio { gain, .. } => Some((20.0 * gain.abs().log10(), cable.muted)),
        _ => None,
    })
}

fn param(song: &Song, machine: &str, name: &str) -> f64 {
    let target = find::target(song, &format!("{machine}.{name}")).unwrap();
    song.target(target).unwrap().value
}

#[test]
fn the_types_can_be_searched_and_looked_into_without_a_trace() {
    let mut bench = Bench::small();
    let all = bench.call("machine_types", json!({}));
    assert!(all.contains("\"Test Synth\": plays notes") && all.contains("\"Test Echo\": effect") && all.contains("macro: built in"), "{all}");
    let some = bench.call("machine_types", json!({"find": "echo test", "kind": "effect"}));
    assert!(some.contains("Test Echo") && !some.contains("Synth") && !some.contains("macro"), "{some}");
    assert!(bench.call("machine_types", json!({"find": "zither"})).contains("Nothing fits"));
    let before = (bench.ws.song().clone(), bench.ws.revision(), bench.ws.is_dirty());
    let one = bench.call("machine_types", json!({"type": "test synth"}));
    assert!(one.contains("Test: First, Second") && one.contains("Tone = 0.50 (0.00 to 1.00, the default)"), "{one}");
    assert!((bench.ws.song().clone(), bench.ws.revision(), bench.ws.is_dirty()) == before);
    assert!(bench.call("machine_types", json!({"type": "macro"})).contains("Knob 1"));
    assert!(bench.refused("machine_types", json!({"type": "Tset Synth"})).contains("Did you mean Test Synth"));
}

#[test]
fn a_machine_is_read_with_its_cables_sounds_and_parameters() {
    let mut bench = Bench::small();
    let text = bench.call("machine_read", json!({"machine": "bass"}));
    for wanted in ["machine Bass type=\"Test Synth\"", "instrument 02 \"Bass\"", "cable Bass -> Echo  gain=-12dB", "cable Heat.Filter -> Bass.Tone", "sounds 2", "Level = 0.50"] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    let text = bench.call("machine_read", json!({"machine": "Bass", "find": "ton"}));
    assert!(text.contains("Tone =") && !text.contains("Level") && !text.contains("cable"), "{text}");
    assert!(bench.call("machine_read", json!({"machine": "Bass", "find": "xyz"})).contains("No parameter"));
    assert!(bench.refused("machine_read", json!({"machine": "Bess"})).contains("Did you mean Bass"));
}

#[test]
fn a_new_machine_is_wired_numbered_and_set() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("machine_add", json!({"type": "Test Synth", "name": "Pad", "sound": "Second", "params": {"Tone": 0.25, "level": "0.75"}}));
    assert_eq!(cable(&song, "Pad", "Master"), Some((0.0, false)));
    assert_eq!((param(&song, "Pad", "Tone"), param(&song, "Pad", "Level")), (0.25, 0.75));
    assert!(answer.contains("Added Pad with instrument 03.") && answer.contains("machine Pad type=\"Test Synth\"") && answer.contains("ins=03"), "{answer}");
    assert!(!answer.contains("Warning"), "{answer}");
    let fake = bench.ws.link().as_any().downcast_mut::<Fake>().unwrap();
    assert!(fake.calls.iter().any(|call| call.starts_with("load_sound")) && fake.called("capture"));
    bench.call("pattern_write", json!({"pattern": "Pads", "text": "row: Pad\n00: C-5"}));
}

#[test]
fn a_machine_goes_where_it_is_told_and_an_effect_can_sit_in_a_cable() {
    let mut bench = Bench::small();
    let (_, song) = bench.change("machine_add", json!({"type": "Test Synth", "name": "Pad", "to": ["Echo gain=-9dB", "Master gain=-20dB"], "instrument": "0A"}));
    assert_eq!((cable(&song, "Pad", "Echo").unwrap().0.round(), cable(&song, "Pad", "Master").unwrap().0.round()), (-9.0, -20.0));
    assert_eq!(song.instruments.last().unwrap().number, 10);
    let (answer, song) = bench.change("machine_add", json!({"type": "Test Echo", "name": "Dirt", "insert": "Bass -> Master"}));
    assert_eq!((cable(&song, "Bass", "Master"), cable(&song, "Dirt", "Master")), (None, Some((0.0, false))));
    assert_eq!(cable(&song, "Bass", "Dirt").unwrap().0.round(), -6.0, "the gain comes along");
    assert!(!answer.contains("Warning"), "{answer}");
    let (_, song) = bench.change("machine_add", json!({"type": "Test Echo", "from": ["Drums gain=-12dB", "Bass"]}));
    assert_eq!(cable(&song, "Drums", "Test Echo").unwrap().0.round(), -12.0);
    let (answer, _) = bench.change("machine_add", json!({"type": "Test Echo", "name": "Alone", "to": []}));
    assert!(answer.contains("Warning: machine Alone is not heard"), "{answer}");
}

#[test]
fn several_machines_are_added_in_one_step_or_not_at_all() {
    let mut bench = Bench::small();
    let text = "Lead type=\"Test Synth\" Tone=0.9 to=\"Master gain=-8dB\"\nmachine Hall type=\"Test Echo\"\nHub type=note_hub";
    let (answer, song) = bench.change("machine_add", json!({"text": text}));
    assert_eq!(song.machines.len(), 8);
    assert!(cable(&song, "Hall", "Master").is_some() && answer.contains("Added Lead with instrument 03, Hall and Hub"), "{answer}");
    let error = bench.refused("machine_add", json!({"text": "X type=\"Test Synth\"\nY type=\"Test Synth\" Tine=1"}));
    assert!(error.contains("Line 2: Y has no parameter \"Tine\"") && error.contains("Tone"), "{error}");
    let error = bench.refused("machine_add", json!({"type": "Test Synth", "name": "drums"}));
    assert!(error.starts_with("There is a machine Drums already."), "{error}");
    assert!(bench.refused("machine_add", json!({"name": "Bass"})).contains("type=NAME"));
    let error = bench.refused("machine_add", json!({"type": "Test Synth", "name": "Z", "params": {"Tone": 7}}));
    assert!(error.contains("0.00 to 1.00") && !error.contains("Line"), "{error}");
}

#[test]
fn a_machine_that_is_wired_to_a_bus_and_still_goes_to_the_master_is_named() {
    let mut bench = Bench::small();
    bench.change("machine_add", json!({"text": "Kit type=\"Test Synth\"\nHat type=\"Test Synth\"\nBus type=\"Test Echo\""}));
    let (answer, song) = bench.change("cable_set", json!({"cables": ["Kit -> Bus gain=-3dB", "Hat -> Bus"]}));
    assert!(answer.contains("Kit and Hat also still go to Master (cable_remove ends that)."), "{answer}");
    assert_eq!(cable(&song, "Kit", "Bus").unwrap().0.round(), -3.0);
    let (answer, _) = bench.change("cable_set", json!({"text": "Kit -> Bus gain=-6dB"}));
    assert!(!answer.contains("also still"), "it is not new: {answer}");
    bench.change("cable_remove", json!({"cables": ["Kit -> Bus", "Hat -> Bus"]}));
    let (answer, _) = bench.change("cable_set", json!({"text": "Kit -> Bus\nKit -> Master gain=-6dB"}));
    assert!(!answer.contains("also still"), "who names both knows it: {answer}");
}

#[test]
fn a_line_can_say_that_a_machine_goes_nowhere() {
    let mut bench = Bench::small();
    let text = "Alone type=\"Test Synth\" to=none\nLone type=\"Test Echo\" to=[]\nTwo type=\"Test Synth\" to=\"Echo gain=-3dB, Lone gain=-12dB\"";
    let (_, song) = bench.change("machine_add", json!({"text": text}));
    assert_eq!((cable(&song, "Alone", "Master"), cable(&song, "Lone", "Master"), cable(&song, "Two", "Master")), (None, None, None));
    assert_eq!((cable(&song, "Two", "Echo").unwrap().0.round(), cable(&song, "Two", "Lone").unwrap().0.round()), (-3.0, -12.0));
    let (_, song) = bench.change("machine_add", json!({"type": "Test Synth", "name": "Solo", "to": "none"}));
    assert_eq!(cable(&song, "Solo", "Master"), None);
}

#[test]
fn a_machine_without_a_name_gets_a_free_one() {
    let mut bench = Bench::new();
    for wanted in ["Test Synth", "Test Synth 2"] {
        let (_, song) = bench.change("machine_add", json!({"type": "test.synth"}));
        assert_eq!(song.machines.last().unwrap().name, wanted);
    }
    let (_, song) = bench.change("machine_add", json!({"type": "macro", "knobs": "Filter, Dirt"}));
    assert_eq!(song.machines.last().unwrap().params[1].name, "Dirt");
}

#[test]
fn parameters_are_set_by_name_and_the_answer_tells_the_old_value() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("machine_set", json!({"machine": "Bass", "params": {"Tone": "0.3", "Level": "min"}}));
    assert_eq!((param(&song, "Bass", "Tone"), param(&song, "Bass", "Level")), (0.3, 0.0));
    assert!(answer.contains("Tone = 0.30 (was 0.50)") && answer.contains("Level = 0.00 (was 0.50)"), "{answer}");
    let (answer, song) = bench.change("machine_set", json!({"machine": "Bass", "name": "Low End", "muted": true}));
    let machine = song.machine(find::machine(&song, "Low End").unwrap()).unwrap();
    assert!(machine.muted && answer.contains("Bass is now called \"Low End\"") && answer.contains("muted"), "{answer}");
    assert_eq!(song.instruments[1].name, "Low End");
    let (_, song) = bench.change("machine_set", json!({"text": "\"Low End\" muted=off Tone=default\nDrums Tone=0.1\nHeat Filter=55% knobs=\",Dirt\""}));
    assert_eq!((param(&song, "Drums", "Tone"), param(&song, "Low End", "Tone"), param(&song, "Heat", "Filter")), (0.1, 0.5, 0.55));
    assert_eq!(song.machine(find::machine(&song, "Heat").unwrap()).unwrap().params[1].name, "Dirt");
}

#[test]
fn solo_is_set_and_read_like_a_mute_and_only_for_what_gives_sound() {
    let mut bench = Bench::small();
    let is_solo = |song: &Song, name: &str| song.machine(find::machine(song, name).unwrap()).unwrap().solo;
    let (answer, song) = bench.change("machine_set", json!({"machine": "Bass", "solo": true}));
    assert!(is_solo(&song, "Bass") && answer.contains("Bass is solo"), "{answer}");
    assert!(bench.call("machine_read", json!({"machine": "Bass"})).contains(" solo"));
    assert!(bench.call("song_read", json!({})).contains(") solo -> "));
    let (_, song) = bench.change("machine_set", json!({"text": "Bass solo=off\nDrums solo"}));
    assert!(!is_solo(&song, "Bass") && is_solo(&song, "Drums"));
    let (answer, _) = bench.change("machine_set", json!({"machine": "Drums", "solo": false}));
    assert!(answer.contains("Drums is no longer solo"), "{answer}");
    for name in ["Master", "Heat"] {
        assert!(bench.refused("machine_set", json!({"machine": name, "solo": true})).contains("cannot be solo"));
    }
}

#[test]
fn what_cannot_be_set_is_refused_with_what_to_do() {
    let mut bench = Bench::small();
    assert!(bench.refused("machine_set", json!({"machine": "Bass", "params": {"Cutoff": 1}})).contains("Bass has no parameter \"Cutoff\""));
    assert!(bench.refused("machine_set", json!({"machine": "Bass"})).contains("nothing to set"));
    assert!(bench.refused("machine_set", json!({"text": "Bass gain=-6dB"})).contains("Bass -> Master gain=-6dB"));
    assert!(bench.refused("machine_set", json!({"machine": "Bass", "name": "Drums"})).contains("already"));
    assert!(bench.refused("machine_set", json!({"machine": "Bass", "sound": "Third"})).contains("First"));
    assert!(bench.refused("machine_set", json!({"machine": "Bass", "knobs": "A"})).contains("only a macro"));
    assert!(bench.refused("machine_set", json!({"params": {"Tone": 1}})).contains("which machine"));
}

#[test]
fn removing_a_machine_names_what_goes_with_it_and_can_bridge_the_gap() {
    let mut bench = Bench::small();
    bench.call("machine_add", json!({"type": "Test Echo", "name": "Dirt", "insert": "Drums -> Master"}));
    bench.call("automation_write", json!({"target": "Dirt.Tone", "points": "b1=0 b2=1"}));
    let (answer, song) = bench.change("machine_remove", json!({"machines": ["Dirt"], "bridge": true}));
    assert_eq!(cable(&song, "Drums", "Master"), Some((0.0, false)));
    assert!(answer.contains("Removed Dirt.") && answer.contains("1 envelope for Dirt went too"), "{answer}");
    let (answer, song) = bench.change("machine_remove", json!({"machines": "Bass, Echo"}));
    assert!(answer.contains("the notes of Bass in 1 pattern have no machine now"), "{answer}");
    assert_eq!(song.machines.len(), 3);
    assert!(bench.refused("machine_remove", json!({"machines": ["Master"]})).to_lowercase().contains("master"));
    assert!(bench.refused("machine_remove", json!({"machines": []})).contains("Say which"));
}

#[test]
fn cables_are_made_changed_and_removed_by_their_ends() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("cable_set", json!({"text": "Drums -> Echo gain=-14dB pan=-0.3\nBass -> Master gain=-3dB"}));
    assert_eq!((cable(&song, "Drums", "Echo").unwrap().0.round(), cable(&song, "Bass", "Master").unwrap().0.round()), (-14.0, -3.0));
    assert!(answer.contains("new Drums -> Echo at -14 dB; Bass -> Master -3 dB (was -6 dB)"), "{answer}");
    let (_, song) = bench.change("cable_set", json!({"text": "Drums -> Echo muted"}));
    assert_eq!(cable(&song, "Drums", "Echo").map(|cable| (cable.0.round(), cable.1)), Some((-14.0, true)), "the gain stays");
    let (answer, song) = bench.change("cable_remove", json!({"cables": ["Drums -> Echo", "Heat.Filter -> Bass.Tone"]}));
    assert_eq!(cable(&song, "Drums", "Echo"), None);
    assert!(answer.contains("Removed Drums -> Echo and Heat.Filter -> Bass.Tone.") && answer.contains("Warning: the knobs of macro Heat"), "{answer}");
    let error = bench.refused("cable_remove", json!({"cables": ["Drums -> Echo"]}));
    assert!(error.contains("Drums -> Master"), "{error}");
}

#[test]
fn a_cable_that_cannot_be_is_refused_in_words() {
    let mut bench = Bench::small();
    for (text, wanted) in [
        ("Echo -> Drums", "Drums takes no sound: it makes its own from notes"),
        ("Drums Echo", "not a cable"),
        ("Drums -> Ecko", "Did you mean Echo"),
        ("Drums -> Echo gain=loud", "decibels"),
        ("Drums -> Echo volume=3", "gain, pan"),
        ("Heat.Filter -> Bass.Tone gain=-3dB", "carries a value"),
        ("Heat -> Bass", "no"),
        ("Heat.Filter -> Bass", "Machine.Parameter"),
        ("Bass.Tone -> Bass.Tone", ""),
    ] {
        let error = bench.refused("cable_set", json!({"text": text}));
        assert!(error.starts_with("Line 1: ") && error.contains(wanted), "{text}: {error}");
    }
}

#[test]
fn one_knob_moves_many_parameters_each_by_its_own_rule() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change(
        "modulation_set",
        json!({"source": "Heat.Dirt", "text": "Bass.Level 0%=0.2 75%=0.33 100%=1\nEcho.Tone 0%=1 100%=0", "value": "30%"}),
    );
    let heat = song.machine(find::machine(&song, "Heat").unwrap()).unwrap();
    assert_eq!((heat.params[1].name.as_str(), heat.params[1].value), ("Dirt", 0.3), "a free knob gets the name");
    assert!(answer.contains("Made knob Heat.Dirt."), "{answer}");
    let row = answer.lines().find(|line| line.starts_with("Bass.Level")).unwrap();
    assert_eq!(row.split_whitespace().collect::<Vec<_>>(), ["Bass.Level", "0.20", "0.24", "0.29", "0.33", "1.00"], "{answer}");
    let (answer, song) = bench.change("modulation_set", json!({"source": "Heat.Dirt", "text": "Echo.Tone remove"}));
    assert!(answer.contains("untied Echo.Tone") && !answer.contains("\nEcho.Tone"), "{answer}");
    let ties = song.cables.iter().filter(|cable| matches!(cable.kind, CableKind::Control { knob: 1, .. })).count();
    assert_eq!(ties, 1);
    let (_, song) = bench.change("modulation_set", json!({"source": "Heat.Dirt", "text": "Bass.Level 0%=1 100%=0"}));
    assert_eq!(song.cables.iter().filter(|cable| matches!(cable.kind, CableKind::Control { .. })).count(), 2, "the rule changed, no second cable");
}

#[test]
fn a_macro_is_made_for_a_source_that_nothing_is_called_like() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("modulation_set", json!({"source": "Space.Depth", "text": "Echo.Level 0%=0 100%=1"}));
    let space = song.machine(find::machine(&song, "Space").unwrap()).unwrap();
    assert_eq!((space.kind.clone(), space.params[0].name.as_str()), (MachineKind::Macro, "Depth"));
    assert!(answer.contains("Made macro Space and knob Space.Depth."), "{answer}");
    // A machine that is only called a little like it has no such knob, so it cannot be meant.
    let (answer, _) = bench.change("modulation_set", json!({"source": "Heal.Rise", "text": "Echo.Level 0%=0 100%=1\nBass.Level 0%=1 100%=0"}));
    assert!(answer.contains("Made macro Heal and knob Heal.Rise.") && answer.contains("Heal.Rise: Echo.Level, Bass.Level."), "{answer}");
    assert!(bench.refused("modulation_set", json!({"source": "Basss.Tone", "text": "Echo.Level 0%=0 100%=1"})).contains("Did you mean Bass"));
    let why = bench.refused("modulation_set", json!({"source": "Heat.Filter", "text": "Drums -> Echo 0%=off 100%=0dB"}));
    assert!(why.contains("the gain of a cable") && why.contains("automation_write"), "{why}");
    assert!(bench.refused("modulation_set", json!({"source": "Hea.Filter", "text": "Echo.Level 0%=0 100%=1"})).contains("Did you mean Heat"));
    assert!(bench.refused("modulation_set", json!({"source": "Heat.Filter", "text": "Echo.Levl 0%=0 100%=1"})).contains("Did you mean Level"));
    assert!(bench.refused("modulation_set", json!({"source": "Heat.Filter", "text": "Echo.Level 0%=0"})).contains("at least two"));
    assert!(bench.refused("modulation_set", json!({"source": "Heat.Filter"})).contains("targets"));
}

#[test]
fn a_song_built_by_tools_is_always_laid_out_and_says_no_places() {
    let mut bench = Bench::small();
    let x = |song: &Song, name: &str| song.machine(find::machine(song, name).unwrap()).unwrap().place.0;
    let (answer, song) = bench.change("machine_add", json!({"type": "Test Synth", "name": "Pad", "to": ["Echo"]}));
    assert!(song.tidy && !answer.contains("at="), "{answer}");
    assert!(x(&song, "Pad") < x(&song, "Echo") && x(&song, "Echo") < x(&song, "Master"));
    assert_eq!((x(&song, "Pad"), x(&song, "Bass")), (x(&song, "Bass"), x(&song, "Echo") - 28));
    let (_, song) = bench.change("cable_remove", json!({"cables": ["Bass -> Echo"]}));
    assert_eq!(x(&song, "Bass"), x(&song, "Echo"), "both go to the master alone now");
    let (_, song) = bench.change("machine_remove", json!({"machines": ["Echo"], "bridge": true}));
    assert_eq!(x(&song, "Pad"), x(&song, "Bass"));
    assert!(song.tidy);
}

#[test]
fn a_place_that_is_given_is_kept_and_all_others_stay_until_the_song_is_tidied() {
    for (tool, arguments) in [
        ("machine_add", json!({"type": "Test Synth", "name": "Pad", "at": "7,70"})),
        ("machine_set", json!({"machine": "Echo", "at": "7,70"})),
    ] {
        let mut bench = Bench::small();
        let before = bench.ws.song().clone();
        let (answer, song) = bench.change(tool, arguments);
        assert!(!song.tidy && answer.contains("at=7,70"), "{answer}");
        let moved: Vec<_> = before.machines.iter().filter(|m| song.machine(m.id).unwrap().place != m.place).map(|m| m.name.as_str()).collect();
        assert_eq!(moved, if tool == "machine_set" { vec!["Echo"] } else { vec![] });
        let (_, song) = bench.change("machine_add", json!({"type": "Test Synth", "name": "New"}));
        assert!(song.machines.iter().any(|machine| machine.place == (7, 70)));
        let (_, song) = bench.change("song_set", json!({"tidy": true}));
        assert!(song.tidy && song.machines.iter().all(|machine| machine.place.0 <= 0));
    }
}
