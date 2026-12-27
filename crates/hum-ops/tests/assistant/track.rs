//! An assistant makes a small piece from an empty song, reads it back, changes it and takes a part back. It knows only
//! what the answers say.

use crate::studio::Studio;
use hum_ops::{Hand, Toolbox, Workspace};
use hum_song::{CableKind, Column, MachineId, Song};
use serde_json::{json, Value};

struct Assistant {
    toolbox: Toolbox,
    ws: Workspace,
}

impl Assistant {
    fn call(&mut self, name: &str, arguments: Value) -> String {
        let answer = self.toolbox.call(&mut self.ws, name, &arguments);
        assert!(!answer.is_error, "{name}: {}\n{arguments}", answer.reply.text);
        assert_eq!(self.ws.song().validate(), [], "after {name}");
        answer.reply.text
    }

    fn refused(&mut self, name: &str, arguments: Value) -> String {
        let before = self.ws.song().clone();
        let answer = self.toolbox.call(&mut self.ws, name, &arguments);
        assert!(answer.is_error, "{name} should be refused: {}", answer.reply.text);
        assert_eq!(*self.ws.song(), before);
        answer.reply.text
    }
}

fn machine(song: &Song, name: &str) -> MachineId {
    song.machines.iter().find(|machine| machine.name == name).unwrap_or_else(|| panic!("no {name}")).id
}

fn value(song: &Song, name: &str, param: &str) -> f64 {
    let id = machine(song, name);
    song.machine(id).unwrap().params.iter().find(|known| known.name == param).unwrap().value
}

fn gain(song: &Song, from: &str, to: &str) -> f32 {
    let (from, to) = (machine(song, from), machine(song, to));
    let cable = song.cables.iter().find(|cable| cable.from == from && cable.to == to).unwrap();
    let CableKind::Audio { gain, .. } = cable.kind else { panic!("no sound") };
    20.0 * gain.log10()
}

#[track_caller]
fn has(answer: &str, wanted: &[&str]) {
    for wanted in wanted {
        assert!(answer.contains(wanted), "\"{wanted}\" is not in:\n{answer}");
    }
}

#[test]
fn a_small_piece_is_made_read_changed_and_taken_back_with_tools_alone() {
    let mut me = Assistant { toolbox: Toolbox::new(), ws: Workspace::new(Box::new(Studio::new())) };

    // It looks around.
    has(&me.call("guide", json!({})), &["HOW HUM WORKS", "song_read"]);
    has(&me.call("song_read", json!({})), &["machines 0", "patterns 0"]);
    has(&me.call("machine_types", json!({"kind": "notes"})), &["Pads: plays notes", "Raver: plays notes"]);
    has(&me.call("machine_types", json!({"type": "Raver"})), &["Basses: Dark Reese, Rolling Sub", "Cutoff = 8.00 kHz (20 Hz to 20.00 kHz, the default)"]);
    assert_eq!(me.ws.song().machines.len(), 1, "looking adds nothing");

    // Machines and cables.
    has(&me.call("song_set", json!({"title": "Harbour Light", "bpm": 172})), &["revision 2.", "tempo 172"]);
    let answer = me.call("machine_add", json!({"type": "Pads", "name": "Drums", "sound": "Break Room", "to": ["Master gain=-6dB"]}));
    has(&answer, &["Added Drums with instrument 01", "cable Drums -> Master  gain=-6dB"]);
    let answer = me.call("machine_add", json!({"type": "Raver", "name": "Bass", "sound": "dark reese", "params": {"Filter Drive": "40%"}, "to": ["Master gain=-9dB"]}));
    has(&answer, &["Added Bass with instrument 02", "Cutoff=200Hz"]);
    assert_eq!((value(me.ws.song(), "Bass", "Cutoff"), value(me.ws.song(), "Bass", "Filter Drive")), (200.0, 0.4), "the sound first, then what was asked for");
    let answer = me.call("machine_add", json!({"type": "Dubwise", "name": "Echo", "sound": "Echo Chamber", "params": {"Mix": 100}, "from": ["Drums gain=off"]}));
    has(&answer, &["Added Echo.", "cable Drums -> Echo  gain=off"]);
    let error = me.refused("machine_set", json!({"machine": "Bass", "params": {"Cutof": "800 Hz"}}));
    has(&error, &["Bass has no parameter \"Cutof\"", "Cutoff"]);

    // A macro with two rules.
    let answer = me.call("modulation_set", json!({"source": "Heat.Open", "text": "Bass.Cutoff 0%=200Hz 75%=1kHz 100%=8kHz\nBass.\"Filter Drive\" 0%=60% 100%=10%", "value": "25%"}));
    has(&answer, &["Made macro Heat and knob Heat.Open", "Heat.Open stands at 25", "1.00 kHz", "60 %"]);

    // Drums in lanes, the bass in the grid.
    let drums = "hits Drums C-3 X.........X.....\nhits Drums:2 D-3 ....X..o.o..X..o\nhits Drums:3 F#3 step=2 XxXxXxXo";
    has(&me.call("pattern_write", json!({"pattern": "Beat", "rows": 64, "text": drums})), &["Made pattern Beat: 60 cells in Drums, Drums:2 and Drums:3", "10-3F = 00-0F"]);
    let bass = "row: Bass | Heat.Open\n00: D-3 v70 | 20%~\n06: F-3 v60 |\n08: === |\n10-3F = 00-0F\n3C: A-2 | 80%";
    let answer = me.call("pattern_write", json!({"pattern": "Beat", "text": bass}));
    has(&answer, &["Bass", "Heat.Open"]);
    let beat = &me.ws.song().patterns[0];
    assert_eq!((beat.rows, beat.tracks.len()), (64, 3));

    // It reads what it wrote, and a wrong row is answered with what is right.
    let text = me.call("pattern_read", json!({"pattern": "beat", "columns": ["Bass"], "rows": "00-0F"}));
    has(&text, &["Bass (02)", "00:", "D-3 .. 70", "06:", "F-3 .. 60"]);
    has(&me.refused("pattern_write", json!({"pattern": "Beat", "text": "row: Bass\n40: D-3"})), &["Line 2", "00 to 3F"]);

    // A second pattern from the first, then the form.
    let answer = me.call("pattern_write", json!({"pattern": "Beat Turn", "from": "Beat", "text": "row: Drums:2\n3C: D-3 Q82\n3E: D-3 v50"}));
    has(&answer, &["Made pattern \"Beat Turn\"", "Warning: pattern \"Beat Turn\" is not in the sequence"]);
    let answer = me.call("sequence_write", json!({"text": "lane Main: rest 4 bars, Beat x3, \"Beat Turn\", Beat x3, \"Beat Turn\""}));
    has(&answer, &["Wrote Main.", "36 bars"]);
    assert!(!answer.contains("Warning"), "{answer}");
    let song = me.ws.song();
    assert_eq!((song.lanes[0].clips.len(), song.length()), (4, 144.0));

    // An envelope that throws a snare into the echo, and one that opens the macro.
    let answer = me.call("automation_write", json!({"target": "Drums -> Echo", "points": "b1=off hold b20+3=-3dB hold b21=off"}));
    has(&answer, &["Drew 3 points for Drums -> Echo", "b20+3=-3dB hold"]);

    // The user turns something down meanwhile.
    me.ws.edit("Volume of the drums", |song| {
        let id = song.cables[0].id;
        song.set_cable_gain(id, 0.25)?;
        Ok(())
    }).unwrap();
    let now = me.ws.revision();
    let error = me.refused("cable_set", json!({"text": "Bass -> Master gain=-12dB", "expect_revision": now - 1}));
    has(&error, &["\"Volume of the drums\" by the user", &format!("expect_revision={now}")]);
    has(&me.call("cable_set", json!({"text": "Bass -> Master gain=-12dB", "expect_revision": now})), &["Bass -> Master -12 dB (was -9 dB)"]);

    // It changes its mind about two things, and stops at what the user did.
    let quiet = me.ws.song().clone();
    me.call("pattern_edit", json!({"pattern": "Beat", "op": "transpose", "amount": "-12", "columns": ["Bass"]}));
    me.call("machine_set", json!({"machine": "Bass", "params": {"Filter": "High Pass", "Cutoff": "1.2 kHz"}}));
    assert_eq!((value(me.ws.song(), "Bass", "Filter"), value(me.ws.song(), "Bass", "Cutoff")), (1.0, 1200.0));
    has(&me.call("history", json!({"action": "undo", "steps": 2})), &["Took back", "transpose"]);
    assert_eq!(*me.ws.song(), quiet);
    has(&me.call("history", json!({"action": "undo", "steps": 5})), &["Stopped before \"Volume of the drums\", which the user did"]);
    assert_eq!((gain(me.ws.song(), "Bass", "Master").round(), gain(me.ws.song(), "Drums", "Master").round()), (-9.0, -12.0));
    has(&me.refused("history", json!({"action": "undo"})), &["the user"]);

    // Everything of the assistant was a step of its own, and the whole reads back as the same song.
    assert_eq!(me.ws.undo_steps().iter().filter(|step| step.by == Hand::User).count(), 1);
    let all = me.call("song_read", json!({"part": "all"}));
    has(&all, &["song \"Harbour Light\" bpm=172", "machine Heat type=macro", "lane Main", "envelope Drums -> Echo"]);
    let mut other = Assistant { toolbox: Toolbox::new(), ws: Workspace::new(Box::new(Studio::new())) };
    other.call("song_build", json!({"text": all, "mode": "new"}));
    let below = |text: &str| text.split_once('\n').unwrap().1.to_owned();
    assert_eq!(below(&other.call("song_read", json!({"part": "all"}))), below(&all));
    let count = |song: &Song| song.patterns.iter().map(|pattern| pattern.note_count()).collect::<Vec<_>>();
    assert_eq!(count(other.ws.song()), count(me.ws.song()));
    let Column::Param(open) = &other.ws.song().patterns[0].tracks[2].columns[0] else { panic!("a column for the macro") };
    assert!(open.cells[0].glide && open.cells[0x3C].value.is_some());

    // The user asks to hear it.
    has(&me.call("transport", json!({"action": "play", "from": "b5"})), &["Playing the song at bar 5"]);
    has(&me.call("transport", json!({"action": "stop"})), &["Stopped"]);
}
