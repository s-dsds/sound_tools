//! Every command of the view with its key: the menu, the help screen and the keyboard all read this table.

use hum_screen::input::{KeyEvent, Mods, Shortcut};
use hum_screen::widgets::MenuItem;
use hum_ui::HelpLine;

/// Ways to move the cursor. With shift each of them selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Left,
    Right,
    ScreenLeft,
    ScreenRight,
    ZeroLeft,
    ZeroRight,
    Start,
    End,
    MarkLeft,
    MarkRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Go(Go),
    GoTo,
    ZoomIn,
    ZoomOut,
    ZoomAll,
    ZoomSelection,
    ZoomClosest,
    Taller,
    Flatter,
    Channels,
    Units,
    Numbers,
    // Selecting.
    SelectAll,
    SelectNone,
    SelectSlice,
    SelectBefore,
    SnapSelection,
    SelectionDouble,
    SelectionHalf,
    SelectionLeft,
    SelectionRight,
    // Hearing.
    Play,
    PlayLooped,
    PlayAll,
    PlayLoop,
    PlayJoin,
    // Editing.
    Cut,
    Copy,
    Paste,
    PasteOver,
    PasteMix,
    Delete,
    Crop,
    Silence,
    InsertSilence,
    Again,
    // Level.
    Amplify,
    Gain,
    Normalise,
    NormaliseTo,
    FadeIn,
    FadeOut,
    FadeCurve,
    Invert,
    RemoveDc,
    Bits,
    // Time, pitch and channels.
    Reverse,
    Pitch,
    Shift,
    Stretch,
    StretchBeats,
    StretchWay,
    Rate,
    SwapChannels,
    ToMono,
    ToStereo,
    Through,
    // Repairs.
    Repair,
    FindClicks,
    // Loop.
    LoopSet,
    LoopStart,
    LoopEnd,
    LoopMode,
    LoopFind,
    LoopFade,
    LoopOff,
    CutBeforeLoop,
    CutAfterLoop,
    // Slices.
    SliceAdd,
    SliceRemove,
    SliceHits,
    SliceEven,
    SliceBeats,
    SliceSnap,
    SliceSnapAll,
    SliceClear,
    ToSampler,
    ToLayer,
    ToPattern,
    ToSamples,
    // The pool.
    Previous,
    Next,
    MoveUp,
    MoveDown,
    Rename,
    Duplicate,
    Remove,
    NewFromSelection,
    ToTimeline,
    Import,
    ImportRaw,
    Replace,
    Export,
    Root,
    Tune,
    GuessRoot,
}

/// What must be there for a command to do anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Nothing,
    /// A sample in the pool.
    Sample,
    /// Its sound, loaded.
    Sound,
    Selection,
    Stereo,
    Clip,
    Loop,
    Slices,
}

impl Need {
    /// Why nothing happened.
    pub fn missing(self) -> &'static str {
        match self {
            Need::Nothing => "",
            Need::Sample => "There is no sample",
            Need::Sound => "There is no sound yet",
            Need::Selection => "Select a part first",
            Need::Stereo => "This sample is mono",
            Need::Clip => "Nothing was cut or copied yet",
            Need::Loop => "This sample has no loop",
            Need::Slices => "This sample has no slices",
        }
    }
}

pub struct Row {
    pub group: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub cmd: Cmd,
    pub need: Need,
}

const fn row(group: &'static str, key: &'static str, label: &'static str, cmd: Cmd, need: Need) -> Row {
    Row { group, key, label, cmd, need }
}

const MOVE: &str = "Move";
const LOOK: &str = "Look";
const SELECT: &str = "Select";
const HEAR: &str = "Listen";
const EDIT: &str = "Edit";
const LEVEL: &str = "Level";
const TIME: &str = "Time, pitch, channels";
const REPAIR: &str = "Repair";
const LOOP: &str = "Loop";
const SLICE: &str = "Slices";
const PLAY: &str = "Play it from keys";
const POOL: &str = "Sample";
const FILE: &str = "In and out";

use Need::*;

pub const TABLE: &[Row] = &[
    row(MOVE, "Left", "One pixel left", Cmd::Go(Go::Left), Sound),
    row(MOVE, "Right", "One pixel right", Cmd::Go(Go::Right), Sound),
    row(MOVE, "Ctrl+Left", "One screen left", Cmd::Go(Go::ScreenLeft), Sound),
    row(MOVE, "Ctrl+Right", "One screen right", Cmd::Go(Go::ScreenRight), Sound),
    row(MOVE, "Alt+Left", "Zero crossing before", Cmd::Go(Go::ZeroLeft), Sound),
    row(MOVE, "Alt+Right", "Zero crossing after", Cmd::Go(Go::ZeroRight), Sound),
    row(MOVE, "PageUp", "Slice or marker before", Cmd::Go(Go::MarkLeft), Sound),
    row(MOVE, "PageDown", "Slice or marker after", Cmd::Go(Go::MarkRight), Sound),
    row(MOVE, "Home", "Start", Cmd::Go(Go::Start), Sound),
    row(MOVE, "End", "End", Cmd::Go(Go::End), Sound),
    row(MOVE, "Ctrl+G", "Go to a place, or type a selection…", Cmd::GoTo, Sound),
    row(LOOK, "Up", "Zoom in", Cmd::ZoomIn, Sound),
    row(LOOK, "Down", "Zoom out", Cmd::ZoomOut, Sound),
    row(LOOK, "Ctrl+Up", "Zoom to the selection", Cmd::ZoomSelection, Selection),
    row(LOOK, "Ctrl+Down", "Show everything", Cmd::ZoomAll, Sound),
    row(LOOK, "Alt+Up", "Single samples (the mouse draws)", Cmd::ZoomClosest, Sound),
    row(LOOK, "Shift+Up", "Taller wave", Cmd::Taller, Sound),
    row(LOOK, "Shift+Down", "Flatter wave", Cmd::Flatter, Sound),
    row(LOOK, "Alt+O", "One wave or both channels", Cmd::Channels, Sample),
    row(LOOK, "Alt+U", "Ruler in seconds or beats", Cmd::Units, Sample),
    row(LOOK, "Alt+S", "More of the numbers below, in a small window", Cmd::Numbers, Sample),
    row(SELECT, "Ctrl+A", "Everything", Cmd::SelectAll, Sound),
    row(SELECT, "Ctrl+D", "Nothing", Cmd::SelectNone, Sound),
    row(SELECT, "Ctrl+E", "The slice at the cursor", Cmd::SelectSlice, Sound),
    row(SELECT, "Ctrl+B", "Move both ends to zero crossings", Cmd::SnapSelection, Selection),
    row(SELECT, "Ctrl+Shift+Up", "Twice as long", Cmd::SelectionDouble, Selection),
    row(SELECT, "Ctrl+Shift+Down", "Half as long", Cmd::SelectionHalf, Selection),
    row(SELECT, "Alt+PageDown", "On by its own length", Cmd::SelectionRight, Selection),
    row(SELECT, "Alt+PageUp", "Back by its own length", Cmd::SelectionLeft, Selection),
    row(SELECT, "Backspace", "The selection before this one", Cmd::SelectBefore, Sound),
    row(HEAR, "Space", "Play the selection or from the cursor; stop", Cmd::Play, Sound),
    row(HEAR, "Shift+Space", "The same, round and round", Cmd::PlayLooped, Sound),
    row(HEAR, "Enter", "Play everything", Cmd::PlayAll, Sound),
    row(HEAR, "Ctrl+Space", "Play the loop", Cmd::PlayLoop, Loop),
    row(HEAR, "Ctrl+J", "Hear the join without the selection", Cmd::PlayJoin, Selection),
    row(EDIT, "Ctrl+X", "Cut", Cmd::Cut, Sound),
    row(EDIT, "Ctrl+C", "Copy", Cmd::Copy, Sound),
    row(EDIT, "Ctrl+V", "Paste in", Cmd::Paste, Clip),
    row(EDIT, "Ctrl+Shift+V", "Paste over", Cmd::PasteOver, Clip),
    row(EDIT, "Ctrl+M", "Mix paste", Cmd::PasteMix, Clip),
    row(EDIT, "Delete", "Delete", Cmd::Delete, Sound),
    row(EDIT, "Ctrl+T", "Crop to the selection", Cmd::Crop, Selection),
    row(EDIT, "Alt+Delete", "Silence", Cmd::Silence, Sound),
    row(EDIT, "Ctrl+Insert", "Insert silence…", Cmd::InsertSilence, Sound),
    row(EDIT, "Ctrl+R", "Do the last edit again", Cmd::Again, Sound),
    row(LEVEL, "Alt+M", "Amplify in percent, far into distortion…", Cmd::Amplify, Sound),
    row(LEVEL, "Alt+J", "Gain in dB…", Cmd::Gain, Sound),
    row(LEVEL, "Ctrl+N", "Normalise", Cmd::Normalise, Sound),
    row(LEVEL, "Ctrl+Shift+N", "Normalise to…", Cmd::NormaliseTo, Sound),
    row(LEVEL, "Ctrl+F", "Fade in", Cmd::FadeIn, Sound),
    row(LEVEL, "Ctrl+Shift+F", "Fade out", Cmd::FadeOut, Sound),
    row(LEVEL, "Alt+F", "Another curve for fades", Cmd::FadeCurve, Sample),
    row(LEVEL, "Alt+I", "Invert", Cmd::Invert, Sound),
    row(LEVEL, "Alt+H", "Centre (remove DC)", Cmd::RemoveDc, Sound),
    row(LEVEL, "Alt+Q", "Reduce bits…", Cmd::Bits, Sound),
    row(TIME, "Alt+G", "Reverse", Cmd::Reverse, Sound),
    row(TIME, "Alt+T", "Speed by semitones…", Cmd::Pitch, Sound),
    row(TIME, "Alt+Shift+T", "Pitch by semitones, same length…", Cmd::Shift, Sound),
    row(TIME, "Ctrl+Shift+T", "Time-stretch by percent…", Cmd::Stretch, Sound),
    row(TIME, "Ctrl+Shift+B", "Time-stretch to beats…", Cmd::StretchBeats, Sound),
    row(TIME, "Alt+C", "Another way to stretch", Cmd::StretchWay, Sample),
    row(TIME, "Alt+E", "Resample to a rate…", Cmd::Rate, Sound),
    row(TIME, "Ctrl+W", "Swap channels", Cmd::SwapChannels, Stereo),
    row(TIME, "Ctrl+1", "To mono", Cmd::ToMono, Stereo),
    row(TIME, "Ctrl+2", "To stereo", Cmd::ToStereo, Sound),
    row(TIME, "Ctrl+P", "Process through effects…", Cmd::Through, Sound),
    row(REPAIR, "Alt+X", "Repair the selection as a click", Cmd::Repair, Selection),
    row(REPAIR, "Alt+Shift+X", "Find clicks and step through them", Cmd::FindClicks, Sound),
    row(LOOP, "Ctrl+L", "Loop the selection", Cmd::LoopSet, Sound),
    row(LOOP, "Ctrl+Home", "Loop starts at the cursor", Cmd::LoopStart, Sound),
    row(LOOP, "Ctrl+End", "Loop ends at the cursor", Cmd::LoopEnd, Sound),
    row(LOOP, "Alt+W", "Forward or ping-pong", Cmd::LoopMode, Loop),
    row(LOOP, "Ctrl+U", "Find a good end; again for the next best", Cmd::LoopFind, Loop),
    row(LOOP, "Alt+V", "Crossfade the loop…", Cmd::LoopFade, Loop),
    row(LOOP, "Alt+B", "Cut away before the loop", Cmd::CutBeforeLoop, Loop),
    row(LOOP, "Alt+L", "Cut away after the loop", Cmd::CutAfterLoop, Loop),
    row(LOOP, "Ctrl+Shift+L", "No loop", Cmd::LoopOff, Loop),
    row(SLICE, "Insert", "Slice at the cursor", Cmd::SliceAdd, Sound),
    row(SLICE, "Ctrl+Delete", "Remove the nearest slice point", Cmd::SliceRemove, Slices),
    row(SLICE, "Ctrl+H", "Slice by hits", Cmd::SliceHits, Sound),
    row(SLICE, "Ctrl+Shift+H", "Slice evenly…", Cmd::SliceEven, Sound),
    row(SLICE, "Alt+Shift+H", "Slice by beats…", Cmd::SliceBeats, Sound),
    row(SLICE, "Alt+Z", "Nearest point to a zero crossing", Cmd::SliceSnap, Slices),
    row(SLICE, "Alt+Shift+Z", "All points to zero crossings", Cmd::SliceSnapAll, Slices),
    row(SLICE, "Ctrl+Shift+Delete", "Remove all slice points", Cmd::SliceClear, Slices),
    row(PLAY, "Alt+1", "To a new instrument, slices on keys", Cmd::ToSampler, Sample),
    row(PLAY, "Alt+5", "To a layer of the instrument in hand", Cmd::ToLayer, Sample),
    row(PLAY, "Alt+2", "Slices to a pattern", Cmd::ToPattern, Slices),
    row(PLAY, "Alt+3", "Slices to samples", Cmd::ToSamples, Slices),
    row(POOL, "Ctrl+PageUp", "Sample before", Cmd::Previous, Sample),
    row(POOL, "Ctrl+PageDown", "Sample after", Cmd::Next, Sample),
    row(POOL, "Ctrl+Shift+PageUp", "Move up in the list", Cmd::MoveUp, Sample),
    row(POOL, "Ctrl+Shift+PageDown", "Move down in the list", Cmd::MoveDown, Sample),
    row(POOL, "Alt+N", "Name…", Cmd::Rename, Sample),
    row(POOL, "Alt+P", "Copy to a new slot", Cmd::Duplicate, Sample),
    row(POOL, "Alt+D", "Delete the sample", Cmd::Remove, Sample),
    row(POOL, "Alt+K", "Root key…", Cmd::Root, Sample),
    row(POOL, "Alt+Shift+K", "Fine tune…", Cmd::Tune, Sample),
    row(POOL, "Ctrl+K", "Hear the root key from the sound", Cmd::GuessRoot, Sound),
    row(FILE, "Ctrl+O", "Load a sound…", Cmd::Import, Nothing),
    row(FILE, "Ctrl+Shift+O", "Load any file as raw sound…", Cmd::ImportRaw, Nothing),
    row(FILE, "Alt+R", "Another file for this sample…", Cmd::Replace, Sample),
    row(FILE, "Ctrl+Shift+E", "Save the selection or everything as WAV…", Cmd::Export, Sample),
    row(FILE, "Ctrl+Shift+C", "New sample from the selection", Cmd::NewFromSelection, Sound),
    row(FILE, "Alt+4", "To the timeline, at its cursor", Cmd::ToTimeline, Sample),
];

/// Keys that are no commands of the menu.
const MORE: &[(&str, &str, &str)] = &[
    (SELECT, "Shift + any move", "Select from the cursor to there"),
    (HEAR, "Z S X D C … Q 2 W", "Play it on the piano keys: the selection, else the slice at the cursor"),
    (HEAR, "1 to 0", "Play slice 1 to 10, with Shift 11 to 20 (once there are slices)"),
    (POOL, "Tab", "Between the list and the wave"),
    ("Mouse", "Drag", "Select; pull an end of the selection; pull a flag above the wave"),
    ("Mouse", "Drag, single samples", "Draw them; with Shift select"),
    ("Mouse", "Double click", "Select the slice"),
    ("Mouse", "Wheel", "Zoom; with Shift scroll, with Ctrl taller and flatter"),
    ("Mouse", "Drag the overview", "Scroll"),
    ("Mouse", "Wheel on the numbers", "More of them, in a small window"),
    ("Mouse", "Right button", "All commands (as Esc)"),
];

pub fn groups() -> Vec<&'static str> {
    let mut groups: Vec<&str> = TABLE.iter().map(|row| row.group).collect();
    groups.dedup();
    groups
}

pub fn help() -> Vec<HelpLine> {
    let mut lines = Vec::new();
    for group in groups().into_iter().chain(["Mouse"]) {
        lines.extend(TABLE.iter().filter(|row| row.group == group).map(|row| HelpLine::new(group, row.key, row.label)));
        lines.extend(MORE.iter().filter(|more| more.0 == group).map(|more| HelpLine::new(group, more.1, more.2)));
    }
    lines
}

pub fn need(cmd: Cmd) -> Need {
    TABLE.iter().find(|row| row.cmd == cmd).map_or(Need::Nothing, |row| row.need)
}

/// What a menu entry leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Group(&'static str),
    Run(Cmd),
}

pub fn group_items() -> Vec<MenuItem<Entry>> {
    groups().into_iter().map(|group| MenuItem::new(&format!("{group:<22} ▸"), Entry::Group(group))).collect()
}

pub fn command_items(group: &str, has: impl Fn(Need) -> bool) -> Vec<MenuItem<Entry>> {
    let rows = TABLE.iter().filter(|row| row.group == group);
    rows.map(|row| MenuItem::new(row.label, Entry::Run(row.cmd)).with_shortcut(row.key).enabled(has(row.need))).collect()
}

/// The table's keys, read once.
pub struct Keys(Vec<(Shortcut, Cmd)>);

impl Default for Keys {
    fn default() -> Self {
        Self(TABLE.iter().map(|row| (row.key.parse().unwrap_or_else(|e| panic!("{e}")), row.cmd)).collect())
    }
}

impl Keys {
    pub fn command(&self, event: &KeyEvent) -> Option<Cmd> {
        self.0.iter().find(|(shortcut, _)| shortcut.matches(event)).map(|(_, cmd)| *cmd)
    }

    /// A move with shift held: selects.
    pub fn move_with_shift(&self, event: &KeyEvent) -> Option<Go> {
        if !event.mods.shift {
            return None;
        }
        let plain = KeyEvent { mods: Mods { shift: false, ..event.mods }, ..event.clone() };
        match self.command(&plain) {
            Some(Cmd::Go(go)) => Some(go),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hum_screen::input::Key;

    #[test]
    fn no_key_stands_for_two_commands_and_none_is_the_programs_own() {
        let keys = Keys::default();
        for (i, (key, cmd)) in keys.0.iter().enumerate() {
            assert!(keys.0[..i].iter().all(|(other, _)| other != key), "{key} is there twice");
            assert_eq!(keys.command(&key.event()), Some(*cmd), "{key}");
            for own in ["Ctrl+S", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+Q"] {
                assert_ne!(*key, own.parse().unwrap());
            }
        }
    }

    #[test]
    fn no_move_with_shift_is_another_command() {
        let keys = Keys::default();
        for (key, _) in keys.0.iter().filter(|(_, cmd)| matches!(cmd, Cmd::Go(_))) {
            let shifted = Shortcut { mods: key.mods | Mods::SHIFT, ..*key };
            assert_eq!(keys.command(&shifted.event()), None, "{shifted}");
            assert!(keys.move_with_shift(&shifted.event()).is_some());
        }
    }

    #[test]
    fn letters_without_modifiers_are_left_to_the_piano() {
        for (key, _) in Keys::default().0 {
            assert!(!(key.mods.is_none() && matches!(key.key, hum_screen::input::ShortcutKey::Key(Key::Char(_)))), "{key}");
        }
    }

    #[test]
    fn a_group_of_commands_fits_a_small_screen() {
        for group in groups() {
            assert!(command_items(group, |_| true).len() <= 40, "{group}");
        }
        assert!(help().len() > TABLE.len());
    }
}
