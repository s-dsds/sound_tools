//! Drives the plugin through the CLAP API the way a host does, in-process.

use clack_extensions::note_name::{HostNoteName, HostNoteNameImpl, NoteNameBuffer, PluginNoteName};
use clack_extensions::params::{ParamInfoBuffer, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent, ParamValueEvent, TransportEvent};
use clack_host::prelude::*;
use scratch::PLUGIN_ID;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const SR: f64 = 48_000.0;
const BLOCK: usize = 256;

/// Main-thread callbacks requested by any instance; the GUI tests pump them.
static CALLBACK_REQUESTS: AtomicUsize = AtomicUsize::new(0);

struct HostShared;

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {
        CALLBACK_REQUESTS.fetch_add(1, Ordering::SeqCst);
    }
}

/// Times any instance told the host its note names changed.
static NOTE_NAME_CHANGES: AtomicUsize = AtomicUsize::new(0);

struct HostMain;

impl MainThreadHandler<'_> for HostMain {}

impl HostNoteNameImpl for HostMain {
    fn changed(&self) {
        NOTE_NAME_CHANGES.fetch_add(1, Ordering::SeqCst);
    }
}

struct TestHost;

impl HostHandlers for TestHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = HostMain;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Self::Shared<'_>) {
        builder.register::<HostNoteName>();
    }
}

fn new_instance() -> PluginInstance<TestHost> {
    // Through the exported `clap_entry`, exactly what a host finds in the .clap file.
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(&scratch::clap_entry, c"/test/scratch.clap") }.unwrap();
    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let id = CString::new(PLUGIN_ID).unwrap();
    {
        let factory = entry.get_plugin_factory().unwrap();
        let ids: Vec<_> = factory.plugin_descriptors().map(|d| d.id().unwrap().to_owned()).collect();
        assert_eq!(ids, vec![id.clone()]);
    }
    PluginInstance::<TestHost>::new(|_| HostShared, |_| HostMain, &entry, &id, &info).unwrap()
}

/// A plugin instance that is activated and processing.
struct Rig {
    instance: PluginInstance<TestHost>,
    processor: Option<StartedPluginAudioProcessor<TestHost>>,
    ports: AudioPorts,
}

impl Rig {
    fn new() -> Self {
        let mut instance = new_instance();
        let config = PluginAudioConfiguration { sample_rate: SR, min_frames_count: 1, max_frames_count: BLOCK as u32 };
        let processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
        Self { instance, processor: Some(processor), ports: AudioPorts::with_capacity(2, 1) }
    }

    /// Processes one block with `events` at its start; returns the left channel.
    fn block(&mut self, events: &EventBuffer) -> Vec<f32> {
        self.block_with(events, None)
    }

    fn block_with(&mut self, events: &EventBuffer, transport: Option<&TransportEvent>) -> Vec<f32> {
        let mut buffers = [[9.0f32; BLOCK]; 2];
        let mut out_events = EventBuffer::new();
        let mut outputs = self.ports.with_output_buffers([AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only(buffers.iter_mut().map(|b| b.as_mut_slice())),
        }]);
        self.processor
            .as_mut()
            .unwrap()
            .process(
                &InputAudioBuffers::empty(),
                &mut outputs,
                &InputEvents::from_buffer(events),
                &mut OutputEvents::from_buffer(&mut out_events),
                None,
                transport,
            )
            .unwrap();
        assert!(buffers.iter().flatten().all(|v| v.is_finite() && v.abs() <= 2.0), "bad output");
        buffers[0].to_vec()
    }

    fn run(&mut self, seconds: f64) -> Vec<f32> {
        let empty = EventBuffer::new();
        let mut out = Vec::new();
        for _ in 0..(seconds * SR / BLOCK as f64).ceil() as usize {
            out.extend(self.block(&empty));
        }
        out
    }

    fn send<E: AsRef<UnknownEvent>>(&mut self, event: E) -> Vec<f32> {
        let mut events = EventBuffer::new();
        events.push(&event);
        self.block(&events)
    }

    fn save(&mut self) -> Vec<u8> {
        let mut plugin = self.instance.plugin_handle();
        let state = plugin.get_extension::<PluginState>().unwrap();
        let mut bytes = Vec::new();
        state.save(&mut plugin, &mut bytes).unwrap();
        bytes
    }

    fn load(&mut self, mut bytes: &[u8]) -> bool {
        let mut plugin = self.instance.plugin_handle();
        let state = plugin.get_extension::<PluginState>().unwrap();
        state.load(&mut plugin, &mut bytes).is_ok()
    }

    fn param(&mut self, id: u32) -> f64 {
        let plugin = self.instance.plugin_handle();
        let params = plugin.get_extension::<PluginParams>().unwrap();
        params.get_value(&plugin, ClapId::new(id)).unwrap()
    }

    /// Loads `path` by restoring a saved state that points at it, then waits for the decode.
    fn load_sample(&mut self, path: &Path) {
        let mut state: serde_json::Value = serde_json::from_slice(&self.save()).unwrap();
        state["doc"]["sample_path"] = path.to_str().unwrap().into();
        assert!(self.load(&serde_json::to_vec(&state).unwrap()));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            // The motor makes the sample audible as soon as it arrives.
            self.send(ParamValueEvent::new(0, ClapId::new(1), Pckn::match_all(), 1.0));
            if peak(&self.run(0.05)) > 0.05 {
                break;
            }
            assert!(Instant::now() < deadline, "sample never became audible");
            std::thread::sleep(Duration::from_millis(10));
        }
        self.send(ParamValueEvent::new(0, ClapId::new(1), Pckn::match_all(), 0.0));
        self.run(2.0);
        assert!(peak(&self.run(0.1)) < 1e-3, "motor off should fall silent");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(processor) = self.processor.take() {
            self.instance.deactivate(processor.stop_processing());
        }
    }
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn key(k: u16) -> Pckn {
    Pckn::new(0u16, 0u16, k, 0u32)
}

/// Writes a 3 s, 16-bit mono WAV of a 440 Hz tone and returns its path.
fn tone_file(name: &str) -> PathBuf {
    tone_file_of(name, 3)
}

fn tone_file_of(name: &str, seconds: u32) -> PathBuf {
    let rate = 44_100u32;
    let samples: Vec<i16> =
        (0..rate * seconds).map(|i| ((std::f64::consts::TAU * 440.0 * f64::from(i) / f64::from(rate)).sin() * 16_000.0) as i16).collect();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + samples.len() as u32 * 2).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
    for s in samples {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    let dir = std::env::temp_dir().join(format!("scratch-host-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn exposes_parameters_with_text() {
    let mut instance = new_instance();
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    assert_eq!(params.count(&plugin), 12);
    let mut names = Vec::new();
    for i in 0..params.count(&plugin) {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&plugin, i, &mut buffer).unwrap();
        assert!(info.min_value < info.max_value);
        assert_eq!(params.get_value(&plugin, info.id), Some(info.default_value));
        names.push(String::from_utf8_lossy(info.name).into_owned());
    }
    assert_eq!(&names[..4], ["Motor", "Speed", "Depth", "Cut"]);
}

#[test]
fn silent_until_a_sample_is_loaded_then_keys_scratch() {
    let mut rig = Rig::new();
    rig.send(NoteOnEvent::new(0, key(60), 1.0));
    assert_eq!(peak(&rig.run(0.2)), 0.0, "no sample, no sound");
    rig.send(NoteOffEvent::new(0, key(60), 0.0));

    rig.load_sample(&tone_file("keys.wav"));

    // CLAP note events.
    rig.send(NoteOnEvent::new(0, key(60), 1.0));
    assert!(peak(&rig.run(0.3)) > 0.05, "a move key scratches");
    rig.send(NoteOffEvent::new(0, key(60), 0.0));
    rig.run(1.5);
    assert!(peak(&rig.run(0.1)) < 1e-3, "and stops after the key is released");

    // Raw MIDI notes do the same.
    rig.send(MidiEvent::new(0, 0, [0x90, 62, 100]));
    assert!(peak(&rig.run(0.3)) > 0.05);
    rig.send(MidiEvent::new(0, 0, [0x80, 62, 0]));
    rig.run(1.5);
    assert!(peak(&rig.run(0.1)) < 1e-3);

    // The pitch wheel pushes the record by hand.
    rig.send(MidiEvent::new(0, 0, [0xE0, 0x7F, 0x7F]));
    assert!(peak(&rig.run(0.1)) > 0.01);
}

#[test]
fn events_inside_a_block_are_applied_at_their_time() {
    let mut rig = Rig::new();
    rig.load_sample(&tone_file("timing.wav"));
    let mut events = EventBuffer::new();
    events.push(&ParamValueEvent::new(200, ClapId::new(1), Pckn::match_all(), 1.0));
    let out = rig.block(&events);
    assert_eq!(peak(&out[..200]), 0.0, "motor is still off before the event");
    let later = rig.run(0.2);
    assert!(peak(&later) > 0.05);
}

/// A transport block as a host fills it in: at `tempo`, header complete, not rolling.
fn transport(tempo: f64) -> TransportEvent {
    use clap_sys::events::{clap_event_header, clap_event_transport, CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_TEMPO};
    // SAFETY: the struct is plain numbers; all-zero is a valid value.
    let mut raw: clap_event_transport = unsafe { std::mem::zeroed() };
    raw.header = clap_event_header {
        size: std::mem::size_of::<clap_event_transport>() as u32,
        time: 0,
        space_id: 0,
        type_: CLAP_EVENT_TRANSPORT,
        flags: 0,
    };
    raw.flags = CLAP_TRANSPORT_HAS_TEMPO;
    raw.tempo = tempo;
    TransportEvent::from_raw(&raw)
}

/// Like [`transport`], with the host's play state set.
fn transport_playing(tempo: f64, playing: bool) -> TransportEvent {
    let mut event = transport(tempo);
    if playing {
        // SAFETY: only the flags word is changed, to a valid combination of transport flags.
        unsafe { event.as_raw_mut() }.flags |= clap_sys::events::CLAP_TRANSPORT_IS_PLAYING;
    }
    event
}

#[test]
fn the_motor_follows_the_host_transport() {
    let motor_on = ParamValueEvent::new(0, ClapId::new(1), Pckn::match_all(), 1.0);
    let heard = |transport: Option<TransportEvent>, motor_when_stopped: bool, name: &str| {
        let mut rig = Rig::new();
        rig.load_sample(&tone_file(name));
        if motor_when_stopped {
            let mut state: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
            state["doc"]["settings"]["motor_when_stopped"] = true.into();
            assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
            rig.load_sample(&tone_file(name));
        }
        let mut events = EventBuffer::new();
        events.push(&motor_on);
        rig.block_with(&events, transport.as_ref());
        let empty = EventBuffer::new();
        let mut out = Vec::new();
        for _ in 0..(0.3 * SR / BLOCK as f64) as usize {
            out.extend(rig.block_with(&empty, transport.as_ref()));
        }
        peak(&out) > 0.05
    };
    assert!(!heard(Some(transport_playing(120.0, false)), false, "stopped.wav"), "stopped host, motor held back");
    assert!(heard(Some(transport_playing(120.0, true)), false, "playing.wav"), "playing host");
    assert!(heard(None, false, "none.wav"), "no transport at all");
    assert!(heard(Some(transport_playing(120.0, false)), true, "allowed.wav"), "allowed while stopped");
    // A host that passes a transport block but fills in no flags is not saying "stopped".
    let mut blank = transport_playing(120.0, false);
    // SAFETY: zero is a valid flags value.
    unsafe { blank.as_raw_mut() }.flags = 0;
    assert!(heard(Some(blank), false, "blank-flags.wav"), "host that does not report its state");
}

#[test]
fn keys_still_scratch_while_the_host_is_stopped() {
    let mut rig = Rig::new();
    rig.load_sample(&tone_file("stopped-keys.wav"));
    let stopped = transport_playing(120.0, false);
    let mut events = EventBuffer::new();
    events.push(&NoteOnEvent::new(0, key(60), 1.0));
    let mut out = rig.block_with(&events, Some(&stopped));
    let empty = EventBuffer::new();
    for _ in 0..(0.3 * SR / BLOCK as f64) as usize {
        out.extend(rig.block_with(&empty, Some(&stopped)));
    }
    assert!(peak(&out) > 0.05);
}

#[test]
fn follows_the_host_tempo() {
    // Baby is one beat long: with the key released it ends after one beat of host time.
    let still_playing_after = |tempo: f64, seconds: f64| {
        let mut rig = Rig::new();
        rig.load_sample(&tone_file(&format!("tempo-{tempo}.wav")));
        let transport = transport(tempo);
        let mut events = EventBuffer::new();
        events.push(&NoteOnEvent::new(0, key(60), 1.0));
        events.push(&NoteOffEvent::new(1, key(60), 0.0));
        rig.block_with(&events, Some(&transport));
        let empty = EventBuffer::new();
        let mut last = Vec::new();
        for _ in 0..(seconds * SR / BLOCK as f64) as usize {
            last = rig.block_with(&empty, Some(&transport));
        }
        peak(&last) > 1e-3
    };
    assert!(still_playing_after(60.0, 0.6), "one beat at 60 bpm lasts a second");
    assert!(!still_playing_after(240.0, 0.6), "one beat at 240 bpm lasts a quarter second");
}

#[test]
fn tolerates_a_host_that_leaves_the_transport_header_blank() {
    // Seen in the wild: the transport pointer is set and its tempo is right, but the event
    // header was never filled in. The plugin must keep running and still read the tempo.
    let mut rig = Rig::new();
    rig.load_sample(&tone_file("blank-header.wav"));
    let mut transport = transport(240.0);
    // SAFETY: only the header's type tag is changed; the test never reads it back as a transport.
    unsafe { transport.as_raw_mut() }.header.type_ = 0;
    unsafe { transport.as_raw_mut() }.header.size = 0;

    let mut events = EventBuffer::new();
    events.push(&NoteOnEvent::new(0, key(60), 1.0));
    events.push(&NoteOffEvent::new(1, key(60), 0.0));
    rig.block_with(&events, Some(&transport));
    let empty = EventBuffer::new();
    let mut heard = 0.0f32;
    let mut last = Vec::new();
    for _ in 0..(0.6 * SR / BLOCK as f64) as usize {
        last = rig.block_with(&empty, Some(&transport));
        heard = heard.max(peak(&last));
    }
    assert!(heard > 0.05, "the move plays");
    assert!(peak(&last) < 1e-3, "and it ran at the host's 240 bpm, not the manual 100");
}

#[test]
fn state_round_trips_between_instances() {
    let mut a = Rig::new();
    a.send(ParamValueEvent::new(0, ClapId::new(2), Pckn::match_all(), 2.5));
    a.send(ParamValueEvent::new(0, ClapId::new(4), Pckn::match_all(), 0.25));
    let saved = a.save();
    assert!(saved.starts_with(b"{"));

    let mut b = Rig::new();
    assert_eq!(b.param(2), 1.0);
    assert!(b.load(&saved));
    assert_eq!(b.param(2), 2.5);
    assert_eq!(b.param(4), 0.25);
    assert_eq!(b.save(), saved);

    assert!(!b.load(b"garbage"), "a damaged state is refused");
    assert_eq!(b.param(2), 2.5, "and leaves the instance untouched");
}

#[test]
fn a_missing_sample_file_is_survivable() {
    let mut rig = Rig::new();
    let mut state: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    state["doc"]["sample_path"] = "/nonexistent/dir/gone.wav".into();
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    rig.send(NoteOnEvent::new(0, key(60), 1.0));
    assert_eq!(peak(&rig.run(0.3)), 0.0);
    // The reference to the file is kept, so the project can be fixed by restoring the file.
    let again: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    assert_eq!(again["doc"]["sample_path"], "/nonexistent/dir/gone.wav");
}

#[test]
fn a_shorter_sample_drops_the_cues_past_its_end() {
    let long = tone_file_of("long-for-cues.wav", 8);
    let short = tone_file_of("short-for-cues.wav", 1);
    let mut rig = Rig::new();
    let mut state: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    state["doc"]["cues"] = serde_json::json!([{"seconds": 0.0}, {"seconds": 0.5}, {"seconds": 5.0}]);
    state["params"]["cue"] = 2.0.into();
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));

    let cues = |rig: &mut Rig| -> Vec<f64> {
        let state: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
        state["doc"]["cues"].as_array().unwrap().iter().map(|c| c["seconds"].as_f64().unwrap()).collect()
    };
    rig.load_sample(&long);
    assert_eq!(cues(&mut rig), vec![0.0, 0.5, 5.0], "all fit in the long sample");
    assert_eq!(rig.param(10), 2.0);

    rig.load_sample(&short);
    assert_eq!(cues(&mut rig), vec![0.0, 0.5]);
    assert_eq!(rig.param(10), 0.0, "the selected cue was among those removed");
}

fn note_names(rig: &mut Rig) -> Vec<(u16, String)> {
    let plugin = rig.instance.plugin_handle();
    let ext = plugin.get_extension::<PluginNoteName>().unwrap();
    (0..ext.count(&plugin) as u32)
        .map(|i| {
            let mut buffer = NoteNameBuffer::new();
            let name = ext.get(&plugin, i, &mut buffer).unwrap();
            assert!(name.port.is_all() && name.channel.is_all());
            (name.key.into_specific().unwrap(), String::from_utf8_lossy(name.name).into_owned())
        })
        .collect()
}

#[test]
fn names_its_keys_and_tells_the_host_when_they_change() {
    let mut rig = Rig::new();
    let names = note_names(&mut rig);
    assert_eq!(names.len(), 11, "one cue and ten factory moves");
    assert_eq!(names[0], (36, "Cue 1".to_owned()));
    assert_eq!(names[1], (60, "Baby".to_owned()));
    assert_eq!(names[4], (63, "Transform".to_owned()));

    // A project with a second cue, a renamed move and the move keys an octave down.
    let mut state: serde_json::Value = serde_json::from_slice(&rig.save()).unwrap();
    state["doc"]["cues"] = serde_json::json!([{ "seconds": 0.0 }, { "seconds": 0.5, "name": "ahh" }]);
    state["doc"]["moves"][0]["name"] = "Wicki".into();
    state["doc"]["settings"]["move_base"] = 48.into();
    let (changes, callbacks) = (NOTE_NAME_CHANGES.load(Ordering::SeqCst), CALLBACK_REQUESTS.load(Ordering::SeqCst));
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    assert!(CALLBACK_REQUESTS.load(Ordering::SeqCst) > callbacks, "asks for the main thread");
    assert_eq!(NOTE_NAME_CHANGES.load(Ordering::SeqCst), changes, "and says nothing before it gets it");
    rig.instance.call_on_main_thread_callback();
    assert!(NOTE_NAME_CHANGES.load(Ordering::SeqCst) > changes);

    let names = note_names(&mut rig);
    assert_eq!(&names[..3], [(36, "Cue 1".to_owned()), (37, "Cue 2: ahh".to_owned()), (48, "Wicki".to_owned())]);

    // Nothing changed: nothing is announced.
    let changes = NOTE_NAME_CHANGES.load(Ordering::SeqCst);
    assert!(rig.load(&serde_json::to_vec(&state).unwrap()));
    rig.instance.call_on_main_thread_callback();
    assert_eq!(NOTE_NAME_CHANGES.load(Ordering::SeqCst), changes);
}

// ---- editor window ------------------------------------------------------------------------

mod gui {
    use super::*;
    use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui, Window as ClapWindow};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use ui_kit::baseview::{Event, EventStatus, HandlerError, Window, WindowContext, WindowHandler, WindowSettings, WindowSize};

    /// Windows need a display; skip quietly on headless machines (CI).
    fn display_available() -> bool {
        cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
    }

    /// Lets the plugin run the main-thread callbacks its window asks for, like a host's event loop.
    fn pump(instance: &mut PluginInstance<TestHost>, duration: Duration) {
        let end = Instant::now() + duration;
        while Instant::now() < end {
            if CALLBACK_REQUESTS.swap(0, Ordering::SeqCst) > 0 {
                instance.call_on_main_thread_callback();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn opens_as_a_floating_window() {
        if !display_available() {
            return;
        }
        let mut instance = new_instance();
        let plugin = instance.plugin_handle();
        let gui = plugin.get_extension::<PluginGui>().unwrap();
        let config = GuiConfiguration { api_type: GuiApiType::X11, is_floating: true };
        assert!(gui.is_api_supported(&plugin, config));
        assert!(!gui.is_api_supported(&plugin, GuiConfiguration { api_type: GuiApiType::WIN32, is_floating: true }));
        assert_eq!(gui.get_preferred_api(&plugin).map(|c| c.is_floating), Some(false));
        assert!(gui.show(&plugin).is_err(), "nothing to show before create");

        gui.create(&plugin, config).unwrap();
        gui.set_scale(&plugin, 1.0).unwrap();
        assert_eq!(gui.get_size(&plugin), Some(GuiSize { width: 980, height: 680 }));
        gui.show(&plugin).unwrap();
        pump(&mut instance, Duration::from_millis(400));
        let plugin = instance.plugin_handle();
        gui.hide(&plugin).unwrap();
        gui.destroy(&plugin);
        // And again: a host may open and close the editor many times.
        gui.create(&plugin, config).unwrap();
        gui.show(&plugin).unwrap();
        pump(&mut instance, Duration::from_millis(200));
        gui.destroy(&instance.plugin_handle());
    }

    struct Blank;

    impl WindowHandler for Blank {
        fn draw(&self) -> Result<(), HandlerError> {
            Ok(())
        }
        fn resized(&self, _: WindowSize) -> Result<(), HandlerError> {
            Ok(())
        }
        fn on_event(&self, _: Event) -> EventStatus {
            EventStatus::Ignored
        }
    }

    #[test]
    fn embeds_in_a_host_window() {
        if !display_available() {
            return;
        }
        // A plain window standing in for the host's plugin frame.
        let (send, receive) = std::sync::mpsc::channel();
        let parent = Window::create(WindowSettings::new().with_title("test host frame"), move |ctx: WindowContext| {
            let id = match ctx.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Xcb(h)) => Some(u64::from(h.window.get())),
                Ok(RawWindowHandle::Xlib(h)) => Some(h.window as u64),
                _ => None,
            };
            let _ = send.send(id);
            Ok(Blank)
        })
        .unwrap();
        parent.show().unwrap();
        let parent_id = receive.recv_timeout(Duration::from_secs(5)).unwrap().expect("an X11 window id");

        let mut instance = new_instance();
        let plugin = instance.plugin_handle();
        let gui = plugin.get_extension::<PluginGui>().unwrap();
        gui.create(&plugin, GuiConfiguration { api_type: GuiApiType::X11, is_floating: false }).unwrap();
        gui.set_scale(&plugin, 1.0).unwrap();
        assert!(gui.show(&plugin).is_err(), "an embedded editor cannot be shown without a parent");
        // SAFETY: `parent` outlives the plugin's window: the editor is destroyed below, first.
        unsafe { gui.set_parent(&plugin, ClapWindow::from_x11_handle(parent_id as std::ffi::c_ulong)) }.unwrap();
        gui.show(&plugin).unwrap();
        pump(&mut instance, Duration::from_millis(500));
        let plugin = instance.plugin_handle();
        assert_eq!(gui.get_size(&plugin), Some(GuiSize { width: 980, height: 680 }));
        gui.destroy(&plugin);
        drop(instance);
        drop(parent);
    }
}
