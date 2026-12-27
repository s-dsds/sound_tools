//! The effect commands of a note column, as far as they are arithmetic.
//!
//! The table in `docs/design/hum.md` says what each command does. Where it is short, this follows the classic DOS
//! tracker, as far as its manner is known:
//!
//! * **Ticks.** Slides (`D`, `E`, `F`, `G`, `N`, `P`, `W`, `T0x`, `T1x`) move on every tick but the first of the row,
//!   so with 6 ticks a slide makes 5 steps a row. The fine ones move once, on the first. Vibrato, tremolo, panbrello,
//!   arpeggio, tremor and retrigger count every tick. A row ends what they did to the sound unless it has the command
//!   again; what slides did stays with the note.
//! * **Slides `Dxy`, `Nxy`, `Wxy`, `Pxy`.** `x0` one way, `0y` the other, on each tick; `xF` and `Fy` once. `F0` and
//!   `0F` are slides of 15 a tick, `FF` is a fine one up. Two other digits at once do nothing. One step is 1/64 of the
//!   whole range, for the master 1/128. `P`: `0y` goes right, `x0` left, `Fy` and `xF` the same once.
//! * **Memory.** Value 00 repeats the last value: `D`, `K` and `L` share one memory, `E` and `F` another, `H` and `U` a
//!   third, and each other command has its own. `H`, `U`, `R` and `Y` remember speed and depth apart, so `H04` keeps the
//!   speed. Where 00 would do nothing at all it repeats too (`I`, `N`, `P`, `Q`, `T`, `W`, `Y`). Where 00 is a value it
//!   is one (`M`, `O`, `V`, `X`, `Z`).
//! * **Levels.** A note's level lives between 0 and `7F`. The volume column sets it, `D`, `Q` and tremolo move it, and
//!   none of them lifts it above `7F`. Column volume `M` stays with the column. Values above the top of `M` (`40`) and
//!   `V` (`80`) are ignored.
//! * **Pan.** The pan column and `X` set the pan of the column: later notes begin there. `X00` is left, `X80` the
//!   middle, `XFF` right.
//! * **Waves.** All are sines that begin at zero with the note. Vibrato and tremolo go around in 64/x ticks, panbrello
//!   in 256/x. Depth y is y/16 of a semitone for `H`, y/64 for `U`, y/32 of the full level for `R`, y/32 of the way from
//!   left to right for `Y`.
//! * **Tremor** `Ixy`: a digit 0 counts as 1.
//! * **Retrigger** `Qxy` counts from the note's start, on through following rows that have it too. It starts the note
//!   again at its present level and pitch.
//! * **`G` and `L`** start the note after all if the column sounds none. The volume and pan of their cell act on the
//!   sounding note. It stays on its machine, whatever instrument the cell names.
//! * **`SCx`, `SDx`**: 0 counts as 1. With x at or above the ticks of a row, `SC` does not cut and `SD` does not start.
//!   `SD` holds back the cell's note, volume and pan, not its other command.
//! * **`Oxx`** acts only in a cell whose note starts. All values of one frame are sent before its notes, so of two notes
//!   at one frame on one instrument both get the offset.
//! * **`T`**: values below 20h slide, 20h and above set.

use hum_song::{Fx, NoteCell};
use std::f64::consts::TAU;

/// What the commands of one column did last, for value 00.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Memory {
    volume: u8,
    pitch: u8,
    glide: u8,
    vibrato: u8,
    arpeggio: u8,
    tremor: u8,
    column: u8,
    pan: u8,
    retrigger: u8,
    tremolo: u8,
    tempo: u8,
    master: u8,
    panbrello: u8,
}

impl Memory {
    /// The command with the value it acts with, and a capital letter.
    pub fn recall(&mut self, fx: Fx) -> Fx {
        let command = fx.command.to_ascii_uppercase();
        let whole = |memory: &mut u8| {
            if fx.value != 0 {
                *memory = fx.value;
            }
            *memory
        };
        let digits = |memory: &mut u8| {
            for mask in [0xF0, 0x0F] {
                if fx.value & mask != 0 {
                    *memory = (*memory & !mask) | (fx.value & mask);
                }
            }
            *memory
        };
        let value = match command {
            b'D' | b'K' | b'L' => whole(&mut self.volume),
            b'E' | b'F' => whole(&mut self.pitch),
            b'G' => whole(&mut self.glide),
            b'H' | b'U' => digits(&mut self.vibrato),
            b'I' => whole(&mut self.tremor),
            b'J' => whole(&mut self.arpeggio),
            b'N' => whole(&mut self.column),
            b'P' => whole(&mut self.pan),
            b'Q' => whole(&mut self.retrigger),
            b'R' => digits(&mut self.tremolo),
            b'T' => whole(&mut self.tempo),
            b'W' => whole(&mut self.master),
            b'Y' => digits(&mut self.panbrello),
            _ => fx.value,
        };
        Fx { command, value }
    }

    /// `K` goes on with it, whose own value is for the volume.
    pub fn vibrato(&self) -> u8 {
        self.vibrato
    }

    /// `L` goes on with it.
    pub fn glide(&self) -> u8 {
        self.glide
    }
}

/// The first and the second digit.
pub(crate) fn digits(value: u8) -> (u8, u8) {
    (value >> 4, value & 0x0F)
}

/// Steps of a slide `xy` on this tick: `x0` up, `0y` down, `xF` and `Fy` on the first tick only.
pub(crate) fn slide(value: u8, tick: u8) -> f64 {
    let first = tick == 0;
    match digits(value) {
        (x, 0) if !first => f64::from(x),
        (0, y) if !first => -f64::from(y),
        (x @ 1.., 0xF) if first => f64::from(x),
        (0xF, y @ 1..) if first => -f64::from(y),
        _ => 0.0,
    }
}

/// Semitones of a pitch slide `xx` on this tick, without its direction.
pub(crate) fn bend(value: u8, tick: u8) -> f64 {
    let (x, y) = digits(value);
    match (x, tick) {
        (0xF, 0) => f64::from(y) / 16.0,
        (0xE, 0) => f64::from(y) / 64.0,
        (0xE | 0xF, _) | (_, 0) => 0.0,
        _ => f64::from(value) / 16.0,
    }
}

/// The level after a retrigger with `x`.
pub(crate) fn retriggered(x: u8, level: f64) -> f64 {
    let step = |steps: f64| level + steps / 64.0;
    let level = match x {
        1..=5 => step(-f64::from(1u8 << (x - 1))),
        6 => level * 2.0 / 3.0,
        7 => level / 2.0,
        9..=13 => step(f64::from(1u8 << (x - 9))),
        14 => level * 1.5,
        15 => level * 2.0,
        _ => level,
    };
    level.clamp(0.0, 1.0)
}

/// 0 to 1 from the value of `Xxx`.
pub(crate) fn pan(value: u8) -> f64 {
    if value <= 0x80 { f64::from(value) / 256.0 } else { 0.5 + f64::from(value - 0x80) / 254.0 }
}

/// Where a wave is, in steps of `1 / LENGTH` of its way around.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Wave<const LENGTH: u16>(u16);

impl<const LENGTH: u16> Wave<LENGTH> {
    /// -1 to 1, and goes on by `speed` for the next tick.
    pub fn next(&mut self, speed: u8) -> f64 {
        let value = (TAU * f64::from(self.0) / f64::from(LENGTH)).sin();
        self.0 = (self.0 + u16::from(speed)) % LENGTH;
        value
    }
}

/// The tick on which the cell's note starts.
pub(crate) fn start_tick(fx: &[Fx; 2]) -> u8 {
    fx.iter().find(|fx| fx.command == b'S' && fx.value >> 4 == 0xD).map_or(0, |fx| (fx.value & 0x0F).max(1))
}

/// The note does not start; the sounding one goes there.
pub(crate) fn slides_to_note(fx: &[Fx; 2]) -> bool {
    fx.iter().any(|fx| matches!(fx.command, b'G' | b'L'))
}

/// Something is left to do after the row's first tick.
pub(crate) fn runs_on_ticks(fx: &[Fx; 2]) -> bool {
    fx.iter().any(|fx| matches!(fx.command, b'D'..=b'L' | b'N' | b'P'..=b'U' | b'W' | b'Y'))
}

pub(crate) fn changes_tempo(cell: &NoteCell) -> bool {
    cell.fx.iter().any(|fx| matches!(fx.command, b'T' | b't'))
}

/// The command changes the tempo on the first tick of its row, or on the others.
pub(crate) fn moves_tempo(fx: &Fx, first: bool) -> bool {
    // 00 may repeat either kind.
    matches!((fx.command, fx.value, first), (b'T' | b't', 0x20.. | 0, true) | (b'T', 0x01..=0x1F, false))
}

/// The cell sets a parameter. Starting a note may too: it takes back the offset of the note before.
pub(crate) fn sets_params(cell: &NoteCell) -> bool {
    let sets = |fx: &Fx| matches!(fx.command.to_ascii_uppercase(), b'O' | b'V' | b'W' | b'Z');
    matches!(cell.note, hum_song::Note::Key(_)) || cell.fx.iter().any(sets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retrigger_changes_the_level_by_its_first_digit() {
        let steps = [0.0, -1.0, -2.0, -4.0, -8.0, -16.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 8.0, 16.0];
        for (x, step) in (0u8..).zip(steps).filter(|(x, _)| !matches!(x, 6 | 7)) {
            assert_eq!(retriggered(x, 0.5), 0.5 + step / 64.0, "{x:X}");
        }
        assert_eq!([6, 7, 14, 15].map(|x| retriggered(x, 0.375)), [0.25, 0.1875, 0.5625, 0.75]);
        assert_eq!((retriggered(5, 0.125), retriggered(15, 0.75)), (0.0, 1.0));
    }

    #[test]
    fn a_command_with_value_00_repeats_what_its_own_kind_did_last() {
        let mut memory = Memory::default();
        let mut recall = |command, value| memory.recall(Fx { command, value }).value;
        assert_eq!(recall(b'D', 0), 0);
        // Each kind apart, and small letters are the same commands.
        for (n, command) in (1u8..).zip(*b"dEGIJNPQTW") {
            assert_eq!(recall(command, 0x10 + n), 0x10 + n);
        }
        for (n, command) in (1u8..).zip(*b"DFGIJNPQTW") {
            assert_eq!(recall(command, 0), 0x10 + n, "{}", char::from(command));
        }
        for command in *b"MOVXZ" {
            recall(command, 0x33);
            assert_eq!(recall(command, 0), 0, "{}", char::from(command));
        }
        for command in *b"HRY" {
            assert_eq!([recall(command, 0x42), recall(command, 0x05), recall(command, 0x70)], [0x42, 0x45, 0x75]);
        }
        assert_eq!((recall(b'U', 0), recall(b'K', 0), recall(b'L', 0)), (0x75, 0x11, 0x11));
    }
}
