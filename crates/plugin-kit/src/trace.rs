//! Opt-in log of what the host does, for diagnosing a host rather than the plugin.
//!
//! Set `PLUGIN_KIT_TRACE=1` in the host's environment. Everything goes to stderr, prefixed
//! `plugin-kit trace:`. Printing from the audio thread is not real-time safe; this is a
//! debugging aid and stays silent (one relaxed atomic load per block) unless asked for.

use clap_sys::events::{
    clap_event_header, clap_event_midi, clap_event_note, clap_event_param_gesture, clap_event_param_value,
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI, CLAP_EVENT_NOTE_CHOKE, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON,
    CLAP_EVENT_PARAM_GESTURE_BEGIN, CLAP_EVENT_PARAM_GESTURE_END, CLAP_EVENT_PARAM_VALUE,
};
use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::host::clap_host;
use clap_sys::process::clap_process;
use std::ffi::{c_char, CStr};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

/// Host extensions worth knowing about when a feature does not work in some host.
const HOST_EXTENSIONS: [&CStr; 12] = [
    c"clap.params",
    c"clap.note-name",
    c"clap.state",
    c"clap.gui",
    c"clap.note-ports",
    c"clap.audio-ports",
    c"clap.latency",
    c"clap.tail",
    c"clap.log",
    c"clap.thread-check",
    c"clap.timer-support",
    c"clap.posix-fd-support",
];
/// Blocks described in full before only blocks that carry events are.
const FULL_BLOCKS: u32 = 3;
/// Stop after this many lines so a forgotten variable cannot fill a disk.
const MAX_LINES: u32 = 2000;

static ENABLED: AtomicBool = AtomicBool::new(false);
static HOST: AtomicPtr<clap_host> = AtomicPtr::new(std::ptr::null_mut());
static HOST_REPORTED: AtomicBool = AtomicBool::new(false);
static BLOCKS: AtomicU32 = AtomicU32::new(0);
static LINES: AtomicU32 = AtomicU32::new(0);
static LAST_TRANSPORT_FLAGS: AtomicU32 = AtomicU32::new(u32::MAX);

/// Adds a line to the trace, if it is on. For things only the plugin sees, such as the host
/// calling one of its extensions.
pub fn log(text: std::fmt::Arguments) {
    if ENABLED.load(Ordering::Relaxed) {
        line(text);
    }
}

fn line(text: std::fmt::Arguments) {
    if LINES.fetch_add(1, Ordering::Relaxed) < MAX_LINES {
        eprintln!("plugin-kit trace: {text}");
    }
}

fn text(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return "(null)".to_owned();
    }
    // SAFETY: CLAP strings are valid, NUL-terminated and outlive the host struct they sit in.
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

/// Called when the host creates an instance.
///
/// # Safety
/// `host` must be null or the valid `clap_host` the instance was created with.
pub(crate) unsafe fn created(host: *const clap_host) {
    if std::env::var_os("PLUGIN_KIT_TRACE").is_none_or(|v| v.is_empty() || v == "0") {
        return;
    }
    ENABLED.store(true, Ordering::Relaxed);
    HOST.store(host.cast_mut(), Ordering::Relaxed);
    HOST_REPORTED.store(false, Ordering::Relaxed);
    // SAFETY: valid per the contract; only plain fields are read here, no callbacks.
    if let Some(h) = unsafe { host.as_ref() } {
        let v = h.clap_version;
        line(format_args!(
            "host \"{}\" {} by \"{}\", CLAP {}.{}.{}",
            text(h.name),
            text(h.version),
            text(h.vendor),
            v.major,
            v.minor,
            v.revision
        ));
    }
}

/// Called at the top of every `process`.
///
/// # Safety
/// `process` must be the valid `clap_process` the host passed.
pub(crate) unsafe fn block(process: &clap_process) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if !HOST_REPORTED.swap(true, Ordering::Relaxed) {
        // SAFETY: the host outlives its instances, and `get_extension` is callable from any thread.
        if let Some(h) = unsafe { HOST.load(Ordering::Relaxed).as_ref() } {
            for id in HOST_EXTENSIONS {
                let offered = h.get_extension.is_some_and(|get| !unsafe { get(h, id.as_ptr()) }.is_null());
                line(format_args!("host extension {} {}", id.to_string_lossy(), if offered { "offered" } else { "missing" }));
            }
        }
    }
    let index = BLOCKS.fetch_add(1, Ordering::Relaxed);
    // SAFETY: valid or null per CLAP.
    let events = unsafe { process.in_events.as_ref() };
    let count = events.and_then(|e| e.size.map(|size| unsafe { size(e) })).unwrap_or(0);
    // SAFETY: valid or null per CLAP.
    let transport = unsafe { process.transport.as_ref() };
    let flags = transport.map_or(u32::MAX - 1, |t| t.flags);
    let transport_changed = LAST_TRANSPORT_FLAGS.swap(flags, Ordering::Relaxed) != flags;
    if index >= FULL_BLOCKS && count == 0 && !transport_changed {
        return;
    }
    let out = unsafe { process.out_events.as_ref() };
    // SAFETY: the host passes `count` valid buffers (or a null list with a count of 0).
    let (inputs, outputs) = unsafe {
        (port_list(process.audio_inputs, process.audio_inputs_count), port_list(process.audio_outputs, process.audio_outputs_count))
    };
    let in_place = match (inputs.first(), outputs.first()) {
        // SAFETY: valid buffers per CLAP; only their first channel pointers are compared.
        (Some(i), Some(o)) if !i.data32.is_null() && !o.data32.is_null() && i.channel_count > 0 && o.channel_count > 0 => unsafe {
            *i.data32 == *o.data32
        },
        _ => false,
    };
    line(format_args!(
        "block {index}: {} frames, steady_time {}, {} in events, out_events {}, inputs [{}], outputs [{}]{}",
        process.frames_count,
        process.steady_time,
        count,
        match out {
            None => "NULL",
            Some(o) if o.try_push.is_none() => "without try_push",
            Some(_) => "present",
        },
        ports_text(inputs),
        ports_text(outputs),
        if in_place { ", main pair in place" } else { "" },
    ));
    match transport {
        None => line(format_args!("  transport: NULL")),
        Some(t) => {
            let h = t.header;
            line(format_args!(
                "  transport: header(size {}, space {}, type {}), flags {:#b} (tempo {}, beats {}, seconds {}, tsig {}, playing {}, \
                 recording {}, loop {}), tempo {}, song_pos_beats {:.4}, bar {}",
                h.size,
                h.space_id,
                h.type_,
                t.flags,
                t.flags & 1 != 0,
                t.flags & 2 != 0,
                t.flags & 4 != 0,
                t.flags & 8 != 0,
                t.flags & 16 != 0,
                t.flags & 32 != 0,
                t.flags & 64 != 0,
                t.tempo,
                t.song_pos_beats as f64 / (1i64 << 31) as f64,
                t.bar_number,
            ));
        }
    }
    let Some(events) = events else { return };
    let Some(get) = events.get else { return };
    for i in 0..count {
        // SAFETY: `i` is below the size the list just reported.
        let Some(header) = (unsafe { get(events, i).as_ref() }) else { continue };
        // SAFETY: the header says which event struct it starts.
        unsafe { event(header) };
    }
}

/// # Safety
/// `buffers` must be null or point at `count` valid buffers.
unsafe fn port_list<'a>(buffers: *const clap_audio_buffer, count: u32) -> &'a [clap_audio_buffer] {
    if buffers.is_null() || count == 0 {
        &[]
    } else {
        // SAFETY: per the contract.
        unsafe { std::slice::from_raw_parts(buffers, count as usize) }
    }
}

/// "2 ch, 1 ch f64" for a list of audio buffers.
fn ports_text(buffers: &[clap_audio_buffer]) -> String {
    let port = |b: &clap_audio_buffer| {
        let kind = if !b.data32.is_null() { "" } else if !b.data64.is_null() { " f64" } else { " no data" };
        format!("{} ch{kind}", b.channel_count)
    };
    buffers.iter().map(port).collect::<Vec<_>>().join(", ")
}

/// # Safety
/// `header` must start a complete event of the type it names.
unsafe fn event(header: &clap_event_header) {
    let at = header.time;
    let ptr = std::ptr::from_ref(header);
    if header.space_id != CLAP_CORE_EVENT_SPACE_ID {
        line(format_args!("  @{at} event in space {} type {}", header.space_id, header.type_));
        return;
    }
    // SAFETY (all casts below): a core event of this type is this struct.
    match header.type_ {
        kind @ (CLAP_EVENT_NOTE_ON | CLAP_EVENT_NOTE_OFF | CLAP_EVENT_NOTE_CHOKE) => {
            let e = unsafe { &*ptr.cast::<clap_event_note>() };
            let name = ["NOTE_ON", "NOTE_OFF", "NOTE_CHOKE"][usize::from(kind)];
            line(format_args!("  @{at} {name} key {} channel {} port {} velocity {:.3}", e.key, e.channel, e.port_index, e.velocity));
        }
        CLAP_EVENT_MIDI => {
            let e = unsafe { &*ptr.cast::<clap_event_midi>() };
            line(format_args!("  @{at} MIDI port {} [{:#04x}, {}, {}]", e.port_index, e.data[0], e.data[1], e.data[2]));
        }
        CLAP_EVENT_PARAM_VALUE => {
            let e = unsafe { &*ptr.cast::<clap_event_param_value>() };
            line(format_args!(
                "  @{at} PARAM_VALUE id {} value {} (note_id {}, port {}, channel {}, key {}, header flags {:#b})",
                e.param_id, e.value, e.note_id, e.port_index, e.channel, e.key, header.flags
            ));
        }
        kind @ (CLAP_EVENT_PARAM_GESTURE_BEGIN | CLAP_EVENT_PARAM_GESTURE_END) => {
            let e = unsafe { &*ptr.cast::<clap_event_param_gesture>() };
            let name = if kind == CLAP_EVENT_PARAM_GESTURE_BEGIN { "PARAM_GESTURE_BEGIN" } else { "PARAM_GESTURE_END" };
            line(format_args!("  @{at} {name} id {}", e.param_id));
        }
        other => line(format_args!("  @{at} core event type {other} (size {})", header.size)),
    }
}
