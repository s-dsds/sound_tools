//! sequence_write, automation_write and transport.

use super::Bench;
use hum_link::Fake;
use hum_song::{EnvTarget, Shape, Song};
use serde_json::json;

/// Clips of a lane as `start+length`.
fn clips(song: &Song, lane: usize) -> String {
    song.lanes[lane].clips.iter().map(|clip| format!("{}+{}", clip.start, clip.length)).collect::<Vec<_>>().join(" ")
}

#[test]
fn lanes_are_written_side_by_side_and_read_back() {
    let mut bench = Bench::small();
    let text = "lane Drums: Beat x4, Fill, rest 1 bar, Beat x1.5\nlane Bass\n  rest 2 bars\n  Beat len=2 from=08\n  at b9 Fill muted\nend";
    let (answer, song) = bench.change("sequence_write", json!({"text": text}));
    assert_eq!(clips(&song, 1), "0+16 16+4 24+6");
    assert_eq!(clips(&song, 2), "8+2 32+4");
    assert!(song.lanes[2].clips[1].muted);
    assert!(answer.contains("Wrote Drums and Bass. The song is now 9 bars, 36 beats, 0:18 long."), "{answer}");
    let read = bench.call("song_read", json!({"part": "sequence"}));
    bench.call("sequence_write", json!({"text": read, "mode": "all"}));
    assert_eq!((clips(bench.ws.song(), 1), clips(bench.ws.song(), 2)), (clips(&song, 1), clips(&song, 2)));
}

#[test]
fn text_can_go_behind_between_or_in_place_of_what_is_there() {
    let mut bench = Bench::small();
    assert_eq!(clips(bench.ws.song(), 0), "0+12 12+4");
    let (_, song) = bench.change("sequence_write", json!({"text": "Fill, Beat", "mode": "append"}));
    assert_eq!(clips(&song, 0), "0+12 12+4 16+4 20+4");
    let (_, song) = bench.change("sequence_write", json!({"text": "lane Main: Fill x2", "mode": "insert", "at": "b2"}));
    assert_eq!(clips(&song, 0), "0+4 12+8 20+4 24+4 28+4 4+8", "the long clip is cut and what follows moves back");
    let (_, song) = bench.change("sequence_write", json!({"text": "Beat"}));
    assert_eq!(clips(&song, 0), "0+4");
    let (_, song) = bench.change("sequence_write", json!({"text": "lane New: Fill", "mode": "all"}));
    assert_eq!((song.lanes.len(), song.lanes[0].name.as_str()), (1, "New"));
    let (answer, song) = bench.change("sequence_write", json!({"remove": ["New"]}));
    assert!(song.lanes.is_empty() && answer.contains("Removed New"), "{answer}");
}

#[test]
fn envelopes_stay_when_the_clips_are_written_anew() {
    let mut bench = Bench::small();
    bench.call("automation_write", json!({"target": "Bass.Tone", "points": "b1=0.2 b5=0.8", "lane": "Main"}));
    let (_, song) = bench.change("sequence_write", json!({"text": "lane Main: Beat"}));
    assert_eq!(song.lanes[0].envelopes.len(), 1);
}

#[test]
fn clips_that_lie_over_each_other_bring_a_warning() {
    let mut bench = Bench::small();
    let (answer, _) = bench.change("sequence_write", json!({"text": "lane Main: Beat x4, at b2 Fill"}));
    assert!(answer.contains("Warning: in lane Main something begins at bar 2 while what is before it plays until bar 5"), "{answer}");
}

#[test]
fn mistakes_in_the_sequence_are_named_with_their_lines() {
    let mut bench = Bench::small();
    for (arguments, wanted) in [
        (json!({"text": "lane Drums\nBeet x4\nend"}), "Line 2: There is no pattern \"Beet\". Did you mean Beat"),
        (json!({"text": "lane Drums: Beat 4"}), "no pattern"),
        (json!({"text": "Beat x4", "mode": "insert"}), "at=b17"),
        (json!({"text": "Beat x4", "at": "b3"}), "mode=insert"),
        (json!({"text": ""}), "Say what plays"),
        (json!({"text": "lane A: rest soon"}), "rest 4"),
        (json!({"text": "lane A: at noon Beat"}), "is not a time"),
        (json!({"text": "lane A: Beat\nend\nBeat"}), "stands in no lane"),
        (json!({"text": "lane A: audio Vocals"}), "no sample"),
        (json!({"remove": ["Mian"]}), "Did you mean Main"),
    ] {
        let error = bench.refused("sequence_write", arguments.clone());
        assert!(error.contains(wanted), "{arguments}: {error}");
    }
}

#[test]
fn a_parameter_and_the_gain_of_a_cable_can_be_drawn() {
    let mut bench = Bench::small();
    let (answer, song) = bench.change("automation_write", json!({"target": "Bass.Tone", "points": "b1=0.2 smooth b3+2=0.8"}));
    let lane = song.lanes.last().unwrap();
    assert_eq!((lane.name.as_str(), lane.envelopes[0].points.len(), lane.envelopes[0].points[1].at), ("Automation", 2, 10.0));
    assert_eq!(lane.envelopes[0].points[0].shape, Shape::Smooth);
    assert!(answer.contains("Drew 2 points for Bass.Tone in lane Automation.") && answer.contains("envelope Bass.Tone  b1=0.20 smooth b3+2=0.80"), "{answer}");
    let (_, song) = bench.change("automation_write", json!({"target": "Bass -> Echo", "points": "b1=off hold b2=-6dB hold b2+1=off"}));
    let envelope = &song.lanes.last().unwrap().envelopes[1];
    assert!(matches!(envelope.target, EnvTarget::CableGain(_)));
    assert_eq!((envelope.points[0].value, envelope.points[2].value), (0.0, 0.0));
}

#[test]
fn a_stretch_of_an_envelope_can_be_drawn_anew_and_an_envelope_removed() {
    let mut bench = Bench::small();
    bench.call("automation_write", json!({"target": "Bass.Tone", "points": "0=0 4=0.5 8=1 12=0"}));
    let at = |song: &Song| song.lanes.last().unwrap().envelopes[0].points.iter().map(|point| point.at).collect::<Vec<_>>();
    let (_, song) = bench.change("automation_write", json!({"target": "Bass.Tone", "points": "5=1 7=0", "from": "4", "to": "b3"}));
    assert_eq!(at(&song), [0.0, 5.0, 7.0, 12.0]);
    let (_, song) = bench.change("automation_write", json!({"target": "Bass.Tone", "remove": true, "from": "6"}));
    assert_eq!(at(&song), [0.0, 5.0]);
    assert!(bench.refused("automation_write", json!({"target": "Bass.Tone", "points": "1=1", "from": "4"})).contains("not between"));
    let (_, song) = bench.change("automation_write", json!({"target": "Bass.Tone", "remove": true}));
    assert!(song.lanes.last().unwrap().envelopes.is_empty());
    assert!(bench.refused("automation_write", json!({"target": "Bass.Tone", "remove": true})).contains("no envelope"));
    assert!(bench.refused("automation_write", json!({"target": "Bass.Tone"})).contains("points="));
    assert!(bench.refused("automation_write", json!({"target": "Bass.Tone", "points": "b1=9"})).contains("0.00 to 1.00"));
}

#[test]
fn the_transport_plays_and_stops_and_changes_nothing_in_the_song() {
    let mut bench = Bench::small();
    let before = (bench.ws.song().clone(), bench.ws.revision());
    assert!(bench.call("transport", json!({})).contains("Stopped"));
    assert!(bench.call("transport", json!({"action": "play", "from": "b3"})).contains("bar 3"));
    assert!(bench.call("transport", json!({"pattern": "Fill", "loop": true, "from": "08"})).contains("Playing pattern Fill from row 08"));
    assert!(bench.call("transport", json!({"action": "stop"})).contains("Stopped"));
    assert!(bench.refused("transport", json!({"action": "play", "from": "soon"})).contains("not a time"));
    assert!((bench.ws.song().clone(), bench.ws.revision()) == before);
    let id = bench.ws.song().patterns[1].id.0;
    let fake = bench.ws.link().as_any().downcast_mut::<Fake>().unwrap();
    assert!(fake.called("play song 8") && fake.called(&format!("play pattern {id} 8 true")) && fake.called("stop"), "{:?}", fake.calls);
}
