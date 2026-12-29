//! Every command of the view with its keys: one table for the keyboard, the menu and the help screen.

use crate::feel::Kind;
use crate::fields::Stop;
use hum_screen::input::{KeyEvent, Shortcut};
use hum_ui::HelpLine;

/// How much of the pattern a command takes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Span {
    Column,
    Track,
    Pattern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Instrument,
    Volume,
    Pan,
    Delay,
    Effects,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    // Typing.
    NoteOff,
    NoteCut,
    NoteFade,
    ClearField,
    Again,
    PickUp,
    Mask,
    Back,
    Glide,
    Present,
    InsertRow(Span),
    DeleteRow(Span),
    // Moving.
    NextTrack,
    PreviousTrack,
    Beside(isize),
    Bar(i64),
    FirstRow,
    LastRow,
    Home,
    End,
    Row(i64),
    GoToRow,
    // The hand.
    Octave(i8),
    Instrument(i8),
    ChooseInstrument,
    Step(u8),
    ChooseStep,
    TakeInstrument,
    Record,
    Follow,
    // Blocks.
    BlockStart,
    BlockEnd,
    MarkBar,
    MarkMore,
    MarkAll,
    Unmark,
    Copy,
    Cut,
    PasteOver,
    PasteInsert,
    PasteMixed,
    ClearBlock,
    Transpose(i32),
    SetInstrument,
    SetVolume,
    Ramp,
    RampEffect,
    Scale,
    ByHand(Kind),
    Stretch,
    Shrink,
    // Playing.
    PlayPattern,
    PlayFromCursor,
    Stop,
    PlayRow,
    PlayNote,
    Render,
    RenderFile,
    // The pattern.
    GoToPattern(isize),
    ChoosePattern,
    NewPattern,
    CopyPattern,
    DeletePattern,
    RenamePattern,
    Rows,
    RowsPerBeat,
    DoubleResolution,
    HalveResolution,
    SideBySide,
    SmallRows,
    // Tracks.
    AddTrack,
    RemoveTrack,
    MoveTrack(isize),
    RenameTrack,
    TrackInstrument,
    MuteTrack,
    SoloTrack,
    Fold,
    FoldOthers,
    // Columns.
    AddNoteColumn,
    AddParamColumn,
    RemoveColumn,
    MoveColumn(isize),
    Parts,
    ShowPart(Part),
    Digits,
    Graph,
    /// The view's menu itself.
    Menu,
}

/// Where the cursor has to be for a key to mean its command. Letters and digits type something elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    Always,
    OnNote,
    OnValue,
}

pub struct Line {
    pub group: &'static str,
    pub label: &'static str,
    pub command: Command,
    /// The first one is shown in the menu. A name in brackets is a place on the keyboard.
    keys: &'static [&'static str],
    when: When,
}

pub const GROUPS: [&str; 8] = ["Typing", "Moving", "Hand", "Block", "Playing", "Pattern", "Track", "Column"];

const fn line(group: &'static str, label: &'static str, command: Command, keys: &'static [&'static str]) -> Line {
    Line { group, label, command, keys, when: When::Always }
}

const fn on_note(label: &'static str, command: Command, keys: &'static [&'static str]) -> Line {
    Line { group: "Typing", label, command, keys, when: When::OnNote }
}

use Command as C;

pub const TABLE: &[Line] = &[
    on_note("Note off", C::NoteOff, &["`", "[Backquote]", "[IntlBackslash]"]),
    on_note("Note cut", C::NoteCut, &["1"]),
    on_note("Note fade", C::NoteFade, &["Shift+`", "Shift+[Backquote]", "Shift+[IntlBackslash]"]),
    line("Typing", "Clear the field", C::ClearField, &[".", "[Period]"]),
    line("Typing", "Write the last again", C::Again, &["Space"]),
    line("Typing", "Pick up what is here", C::PickUp, &["Enter"]),
    line("Typing", "Write with notes, or not", C::Mask, &[",", "[Comma]"]),
    line("Typing", "Back by one step", C::Back, &["Backspace"]),
    Line { group: "Typing", label: "Glide to the next value", command: C::Glide, keys: &["G"], when: When::OnValue },
    Line { group: "Typing", label: "Write the value it has now", command: C::Present, keys: &["Ctrl+W"], when: When::OnValue },
    line("Typing", "Delete row in the column", C::DeleteRow(Span::Column), &["Delete"]),
    line("Typing", "Delete row in the track", C::DeleteRow(Span::Track), &["Shift+Delete"]),
    line("Typing", "Delete row in all tracks", C::DeleteRow(Span::Pattern), &["Alt+Delete"]),
    line("Typing", "Insert row in the column", C::InsertRow(Span::Column), &["Insert"]),
    line("Typing", "Insert row in the track", C::InsertRow(Span::Track), &["Shift+Insert"]),
    line("Typing", "Insert row in all tracks", C::InsertRow(Span::Pattern), &["Alt+Insert"]),
    line("Moving", "Next track", C::NextTrack, &["Tab"]),
    line("Moving", "Start of track, previous track", C::PreviousTrack, &["Shift+Tab"]),
    line("Moving", "Same field, next track", C::Beside(1), &["Alt+Right"]),
    line("Moving", "Same field, previous track", C::Beside(-1), &["Alt+Left"]),
    line("Moving", "A bar down", C::Bar(1), &["PageDown"]),
    line("Moving", "A bar up", C::Bar(-1), &["PageUp"]),
    line("Moving", "Start of column, track, pattern", C::Home, &["Home"]),
    line("Moving", "End of column, track, pattern", C::End, &["End"]),
    line("Moving", "First row", C::FirstRow, &["Ctrl+PageUp"]),
    line("Moving", "Last row", C::LastRow, &["Ctrl+PageDown"]),
    line("Moving", "One row up, whatever the step", C::Row(-1), &["Ctrl+Home"]),
    line("Moving", "One row down, whatever the step", C::Row(1), &["Ctrl+End"]),
    line("Moving", "Go to row…", C::GoToRow, &["Ctrl+G"]),
    line("Hand", "Octave up", C::Octave(1), &["Alt+Up", "[NumpadMultiply]"]),
    line("Hand", "Octave down", C::Octave(-1), &["Alt+Down", "[NumpadDivide]"]),
    line("Hand", "Next instrument", C::Instrument(1), &["Ctrl+Down"]),
    line("Hand", "Previous instrument", C::Instrument(-1), &["Ctrl+Up"]),
    line("Hand", "Choose instrument…", C::ChooseInstrument, &["Alt+I"]),
    line("Hand", "Step…", C::ChooseStep, &["Alt+N"]),
    line("Hand", "Take the track's instrument", C::TakeInstrument, &["Ctrl+K"]),
    line("Hand", "Record", C::Record, &["Alt+R"]),
    line("Hand", "Follow the playing row", C::Follow, &["Ctrl+F", "ScrollLock"]),
    line("Block", "Begin at the cursor", C::BlockStart, &["Alt+B"]),
    line("Block", "End at the cursor", C::BlockEnd, &["Alt+E"]),
    line("Block", "Mark a bar, again: twice as much", C::MarkBar, &["Alt+D"]),
    line("Block", "Mark column, track, pattern", C::MarkMore, &["Alt+L"]),
    line("Block", "Mark everything", C::MarkAll, &["Ctrl+A"]),
    line("Block", "Unmark", C::Unmark, &["Alt+U"]),
    line("Block", "Copy", C::Copy, &["Ctrl+C", "Alt+C"]),
    line("Block", "Cut", C::Cut, &["Ctrl+X", "Alt+Z"]),
    line("Block", "Paste over", C::PasteOver, &["Ctrl+V", "Alt+O"]),
    line("Block", "Paste by inserting", C::PasteInsert, &["Alt+P"]),
    line("Block", "Paste into empty fields", C::PasteMixed, &["Alt+M"]),
    line("Block", "Clear", C::ClearBlock, &["Ctrl+Delete"]),
    line("Block", "Semitone up", C::Transpose(1), &["Alt+Q"]),
    line("Block", "Semitone down", C::Transpose(-1), &["Alt+A"]),
    line("Block", "Octave up", C::Transpose(12), &["Alt+Shift+Q"]),
    line("Block", "Octave down", C::Transpose(-12), &["Alt+Shift+A"]),
    line("Block", "Set the instrument", C::SetInstrument, &["Alt+S"]),
    line("Block", "Set the volume typed last", C::SetVolume, &["Alt+V"]),
    line("Block", "Ramp the field under the cursor", C::Ramp, &["Alt+K"]),
    line("Block", "Ramp the effect's value", C::RampEffect, &["Alt+X"]),
    line("Block", "Scale or fade the volumes…", C::Scale, &["Alt+J"]),
    line("Block", "Feel: played by hand…", C::ByHand(Kind::Feel), &["Alt+W"]),
    line("Block", "Spread the chords…", C::ByHand(Kind::Spread), &["Alt+Shift+W"]),
    line("Block", "Phrase: volumes that swell…", C::ByHand(Kind::Phrase), &["Alt+Y"]),
    line("Block", "Double the length", C::Stretch, &["Alt+F"]),
    line("Block", "Halve the length", C::Shrink, &["Alt+G"]),
    line("Playing", "Play the pattern", C::PlayPattern, &["F6"]),
    line("Playing", "Play from the cursor", C::PlayFromCursor, &["F7"]),
    line("Playing", "Stop", C::Stop, &["F8"]),
    line("Playing", "Play the row and move on", C::PlayRow, &["Ctrl+Enter"]),
    Line { group: "Playing", label: "Play the row and move on", command: C::PlayRow, keys: &["8"], when: When::OnNote },
    Line { group: "Playing", label: "Play the note under the cursor", command: C::PlayNote, keys: &["4"], when: When::OnNote },
    line("Playing", "Render to a sample", C::Render, &["Ctrl+R"]),
    line("Playing", "Render to a file…", C::RenderFile, &["Ctrl+Shift+R"]),
    line("Pattern", "Next pattern", C::GoToPattern(1), &["Ctrl+Right", "[NumpadAdd]"]),
    line("Pattern", "Previous pattern", C::GoToPattern(-1), &["Ctrl+Left", "[NumpadSubtract]"]),
    line("Pattern", "Choose pattern…", C::ChoosePattern, &["Ctrl+P"]),
    line("Pattern", "New pattern", C::NewPattern, &["Ctrl+N"]),
    line("Pattern", "Copy of this pattern", C::CopyPattern, &["Ctrl+D"]),
    line("Pattern", "Delete pattern", C::DeletePattern, &["Ctrl+Shift+Delete"]),
    line("Pattern", "Rename…", C::RenamePattern, &["Ctrl+E"]),
    line("Pattern", "Number of rows…", C::Rows, &["Ctrl+L"]),
    line("Pattern", "Rows per beat…", C::RowsPerBeat, &["Ctrl+B"]),
    line("Pattern", "Double the resolution", C::DoubleResolution, &["Alt+Shift+F"]),
    line("Pattern", "Halve the resolution", C::HalveResolution, &["Alt+Shift+G"]),
    line("Pattern", "Side by side…", C::SideBySide, &["Ctrl+Shift+B"]),
    line("Pattern", "Small rows", C::SmallRows, &["Ctrl+Shift+L"]),
    line("Track", "Add track…", C::AddTrack, &["Ctrl+T"]),
    line("Track", "Remove track", C::RemoveTrack, &["Ctrl+Shift+T"]),
    line("Track", "Move track left", C::MoveTrack(-1), &["Ctrl+Shift+Left"]),
    line("Track", "Move track right", C::MoveTrack(1), &["Ctrl+Shift+Right"]),
    line("Track", "Rename…", C::RenameTrack, &["Ctrl+Shift+E"]),
    line("Track", "Instrument of the track…", C::TrackInstrument, &["Ctrl+Shift+I"]),
    line("Track", "Mute", C::MuteTrack, &["Ctrl+M"]),
    line("Track", "Mute all others", C::SoloTrack, &["Ctrl+Shift+M"]),
    line("Track", "Fold to a strip", C::Fold, &["Alt+T"]),
    line("Track", "Fold all others", C::FoldOthers, &["Alt+Shift+T"]),
    line("Column", "Add note column", C::AddNoteColumn, &["Ctrl+Shift+N"]),
    line("Column", "Add parameter column…", C::AddParamColumn, &["Ctrl+Shift+P"]),
    line("Column", "Remove column", C::RemoveColumn, &["Ctrl+Shift+X"]),
    line("Column", "Move column left", C::MoveColumn(-1), &["Alt+Shift+Left"]),
    line("Column", "Move column right", C::MoveColumn(1), &["Alt+Shift+Right"]),
    line("Column", "Shown parts…", C::Parts, &["Alt+H"]),
    line("Column", "Show instruments in the track", C::ShowPart(Part::Instrument), &["Ctrl+1"]),
    line("Column", "Show volumes in the track", C::ShowPart(Part::Volume), &["Ctrl+2"]),
    line("Column", "Show pans in the track", C::ShowPart(Part::Pan), &["Ctrl+3"]),
    line("Column", "Show delays in the track", C::ShowPart(Part::Delay), &["Ctrl+4"]),
    line("Column", "Show 0, 1, 2 effects in the track", C::ShowPart(Part::Effects), &["Ctrl+5"]),
    line("Column", "Two or four digits", C::Digits, &["Ctrl+Shift+D"]),
    line("Column", "Graph beside the digits", C::Graph, &["Ctrl+Shift+G"]),
];

/// What is no command of the menu, because it needs the key or the mouse itself.
const BY_HAND: &[(&str, &str, &str)] = &[
    ("Typing", "Z S X D C V G B H N J M", "Notes from the C of the octave on, by the place of the keys"),
    ("Typing", "Q 2 W 3 E R 5 T 6 Y 7 U I 9 O 0 P", "Notes from an octave higher on"),
    ("Typing", "Shift+piano keys", "A chord: each note goes into the next column of the track"),
    ("Typing", "0 to 9 on the octave", "Another octave for the note"),
    ("Typing", "0 to 9, A to F", "Instrument, volume, pan, delay, values: hex digits"),
    ("Typing", "A to Z, then two digits", "An effect"),
    ("Moving", "Arrows", "One field, or as many rows as the step"),
    ("Hand", "Alt+0 to Alt+9", "Set the step"),
    ("Hand", "MIDI keyboard, Record on", "Notes go to the row that is heard, or to the cursor while nothing plays"),
    ("Hand", "A knob, with Record on", "Moves of a parameter are written into its column, if the pattern has one"),
    ("Pattern", "Ctrl+R, Ctrl+Shift+R", "In the list of patterns: render the marked one to a sample, to a file"),
    ("Block", "Shift+arrows, pages, Home, End", "Mark while moving"),
    ("Mouse", "Click, drag", "Place the cursor, mark a block"),
    ("Mouse", "Drag a marked block", "Move it; with Ctrl: a copy of it"),
    ("Mouse", "Drag in a graph", "Draw values; with Shift: a straight line; with Ctrl: take them away"),
    ("Mouse", "Wheel", "Scroll rows; with Shift: tracks; with Ctrl: change the number under the pointer"),
    ("Mouse", "Click on a track's name", "Mute at its right end; twice: rename"),
    ("Mouse", "Right button", "This view's menu"),
];

impl Line {
    fn shortcuts(&self) -> impl Iterator<Item = Shortcut> + '_ {
        self.keys.iter().map(|key| key.parse().unwrap_or_else(|e| panic!("{e}")))
    }

    /// The one that menus show.
    pub fn shortcut(&self) -> Shortcut {
        self.shortcuts().next().expect("every command has a key")
    }
}

/// The table as the keyboard wants it: parsed once.
pub struct Bindings(Vec<(Shortcut, When, Command)>);

impl Default for Bindings {
    fn default() -> Self {
        let all = TABLE.iter().flat_map(|line| line.shortcuts().map(|key| (key, line.when, line.command)));
        let steps = (0..=9u8).map(|step| (format!("Alt+{step}").parse().expect("a shortcut"), When::Always, C::Step(step)));
        let menu = ("Esc".parse().expect("a shortcut"), When::Always, C::Menu);
        Self(all.chain(steps).chain([menu]).collect())
    }
}

impl Bindings {
    pub fn find(&self, event: &KeyEvent, stop: Stop) -> Option<Command> {
        let there = |when: When| match when {
            When::Always => true,
            When::OnNote => stop == Stop::Note,
            When::OnValue => matches!(stop, Stop::Value(_)),
        };
        let all = || self.0.iter().filter(|(key, when, _)| there(*when) && key.matches(event));
        // A sign counts with or without Shift; one that has a command of its own with Shift means that.
        all().find(|(key, ..)| key.mods == event.mods).or_else(|| all().next()).map(|(_, _, command)| *command)
    }
}

pub fn help() -> Vec<HelpLine> {
    let mut lines = Vec::new();
    for group in GROUPS.into_iter().chain(["Mouse"]) {
        lines.extend(BY_HAND.iter().filter(|(of, ..)| *of == group).map(|(_, keys, what)| HelpLine::new(group, keys, what)));
        for line in TABLE.iter().filter(|line| line.group == group) {
            let keys = line.keys.iter().filter_map(|key| said(key)).collect::<Vec<_>>().join(", ");
            lines.push(HelpLine::new(group, &keys, line.label.trim_end_matches('…')));
        }
        if group == "Hand" {
            lines.push(HelpLine::new(group, "Esc", "This view's menu"));
        }
    }
    lines
}

/// A key as a person reads it. Places that stand for a sign already named are left out.
fn said(key: &str) -> Option<String> {
    Some(match key {
        "`" => "` (under Esc)".to_owned(),
        "[IntlBackslash]" => "< (beside Shift)".to_owned(),
        "[NumpadMultiply]" => "Pad *".to_owned(),
        "[NumpadDivide]" => "Pad /".to_owned(),
        "[NumpadAdd]" => "Pad +".to_owned(),
        "[NumpadSubtract]" => "Pad -".to_owned(),
        key if key.contains('[') => return None,
        key => key.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_means_two_things_at_the_same_place() {
        let all = Bindings::default().0;
        for (i, (key, when, command)) in all.iter().enumerate() {
            for (other_key, other_when, other) in &all[..i] {
                let meet = when == other_when || *when == When::Always || *other_when == When::Always;
                assert!(!(meet && key == other_key), "{key} is both {command:?} and {other:?}");
            }
        }
    }

    #[test]
    fn the_program_keeps_its_own_keys() {
        for line in TABLE.iter().filter(|line| line.group != "Playing") {
            for key in line.shortcuts() {
                let text = key.to_string();
                let taken = ["Ctrl+S", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+Q"].contains(&text.as_str());
                assert!(!taken && !text.contains('F') || text.ends_with("+F"), "{text} for {} is the program's", line.label);
            }
        }
    }

    #[test]
    fn every_command_stands_under_a_group_of_the_menu_and_in_the_help() {
        let help = help();
        for line in TABLE {
            assert!(GROUPS.contains(&line.group), "{}", line.label);
            let found = help.iter().any(|help| help.what == line.label.trim_end_matches('…') && !help.keys.is_empty());
            assert!(found, "{} is not in the help", line.label);
        }
    }
}
