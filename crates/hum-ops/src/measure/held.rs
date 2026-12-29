//! Notes that are held far longer than anybody meant: a pick-up at the end of a pattern whose machine has nothing in the
//! patterns that follow sounds on until something ends it, and nobody sees that in the patterns.

use crate::text::emptied::place_name;
use crate::text::find::pattern_name;
use crate::text::units::{bar_in_words, number};
use crate::Workspace;
use hum_seq::{overhangs, Overhang};
use hum_song::{Column, MachineId, MachineKind, Note, Song};
use std::collections::HashSet;

/// Bars that a note may sound on after the clip it began in; and where the patterns after it know nothing of its machine.
const FAR: f64 = 2.0;
const FAR_IF_LOST: f64 = 1.0;
/// Warnings in one answer.
const MOST: usize = 4;

/// Machines whose notes end by themselves: drums, and samplers that the song never tells to stop.
fn one_shots(ws: &mut Workspace, song: &Song) -> HashSet<MachineId> {
    let choices = ws.link().plugins();
    let has = |id: &str, words: &[&str]| choices.iter().any(|choice| choice.id == id && choice.features.iter().any(|feature| words.contains(&feature.as_str())));
    let is_one = |machine: &&std::sync::Arc<hum_song::Machine>| match &machine.kind {
        MachineKind::Plugin(plugin) => has(&plugin.id, &["drum", "drum-machine"]) || has(&plugin.id, &["sampler"]) && !is_ended(song, machine.id),
        _ => false,
    };
    song.machines.iter().filter(is_one).map(|machine| machine.id).collect()
}

/// Some note of the machine is ended by hand.
fn is_ended(song: &Song, machine: MachineId) -> bool {
    let ours = |number: u8| song.instrument(number).is_some_and(|instrument| instrument.machine == machine);
    let tracks = song.patterns.iter().flat_map(|pattern| &pattern.tracks).filter(|track| ours(track.instrument));
    let columns = tracks.flat_map(|track| &track.columns);
    let mut cells = columns.filter_map(|column| if let Column::Notes(notes) = column { Some(&notes.cells) } else { None }).flatten();
    cells.any(|cell| matches!(cell.note, Note::Off | Note::Cut | Note::Fade))
}

/// A line for each place in a pattern from which a note is held on so far, if that is heard between two beats and
/// `counts` says that it matters.
pub(crate) fn held_too_long(ws: &mut Workspace, song: &Song, (from, to): (f64, f64), counts: impl Fn(&Overhang) -> bool) -> Vec<String> {
    let bar = f64::from(song.beats_per_bar.max(1));
    let is_far = |one: &Overhang| one.ended - one.left > bar * if one.is_lost { FAR_IF_LOST } else { FAR } - 0.01;
    let mut all = overhangs(song);
    all.retain(|one| is_far(one) && one.left < to - 1e-6 && one.ended > from + 1e-6 && counts(one));
    if all.is_empty() {
        return Vec::new();
    }
    let by_themselves = one_shots(ws, song);
    all.retain(|one| !by_themselves.contains(&one.machine));
    // The same cell is played wherever its pattern is. The longest speaks for all.
    all.sort_by(|a, b| (b.ended - b.left).total_cmp(&(a.ended - a.left)));
    let mut places: Vec<(Overhang, usize)> = Vec::new();
    for one in all {
        match places.iter_mut().find(|(first, _)| (first.pattern, first.track, first.column, first.row) == (one.pattern, one.track, one.column, one.row)) {
            Some((_, times)) => *times += 1,
            None => places.push((one, 1)),
        }
    }
    let more = places.len().saturating_sub(MOST);
    let mut lines: Vec<String> = places.iter().take(MOST).map(|(one, times)| in_words(song, one, *times, bar)).collect();
    if more > 0 {
        lines.push(format!("{more} more notes are held on like that after their patterns"));
    }
    lines
}

/// The notes were timed with a coarse clock.
fn on_grid(beat: f64) -> f64 {
    (beat * 96.0).round() / 96.0
}

fn in_words(song: &Song, one: &Overhang, times: usize, bar: f64) -> String {
    let place = place_name(song, one.pattern, (one.track, one.column), one.row);
    let why = if one.is_lost { "the pattern after it has no column for that machine" } else { "nothing in the patterns after it ends it" };
    let again = if times > 1 { format!(", and {} more times", times - 1) } else { String::new() };
    format!(
        "a note is held {} bars longer than its pattern: {} at {place} of {}, from {} to {}{again}; {why}. If that is not meant, write === behind it",
        number((one.ended - one.left) / bar, 1),
        Note::Key(one.key),
        pattern_name(song, one.pattern),
        bar_in_words(song, on_grid(one.began)),
        bar_in_words(song, on_grid(one.ended)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::{workspace, Folder};
    use hum_song::{Builder, TrackSpec};

    /// The answers for a song in which the horns hold their pick-up into patterns without them.
    fn told(ending: &str, range: (f64, f64)) -> Vec<String> {
        let folder = Folder::new();
        let mut b = Builder::new("Pick-up", 120.0);
        let (bass, horns) = (b.synth("Bass", &[]), b.synth("Horns", &[]));
        let (bass, horns) = (b.instrument(bass), b.instrument(horns));
        let tracks = [TrackSpec::notes("Bass", bass, 1), TrackSpec::notes("Horns", horns, 2)];
        let first = b.pattern("Verse", 64, &tracks, &format!("00: C-3 | ...  ... \n 3C: ... | ...  E-4 {ending}"));
        let next = b.pattern("Break", 64, &tracks, "00: C-3 | ...  ...");
        b.play(first, 0.0);
        (1..=10).for_each(|n| _ = b.play(next, 16.0 * f64::from(n)));
        held_too_long(&mut workspace(&folder), &b.song, range, |_| true)
    }

    #[test]
    fn a_pick_up_that_nothing_ends_is_named_with_its_place_and_its_length() {
        let lines = told("", (0.0, 176.0));
        assert_eq!(lines.len(), 1, "{lines:?}");
        for words in ["held 40 bars longer", "E-4 at Horns:2 row 3C of Verse", "from bar 4 beat 4 to bar 45", "write ==="] {
            assert!(lines[0].contains(words), "{words}: {lines:?}");
        }
    }

    #[test]
    fn nothing_is_said_of_a_note_that_ends_or_of_bars_in_which_it_is_not_heard() {
        assert_eq!(told("\n 3E: ... | ...  ===", (0.0, 176.0)), Vec::<String>::new());
        assert_eq!(told("", (0.0, 16.0)), Vec::<String>::new(), "it is still in its pattern");
        assert_eq!(told("", (100.0, 120.0)).len(), 1);
    }
}
