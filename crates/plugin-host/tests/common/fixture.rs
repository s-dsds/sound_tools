//! A small instrument and effect that does on command what a host has to cope with.
//!
//! It is linked into the tests, and built as a file by `examples/fixture.rs`. It behaves badly when its file name
//! asks for it, see [`FixtureEntry`].
#![allow(dead_code)]

use super::voice::Sound;
use clack_extensions::audio_ports::*;
use clack_extensions::gui::*;
use clack_extensions::latency::{PluginLatency, PluginLatencyImpl};
use clack_extensions::log::{HostLog, LogSeverity};
use clack_extensions::note_name::*;
use clack_extensions::note_ports::*;
use clack_extensions::params::*;
use clack_extensions::posix_fd::*;
use clack_extensions::render::{PluginRender, PluginRenderImpl, RenderMode};
use clack_extensions::state::{HostState, PluginState, PluginStateImpl};
use clack_extensions::tail::{HostTail, PluginTail, PluginTailImpl, TailLength};
use clack_extensions::thread_check::HostThreadCheck;
use clack_extensions::timer::*;
use clack_plugin::entry::prelude::*;
use clack_plugin::events::Match;
use clack_plugin::plugin::features::{AUDIO_EFFECT, INSTRUMENT};
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::fmt::Write as _;
use std::io::{Read, Write as _};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};

pub const ID: &str = "test.fixture";
pub const LATENCY: u32 = 32;

pub const GAIN: u32 = 10;
pub const VOICE: u32 = 20;
pub const SPARE: u32 = 30;
pub const METER: u32 = 50;
/// Setting this to one of the values in [`command`] makes the plugin do something.
pub const COMMAND: u32 = 99;

pub mod command {
    /// Other names for parameters and keys, and one more parameter to be seen.
    pub const RENAME: u32 = 1;
    /// As if the user turned the gain to 0.25 in the editor.
    pub const TURN: u32 = 2;
    /// A restart, for twice the latency.
    pub const RESTART: u32 = 3;
    /// Logs what the transport says, now and whenever it changes within a block.
    pub const TELL_TRANSPORT: u32 = 4;
    /// Logs what the host thinks of the threads.
    pub const TELL_THREADS: u32 = 5;
    /// A timer that fires twice, and a file descriptor with a byte to read.
    pub const WATCH: u32 = 6;
    pub const RESIZE_EDITOR: u32 = 7;
    pub const EDITOR_CLOSED: u32 = 8;
    /// Holds the gain and sends far too many values, then lets go.
    pub const FLOOD: u32 = 9;
    pub const CLEAR: u32 = 10;
    /// Holds the gain and forgets to let go.
    pub const HOLD: u32 = 11;
    /// One more output.
    pub const MORE_PORTS: u32 = 12;
    pub const WANT_PROCESS: u32 = 13;
    /// The next block fails.
    pub const FAIL: u32 = 14;
    pub const LONGER_TAIL: u32 = 15;
    /// Asks for a flush, and only then sends the gain as 0.75.
    pub const WANT_FLUSH: u32 = 16;
    /// Logs a hundred lines at once.
    pub const CHATTER: u32 = 17;
}

pub struct Fixture;

impl Plugin for Fixture {
    type AudioProcessor<'a> = Audio_<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = Main<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _: Option<&Shared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginNoteName>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginLatency>()
            .register::<PluginTail>()
            .register::<PluginTimer>()
            .register::<PluginPosixFd>()
            .register::<PluginRender>()
            .register::<PluginGui>();
    }
}

impl DefaultPluginFactory for Fixture {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(ID, "Fixture")
            .with_vendor("Tests")
            .with_version("1.2.3")
            .with_description("For the tests of plugin-host.")
            .with_features([INSTRUMENT, AUDIO_EFFECT])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared {
            host,
            gain: AtomicU64::new(1.0f64.to_bits()),
            voice: AtomicU64::new(1.0f64.to_bits()),
            names: AtomicU32::new(0),
            latency: AtomicU32::new(LATENCY),
            tail: AtomicU32::new(100),
            more_ports: AtomicBool::new(false),
            edited: AtomicBool::new(false),
            tasks: AtomicU64::new(0),
        })
    }

    fn new_main_thread<'a>(host: HostMainThreadHandle<'a>, shared: &'a Shared<'a>) -> Result<Main<'a>, PluginError> {
        Ok(Main { host, shared, timer: Cell::new(None), fired: Cell::new(0), pipe: RefCell::new(None), size: Cell::new((400, 300)) })
    }
}

pub struct Shared<'a> {
    host: HostSharedHandle<'a>,
    gain: AtomicU64,
    voice: AtomicU64,
    /// How often things were renamed.
    names: AtomicU32,
    latency: AtomicU32,
    tail: AtomicU32,
    more_ports: AtomicBool,
    /// A value from the editor waits to be sent.
    edited: AtomicBool,
    /// Commands for the main thread, a bit for each.
    tasks: AtomicU64,
}

impl<'a> PluginShared<'a> for Shared<'a> {}

impl Shared<'_> {
    fn say(&self, text: &str) {
        if let Some(log) = self.host.get_extension::<HostLog>() {
            log.log(&self.host, LogSeverity::Info, &CString::new(text).unwrap());
        }
    }

    fn renamed(&self) -> bool {
        self.names.load(SeqCst) % 2 == 1
    }

    fn threads(&self) -> (Option<bool>, Option<bool>) {
        let check = self.host.get_extension::<HostThreadCheck>().unwrap();
        (check.is_main_thread(&self.host), check.is_audio_thread(&self.host))
    }

    /// Commands and values that work in a block and in a flush alike. False if it is something else.
    fn take(&self, id: u32, value: f64, out: &mut OutputEvents) -> bool {
        let gain = ClapId::new(GAIN);
        let set = |out: &mut OutputEvents, value: f64| {
            self.gain.store(value.to_bits(), SeqCst);
            let _ = out.try_push(ParamValueEvent::new(0, gain, Pckn::match_all(), value));
        };
        match (id, value as u32) {
            (GAIN, _) => self.gain.store(value.to_bits(), SeqCst),
            (VOICE, _) => self.voice.store(value.to_bits(), SeqCst),
            (COMMAND, command::TURN) => {
                let _ = out.try_push(ParamGestureBeginEvent::new(0, gain));
                set(out, 0.25);
                let _ = out.try_push(ParamGestureEndEvent::new(0, gain));
            }
            (COMMAND, command::HOLD) => {
                let _ = out.try_push(ParamGestureBeginEvent::new(0, gain));
            }
            (COMMAND, command::FLOOD) => {
                let _ = out.try_push(ParamGestureBeginEvent::new(0, gain));
                (1..=10_000).for_each(|i| set(out, f64::from(i) / 10_000.0));
                let _ = out.try_push(ParamGestureEndEvent::new(0, gain));
            }
            (COMMAND, command::RESTART) => {
                self.latency.store(2 * LATENCY, SeqCst);
                self.host.request_restart();
            }
            (COMMAND, command::WANT_PROCESS) => self.host.request_process(),
            (COMMAND, command::WANT_FLUSH) => {
                self.edited.store(true, SeqCst);
                self.host.get_extension::<HostParams>().unwrap().request_flush(&self.host);
            }
            (COMMAND, command::CHATTER) => {
                let log = self.host.get_extension::<HostLog>().unwrap();
                (0..100).for_each(|_| log.log(&self.host, LogSeverity::Info, c"chatter"));
            },
            (COMMAND, command::RESIZE_EDITOR) => {
                let gui = self.host.get_extension::<HostGui>().unwrap();
                gui.request_resize(&self.host, 640, 480).unwrap();
            }
            (COMMAND, command::EDITOR_CLOSED) => self.host.get_extension::<HostGui>().unwrap().closed(&self.host, true),
            (COMMAND, command::TELL_TRANSPORT | command::FAIL | command::LONGER_TAIL) => return false,
            (COMMAND, task) => {
                self.tasks.fetch_or(1 << task, SeqCst);
                self.host.request_callback();
            }
            _ => {}
        }
        true
    }

    fn send_edits(&self, out: &mut OutputEvents) {
        if self.edited.swap(false, SeqCst) {
            self.gain.store(0.75f64.to_bits(), SeqCst);
            let _ = out.try_push(ParamValueEvent::new(0, ClapId::new(GAIN), Pckn::match_all(), 0.75));
        }
    }

    fn flush(&self, input: &InputEvents, out: &mut OutputEvents) {
        for event in input.iter().filter_map(|event| event.as_event::<ParamValueEvent>()) {
            self.take(event.param_id().unwrap().get(), event.value(), out);
        }
        self.send_edits(out);
    }
}

use clack_plugin::events::event_types::{
    MidiEvent, NoteEndEvent, NoteOffEvent, NoteOnEvent, ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent,
    TransportEvent,
};

pub struct Main<'a> {
    host: HostMainThreadHandle<'a>,
    shared: &'a Shared<'a>,
    timer: Cell<Option<TimerId>>,
    fired: Cell<u32>,
    pipe: RefCell<Option<[UnixStream; 2]>>,
    size: Cell<(u32, u32)>,
}

impl<'a> PluginMainThread<'a, Shared<'a>> for Main<'a> {
    fn on_main_thread(&self) {
        let tasks = self.shared.tasks.swap(0, SeqCst);
        let has = |command: u32| tasks & (1 << command) != 0;
        let host = &self.host;
        if has(command::RENAME) {
            self.shared.names.fetch_add(1, SeqCst);
            let flags = ParamRescanFlags::INFO | ParamRescanFlags::TEXT | ParamRescanFlags::VALUES;
            host.get_extension::<HostParams>().unwrap().rescan(host, flags);
            host.get_extension::<HostNoteName>().unwrap().changed(host);
            host.get_extension::<HostState>().unwrap().mark_dirty(host);
        }
        if has(command::CLEAR) {
            let params = host.get_extension::<HostParams>().unwrap();
            params.clear(host, ClapId::new(GAIN), ParamClearFlags::AUTOMATIONS);
        }
        if has(command::MORE_PORTS) {
            self.shared.more_ports.store(true, SeqCst);
            host.get_extension::<HostAudioPorts>().unwrap().rescan(host, AudioPortRescanFlags::LIST);
        }
        if has(command::TELL_THREADS) {
            self.shared.say(&format!("on main: {:?}", self.shared.threads()));
        }
        if has(command::WATCH) {
            self.timer.set(Some(host.get_extension::<HostTimer>().unwrap().register_timer(host, 10).unwrap()));
            let mut pipe: [UnixStream; 2] = UnixStream::pair().unwrap().into();
            pipe[0].write_all(b"x").unwrap();
            let fds = host.get_extension::<HostPosixFd>().unwrap();
            fds.register_fd(host, pipe[1].as_raw_fd(), FdFlags::READ).unwrap();
            *self.pipe.borrow_mut() = Some(pipe);
        }
    }
}

impl PluginTimerImpl for Main<'_> {
    fn on_timer(&self, id: TimerId) {
        assert_eq!(Some(id), self.timer.get());
        self.fired.set(self.fired.get() + 1);
        self.shared.say(&format!("timer {}", self.fired.get()));
        if self.fired.get() == 2 {
            self.host.get_extension::<HostTimer>().unwrap().unregister_timer(&self.host, id).unwrap();
        }
    }
}

impl PluginPosixFdImpl for Main<'_> {
    fn on_fd(&self, fd: i32, flags: FdFlags) {
        let [_, mut end] = self.pipe.borrow_mut().take().unwrap();
        let mut byte = [0];
        end.read_exact(&mut byte).unwrap();
        self.shared.say(&format!("fd {} {flags:?}", char::from(byte[0])));
        self.host.get_extension::<HostPosixFd>().unwrap().unregister_fd(&self.host, fd).unwrap();
    }
}

impl PluginAudioPortsImpl for Main<'_> {
    fn count(&self, input: bool) -> u32 {
        if input { 1 } else { 3 + u32::from(self.shared.more_ports.load(SeqCst)) }
    }

    fn get(&self, index: u32, input: bool, writer: &mut AudioPortInfoWriter) {
        let (name, channels): (&[u8], _) = match (input, index) {
            (true, _) => (b"In", 2),
            (_, 0) => (b"Main", 2),
            (_, 1) => (b"Second", 2),
            (_, 2) => (b"Bend", 1),
            _ => (b"Late", 2),
        };
        writer.set(&AudioPortInfo {
            id: ClapId::new(100 + index),
            name,
            channel_count: channels,
            flags: if index == 0 { AudioPortFlags::IS_MAIN } else { AudioPortFlags::empty() },
            port_type: AudioPortType::from_channel_count(channels),
            in_place_pair: None,
        });
    }
}

impl PluginNotePortsImpl for Main<'_> {
    fn count(&self, input: bool) -> u32 {
        if input { 2 } else { 1 }
    }

    fn get(&self, index: u32, _input: bool, writer: &mut NotePortInfoWriter) {
        let (name, dialects, preferred): (&[u8], _, _) = match index {
            0 => (b"Keys", NoteDialects::CLAP | NoteDialects::MIDI, NoteDialect::Clap),
            _ => (b"Old Keys", NoteDialects::MIDI, NoteDialect::Midi),
        };
        writer.set(&NotePortInfo {
            id: ClapId::new(200 + index), name, supported_dialects: dialects, preferred_dialect: Some(preferred),
        });
    }
}

impl PluginNoteNameImpl for Main<'_> {
    fn count(&self) -> u32 {
        2
    }

    fn get(&self, index: u32, writer: &mut NoteNameWriter) {
        let name: &[u8] = match (index, self.shared.renamed()) {
            (0, _) => b"Any key",
            (_, false) => b"Low",
            (_, true) => "Très low".as_bytes(),
        };
        let key = if index == 0 { Match::All } else { Match::Specific(36) };
        writer.write(&NoteName { name, port: Match::All, channel: Match::All, key });
    }
}

impl PluginMainThreadParams for Main<'_> {
    fn count(&self) -> u32 {
        5
    }

    fn get_info(&self, index: u32, writer: &mut ParamInfoWriter) {
        let renamed = self.shared.renamed();
        let auto = ParamInfoFlags::IS_AUTOMATABLE;
        let (id, name, module, max, default, flags): (_, _, &[u8], _, _, _) = match index {
            0 => (GAIN, if renamed { "Feedback" } else { "Gain" }, b"Main", 2.0, 1.0, auto),
            1 => (VOICE, "Voice", b"Main/Tone", 3.0, 1.0, auto | ParamInfoFlags::IS_STEPPED | ParamInfoFlags::IS_ENUM),
            2 => (SPARE, "Spare", b"", 1.0, 0.0, if renamed { auto } else { auto | ParamInfoFlags::IS_HIDDEN }),
            3 => (METER, "Meter", b"", 1.0, 0.0, ParamInfoFlags::IS_READONLY),
            _ => (COMMAND, "Command", b"", 63.0, 0.0, ParamInfoFlags::IS_STEPPED),
        };
        let cookie = Default::default();
        writer.set(&ParamInfo {
            id: ClapId::new(id), flags, cookie, name: name.as_bytes(), module, min_value: 0.0, max_value: max, default_value: default,
        });
    }

    fn get_value(&self, id: ClapId) -> Option<f64> {
        match id.get() {
            GAIN => Some(f64::from_bits(self.shared.gain.load(SeqCst))),
            VOICE => Some(f64::from_bits(self.shared.voice.load(SeqCst))),
            SPARE | METER | COMMAND => Some(0.0),
            _ => None,
        }
    }

    fn value_to_text(&self, id: ClapId, value: f64, writer: &mut ParamDisplayWriter) -> std::fmt::Result {
        match id.get() {
            GAIN => write!(writer, "{:.0} %", value * 100.0),
            _ => write!(writer, "{value}"),
        }
    }

    fn text_to_value(&self, id: ClapId, text: &CStr) -> Option<f64> {
        let number: f64 = text.to_str().ok()?.trim_end_matches(" %").parse().ok()?;
        Some(if id.get() == GAIN { number / 100.0 } else { number })
    }

    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        assert_eq!(self.shared.threads(), (Some(true), Some(false)));
        self.shared.flush(input, output);
    }
}

impl PluginStateImpl for Main<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        let value = |of: &AtomicU64| f64::from_bits(of.load(SeqCst));
        Ok(write!(output, "fixture {} {}", value(&self.shared.gain), value(&self.shared.voice))?)
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut text = String::new();
        input.read_to_string(&mut text)?;
        let words: Vec<_> = text.split(' ').collect();
        let ["fixture", gain, voice] = words[..] else { return Err(PluginError::Message("not mine")) };
        self.shared.gain.store(gain.parse::<f64>()?.to_bits(), SeqCst);
        self.shared.voice.store(voice.parse::<f64>()?.to_bits(), SeqCst);
        Ok(())
    }
}

impl PluginLatencyImpl for Main<'_> {
    fn get(&self) -> u32 {
        self.shared.latency.load(SeqCst)
    }
}

impl PluginRenderImpl for Main<'_> {
    fn has_hard_realtime_requirement(&self) -> bool {
        false
    }

    fn set(&self, mode: RenderMode) -> Result<(), PluginError> {
        self.shared.say(&format!("render {mode:?}"));
        Ok(())
    }
}

/// No window, only the talk about one.
impl PluginGuiImpl for Main<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        configuration.api_type == GuiApiType::X11
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration { api_type: GuiApiType::X11, is_floating: false })
    }

    fn create(&self, configuration: GuiConfiguration) -> Result<(), PluginError> {
        self.shared.say(if configuration.is_floating { "gui floating" } else { "gui embedded" });
        Ok(())
    }

    fn destroy(&self) {
        self.shared.say("gui destroyed");
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        self.size.set(((400.0 * scale) as u32, (300.0 * scale) as u32));
        Ok(())
    }

    fn get_size(&self) -> Option<GuiSize> {
        let (width, height) = self.size.get();
        Some(GuiSize { width, height })
    }

    fn can_resize(&self) -> bool {
        true
    }

    /// Only in steps of 100.
    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        Some(GuiSize { width: size.width / 100 * 100, height: size.height / 100 * 100 })
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        self.size.set((size.width, size.height));
        Ok(())
    }

    fn set_parent(&self, window: Window) -> Result<(), PluginError> {
        match window.as_x11_handle() {
            Some(0) | None => Err(PluginError::Message("no window")),
            Some(window) => {
                self.shared.say(&format!("gui in {window}"));
                Ok(())
            }
        }
    }

    fn set_transient(&self, _window: Window) -> Result<(), PluginError> {
        Ok(())
    }

    fn suggest_title(&self, title: &str) {
        self.shared.say(&format!("gui title {title}"));
    }

    fn show(&self) -> Result<(), PluginError> {
        self.shared.say("gui shown");
        Ok(())
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.shared.say("gui hidden");
        Ok(())
    }
}

pub struct Audio_<'a> {
    shared: &'a Shared<'a>,
    host: HostAudioProcessorHandle<'a>,
    sound: Sound,
    max_frames: u32,
    /// It has been asked about the transport.
    telling: bool,
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, Main<'a>> for Audio_<'a> {
    fn activate(
        host: HostAudioProcessorHandle<'a>, _main: &Main<'a>, shared: &'a Shared<'a>, configuration: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let sound = Sound::new(configuration.sample_rate);
        Ok(Self { shared, host, sound, max_frames: configuration.max_frames_count, telling: false })
    }

    fn reset(&mut self) {
        self.sound.quiet();
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let frames = audio.frames_count();
        assert!(frames > 0 && frames <= self.max_frames);
        self.shared.send_edits(events.output);
        let (inputs, outputs) = audio.raw_buffers();
        let mut inputs = inputs.iter().flat_map(|p| (0..p.channel_count as usize).map(|c| unsafe { *p.data32.add(c) }));
        let input: [*mut f32; 2] = std::array::from_fn(|_| inputs.next().unwrap());
        let mut channels = outputs.iter().flat_map(|p| (0..p.channel_count as usize).map(|c| unsafe { *p.data32.add(c) }));
        let output: [*mut f32; 7] = std::array::from_fn(|_| channels.next().unwrap_or(std::ptr::null_mut()));

        let mut next = events.input.iter().peekable();
        let (mut before, mut heard) = (0, false);
        for frame in 0..frames {
            while let Some(event) = next.next_if(|event| event.header().time() <= frame) {
                let time = event.header().time();
                assert!(time >= before, "events are sorted");
                before = time;
                self.event(event, frame, &process, events.output)?;
            }
            let gain = f64::from_bits(self.shared.gain.load(SeqCst));
            let voice = f64::from_bits(self.shared.voice.load(SeqCst));
            // SAFETY: the host gives `frames` samples for each channel.
            let of = |channel: *mut f32| unsafe { &mut *channel.add(frame as usize) };
            let given = input.map(|channel| *of(channel));
            heard |= given != [0.0; 2];
            for (channel, sample) in output.iter().zip(self.sound.frame(given, gain as f32, voice as f32)) {
                if !channel.is_null() {
                    *of(*channel) = sample;
                }
            }
        }
        assert!(next.next().is_none(), "events lie within the block");
        Ok(if heard || self.sound.is_playing() { ProcessStatus::Continue } else { ProcessStatus::Sleep })
    }
}

impl Audio_<'_> {
    fn event(&mut self, event: &UnknownEvent, frame: u32, process: &Process, out: &mut OutputEvents) -> Result<(), PluginError> {
        if let Some(on) = event.as_event::<NoteOnEvent>() {
            let key = on.key().into_specific().unwrap();
            self.sound.on(key.into(), on.velocity());
            let _ = out.try_push(NoteOnEvent::new(frame, Pckn::new(0u16, 0u16, key + 12, 7u32), on.velocity()));
        } else if let Some(off) = event.as_event::<NoteOffEvent>() {
            let key = off.key().into_specific();
            self.sound.off(key.map(usize::from));
            if let Some(key) = key {
                let _ = out.try_push(NoteOffEvent::new(frame, Pckn::new(0u16, 0u16, key + 12, 7u32), 0.0));
                let _ = out.try_push(NoteEndEvent::new(frame, Pckn::new(0u16, 0u16, key, Match::All)));
            }
        } else if let Some(midi) = event.as_event::<MidiEvent>() {
            self.sound.midi(midi.data());
        } else if let Some(transport) = event.as_event::<TransportEvent>() {
            if self.telling {
                self.tell(transport, frame);
            }
        } else if let Some(param) = event.as_event::<ParamValueEvent>() {
            let (id, value) = (param.param_id().unwrap().get(), param.value());
            if id == COMMAND && value as u32 == command::TELL_THREADS {
                self.shared.say(&format!("on audio: {:?}", self.shared.threads()));
            }
            if !self.shared.take(id, value, out) {
                match value as u32 {
                    command::TELL_TRANSPORT => {
                        self.telling = true;
                        self.shared.say(&format!("steady {:?}", process.steady_time));
                        self.tell(process.transport.unwrap(), 0);
                    }
                    command::LONGER_TAIL => {
                        self.shared.tail.store(999, SeqCst);
                        let tail = self.host.get_extension::<HostTail>().unwrap();
                        tail.changed(&mut self.host);
                    }
                    _ => return Err(PluginError::Message("told to fail")),
                }
            }
        }
        Ok(())
    }

    fn tell(&self, transport: &TransportEvent, frame: u32) {
        let t = transport.as_raw();
        let beats = |fixed: i64| fixed as f64 / (1i64 << 31) as f64;
        self.shared.say(&format!(
            "@{frame} header {} {} flags {:08b} beats {} seconds {} tempo {} bar {} from {}",
            t.header.size, t.header.type_, t.flags, beats(t.song_pos_beats), beats(t.song_pos_seconds), t.tempo, t.bar_number,
            beats(t.bar_start),
        ));
        self.shared.say(&format!(
            "loop {} to {} beats, {} to {} seconds, signature {}/{}",
            beats(t.loop_start_beats), beats(t.loop_end_beats), beats(t.loop_start_seconds), beats(t.loop_end_seconds), t.tsig_num,
            t.tsig_denom,
        ));
    }
}

impl PluginAudioProcessorParams for Audio_<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        assert_eq!(self.shared.threads(), (Some(false), Some(true)));
        self.shared.flush(input, output);
    }
}

impl PluginTailImpl for Audio_<'_> {
    fn get(&self) -> TailLength {
        TailLength::Finite(self.shared.tail.load(SeqCst))
    }
}

/// What `crash`, `hang` or `chatter` in the name of its file makes it do as it is opened.
pub struct FixtureEntry(SinglePluginEntry<Fixture>);

impl Entry for FixtureEntry {
    fn new(path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        let path = path.unwrap_or_default().to_string_lossy().into_owned();
        let name = path.rsplit('/').next().unwrap();
        if name.contains("crash") {
            std::process::abort();
        }
        if name.contains("hang") {
            std::thread::sleep(std::time::Duration::from_secs(600));
        }
        if name.contains("chatter") {
            print!("{}\nno newline at the end", "a line that is no answer\n".repeat(10_000));
        }
        SinglePluginEntry::new(None).map(Self)
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        self.0.declare_factories(builder);
    }
}
