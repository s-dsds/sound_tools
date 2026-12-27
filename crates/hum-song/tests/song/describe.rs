use crate::common::{rich, small, target};
use hum_song::*;

#[test]
fn a_song_on_a_page() {
    let mut small = small();
    let hub = small.song.add_machine("Hub", MachineKind::NoteHub, (0, 0)).unwrap();
    small.song.connect_notes(hub, small.bass, NoteRule { transpose: 12, ..NoteRule::default() }).unwrap();
    small.song.connect_control(target(small.bass, 0), target(small.echo, 0), Transfer::range(0.25, 1.0)).unwrap();
    let cable = small.song.cables[0].id;
    small.song.set_cable_gain(cable, 0.707_945_76).unwrap();
    small.song.mute_cable(cable, true).unwrap();
    let expected = "\
\"Small\"
120 BPM, 4 rows in a beat, 6 ticks in a row, 4 beats in a bar, 4 beats long (0:02)

Machines:
  [0] Master (master; audio input: In; 2 parameters)
  [1] Bass (plugin \"Bass\", clap test.bass; audio output: Out; note input: Notes; 2 parameters)
  [3] Echo (plugin \"Echo\", clap test.echo; audio input: In; audio output: Out; 1 parameter)
  [8] Hub (note hub; note input: In; note output: Out)

Cables:
  [2] Bass -> Master (audio, -3 dB, muted)
  [4] Echo -> Master (audio, 0 dB)
  [9] Hub -> Bass (notes, +12 semitones)
  [10] Bass.Cutoff -> Echo.Mix (control, 0 gives 0.25, 1 gives 1)

Instruments:
  01 Bass -> Bass, Oxx sets Bass.Offset

Patterns:
  [5] A: 16 rows, 4 beats, 3 notes, in 1 clip
      track 0 Bass: notes | notes | Bass.Cutoff, instrument 01
      track 1 Echo: Echo.Mix

Lanes:
  [6] Song
      [7] beat 0 to 4: pattern A

Samples: none

Markers: none
";
    assert_eq!(describe(&small.song), expected);
}

#[test]
fn every_part_of_a_rich_song_is_on_the_page() {
    let mut song = rich();
    song.patterns[0] = song.patterns[0].clone();
    song.edit_pattern(song.patterns[0].id, |pattern| pattern.set_cell_text(Place::default(), "C-3 20")).unwrap();
    let page = describe(&song);
    let expected = [
        "\"Rich \"song\" of two lines\" by nobody",
        "Loop on, beat 1.1 to 12.7",
        "MIDI in, \"My keyboard\"",
        "Keys -> Note hub (notes)",
        "keys 24 to 60, -12 semitones, velocity 0 gives 0.3, 1 gives 1, channel 9)",
        "(control, 0.1 gives 0, 0.75 gives 0.33, muted)",
        "Bass -> Echo (audio, -20 dB, pan -0.3)",
        "-5 semitones, Oxx sets Bass.Offset, Zxx sets Echo.Mix",
        "names instruments that do not exist: 20",
        "curve for Bass.Offset, 3 points",
        "pattern A from row 03",
        "envelope for Master.Tempo, 1 point",
        "envelope for the gain of cable",
        "Vocal, through Tape Vocal, muted, solo",
        "sample Vocal from 0.1 s, -3.1 dB, -1.3 semitones, reversed, muted",
        "Vocal: /recordings/vocal.wav, 10.884 s, 1 channel at 44100 Hz, looped, 4 slices",
        "beat 8: Verse",
        "; muted; bypassed; solo)",
    ];
    for part in expected {
        assert!(page.contains(part), "\"{part}\" is not in\n{page}");
    }
}

#[test]
fn clips_are_listed_in_the_order_of_their_time() {
    let mut small = small();
    small.song.move_clip(small.clip, small.lane, 8.0).unwrap();
    small.song.add_pattern_clip(small.lane, small.pattern, 0.0).unwrap();
    let page = describe(&small.song);
    assert!(page.find("beat 0 to 4").unwrap() < page.find("beat 8 to 12").unwrap(), "{page}");
}

#[test]
fn a_name_cannot_pass_for_a_part_of_the_page() {
    let mut small = small();
    small.song.rename_machine(small.bass, "x\n\nCables:\n").unwrap();
    assert_eq!(describe(&small.song).matches("\nCables:\n").count(), 1);
}

#[test]
fn one_machine_with_its_parameters_and_cables() {
    let song = rich();
    let echo = song.machines.iter().find(|machine| machine.name == "Echo").unwrap().id;
    let page = describe_machine(&song, echo).unwrap();
    assert!(page.contains("0 Mix: 0 (0 to 1, default 0)"), "{page}");
    let time = "4000000000 Left/Fine/Time: -0.333 (-1.5 to 0, default -0.1, whole numbers, cannot be automated)";
    assert!(page.contains(time), "{page}");
    assert!(page.contains("Bass -> Echo") && !page.contains("Bass -> Master"), "{page}");
    assert_eq!(describe_machine(&song, MachineId(999)), None);
}
