//! An assistant at work with the tools of this half, from a file on disk to a song that opens again.

use super::*;
use crate::deed::sampler;
use crate::pool::stage::frames_of;
use hum_link::Render;
use std::path::Path;

/// Plays the slices of the first sampler as the pattern says, one after the other, which is what the engine would do.
fn play(render: &Render) -> Sound {
    let song = &render.song;
    let mut out = vec![vec![0.0f32; frames_of(render)]; 2];
    let machine = song.machines.iter().find(|machine| sampler::is_sampler(machine)).unwrap();
    let layer = sampler::read(machine).unwrap().instrument.layers.remove(0);
    let sound = pool::read_file(layer.source.path().unwrap()).unwrap();
    let row = 60.0 / song.tempo() / 4.0 * RATE;
    let pattern = &song.patterns[0];
    let long = f64::from(pattern.rows);
    for row_at in 0..pattern.rows {
        let Ok(cell) = pattern.note(hum_song::Place { track: 0, column: 0, row: row_at }) else { continue };
        let hum_song::Note::Key(key) = cell.note else { continue };
        let Some(slice) = layer.slice_of(key) else { continue };
        let [from, to] = layer.region(Some(slice), sound.frames());
        let mut turn = 0.0;
        while turn * long < render.to * 4.0 {
            let at = (((turn * long + f64::from(row_at)) - render.from * 4.0) * row).round();
            for (side, out) in out.iter_mut().enumerate() {
                for (i, v) in sound.channels[side.min(sound.channels.len() - 1)][from..to].iter().enumerate() {
                    if let Some(out) = (at >= 0.0).then_some(at as usize + i).and_then(|at| out.get_mut(at)) {
                        *out += v;
                    }
                }
            }
            turn += 1.0;
        }
    }
    Sound::new(out, RATE)
}

#[test]
fn a_break_is_loaded_cut_bent_played_measured_saved_and_found_again() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    stage(&mut ws).player = Some(Box::new(play));
    fs::create_dir_all(folder.join("sounds/breaks")).unwrap();
    folder.wav("sounds/breaks/Dusty 140bpm.wav", &drums("x...o..-x.x.o..-x...o..-x.x.o.-o", 140.0));

    // Find it by a word, and load it by the path that was shown.
    let found = call(&mut ws, "sample_find", json!({"query": "dusty", "kind": "loop"}));
    let path = found.lines().find(|line| line.contains("Dusty")).and_then(|line| line.trim().split("  ").next()).unwrap().to_owned();
    call(&mut ws, "sample_load", json!({"files": [{"path": path, "name": "Break"}]}));
    let read = call(&mut ws, "sample_read", json!({"sample": "Break"}));
    assert!(read.contains("3.43 s, 48000 Hz, stereo, 7.14 beats at the song's 125") && read.contains("as a loop 8 beats, which makes it 140.0"), "{read}");

    // Cut it, once into samples and once under a pattern, which plays it at the song's tempo.
    call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slice", "count": 16}));
    let pieces = call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slices_to_samples"}));
    assert!(pieces.starts_with("16 slices of \"Break\" are samples now"), "{pieces}");
    let pattern = call(&mut ws, "sample_edit", json!({"sample": "Break", "op": "slices_to_pattern"}));
    assert!(pattern.contains("(32 rows)") && pattern.contains("1E: D#4"), "{pattern}");

    // The first beat hard into the clipper, the last slice backwards; the sampler plays what comes of it.
    let steps = json!([{"op": "gain", "db": 12, "slice": [1, 2]}, {"op": "reverse", "slice": 16}]);
    let bent = call(&mut ws, "sample_edit", json!({"sample": "Break", "steps": steps}));
    assert!(bent.contains("gain +12.0 dB in slices 1 to 2") && bent.contains("flat at full scale; reversed in slice 16"), "{bent}");

    // Two bars of it as a new sample, laid on the song's tempo.
    let made = call(&mut ws, "render", json!({"what": "Break slices", "to_sample": "Bent", "slice": 8, "sampler": true}));
    assert!(made.contains("\"Bent\"  3.84 s  8 beats here") && made.contains("Instrument 02 \"Bent\" plays it on the keys C-3 to G-3"), "{made}");

    // On a lane four times, measured: it says that nothing changes, and that it clips.
    ws.edit("Arrange", |song| {
        let (pattern, lane) = (song.patterns[0].id, song.add_lane("Drums"));
        let clip = song.add_pattern_clip(lane, pattern, 0.0)?;
        Ok(song.resize_clip(clip, 80.0)?)
    })
    .unwrap();
    let heard = call(&mut ws, "measure", json!({}));
    assert!(heard.contains("bar 1 to bar 21, 38.40 s"), "{heard}");
    assert!(heard.contains("- clips: ") && heard.contains("- the same 2 bars over and over for 20 bars from bar 1"), "{heard}");

    // Saved, closed, opened: everything is where it was, and lies next to the song.
    let saved = call(&mut ws, "song_save", json!({"path": "dusty/song"}));
    assert!(saved.contains("dusty/song.hum") && saved.contains(" copied next to it"), "{saved}");
    let before = ws.song().clone();
    call(&mut ws, "song_open", json!({}));
    let opened = call(&mut ws, "song_open", json!({"path": "dusty/song.hum"}));
    assert!(!opened.contains("warning"), "{opened}");
    assert_eq!(*ws.song(), before);
    let home = folder.join("dusty/samples");
    assert!(ws.song().samples.iter().all(|sample| Path::new(&sample.file).starts_with(&home) && Path::new(&sample.file).is_file()));
    assert!(sampler::files(ws.song()).iter().all(|file| file.starts_with(&home) && file.is_file()));
    assert_eq!(call(&mut ws, "measure", json!({})), heard, "and it sounds the same");
    call(&mut ws, "render", json!({"file": "dusty"}));
    assert!(folder.join("dusty/renders/dusty.wav").is_file());
}
