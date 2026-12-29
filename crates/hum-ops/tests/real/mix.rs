//! What a song writer without ears asks about a mix: its parts one by one, and what a stage adds to it.

use super::common::*;
use serde_json::json;

const MACHINES: &str = "End type=Duck to=Master
Desk type=Duck to=End
Drums type=Pads sound=\"Synthetic\" to=\"Desk gain=-6dB\"
Low type=Duck to=\"Desk gain=-9dB\"
Bass type=Raver sound=\"Rolling Sub\" to=Low";

#[test]
fn the_buses_added_up_are_what_goes_into_the_desk() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    call(&mut ws, "machine_add", json!({"text": MACHINES}));
    // Without a key a Duck passes everything on bit by bit, only later, so what comes out at the end is what goes into the desk.
    call(&mut ws, "pattern_write", json!({"pattern": "Beat", "rows": 32, "text": "hits Drums C-3 X.......x.......X.....x.x.......\nline Bass step=4 A-1 A-1 C-2 A-1 A-1 A-1 G-1 A-1"}));
    call(&mut ws, "sequence_write", json!({"text": "at b1 Beat"}));
    let text = call(&mut ws, "render", json!({"file": "mix.wav", "stems": "buses", "format": "wav32f", "tail": 0}));
    let read = |name: &str| {
        let mut files = std::fs::read_dir(folder.join("renders")).unwrap().map(|entry| entry.unwrap().path());
        let path = files.find(|path| path.file_name().unwrap().to_str() == Some(name)).unwrap_or_else(|| panic!("no {name}: {text}"));
        sample_kit::loader::load(&path).unwrap()
    };
    let (mix, drums, bass) = (read("mix.wav"), read("mix - Drums.wav"), read("mix - Low.wav"));
    for side in 0..2 {
        let (mix, drums, bass) = (&mix.channels()[side], &drums.channels()[side], &bass.channels()[side]);
        assert!(power(drums) > 1e-6 && power(bass) > 1e-6);
        let rest: Vec<f32> = mix.iter().zip(drums).zip(bass).map(|((mix, drums), bass)| mix - drums - bass).collect();
        let db = 10.0 * (power(&rest).max(1e-30) / power(mix)).log10();
        println!("side {side}: the rest is at {db:.1} dB");
        assert!(db < -120.0);
    }
}

#[test]
fn a_tape_on_the_desk_is_found_and_a_clean_desk_is_told_to_be_clean() {
    let folder = Folder::new();
    let mut ws = workspace(&folder);
    call(&mut ws, "machine_add", json!({"text": "Desk type=Strip \"Colour On\"=On \"Colour Drive\"=18dB to=Master\nBass type=Raver sound=\"Rolling Sub\" to=Desk"}));
    call(&mut ws, "pattern_write", json!({"pattern": "Beat", "rows": 32, "text": "line Bass step=8 A-3 A-3 C-4 A-3"}));
    let text = call(&mut ws, "measure", json!({"what": "Beat", "without": ["Desk.Colour On"]}));
    assert!(text.contains("without   Desk.\"Colour On\" Off (is On)") && text.contains("dirty at "), "{text}");
    call(&mut ws, "machine_set", json!({"machine": "Desk", "params": {"Output Gain": "-3dB"}}));
    let text = call(&mut ws, "measure", json!({"what": "Beat", "without": ["Desk.Output Gain"]}));
    assert!(text.contains("nothing is new"), "{text}");
}
