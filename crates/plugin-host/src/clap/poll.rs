//! What the main thread does for the plugin from time to time, and what the application hears about it.

use super::shared::lock;
use super::{watch, Plugin};
use crate::{EditorSize, FdWatch, Tail};
use clack_extensions::audio_ports::AudioPortRescanFlags;
use clack_extensions::gui::GuiSize;
use clack_extensions::params::{ParamClearFlags, ParamRescanFlags};
use clack_extensions::timer::TimerId;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamChange {
    /// The user took hold of it.
    Begin,
    /// A plain value. May also come without a gesture around it.
    Value(f64),
    /// Always follows a `Begin`, even if the plugin forgot it as its editor closed.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Warning,
    Error,
    /// The plugin complains about this crate or the application.
    HostMisbehaving,
    PluginMisbehaving,
}

/// Something the application should know. Whatever it is about has already been read again.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// The plugin moved a parameter by itself, mostly because the user did so in its editor. Not to be sent back.
    /// The same change, with its frame, is among the events of the block.
    Param { id: u32, change: ParamChange },
    /// `values`: ask for the values again. `texts`: they are written in another way. `infos`: names, modules or what
    /// is hidden. `all`: parameters came or went, or their ranges changed.
    ParamsRescanned { values: bool, texts: bool, infos: bool, all: bool },
    /// The plugin asks to forget the curves or the modulation of a parameter.
    ParamCleared { id: u32, automation: bool, modulation: bool },
    /// The state is not the one that was saved last.
    StateDirty,
    LatencyChanged(u32),
    TailChanged(Tail),
    NoteNamesChanged,
    /// [`Plugin::sounds`] is another list. A sound that was loaded is no reason for this notice.
    SoundsChanged,
    /// Which ports there are, their names or their channels.
    AudioPortsChanged,
    NotePortsChanged,
    /// Get the processor back from the audio thread and call [`Plugin::restart`]. Changes that need it, such as other
    /// ports or another latency, are announced afterwards.
    RestartWanted,
    /// The window around the editor should get this size. Then call [`Plugin::resize_editor`] with it.
    EditorResize(EditorSize),
    /// Ask [`Plugin::editor_can_resize`] again.
    EditorResizeHintsChanged,
    /// The plugin would like its editor to be shown (true) or hidden (false).
    EditorShow(bool),
    /// The user closed the window of a floating editor. It is gone, as after [`Plugin::close_editor`].
    EditorClosed,
    /// [`Plugin::fds`] or [`Plugin::next_timer`] is not what it was.
    WatchesChanged,
    Log { level: LogLevel, text: String },
    /// So many messages came too fast.
    LogLost(usize),
}

impl Plugin {
    /// Does what the plugin asked for and tells what happened. To be called from the main thread's event loop, some
    /// thirty times a second or when the waker calls, a file descriptor is ready or a timer is due.
    pub fn poll(&mut self) -> Vec<Notice> {
        self.shared.sleep();
        if self.shared.callback.swap(false, SeqCst) {
            self.instance.borrow_mut().call_on_main_thread_callback();
        }
        self.run_watches();
        if !self.is_active() && self.shared.flush.swap(false, SeqCst) {
            self.flush(&[]);
        }
        self.send_sets();

        let mut notices = Vec::new();
        self.param_notices(&mut notices);
        self.other_notices(&mut notices);
        self.editor_notices(&mut notices);
        notices
    }

    /// File descriptors to wait for in the event loop, together with those of all other plugins.
    pub fn fds(&self) -> Vec<FdWatch> {
        lock(&self.shared.watches).fds.clone()
    }

    /// When [`poll`](Self::poll) has to be called at the latest.
    pub fn next_timer(&self) -> Option<Instant> {
        lock(&self.shared.watches).next_timer()
    }

    fn run_watches(&mut self) {
        // The plugin may add and remove some while it is being called.
        let due = lock(&self.shared.watches).due(Instant::now());
        for id in due {
            let there = lock(&self.shared.watches).has_timer(id);
            if let (true, Some(timer)) = (there, self.offers.timer) {
                self.call(|p| timer.on_timer(p, TimerId(id)));
            }
        }
        #[cfg(unix)]
        for (fd, flags) in watch::ready(&self.fds()) {
            let there = lock(&self.shared.watches).fds.iter().any(|watch| watch.fd == fd);
            if let (true, Some(ext)) = (there, self.offers.fd) {
                self.call(|p| ext.on_fd(p, fd, flags));
            }
        }
    }

    fn param_notices(&mut self, notices: &mut Vec<Notice>) {
        // What comes in meanwhile is for the next poll, or a busy plugin could keep this going for ever.
        for _ in 0..self.shared.moves.len() {
            let Some((id, change)) = self.shared.moves.pop() else { break };
            let held = self.gestures.iter().position(|held| *held == id);
            match (change, held) {
                (ParamChange::Begin, None) => self.gestures.push(id),
                (ParamChange::End, Some(at)) => drop(self.gestures.remove(at)),
                (ParamChange::Value(_), _) => {}
                // Held already, or let go already.
                _ => continue,
            }
            notices.push(Notice::Param { id, change });
        }
        if std::mem::take(&mut self.end_gestures) | self.shared.gestures_lost.swap(false, SeqCst) {
            notices.extend(self.gestures.drain(..).map(|id| Notice::Param { id, change: ParamChange::End }));
        }

        let mut flags = ParamRescanFlags::from_bits_truncate(self.shared.params_rescan.swap(0, SeqCst));
        if self.shared.values_lost.swap(false, SeqCst) {
            flags |= ParamRescanFlags::VALUES;
        }
        let all = flags.contains(ParamRescanFlags::ALL);
        let has = |flag| all || flags.contains(flag);
        if has(ParamRescanFlags::INFO) {
            self.read_params();
        }
        if !flags.is_empty() {
            let (values, texts) = (has(ParamRescanFlags::VALUES), has(ParamRescanFlags::TEXT));
            notices.push(Notice::ParamsRescanned { values, texts, infos: has(ParamRescanFlags::INFO), all });
        }
        for (id, flags) in lock(&self.shared.cleared).drain(..) {
            let flags = ParamClearFlags::from_bits_truncate(flags);
            let has = |flag| flags.intersects(flag | ParamClearFlags::ALL);
            let (automation, modulation) = (has(ParamClearFlags::AUTOMATIONS), has(ParamClearFlags::MODULATIONS));
            notices.push(Notice::ParamCleared { id, automation, modulation });
        }
    }

    fn other_notices(&mut self, notices: &mut Vec<Notice>) {
        let mut restart = self.shared.restart.swap(false, SeqCst);
        let audio = AudioPortRescanFlags::from_bits_truncate(self.shared.audio_ports_rescan.load(SeqCst));
        let notes = self.shared.note_ports_rescan.load(SeqCst);
        if self.is_active() && audio.requires_deactivate() {
            // Too early: the processor still works with the ports as they were.
            restart = true;
        } else if !audio.is_empty() || notes != 0 {
            self.read_changed_ports();
        }
        let [audio, notes] = std::mem::take(&mut self.ports_changed);
        notices.extend(audio.then_some(Notice::AudioPortsChanged));
        notices.extend(notes.then_some(Notice::NotePortsChanged));
        if restart && self.is_active() {
            notices.push(Notice::RestartWanted);
        }
        if self.shared.latency.swap(false, SeqCst) {
            self.read_latency();
            notices.push(Notice::LatencyChanged(self.latency));
        }
        if self.shared.tail_changed.swap(false, SeqCst) {
            notices.extend(self.tail().map(Notice::TailChanged));
        }
        if self.shared.note_names.swap(false, SeqCst) {
            self.read_note_names();
            notices.push(Notice::NoteNamesChanged);
        }
        if self.shared.sounds.swap(false, SeqCst) {
            self.read_sounds();
            notices.push(Notice::SoundsChanged);
        }
        if self.shared.state_dirty.swap(false, SeqCst) {
            notices.push(Notice::StateDirty);
        }
        if std::mem::take(&mut lock(&self.shared.watches).changed) {
            notices.push(Notice::WatchesChanged);
        }
        for _ in 0..self.shared.logs.len() {
            let Some(line) = self.shared.logs.pop() else { break };
            notices.push(Notice::Log { level: line.level, text: line.text() });
        }
        let lost = self.shared.logs_lost.swap(0, SeqCst);
        notices.extend((lost > 0).then_some(Notice::LogLost(lost)));
    }

    fn editor_notices(&mut self, notices: &mut Vec<Notice>) {
        let size = GuiSize::unpack_from_u64(self.shared.editor_size.swap(0, SeqCst));
        let [hints, show, hide, closed] =
            [&self.shared.editor_hints, &self.shared.editor_show, &self.shared.editor_hide, &self.shared.editor_closed]
                .map(|flag| flag.swap(false, SeqCst));
        if !self.editor_open {
            return;
        }
        if closed {
            self.close_editor();
            notices.push(Notice::EditorClosed);
            return;
        }
        if size.width > 0 && size.height > 0 {
            notices.push(Notice::EditorResize(EditorSize { width: size.width, height: size.height }));
        }
        notices.extend(hints.then_some(Notice::EditorResizeHintsChanged));
        notices.extend((show || hide).then_some(Notice::EditorShow(show)));
    }
}
