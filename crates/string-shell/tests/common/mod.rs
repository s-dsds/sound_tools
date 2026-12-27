//! A small CLAP host, and the four instruments as it finds them in a plugin file.
#![allow(dead_code)]

use clack_extensions::note_name::{HostNoteName, HostNoteNameImpl};
use clack_extensions::params::{HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags, PluginParams};
use clack_extensions::state::{HostState, HostStateImpl, PluginState};
use clack_host::events::event_types::{
    MidiEvent, NoteChokeEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent, TransportEvent,
};
use clack_host::prelude::*;
use clack_plugin::prelude::SinglePluginEntry;
use plugin_kit::entry::clap_plugin_entry;
use std::ffi::CString;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use string_engine::{Kind, Patch};
use string_shell::{looks, Instrument, Look, StringPlugin};

pub const SR: f64 = 48_000.0;
pub const BLOCK: usize = 256;
/// Largest block the test host ever passes.
pub const MAX_FRAMES: usize = 4096;

struct Bass;
struct Skank;
struct Funk;
struct Dub;
struct Desk;

macro_rules! instrument {
    ($name:ident, $kind:ident, $look:ident, $id:literal) => {
        impl Instrument for $name {
            const KIND: Kind = Kind::$kind;
            const ID: &'static str = $id;
            const DESCRIPTION: &'static str = "For tests.";
            fn look() -> &'static Look {
                &looks::$look
            }
        }
    };
}
instrument!(Bass, Upright, UPRIGHT, "test.upright");
instrument!(Skank, Offbeat, OFFBEAT, "test.offbeat");
instrument!(Funk, Wacka, WACKA, "test.wacka");
instrument!(Dub, Roots, ROOTS, "test.roots");
instrument!(Desk, Dubwise, DUBWISE, "test.dubwise");

static UPRIGHT: clap_plugin_entry = clack_plugin::clack_entry!(SinglePluginEntry<StringPlugin<Bass>>);
static OFFBEAT: clap_plugin_entry = clack_plugin::clack_entry!(SinglePluginEntry<StringPlugin<Skank>>);
static WACKA: clap_plugin_entry = clack_plugin::clack_entry!(SinglePluginEntry<StringPlugin<Funk>>);
static ROOTS: clap_plugin_entry = clack_plugin::clack_entry!(SinglePluginEntry<StringPlugin<Dub>>);
static DUBWISE: clap_plugin_entry = clack_plugin::clack_entry!(SinglePluginEntry<StringPlugin<Desk>>);

/// The entry point of an instrument, for a host of any make.
pub fn raw_entry(kind: Kind) -> &'static clap_plugin_entry {
    // Instances look for the user's presets as they start: send them to a folder that does not
    // exist, before the first one, so these tests never meet the real ones.
    static ELSEWHERE: std::sync::Once = std::sync::Once::new();
    ELSEWHERE.call_once(|| std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("string-shell-tests-no-presets")));
    match kind {
        Kind::Upright => &UPRIGHT,
        Kind::Offbeat => &OFFBEAT,
        Kind::Wacka => &WACKA,
        Kind::Roots => &ROOTS,
        Kind::Dubwise => &DUBWISE,
    }
}

pub fn entry(kind: Kind) -> PluginEntry {
    // SAFETY: the descriptor is a static entry point made by clack.
    unsafe { PluginEntry::load_from_raw(raw_entry(kind), c"/test/strings.clap") }.unwrap()
}

pub struct HostShared {
    callback_requests: AtomicUsize,
}

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {
        self.callback_requests.fetch_add(1, Ordering::SeqCst);
    }
}

impl HostParamsImplShared for HostShared {
    fn request_flush(&self) {}
}

#[derive(Default)]
pub struct HostMain {
    note_name_changes: AtomicUsize,
    value_rescans: AtomicUsize,
    rescans: Mutex<Vec<ParamRescanFlags>>,
    dirty_marks: AtomicUsize,
}

impl MainThreadHandler<'_> for HostMain {}

impl HostNoteNameImpl for HostMain {
    fn changed(&self) {
        self.note_name_changes.fetch_add(1, Ordering::SeqCst);
    }
}

impl HostParamsImplMainThread for HostMain {
    fn rescan(&self, flags: ParamRescanFlags) {
        assert!(!flags.contains(ParamRescanFlags::ALL), "that is not allowed while it plays");
        self.value_rescans.fetch_add(1, Ordering::SeqCst);
        self.rescans.lock().unwrap().push(flags);
    }
    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

impl HostStateImpl for HostMain {
    fn mark_dirty(&self) {
        self.dirty_marks.fetch_add(1, Ordering::SeqCst);
    }
}

pub struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = HostMain;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Self::Shared<'_>) {
        builder.register::<HostNoteName>().register::<HostParams>().register::<HostState>();
    }
}

pub type Instance = PluginInstance<TestHost>;

pub fn new_instance(kind: Kind) -> Instance {
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(format!("test.{}", kind.key())).unwrap();
    Instance::new(
        |_| HostShared { callback_requests: AtomicUsize::new(0) }, |_| HostMain::default(), &entry(kind), &id, &info,
    ).unwrap()
}

/// What a host counted: (value rescans, note name changes, dirty marks).
pub fn heard(instance: &Instance) -> (usize, usize, usize) {
    instance.access_handler(|h| {
        let n = |a: &AtomicUsize| a.load(Ordering::SeqCst);
        (n(&h.value_rescans), n(&h.note_name_changes), n(&h.dirty_marks))
    })
}

/// What the host was asked to read again since the last call.
pub fn rescans(instance: &Instance) -> Vec<ParamRescanFlags> {
    instance.access_handler(|h| std::mem::take(&mut *h.rescans.lock().unwrap()))
}

pub fn callback_requests(instance: &Instance) -> usize {
    instance.access_shared_handler(|h| h.callback_requests.load(Ordering::SeqCst))
}

pub fn param(instance: &mut Instance, index: usize) -> Option<f64> {
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    params.get_value(&plugin, id(index))
}

pub fn save(instance: &mut Instance) -> Vec<u8> {
    let mut plugin = instance.plugin_handle();
    let state = plugin.get_extension::<PluginState>().unwrap();
    let mut bytes = Vec::new();
    state.save(&mut plugin, &mut bytes).unwrap();
    bytes
}

pub fn load(instance: &mut Instance, mut bytes: &[u8]) -> bool {
    let mut plugin = instance.plugin_handle();
    let state = plugin.get_extension::<PluginState>().unwrap();
    state.load(&mut plugin, &mut bytes).is_ok()
}

/// The CLAP id of a parameter: the same for all four instruments.
pub fn id(index: usize) -> ClapId {
    ClapId::new(string_engine::params::table(Kind::Upright)[index].id)
}

/// Something the host sends at a frame.
#[derive(Clone, Copy, Debug)]
pub enum Ev {
    /// Key, velocity (0..=1).
    On(u8, f64),
    Off(u8),
    OffAll,
    Choke(u8),
    Midi([u8; 3]),
    /// Table index, plain value.
    Param(usize, f64),
    Express(u8, NoteExpressionType, f64),
}

impl Ev {
    pub fn push(self, buffer: &mut EventBuffer, time: u32) {
        let key = |k: u8| Pckn::new(0u16, 0u16, u16::from(k), 0u32);
        match self {
            Ev::On(k, v) => buffer.push(&NoteOnEvent::new(time, key(k), v)),
            Ev::Off(k) => buffer.push(&NoteOffEvent::new(time, key(k), 0.0)),
            Ev::OffAll => buffer.push(&NoteOffEvent::new(time, Pckn::match_all(), 0.0)),
            Ev::Choke(k) => buffer.push(&NoteChokeEvent::new(time, key(k))),
            Ev::Midi(data) => buffer.push(&MidiEvent::new(time, 0, data)),
            Ev::Param(i, value) => buffer.push(&ParamValueEvent::new(time, id(i), Pckn::match_all(), value)),
            Ev::Express(k, kind, value) => buffer.push(&NoteExpressionEvent::new(time, key(k), kind, value)),
        }
    }
}

/// A transport block as a host fills it in: playing at `tempo` from `beat`.
pub fn transport_at(tempo: f64, beat: f64) -> TransportEvent {
    use clap_sys::events::{
        clap_event_header, clap_event_transport, CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_BEATS_TIMELINE, CLAP_TRANSPORT_HAS_TEMPO,
        CLAP_TRANSPORT_IS_PLAYING,
    };
    use clap_sys::fixedpoint::CLAP_BEATTIME_FACTOR;
    // SAFETY: the struct is plain numbers; all-zero is a valid value.
    let mut raw: clap_event_transport = unsafe { std::mem::zeroed() };
    raw.header = clap_event_header {
        size: std::mem::size_of::<clap_event_transport>() as u32,
        time: 0,
        space_id: 0,
        type_: CLAP_EVENT_TRANSPORT,
        flags: 0,
    };
    raw.flags = CLAP_TRANSPORT_HAS_TEMPO | CLAP_TRANSPORT_IS_PLAYING | CLAP_TRANSPORT_HAS_BEATS_TIMELINE;
    raw.tempo = tempo;
    raw.song_pos_beats = (beat * CLAP_BEATTIME_FACTOR as f64).round() as i64;
    TransportEvent::from_raw(&raw)
}

/// A plugin instance that is activated and processing.
pub struct Rig {
    pub instance: Instance,
    pub processor: Option<StartedPluginAudioProcessor<TestHost>>,
    pub ports: AudioPorts,
    /// Tempo and song position of the next block, if the host plays; it moves on by itself.
    pub song: Option<(f64, f64)>,
}

impl Rig {
    pub fn new(kind: Kind) -> Self {
        let mut instance = new_instance(kind);
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: MAX_FRAMES as u32 };
        let processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
        Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(2, 1), song: None }
    }

    pub fn with(patch: &Patch) -> Self {
        let mut rig = Self::new(patch.kind);
        assert!(load(&mut rig.instance, patch.to_json().as_bytes()));
        rig
    }

    /// Plays `frames` frames, stereo, in host blocks of `block`.
    pub fn run_in(&mut self, frames: usize, events: &[(usize, Ev)], block: usize) -> [Vec<f32>; 2] {
        let mut out = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
        let mut start = 0;
        while start < frames {
            let end = (start + block).min(frames);
            let mut buffer = EventBuffer::new();
            for &(at, ev) in events.iter().filter(|(at, _)| (start..end).contains(at)) {
                ev.push(&mut buffer, (at - start) as u32);
            }
            let got = self.block(end - start, 2, &buffer);
            for (channel, frames) in out.iter_mut().zip(got) {
                channel.extend(frames);
            }
            start = end;
        }
        out
    }

    pub fn run(&mut self, frames: usize, events: &[(usize, Ev)]) -> [Vec<f32>; 2] {
        self.run_in(frames, events, BLOCK)
    }

    pub fn block(&mut self, n: usize, channels: usize, events: &EventBuffer) -> Vec<Vec<f32>> {
        // Garbage, so anything the plugin leaves unwritten shows.
        let mut buffers = vec![vec![9.0f32; n]; channels];
        let transport = self.song.map(|(bpm, beat)| transport_at(bpm, beat));
        if let Some((bpm, beat)) = &mut self.song {
            *beat += n as f64 / SR * *bpm / 60.0;
        }
        let mut out_events = EventBuffer::new();
        let mut outputs = self.ports.with_output_buffers([AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only(buffers.iter_mut().map(|c| c.as_mut_slice()).collect::<Vec<_>>()),
        }]);
        let processor = self.processor.as_mut().unwrap();
        processor
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &InputEvents::from_buffer(events),
                &mut OutputEvents::from_buffer(&mut out_events),
                None,
                transport.as_ref(),
            )
            .unwrap();
        assert!(buffers.iter().flatten().all(|v| v.is_finite() && v.abs() <= 1.0), "bad output");
        buffers
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.instance.deactivate(processor.stop_processing());
        }
    }
}

pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, v| m.max(v.abs()))
}
