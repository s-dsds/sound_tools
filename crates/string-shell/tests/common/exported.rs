//! What the plugin file of each instrument must do, through the entry it exports. The rest is
//! tested in `crates/string-shell`; here it is that the right instrument is behind the right id.

use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{NoteOnEvent, TransportEvent};
use clack_host::prelude::*;
use clap_sys::events::clap_event_transport;
use std::ffi::CString;
use string_engine::{params, Kind, Patch};

struct Quiet;
impl SharedHandler<'_> for Quiet {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct TestHost;
impl HostHandlers for TestHost {
    type Shared<'a> = Quiet;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

/// A transport whose event header the host forgot to fill in, as some do.
fn blank_transport() -> TransportEvent {
    use clap_sys::events::{clap_event_header, CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_TEMPO};
    // SAFETY: the struct is plain numbers; all-zero is a valid value.
    let mut raw: clap_event_transport = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<clap_event_transport>() as u32;
    raw.header = clap_event_header { size, time: 0, space_id: 0, type_: CLAP_EVENT_TRANSPORT, flags: 0 };
    (raw.flags, raw.tempo) = (CLAP_TRANSPORT_HAS_TEMPO, 140.0);
    let mut event = TransportEvent::from_raw(&raw);
    // SAFETY: only the header is changed; the plugin must not rely on it.
    unsafe { event.as_raw_mut() }.header = clap_event_header { size: 0, time: 0, space_id: 0, type_: 0, flags: 0 };
    event
}

/// Loads the plugin, plays a note with it or sends a sound through, and takes its state out and back in.
pub fn check(entry: &'static EntryPoint, id: &str, kind: Kind) {
    // The user's own presets stay out of it.
    std::env::set_var("XDG_DATA_HOME", std::env::temp_dir().join("string-plugin-tests-no-presets"));
    // SAFETY: the descriptor is the plugin's own static entry point.
    let entry = unsafe { PluginEntry::load_from_raw(entry, c"/test/plugin.clap") }.unwrap();
    let factory = entry.get_plugin_factory().unwrap();
    let all: Vec<_> = factory.plugin_descriptors().map(|d| (d.id().unwrap().to_owned(), d.name().unwrap().to_owned())).collect();
    assert_eq!(all, [(CString::new(id).unwrap(), CString::new(kind.name()).unwrap())]);

    let info = HostInfo::new("test host", "dsds", "", "0").unwrap();
    let mut instance = PluginInstance::<TestHost>::new(|_| Quiet, |_| (), &entry, &all[0].0, &info).unwrap();
    let mut plugin = instance.plugin_handle();
    let shown = plugin.get_extension::<PluginParams>().unwrap().count(&plugin) as usize;
    assert_eq!(shown, params::exposed(kind).len());
    let state = plugin.get_extension::<PluginState>().unwrap();
    let (key, value) = if kind.is_effect() { ("master_width", 0.4) } else { ("hand_mute", 0.4) };
    let sound = Patch::named(kind, "A sound", "Test").with(key, value).to_json();
    state.load(&mut plugin, &mut sound.as_bytes()).unwrap();
    let mut saved = Vec::new();
    state.save(&mut plugin, &mut saved).unwrap();
    assert_eq!(Patch::from_json(kind, &saved).unwrap().get(key), Some(value));

    let config = PluginAudioConfiguration { sample_rate: 48_000.0, min_frames_count: 1, max_frames_count: 1024 };
    let mut processor = instance.activate(|_, _| (), config).unwrap().start_processing().unwrap();
    let (mut ports, mut ways_in) = (AudioPorts::with_capacity(2, 1), AudioPorts::with_capacity(2, 1));
    let (mut events, mut said) = (EventBuffer::new(), EventBuffer::new());
    if !kind.is_effect() {
        events.push(&NoteOnEvent::new(0, Pckn::new(0u16, 0u16, u16::from(kind.range().0 + 12), 0u32), 0.9));
    }
    for _ in 0..20 {
        let (mut l, mut r) = ([9.0f32; 1024], [9.0f32; 1024]);
        let channels = AudioPortBufferType::f32_output_only([&mut l[..], &mut r[..]]);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer { latency: 0, channels }]);
        let (input, mut output) = (InputEvents::from_buffer(&events), OutputEvents::from_buffer(&mut said));
        let (mut in_l, mut in_r) = ([0.25f32; 1024], [0.25f32; 1024]);
        let ways = [&mut in_l, &mut in_r].map(|c| InputChannel::from_buffer(&mut c[..], false));
        let given = ways_in.with_input_buffers([AudioPortBuffer { latency: 0, channels: AudioPortBufferType::f32_input_only(ways) }]);
        let given = if kind.is_effect() { given } else { InputAudioBuffers::empty() };
        processor.process(&given, &mut outputs, &input, &mut output, None, Some(&blank_transport())).unwrap();
        assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() <= 1.0));
        assert!(!kind.is_effect() || l[1000] == 0.25 && r[1000] == 0.25, "as it starts it lets everything through");
        events.clear();
    }
    instance.deactivate(processor.stop_processing());
}

type EntryPoint = clap_sys::entry::clap_plugin_entry;
