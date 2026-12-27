//! Changes of the instrument list, made of the song's own functions.

use hum_song::{Edit, EditError, Machine, Song};

/// Gives an instrument another number. The one that has it already gets the old number in return. With `rewrite`
/// the notes and tracks that name either of them follow.
pub fn give_number(song: &mut Song, from: u8, to: u8, rewrite: bool) -> Edit {
    if from == to || song.instrument(to).is_none() {
        return song.renumber_instrument(from, to, rewrite);
    }
    // A number that neither the list nor any note has: notes that name nothing must not join in.
    let unused = |number: &u8| song.instrument(*number).is_none() && !is_named(song, *number);
    let between = (1..=u8::MAX).rev().find(unused).ok_or(EditError::NoFreeInstrument)?;
    song.renumber_instrument(from, between, rewrite)?;
    song.renumber_instrument(to, from, rewrite)?;
    song.renumber_instrument(between, to, rewrite)
}

/// Moves an instrument to another row of the list. The rows keep their numbers, so those in between move on by
/// one; the notes follow all of them. Gives the instrument's new number.
pub fn move_to(song: &mut Song, number: u8, row: usize) -> Edit<u8> {
    let numbers: Vec<u8> = song.instruments.iter().map(|instrument| instrument.number).collect();
    let from = numbers.iter().position(|n| *n == number).ok_or(EditError::NoInstrument(number))?;
    let row = row.min(numbers.len() - 1);
    let mut at = from;
    while at != row {
        let next = if at < row { at + 1 } else { at - 1 };
        give_number(song, numbers[at], numbers[next], true)?;
        at = next;
    }
    Ok(numbers[row])
}

/// Some note or track of the song names this number.
pub fn is_named(song: &Song, number: u8) -> bool {
    song.patterns.iter().any(|pattern| pattern.names_instrument(number))
}

/// The machines that can play notes, those without an instrument first.
pub fn players(song: &Song) -> Vec<(&Machine, Option<u8>)> {
    let number = |machine: &Machine| song.instruments.iter().find(|i| i.machine == machine.id).map(|i| i.number);
    let all = song.machines.iter().filter(|machine| !machine.ports.note_in.is_empty());
    let mut all: Vec<_> = all.map(|machine| (&**machine, number(machine))).collect();
    all.sort_by_key(|(_, number)| number.is_some());
    all
}
