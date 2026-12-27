//! The scripts under `tests/scripts`, from the first line to the last.

use crate::studio::Studio;
use hum_ops::{script, Toolbox, Workspace};
use serde_json::json;

fn run(text: &str) -> Workspace {
    let toolbox = Toolbox::new();
    let mut ws = Workspace::new(Box::new(Studio::new()));
    let mut heard = String::new();
    let ran = script::run(&toolbox, &mut ws, text, &mut |name, answer| heard.push_str(&format!("@{name}\n{answer}\n\n")));
    assert_eq!(ran.failed, None, "{heard}");
    assert_eq!(ws.song().validate(), []);
    // What a script made can be written down and made again from that.
    // The first line names the revision, which is another then.
    let read = |ws: &mut Workspace| toolbox.call(ws, "song_read", &json!({"part": "all"})).reply.text.split_once('\n').unwrap().1.to_owned();
    let all = read(&mut ws);
    let mut again = Workspace::new(Box::new(Studio::new()));
    let answer = toolbox.call(&mut again, "song_build", &json!({"text": all, "mode": "new"}));
    assert!(!answer.is_error, "{}\n{all}", answer.reply.text);
    assert_eq!(read(&mut again), all);
    ws
}

#[test]
fn the_piece_of_drum_and_bass_is_built_by_its_script() {
    let ws = run(include_str!("../scripts/two-step.hum.txt"));
    let song = ws.song();
    assert_eq!((song.title.as_str(), song.tempo(), song.machines.len(), song.patterns.len()), ("Two Step Sketch", 174.0, 7, 3));
    assert_eq!(song.length() / 4.0, 36.0);
}

#[test]
fn the_piece_of_dub_is_built_by_its_script() {
    let ws = run(include_str!("../scripts/skank-and-echo.hum.txt"));
    let song = ws.song();
    assert_eq!((song.machines.len(), song.patterns.len(), song.lanes.len(), song.markers.len()), (5, 2, 2, 2));
    assert_eq!(song.lanes.iter().map(|lane| lane.envelopes.len()).collect::<Vec<_>>(), [1, 1]);
}

#[test]
fn a_script_that_goes_wrong_says_where_and_keeps_what_came_before() {
    let toolbox = Toolbox::new();
    let mut ws = Workspace::new(Box::new(Studio::new()));
    let text = "@machine_add type=Raver name=Bass\n# the next one has a mistake\n@machine_set machine=Bass\n@song_set title=Never";
    let ran = script::run(&toolbox, &mut ws, text, &mut |_, _| {});
    let (call, line, why) = ran.failed.unwrap();
    assert_eq!((call, line), (2, 3), "{why}");
    assert_eq!((ws.song().machines.len(), ws.song().title.as_str()), (2, ""));
}
