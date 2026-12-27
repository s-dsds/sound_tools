//! From a drum machine to a break of our own to a track.

use super::common::*;
use hum_ops::Workspace;
use hum_song::TrackSpec;
use sample_ops::Sound;
use serde_json::json;

/// Two bars at 165: kick, snare on two and four, hats, a ghost.
const BEAT: &str = "00: C-3 .. 7F | F#3 .. 50
02: ... | F#3 .. 30
04: D-3 .. 70 | F#3 .. 50
06: ... | F#3 .. 30
07: D-3 .. 28
08: ... | F#3 .. 50
0A: C-3 .. 78 | F#3 .. 30
0B: C-3 .. 60
0C: D-3 .. 7F | F#3 .. 50
0E: ... | A#3 .. 50
10: C-3 .. 7F | F#3 .. 50
12: C-3 .. 70 | F#3 .. 30
14: D-3 .. 74 | F#3 .. 50
17: D-3 .. 28 | F#3 .. 30
19: D-3 .. 30 | F#3 .. 50
1A: C-3 .. 7F
1C: D-3 .. 7F | F#3 .. 50
1E: ... | A#3 .. 40";

/// A song at 165 with a drum machine that plays two bars, and the sample of them.
fn with_break(folder: &Folder) -> Workspace {
    let mut ws = workspace(folder);
    ws.edit("Tempo", |song| {
        song.title = "Chain".into();
        let target = hum_song::ParamTarget { machine: song.master_id(), param: hum_song::MASTER_TEMPO };
        Ok(song.set_param(target, 165.0)?)
    })
    .unwrap();
    let (_, drums) = machine(&mut ws, "com.dsds.pads", "Drummer");
    let tracks = [TrackSpec::notes("Drums", drums, 1), TrackSpec::notes("Hats", drums, 1)];
    pattern(&mut ws, "Groove", 32, &tracks, BEAT);
    let text = call(&mut ws, "render", json!({"what": "Groove", "at": "Drummer", "to_sample": "Break", "loop": true, "slice": "hits"}));
    assert!(text.contains("8 beats here") && text.contains("loudness"), "{text}");
    ws
}

/// Each sixteenth of the two is the same sound at the same level. A slice begins on a whole frame and a row between
/// two, so it may stand a frame or two beside its place; its first 3 ms are the fade of the slice before.
#[track_caller]
fn same_slices(a: &Sound, b: &Sound) {
    let slice = a.frames() / 16;
    let count = slice - 400;
    for number in 0..16 {
        let part = |sound: &Sound| sound.channels[0][number * slice + 200..][..count].to_vec();
        let (a, b) = (part(a), part(b));
        let (late, same) = fit(&a, &b, 20);
        let louder = 10.0 * (power(&b) / power(&a)).log10();
        println!("slice {}: {late} frames late, {same:.4} alike, {louder:.2} dB louder", number + 1);
        assert!(late.abs() <= 2 && same > 0.99 && louder.abs() < 0.2, "slice {}", number + 1);
    }
}

#[test]
fn a_break_is_played_rendered_cut_and_played_again_the_same() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let read = call(&mut ws, "sample_read", json!({"sample": "Break"}));
    let kinds: Vec<&str> = read.lines().filter(|line| line.contains("  beat ")).collect();
    assert!((8..=32).contains(&kinds.len()), "{read}");
    assert!(kinds[0].contains("kick"), "{read}");
    assert!(kinds.iter().any(|line| line.contains("beat 1 ") && line.contains("snare")), "{read}");

    // Cut in sixteenths and played in order at the same tempo, it is the break again.
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "beats": 0.5}));
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slices_to_pattern"}));
    call(&mut ws, "render", json!({"what": "Break slices", "at": "Break", "to_sample": "Again"}));
    let (first, again) = (sound(&mut ws, "Break"), sound(&mut ws, "Again"));
    assert!(first.frames().abs_diff(again.frames()) <= 1);
    same_slices(&first, &again);
}

#[test]
fn an_edited_break_is_what_the_sampler_plays() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    // As it starts it passes everything on as it came: nothing is thrown into its echo yet.
    let (room, _) = machine(&mut ws, "com.dsds.dubwise", "Room");
    let slap = ws.link().sounds(room).iter().position(|(_, name)| name == "Slap Echo").unwrap();
    ws.link().load_sound(room, slap).unwrap();
    ws.capture("Sound");
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "count": 16}));
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slices_to_pattern"}));
    let before = sound(&mut ws, "Break");
    let steps = json!([{"op": "reverse", "slice": 3}, {"op": "gain", "db": 9, "slice": 1}, {"op": "apply_machine", "machine": "Room", "slice": 5, "tail": 0.5}]);
    call(&mut ws, "sample_edit", json!({"sample": "Break", "steps": steps}));
    let after = sound(&mut ws, "Break");
    let slice = before.frames() / 16;
    let part = |sound: &Sound, number: usize| sound.channels[0][(number - 1) * slice..number * slice].to_vec();
    // What the room added, against the sound that was there.
    let added = |number: usize| {
        let (dry, wet) = (part(&before, number), part(&after, number));
        let rest: Vec<f32> = wet.iter().zip(&dry).map(|(wet, dry)| wet - dry).collect();
        10.0 * (power(&rest).max(1e-20) / power(&dry)).log10()
    };
    assert!(added(5).max(added(6)) > -40.0, "the echo is heard: {:.1} and {:.1} dB", added(5), added(6));
    assert!(alike(&part(&before, 3), &part(&after, 3)) < 0.9, "it is turned round");
    assert!(alike(&part(&before, 10), &part(&after, 10)) > 0.999, "the rest is as it was");

    call(&mut ws, "render", json!({"what": "Break slices", "at": "Break", "to_sample": "Bent"}));
    let bent = sound(&mut ws, "Bent");
    same_slices(&after, &bent);
}

#[test]
fn a_sample_goes_through_two_plugins_that_the_song_does_not_have() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    let (dry, machines) = (sound(&mut ws, "Break"), ws.song().machines.clone());
    let chain = json!([{"plugin": "Dubwise", "sound": "Slap Echo"}, {"plugin": "Dubwise", "params": {"Volume": "-12 dB"}}]);
    let text = call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "apply_machine", "chain": chain, "tail": "keep", "as": "Wet"}));
    assert!(text.contains("through Dubwise \"Slap Echo\", Dubwise"), "{text}");
    let wet = sound(&mut ws, "Wet");
    assert!(wet.frames() > dry.frames() + 4_800, "the echo rings on: {} after {}", wet.frames(), dry.frames());
    // The second one, 12 dB down, is behind the first.
    let (first, last) = (power(&dry.channels[0]), power(&wet.channels[0][..dry.frames()]));
    let down = 10.0 * (last / first).log10();
    assert!((-14.0..-7.0).contains(&down), "{down:.1} dB");
    assert_eq!(ws.song().machines, machines, "they were only lent");
    assert_eq!(sound(&mut ws, "Break").channels, dry.channels, "the copy has another name");
}

#[test]
fn a_chord_on_a_synth_becomes_a_stab_that_plays_other_keys() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    machine(&mut ws, "com.dsds.raver", "Synth");
    let text = call(&mut ws, "render", json!({"what": "Synth", "notes": ["A-4"], "beats": 1, "to_sample": "Tone", "sampler": true}));
    assert!(text.contains("plays as it is on A-4"), "{text}");
    let tone = sound(&mut ws, "Tone");
    call(&mut ws, "render", json!({"what": "Tone", "notes": ["A-4"], "beats": 4, "to_sample": "Same"}));
    let same = sound(&mut ws, "Same");
    let count = tone.frames().min(same.frames()).min(24_000);
    let alike = alike(&tone.channels[0][..count], &same.channels[0][..count]);
    assert!(alike > 0.98, "the sampler plays the sample at its root as it is: {alike:.3}");
    call(&mut ws, "render", json!({"what": "Tone", "notes": ["A-5"], "beats": 4, "to_sample": "Octave"}));
    let octave = sound(&mut ws, "Octave");
    let hz = |sound: &Sound| hum_ops::measure::Spectrum::of(&sound.channels, sound.sample_rate).partials(1)[0].hz;
    assert!((hz(&octave) / hz(&tone) - 2.0).abs() < 0.03, "{} and {}", hz(&tone), hz(&octave));
}

#[test]
fn a_track_of_it_is_measured_rendered_saved_and_opened_again() {
    let folder = Folder::new();
    let mut ws = with_break(&folder);
    call(&mut ws, "sample_edit", json!({"sample": "Break", "steps": [{"op": "pitch", "semitones": 3}, {"op": "slice", "count": 16}]}));
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slices_to_pattern", "length": 8}));
    call(&mut ws, "instrument_set", json!({"machine": "Break", "change": [{"layer": 1, "gain": 6, "clip": "soft"}], "rename": "Sampler"}));
    let (_, bass) = machine(&mut ws, "com.dsds.raver", "Bass");
    let low = pattern(&mut ws, "Low", 32, &[TrackSpec::notes("Bass", bass, 1)], "00: F-2 .. 60\n0C: ===\n10: G#2 .. 60\n1C: ===");
    ws.edit("Arrange", |song| {
        let slices = song.patterns.iter().find(|pattern| pattern.name == "Break slices").ok_or("no pattern")?.id;
        let (drums, line) = (song.add_lane("Drums"), song.add_lane("Bass"));
        let clip = song.add_pattern_clip(drums, slices, 0.0)?;
        song.resize_clip(clip, 32.0)?;
        let clip = song.add_pattern_clip(line, low, 16.0)?;
        song.resize_clip(clip, 16.0)?;
        // The drummer was only there to be sampled.
        let drummer = song.machines.iter().find(|machine| machine.name == "Drummer").ok_or("no drummer")?.id;
        song.machine_mut(drummer).ok_or("no drummer")?.muted = true;
        Ok(())
    })
    .unwrap();

    let text = call(&mut ws, "measure", json!({"each": "machine"}));
    let line = |name: &str| text.lines().find(|line| line.trim_start().starts_with(name) && line.contains("LUFS  peak")).unwrap_or_else(|| panic!("{name}: {text}"));
    assert!(line("Sampler").contains("|████") || line("Sampler").contains("█"), "{text}");
    assert!(line("Bass").contains("|····"), "it comes in at bar 5: {text}");
    assert!(text.contains("muted: Drummer") && !text.contains("nothing is heard"), "{text}");
    let started = std::time::Instant::now();
    call(&mut ws, "measure", json!({"each": "machine"}));
    println!("measured again in {:?}", started.elapsed());

    call(&mut ws, "render", json!({"file": "chain", "stems": "machines"}));
    assert!(folder.join("renders/chain.wav").is_file() && folder.join("renders/chain - Sampler.wav").is_file());
    call(&mut ws, "render", json!({"to_sample": "Before"}));
    call(&mut ws, "song_save", json!({"path": "chain/song"}));
    call(&mut ws, "song_open", json!({}));
    let opened = call(&mut ws, "song_open", json!({"path": "chain"}));
    assert!(!opened.contains("warning"), "{opened}");
    std::fs::remove_dir_all(folder.join("cache")).unwrap();
    call(&mut ws, "render", json!({"to_sample": "After"}));
    let (before, after) = (sound(&mut ws, "Before"), sound(&mut ws, "After"));
    let loud = |sound: &Sound| 10.0 * power(&sound.channels[0]).log10();
    assert!((loud(&before) - loud(&after)).abs() < 0.5, "{} and {}", loud(&before), loud(&after));
}
