//! What the plugin can call. Everything here only leaves a note for later: a plugin may call from inside any of
//! its own functions, where calling it back would be asking for trouble.

use super::poll::LogLevel;
use super::shared::{lock, on_audio_thread, Shared};
use super::sounds::HostSounds;
use clack_extensions::audio_ports::{AudioPortRescanFlags, HostAudioPorts, HostAudioPortsImpl};
use clack_extensions::gui::{GuiSize, HostGui, HostGuiImpl};
use clack_extensions::latency::{HostLatency, HostLatencyImpl};
use clack_extensions::log::{HostLog, HostLogImpl, LogSeverity};
use clack_extensions::note_name::{HostNoteName, HostNoteNameImpl};
use clack_extensions::note_ports::{HostNotePorts, HostNotePortsImpl, NoteDialects, NotePortRescanFlags};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags,
};
#[cfg(unix)]
use clack_extensions::posix_fd::{FdFlags, HostPosixFd, HostPosixFdImpl};
use clack_extensions::state::{HostState, HostStateImpl};
use clack_extensions::tail::{HostTail, HostTailImpl};
use clack_extensions::thread_check::{HostThreadCheck, HostThreadCheckImpl};
use clack_extensions::timer::{HostTimer, HostTimerImpl, TimerId};
use clack_host::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Instant;

pub(super) struct ClapHost;

pub(super) struct AnyThread(pub Arc<Shared>);
pub(super) struct MainThread(pub Arc<Shared>);
pub(super) struct AudioThread(pub Arc<Shared>);

impl HostHandlers for ClapHost {
    type Shared<'a> = AnyThread;
    type MainThread<'a> = MainThread;
    type AudioProcessor<'a> = AudioThread;

    fn declare_extensions(builder: &mut HostExtensions<Self>, _: &AnyThread) {
        builder
            .register::<HostAudioPorts>()
            .register::<HostGui>()
            .register::<HostLatency>()
            .register::<HostLog>()
            .register::<HostNoteName>()
            .register::<HostNotePorts>()
            .register::<HostParams>()
            .register::<HostSounds>()
            .register::<HostState>()
            .register::<HostTail>()
            .register::<HostThreadCheck>()
            .register::<HostTimer>();
        #[cfg(unix)]
        builder.register::<HostPosixFd>();
    }
}

impl SharedHandler<'_> for AnyThread {
    fn request_restart(&self) {
        self.0.raise(&self.0.restart);
    }

    fn request_process(&self) {
        // For the audio thread, which looks at it by itself.
        self.0.process.store(true, SeqCst);
    }

    fn request_callback(&self) {
        self.0.raise(&self.0.callback);
    }
}

impl HostParamsImplShared for AnyThread {
    fn request_flush(&self) {
        self.0.raise(&self.0.flush);
    }
}

impl HostThreadCheckImpl for AnyThread {
    fn is_main_thread(&self) -> bool {
        self.0.on_main_thread()
    }

    fn is_audio_thread(&self) -> bool {
        on_audio_thread()
    }
}

impl HostLogImpl for AnyThread {
    fn log(&self, severity: LogSeverity, message: &str) {
        let level = match severity {
            LogSeverity::Debug => LogLevel::Debug,
            LogSeverity::Info => LogLevel::Info,
            LogSeverity::Warning => LogLevel::Warning,
            LogSeverity::Error | LogSeverity::Fatal => LogLevel::Error,
            LogSeverity::HostMisbehaving => LogLevel::HostMisbehaving,
            LogSeverity::PluginMisbehaving => LogLevel::PluginMisbehaving,
        };
        self.0.log(level, message);
    }
}

impl HostGuiImpl for AnyThread {
    fn resize_hints_changed(&self) {
        self.0.raise(&self.0.editor_hints);
    }

    fn request_resize(&self, size: GuiSize) -> Result<(), HostError> {
        self.0.editor_size.store(size.pack_to_u64(), SeqCst);
        self.0.wake();
        Ok(())
    }

    fn request_show(&self) -> Result<(), HostError> {
        self.0.editor_hide.store(false, SeqCst);
        self.0.raise(&self.0.editor_show);
        Ok(())
    }

    fn request_hide(&self) -> Result<(), HostError> {
        self.0.editor_show.store(false, SeqCst);
        self.0.raise(&self.0.editor_hide);
        Ok(())
    }

    fn closed(&self, _was_destroyed: bool) {
        self.0.raise(&self.0.editor_closed);
    }
}

impl MainThreadHandler<'_> for MainThread {}

impl MainThread {
    fn add(&self, flags: &AtomicU32, bits: u32) {
        flags.fetch_or(bits, SeqCst);
        self.0.wake();
    }
}

impl HostParamsImplMainThread for MainThread {
    fn rescan(&self, flags: ParamRescanFlags) {
        self.add(&self.0.params_rescan, flags.bits());
    }

    fn clear(&self, id: ClapId, flags: ParamClearFlags) {
        lock(&self.0.cleared).push((id.get(), flags.bits()));
        self.0.wake();
    }
}

impl HostAudioPortsImpl for MainThread {
    fn is_rescan_flag_supported(&self, _flag: AudioPortRescanFlags) -> bool {
        true
    }

    fn rescan(&self, flags: AudioPortRescanFlags) {
        self.add(&self.0.audio_ports_rescan, flags.bits());
    }
}

impl HostNotePortsImpl for MainThread {
    fn supported_dialects(&self) -> NoteDialects {
        NoteDialects::CLAP | NoteDialects::MIDI
    }

    fn rescan(&self, flags: NotePortRescanFlags) {
        self.add(&self.0.note_ports_rescan, flags.bits());
    }
}

impl HostNoteNameImpl for MainThread {
    fn changed(&self) {
        self.0.raise(&self.0.note_names);
    }
}

impl HostStateImpl for MainThread {
    fn mark_dirty(&self) {
        self.0.raise(&self.0.state_dirty);
    }
}

impl HostLatencyImpl for MainThread {
    fn changed(&self) {
        self.0.raise(&self.0.latency);
    }
}

impl HostTimerImpl for MainThread {
    fn register_timer(&self, period_ms: u32) -> Result<TimerId, HostError> {
        let id = lock(&self.0.watches).add_timer(period_ms, Instant::now());
        self.0.wake();
        Ok(TimerId(id))
    }

    fn unregister_timer(&self, id: TimerId) -> Result<(), HostError> {
        let known = lock(&self.0.watches).remove_timer(id.0);
        self.0.wake();
        known.then_some(()).ok_or(HostError::Message("no such timer"))
    }
}

#[cfg(unix)]
impl HostPosixFdImpl for MainThread {
    fn register_fd(&self, fd: i32, flags: FdFlags) -> Result<(), HostError> {
        let new = lock(&self.0.watches).add_fd(fd, flags);
        self.0.wake();
        new.then_some(()).ok_or(HostError::Message("this file descriptor is already registered"))
    }

    fn modify_fd(&self, fd: i32, flags: FdFlags) -> Result<(), HostError> {
        let known = lock(&self.0.watches).change_fd(fd, flags);
        self.0.wake();
        known.then_some(()).ok_or(HostError::Message("no such file descriptor"))
    }

    fn unregister_fd(&self, fd: i32) -> Result<(), HostError> {
        let known = lock(&self.0.watches).remove_fd(fd);
        self.0.wake();
        known.then_some(()).ok_or(HostError::Message("no such file descriptor"))
    }
}

impl AudioProcessorHandler<'_> for AudioThread {}

impl HostTailImpl for AudioThread {
    fn changed(&mut self) {
        // The processor reads the new length after the block.
        self.0.tail_changed.store(true, SeqCst);
    }
}
