//! Every command of the arrangement with its keys: for the keyboard, the menu and the help screen.

use hum_screen::input::{Key, KeyEvent, Shortcut, ShortcutKey};
use hum_ui::HelpLine;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    Earlier, Later, LaneBefore, LaneAfter, PageBack, PageOn, SongStart, SongEnd, EdgeBefore, EdgeAfter, MarkerBefore, MarkerAfter,
    MarkEarlier, MarkLater, MarkLaneBefore, MarkLaneAfter, MarkPageBack, MarkPageOn, Pick, PickAll, Unmark,
    Open, ChoosePattern, NewPattern, OwnPattern, Cut, Copy, Paste, Duplicate, Delete, Split, Mute, Details,
    MoveEarlier, MoveLater, NudgeEarlier, NudgeLater, MoveLaneBefore, MoveLaneAfter, Shorter, Longer, OwnLength,
    Import, ChooseSample, Louder, Softer, FadeIn, FadeOut, Reverse,
    InsertHere, RemoveHere, InsertAll, RemoveAll, LoopHere, LoopOnOff, Marker, RemoveMarker,
    AddLane, RemoveLane, RenameLane, LaneEarlier, LaneLater, MuteLane, SoloLane, LaneSmaller, LaneLarger,
    AddEnvelope, NextEnvelope, HideEnvelope, RemoveEnvelope, SetPoint, Shape, RemovePoint,
    ClipToSample, ClipToFile, PatternToSample, PatternToFile, RangeToSample, RangeToFile, SongToSample, SongToFile,
    Finer, Coarser, ZoomIn, ZoomOut, WholeSong, Follow, Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Moving,
    Marking,
    Clips,
    Sound,
    Time,
    Lanes,
    Envelopes,
    Render,
    View,
}

impl Group {
    pub const ALL: [Group; 9] = [
        Group::Clips, Group::Sound, Group::Time, Group::Lanes, Group::Envelopes, Group::Render, Group::View, Group::Marking,
        Group::Moving,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Group::Moving => "Moving",
            Group::Marking => "Marking",
            Group::Clips => "Clips",
            Group::Sound => "Sound",
            Group::Time => "Time, loop, markers",
            Group::Lanes => "Lanes",
            Group::Envelopes => "Envelopes",
            Group::Render => "Render",
            Group::View => "View",
        }
    }
}

pub struct Entry {
    pub cmd: Cmd,
    pub group: Group,
    /// Divided by commas, the one to show first. Written for time running down: turned, the arrows turn too.
    pub keys: &'static str,
    pub what: &'static str,
}

const fn e(group: Group, cmd: Cmd, keys: &'static str, what: &'static str) -> Entry {
    Entry { cmd, group, keys, what }
}

use Group::*;

pub const TABLE: &[Entry] = &[
    e(Moving, Cmd::Earlier, "Up", "A row earlier"),
    e(Moving, Cmd::Later, "Down", "A row later"),
    e(Moving, Cmd::LaneBefore, "Left,Shift+Tab", "The lane before"),
    e(Moving, Cmd::LaneAfter, "Right,Tab", "The lane after"),
    e(Moving, Cmd::PageBack, "PageUp", "Four bars earlier"),
    e(Moving, Cmd::PageOn, "PageDown", "Four bars later"),
    e(Moving, Cmd::SongStart, "Home", "The song's start"),
    e(Moving, Cmd::SongEnd, "End", "The song's end"),
    e(Moving, Cmd::EdgeBefore, "Ctrl+Up", "The clip edge or point before"),
    e(Moving, Cmd::EdgeAfter, "Ctrl+Down", "The clip edge or point after"),
    e(Moving, Cmd::MarkerBefore, "Shift+J", "The marker before"),
    e(Moving, Cmd::MarkerAfter, "J", "The marker after"),
    e(Marking, Cmd::MarkEarlier, "Shift+Up", "Mark a row earlier"),
    e(Marking, Cmd::MarkLater, "Shift+Down", "Mark a row later"),
    e(Marking, Cmd::MarkLaneBefore, "Shift+Left", "Mark the lane before"),
    e(Marking, Cmd::MarkLaneAfter, "Shift+Right", "Mark the lane after"),
    e(Marking, Cmd::MarkPageBack, "Shift+PageUp", "Mark four bars earlier"),
    e(Marking, Cmd::MarkPageOn, "Shift+PageDown", "Mark four bars later"),
    e(Marking, Cmd::Pick, "Ctrl+Space", "Pick this clip too, or leave it"),
    e(Marking, Cmd::PickAll, "Ctrl+A", "Pick the lane; again: every clip"),
    e(Marking, Cmd::Unmark, "U,Alt+U", "Forget what is marked and picked"),
    e(Clips, Cmd::Open, "Enter,G", "Open the pattern or the sample"),
    e(Clips, Cmd::ChoosePattern, "P", "Put a pattern here, from a list"),
    e(Clips, Cmd::NewPattern, "N", "New pattern here"),
    e(Clips, Cmd::OwnPattern, "Shift+N", "Give the clip a copy of its pattern"),
    e(Clips, Cmd::Cut, "Ctrl+X", "Cut"),
    e(Clips, Cmd::Copy, "Ctrl+C", "Copy"),
    e(Clips, Cmd::Paste, "Ctrl+V", "Paste"),
    e(Clips, Cmd::Duplicate, "Ctrl+D", "Duplicate behind itself"),
    e(Clips, Cmd::Delete, "Delete,.", "Delete"),
    e(Clips, Cmd::Split, "S", "Split at the cursor"),
    e(Clips, Cmd::Mute, "M", "Mute"),
    e(Clips, Cmd::Details, "Q", "Details: start, length, gain, pitch"),
    e(Clips, Cmd::MoveEarlier, "Alt+Up", "Move a row earlier"),
    e(Clips, Cmd::MoveLater, "Alt+Down", "Move a row later"),
    e(Clips, Cmd::NudgeEarlier, "Shift+Alt+Up", "Nudge a hair earlier"),
    e(Clips, Cmd::NudgeLater, "Shift+Alt+Down", "Nudge a hair later"),
    e(Clips, Cmd::MoveLaneBefore, "Alt+Left", "Move to the lane before"),
    e(Clips, Cmd::MoveLaneAfter, "Alt+Right", "Move to the lane after"),
    e(Clips, Cmd::Shorter, "Ctrl+Shift+Up", "Shorter by a row"),
    e(Clips, Cmd::Longer, "Ctrl+Shift+Down", "Longer by a row"),
    e(Clips, Cmd::OwnLength, "T", "As long as its pattern or sample"),
    e(Sound, Cmd::Import, "I", "Import a sound file here"),
    e(Sound, Cmd::ChooseSample, "O", "Put a sample here, from a list"),
    e(Sound, Cmd::Louder, "Ctrl+Shift+Right", "Clip louder by 1 dB"),
    e(Sound, Cmd::Softer, "Ctrl+Shift+Left", "Clip softer by 1 dB"),
    e(Sound, Cmd::FadeIn, "Alt+Home", "Fade in until the cursor"),
    e(Sound, Cmd::FadeOut, "Alt+End", "Fade out from the cursor"),
    e(Sound, Cmd::Reverse, "X", "Play backwards"),
    e(Time, Cmd::InsertHere, "Insert", "Insert a row or the block, this lane"),
    e(Time, Cmd::RemoveHere, "Backspace", "Take out a row or the block, this lane"),
    e(Time, Cmd::InsertAll, "Ctrl+Insert,Ctrl+I", "Insert a row or the block, all lanes"),
    e(Time, Cmd::RemoveAll, "Ctrl+Backspace", "Take out a row or the block, all lanes"),
    e(Time, Cmd::LoopHere, "L", "Loop the block or the clip"),
    e(Time, Cmd::LoopOnOff, "Shift+L", "Loop on or off"),
    e(Time, Cmd::Marker, "K", "Set or rename the marker here"),
    e(Time, Cmd::RemoveMarker, "Shift+K", "Remove the marker here"),
    e(Lanes, Cmd::AddLane, "Ctrl+Enter", "Add a lane"),
    e(Lanes, Cmd::RemoveLane, "Ctrl+Delete", "Remove this lane"),
    e(Lanes, Cmd::RenameLane, "R", "Rename this lane"),
    e(Lanes, Cmd::LaneEarlier, "Ctrl+Left", "Move this lane one before"),
    e(Lanes, Cmd::LaneLater, "Ctrl+Right", "Move this lane one after"),
    e(Lanes, Cmd::MuteLane, "Ctrl+M", "Mute this lane"),
    e(Lanes, Cmd::SoloLane, "Ctrl+L", "Solo this lane"),
    e(Lanes, Cmd::LaneSmaller, "Alt+PageUp", "Show this lane smaller"),
    e(Lanes, Cmd::LaneLarger, "Alt+PageDown", "Show this lane larger"),
    e(Envelopes, Cmd::AddEnvelope, "V", "Add an envelope to this lane"),
    e(Envelopes, Cmd::NextEnvelope, "W", "Edit the next envelope of the lane; last: none"),
    e(Envelopes, Cmd::HideEnvelope, "H", "Hide or show this envelope, or all of the lane"),
    e(Envelopes, Cmd::RemoveEnvelope, "Shift+V", "Remove this envelope"),
    e(Envelopes, Cmd::SetPoint, "Shift+Enter", "Point at the cursor, value typed"),
    e(Envelopes, Cmd::Shape, "Y", "Shape after the point: line, hold, smooth"),
    e(Envelopes, Cmd::RemovePoint, "Shift+Delete", "Remove the point at the cursor"),
    e(Render, Cmd::ClipToSample, "Ctrl+R", "What plays during the clip, to a sample"),
    e(Render, Cmd::ClipToFile, "", "What plays during the clip, to a file"),
    e(Render, Cmd::PatternToSample, "Shift+R", "The clip's pattern alone, to a sample"),
    e(Render, Cmd::PatternToFile, "", "The clip's pattern alone, to a file"),
    e(Render, Cmd::RangeToSample, "Alt+R", "The marked range, to a sample"),
    e(Render, Cmd::RangeToFile, "", "The marked range, to a file"),
    e(Render, Cmd::SongToSample, "", "The whole song, to a sample"),
    e(Render, Cmd::SongToFile, "", "The whole song, to a file"),
    e(View, Cmd::Finer, "Ctrl+PageUp,-", "Shorter rows, finer grid"),
    e(View, Cmd::Coarser, "Ctrl+PageDown,+", "Longer rows, coarser grid"),
    e(View, Cmd::ZoomIn, "Ctrl++,Ctrl+=", "Zoom in"),
    e(View, Cmd::ZoomOut, "Ctrl+-", "Zoom out"),
    e(View, Cmd::WholeSong, "Z", "The whole song on screen, and back"),
    e(View, Cmd::Follow, "ScrollLock", "Follow what plays"),
    e(View, Cmd::Turn, "F11", "Turn: time down, or to the right"),
];

/// What is typed or done with the mouse, and stands in no menu.
const MORE: &[(&str, &str, &str)] = &[
    ("Clips", "0-9 A-F", "Two digits: put that pattern here; over a block: fill it"),
    ("Envelopes", "0-9 -", "While an envelope is edited: type the value at the cursor"),
    ("Envelopes", "Alt+Arrows", "While an envelope is edited: move the point in time"),
    ("Mouse", "Click", "Cursor there; Shift: pick one more clip"),
    ("Mouse", "Double click", "Open the clip, or choose a pattern for an empty place"),
    ("Mouse", "Drag a clip", "Move it. Shift: off the grid. Ctrl: a copy"),
    ("Mouse", "Drag an end", "Trim sound, repeat or cut a pattern"),
    ("Mouse", "Drag the top edge", "Gain of a sound clip; at its corners: the fades"),
    ("Mouse", "Drag an empty place", "Mark a block"),
    ("Mouse", "Drag the ruler", "Set the loop"),
    ("Mouse", "Click an envelope", "Add a point and drag it; right button on a point: remove it"),
    ("Mouse", "Wheel", "Scroll. Shift: lanes. Ctrl: zoom"),
    ("Mouse", "Right button", "This menu"),
];

pub fn shortcuts(entry: &Entry, across: bool) -> impl Iterator<Item = Shortcut> {
    let keys = entry.keys.split(',').filter(|key| !key.is_empty());
    keys.map(move |key| turned(key.parse().unwrap_or_else(|e| panic!("{e}")), across))
}

/// Up is earlier when time runs down; when it runs right, left is.
fn turned(shortcut: Shortcut, across: bool) -> Shortcut {
    let key = match shortcut.key {
        ShortcutKey::Key(key) if across => ShortcutKey::Key(turned_key(key)),
        key => key,
    };
    Shortcut { key, ..shortcut }
}

fn turned_key(key: Key) -> Key {
    match key {
        Key::Up => Key::Left,
        Key::Left => Key::Up,
        Key::Down => Key::Right,
        Key::Right => Key::Down,
        key => key,
    }
}

pub fn find(event: &KeyEvent, across: bool) -> Option<Cmd> {
    TABLE.iter().find(|entry| shortcuts(entry, across).any(|shortcut| shortcut.matches(event))).map(|entry| entry.cmd)
}

pub fn help(across: bool) -> Vec<HelpLine> {
    let groups = [Moving, Marking, Clips, Sound, Time, Lanes, Envelopes, Render, View];
    let mut lines = Vec::new();
    for group in groups {
        for entry in TABLE.iter().filter(|entry| entry.group == group) {
            let keys: Vec<String> = shortcuts(entry, across).map(|shortcut| shortcut.to_string()).collect();
            let keys = if keys.is_empty() { "Esc, menu".to_owned() } else { keys.join(", ") };
            lines.push(HelpLine::new(group.name(), &keys, entry.what));
        }
        for (_, keys, what) in MORE.iter().filter(|more| more.0 == group.name()) {
            lines.push(HelpLine::new(group.name(), keys, what));
        }
    }
    lines.extend(MORE.iter().filter(|more| more.0 == "Mouse").map(|(group, keys, what)| HelpLine::new(group, keys, what)));
    lines.push(HelpLine::new("View", "Esc", "The menu, with every command"));
    lines
}
