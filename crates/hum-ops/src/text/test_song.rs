//! The text of a whole song, written and read.

use super::samples::{renumbered, rich};
use super::song_in::{build, Built};
use super::song_out::show;
use crate::Workspace;
use hum_link::Fake;
use hum_song::{Blob, CableKind, Column, EnvTarget, MachineKind, Note, PluginRef, Ports, Song};

fn workspace(song: Song) -> Workspace {
    let mut ws = Workspace::new(Box::new(Fake::with_plugins()));
    ws.replace(song, None);
    ws
}

fn text(ws: &mut Workspace) -> String {
    let (song, mut link) = ws.parts();
    let plugins = link.plugins();
    show(song, &mut link, &plugins)
}

fn put(ws: &mut Workspace, text: &str, anew: bool) -> Result<Built, String> {
    ws.together("Build", |ws| build(ws, text, anew))
}

/// Compares part by part, so that a failure names the part.
fn same(a: &Song, b: &Song, text: &str) {
    let (a, b) = (renumbered(a), renumbered(b));
    assert_eq!(a.machines, b.machines, "{text}");
    assert_eq!(a.cables, b.cables, "{text}");
    assert_eq!(a.instruments, b.instruments, "{text}");
    assert_eq!(a.samples, b.samples, "{text}");
    assert_eq!(a.patterns, b.patterns, "{text}");
    assert_eq!(a.lanes, b.lanes, "{text}");
    assert_eq!(a, b, "{text}");
}

#[test]
fn a_song_with_everything_in_it_comes_back_from_its_text_as_the_same_song() {
    let song = rich();
    assert_eq!(song.validate(), [], "the song of the test is sound");
    let mut ws = workspace(song.clone());
    let text = text(&mut ws);
    put(&mut ws, &text, true).unwrap_or_else(|why| panic!("{why}\n{text}"));
    same(&song, ws.song(), &text);
    assert_eq!(ws.song().validate(), []);
    assert_eq!(self::text(&mut ws), text, "and its text is the same again");
    assert_eq!(ws.undo().as_deref(), Some("Build"));
    assert_eq!(**ws.song(), song);
}

/// The text cannot say it, but the song that is open knows it.
#[test]
fn a_sampler_says_what_the_text_leaves_out_and_keeps_it() {
    let mut song = Song::new();
    let plugin = PluginRef { format: "clap".into(), id: crate::deed::sampler::PLUGIN.into(), name: "Layers".into(), path: String::new() };
    let ports = Ports { audio_out: vec!["Out".into()], note_in: vec!["Notes".into()], ..Ports::default() };
    let id = song.add_plugin("Kit", plugin, ports, Vec::new(), (0, 6)).unwrap();
    song.machine_mut(id).unwrap().state = Some(Blob::from_bytes(b"{}".to_vec()));
    let mut ws = workspace(song.clone());
    let text = text(&mut ws);
    assert!(text.contains("instrument_set with its name"), "{text}");
    put(&mut ws, &text, true).unwrap_or_else(|why| panic!("{why}\n{text}"));
    same(&song, ws.song(), &text);
}

#[test]
fn an_empty_song_is_one_line_and_comes_back_too() {
    let mut ws = workspace(Song::new());
    let text = text(&mut ws);
    assert_eq!(text, "song \"\" bpm=125 lpb=4 tpl=6 beats_per_bar=4 volume=0dB");
    let mut ws = workspace(rich());
    put(&mut ws, &text, true).unwrap();
    same(&Song::new(), ws.song(), &text);
}

const SMALL: &str = "\
song \"Small\" bpm=170 lpb=4
marker b1 Start
machine Bass type=\"Test Synth\" Level=0.8 to=Master
machine Drums type=test.synth sound=Second Tone=0.25 to=\"Echo gain=-6dB, Master\"
machine Echo type=\"Test Echo\" to=Master
machine Heat type=macro knobs=\"Filter, Dirt\" Filter=30%
Heat.Filter -> Bass.Level  0%=0.2 75%=0.33 100%=0.9
Heat.Filter -> Echo.Tone 0%=1 100%=0

pattern Beat rows=32
hits Drums C-3 X...
hits Drums:2 D-3 ....X...
line Bass step=4 D-3 D-3 F-3 ===
end
pattern Beat2 from=Beat
hits Drums:2 D-3 ....X..x

lane Drums: Beat x4, Beat2 x4
  envelope Drums -> Echo  b1=off b9=-6dB
end
";

#[test]
fn a_song_can_be_written_by_hand_in_a_few_lines() {
    let mut ws = workspace(Song::new());
    let built = put(&mut ws, SMALL, true).unwrap();
    assert_eq!(built.warnings, Vec::<String>::new());
    let song = ws.song().clone();
    assert_eq!(song.validate(), []);
    assert_eq!((song.title.as_str(), song.tempo(), song.machines.len(), song.cables.len()), ("Small", 170.0, 5, 6));
    assert_eq!(song.instruments.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Bass", "Drums"]);
    assert_eq!((song.patterns[0].note_count(), song.patterns[1].note_count()), (8 + 4 + 6, 8 + 8 + 6));
    assert_eq!(song.length(), 64.0);
    let echo = song.cables.iter().find(|cable| cable.from == song.machines[2].id && cable.to == song.machines[3].id).unwrap();
    assert!(matches!(echo.kind, CableKind::Audio { gain, .. } if (gain - 0.501).abs() < 0.001));
    assert_eq!(song.lanes[0].envelopes[0].target, EnvTarget::CableGain(echo.id));
    let CableKind::Control { transfer, .. } = &song.cables.iter().find(|cable| cable.to == song.machines[1].id).unwrap().kind else { panic!("control") };
    assert_eq!(transfer.points, [(0.0, 0.2), (0.75, 0.33), (1.0, 0.9)]);
    let fake = ws.link().as_any().downcast_mut::<Fake>().unwrap();
    assert!(fake.calls.iter().any(|call| call.starts_with("load_sound") && call.ends_with(" 1")), "{:?}", fake.calls);
    assert_eq!(ws.undo().as_deref(), Some("Build"), "all of it is one step");
    assert_eq!(**ws.song(), Song::new());
    assert_eq!(ws.undo(), None);
}

#[test]
fn adding_changes_what_the_text_names_and_leaves_the_rest() {
    let mut ws = workspace(Song::new());
    put(&mut ws, SMALL, true).unwrap();
    let before = ws.song().clone();
    put(&mut ws, "machine Bass Level=0.1\ncable Bass -> Master gain=-3dB\npattern Beat\nrow: Bass\n00: C-3\nend\npattern New rows=8", false).unwrap();
    let song = ws.song().clone();
    assert_eq!(song.machines[1].param(0).unwrap().value, 0.1);
    assert_eq!(song.machines.len(), before.machines.len());
    assert_eq!(song.cables.len(), before.cables.len());
    assert_eq!((song.patterns.len(), song.patterns[0].tracks.len(), song.patterns[0].rows), (3, 1, 32));
    assert_eq!(song.patterns[1], before.patterns[1]);
    assert_eq!(song.lanes, before.lanes);
    let mut old = song.machines.clone();
    old[1] = before.machines[1].clone();
    assert_eq!(old, before.machines);
}

#[test]
fn all_mistakes_of_a_stage_are_named_with_their_lines_and_nothing_happens() {
    let mut ws = workspace(rich());
    let before = ws.song().clone();
    let error = put(&mut ws, "sing \"A\"\nmachine\ncable Bass Master", true).unwrap_err();
    assert!(error.starts_with("3 lines are wrong:\nLine 1: ") && error.contains("\nLine 2: ") && error.contains("\nLine 3: "), "{error}");
    let error = put(&mut ws, "machine A type=Growl9\nmachine B\nmachine C type=macro", true).unwrap_err();
    assert!(error.contains("Line 1: There is no plugin or machine type \"Growl9\"") && error.contains("Line 2: B needs a type"), "{error}");
    let error = put(&mut ws, "machine C type=macro\npattern P rows=16\nrow: D\n00: C-3\nend\npattern Q\nhits C C-3 X", true).unwrap_err();
    assert!(error.contains("Line 3: ") && error.contains("Line 7: "), "{error}");
    let error = put(&mut ws, "machine S type=\"Test Synth\" sound=Third", true).unwrap_err();
    assert!(error.contains("Line 1: S has no sound \"Third\"") && error.contains("Test/First"), "{error}");
    assert_eq!(ws.song(), &before);
    assert_eq!(ws.undo(), None);
}

#[test]
fn a_forgotten_end_does_no_harm() {
    let mut ws = workspace(Song::new());
    let text = "machine S type=\"Test Synth\"\npattern A rows=16\nrow: S\n00: C-3\npattern B rows=16\nrow: S\n00: D-3\nlane L\nA\nB\nlane M: A x2";
    put(&mut ws, text, true).unwrap();
    let song = ws.song();
    assert_eq!(song.patterns.len(), 2);
    let Column::Notes(notes) = &song.patterns[1].tracks[0].columns[0] else { panic!("notes") };
    assert_eq!(notes.cells[0].note, Note::Key(38));
    assert_eq!(song.lanes.iter().map(|lane| lane.clips.len()).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(song.lanes[0].clips[1].start, 4.0);
}

#[test]
fn a_plugin_keeps_its_inner_state_when_the_song_is_built_anew() {
    let mut song = rich();
    let id = song.machines[1].id;
    song.machine_mut(id).unwrap().state = Some(hum_song::Blob::from_bytes(vec![1, 2, 3]));
    let mut ws = workspace(song);
    let text = text(&mut ws);
    put(&mut ws, &text, true).unwrap();
    assert_eq!(ws.song().machines[1].id, id, "the engine does not have to load it again");
    assert!(ws.song().machines[1].state.is_some());
    let mut ids: Vec<_> = ws.song().machines.iter().map(|machine| machine.id).collect();
    ids.sort_unstable_by_key(|id| id.0);
    ids.dedup();
    assert_eq!(ids.len(), ws.song().machines.len());
}

#[test]
fn a_master_can_have_another_name_and_place() {
    let mut song = rich();
    let master = song.master_id();
    song.rename_machine(master, "Out").unwrap();
    song.machine_mut(master).unwrap().place = (4, 5);
    let mut ws = workspace(song.clone());
    let text = text(&mut ws);
    put(&mut ws, &text, true).unwrap_or_else(|why| panic!("{why}\n{text}"));
    same(&song, ws.song(), &text);
}

#[test]
fn a_song_that_the_layout_keeps_in_order_says_no_places_and_comes_back_the_same() {
    let mut song = rich();
    song.tidy_up();
    let mut ws = workspace(song.clone());
    let text = text(&mut ws);
    assert!(!text.contains(" at="), "{text}");
    put(&mut ws, &text, true).unwrap_or_else(|why| panic!("{why}\n{text}"));
    same(&song, ws.song(), &text);
    assert!(ws.song().tidy);
}

#[test]
fn a_macro_can_have_odd_names_for_its_knobs() {
    let mut song = Song::new();
    let id = song.add_machine("Knobs", MachineKind::Macro, (0, 0)).unwrap();
    let names = ["a, b", "", "x\"y", "Knob 4", "type", "Dirt", "Dirt"];
    song.machine_mut(id).unwrap().params.iter_mut().zip(names).for_each(|(param, name)| (param.name, param.value) = (name.into(), 0.4));
    song.machine_mut(id).unwrap().params[1].name = "Two".into();
    song.tidy_up();
    let mut ws = workspace(song.clone());
    let text = text(&mut ws);
    put(&mut ws, &text, true).unwrap_or_else(|why| panic!("{why}\n{text}"));
    same(&song, ws.song(), &text);
}

#[test]
fn random_text_never_panics_and_leaves_a_sound_song() {
    let mut ws = workspace(rich());
    let good = text(&mut ws) + "\n" + SMALL;
    let lines: Vec<&str> = good.lines().collect();
    let words: Vec<&str> = good.split_whitespace().collect();
    let mut seed = 11u32;
    let mut next = |most: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % most
    };
    for round in 0..400 {
        // Lines of a good text in any order, some of them with a word put in or taken out.
        let mut text = String::new();
        for _ in 0..next(12) + 1 {
            let mut line = lines[next(lines.len())].to_owned();
            if next(2) == 0 {
                let at = next(line.chars().count().max(1));
                let rest: String = line.chars().skip(at + next(3)).collect();
                line = line.chars().take(at).chain([' ', '"', '=', ',', 'x'][next(5)..].first().copied()).collect::<String>() + words[next(words.len())] + &rest;
            }
            text.push_str(&line);
            text.push('\n');
        }
        let before = ws.song().clone();
        match put(&mut ws, &text, round % 2 == 0) {
            Ok(_) => assert_eq!(ws.song().validate(), [], "{text}"),
            Err(_) => assert_eq!(ws.song(), &before),
        }
        ws.replace(rich(), None);
    }
}
