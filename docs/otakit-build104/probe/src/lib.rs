//! A CLAP probe: writes down what a host asks for and sends. Not for real use (logs from the audio thread).
#![allow(clippy::missing_safety_doc, static_mut_refs)]
use clap_sys::{audio_buffer::*, entry::*, events::*, ext::{audio_ports::*, latency::*, note_name::*, note_ports::*, params::*, state::*}, factory::plugin_factory::*, host::*, plugin::*, process::*, stream::*, version::*};
use std::{collections::HashSet, ffi::{c_char, c_void, CStr}, io::Write, ptr::null, sync::Mutex, time::Instant};

static LOG: Mutex<Option<(std::fs::File, Instant)>> = Mutex::new(None);
fn log(s: String) {
    let mut l = LOG.lock().unwrap();
    let (f, t) = l.get_or_insert_with(|| {
        let p = std::env::var("PROBE_LOG").unwrap_or_else(|_| format!("{}/probe.log", std::env::var("HOME").unwrap_or_default()));
        (std::fs::OpenOptions::new().create(true).append(true).open(p).unwrap(), Instant::now())
    });
    let _ = writeln!(f, "{:8.3} {s}", t.elapsed().as_secs_f32());
}
macro_rules! say { ($p:expr, $($t:tt)*) => { log(format!("[{}] {}", $p.tag(), format!($($t)*))) } }

struct P {
    fx: bool, keys: bool, host: *const clap_host, rate: f64, seen: Mutex<HashSet<String>>, start: Instant, swaps: u32, asked: u32,
    phase: f64, held: i32, flags: u32, blocks: u64, frames: u32, in_peak: f32, last_say: Instant, values: [f64; 4], beat: f64,
}
impl P { fn tag(&self) -> &'static str { if !self.keys { "fx-nokeys" } else if self.fx { "fx" } else { "synth" } } }
unsafe fn me<'a>(p: *const clap_plugin) -> &'a mut P { &mut *((*p).plugin_data as *mut P) }
fn put(dst: &mut [c_char], s: &str) { for (d, b) in dst.iter_mut().zip(s.bytes().chain([0])) { *d = b as c_char } }

struct Sync2<T>(T);
unsafe impl<T> Sync for Sync2<T> {}
macro_rules! c { ($s:literal) => { concat!($s, "\0").as_ptr() as *const c_char } }
static F_SYNTH: Sync2<[*const c_char; 3]> = Sync2([c!("instrument"), c!("synthesizer"), null()]);
static F_FX: Sync2<[*const c_char; 3]> = Sync2([c!("audio-effect"), c!("stereo"), null()]);
const fn desc(id: *const c_char, name: *const c_char, f: *const *const c_char) -> clap_plugin_descriptor {
    clap_plugin_descriptor { clap_version: CLAP_VERSION, id, name, vendor: c!("test"), url: c!(""), manual_url: c!(""), support_url: c!(""), version: c!("1"), description: c!(""), features: f }
}
static D: [clap_plugin_descriptor; 3] = [desc(c!("test.probe.synth"), c!("Probe Synth"), &F_SYNTH.0 as *const _ as _), desc(c!("test.probe.fx"), c!("Probe FX"), &F_FX.0 as *const _ as _), desc(c!("test.probe.fxn"), c!("Probe FX no keys"), &F_FX.0 as *const _ as _)];

// ---- extensions
unsafe extern "C" fn ap_count(p: *const clap_plugin, input: bool) -> u32 { match (me(p).fx, input) { (true, _) => 1, (false, true) => 0, _ => 3 } }
unsafe extern "C" fn ap_get(p: *const clap_plugin, i: u32, input: bool, o: *mut clap_audio_port_info) -> bool {
    let o = &mut *o; o.id = i; o.flags = if i == 0 { CLAP_AUDIO_PORT_IS_MAIN } else { 0 }; o.channel_count = 2; o.port_type = CLAP_PORT_STEREO.as_ptr(); o.in_place_pair = u32::MAX;
    put(&mut o.name, ["Main", "Kick", "Snare"][i as usize % 3]); say!(me(p), "audio port info input={input} {i}"); true
}
static AP: clap_plugin_audio_ports = clap_plugin_audio_ports { count: Some(ap_count), get: Some(ap_get) };
unsafe extern "C" fn np_count(_: *const clap_plugin, input: bool) -> u32 { input as u32 }
unsafe extern "C" fn np_get(_: *const clap_plugin, _: u32, _: bool, o: *mut clap_note_port_info) -> bool {
    let o = &mut *o; o.id = 1; o.supported_dialects = CLAP_NOTE_DIALECT_CLAP | CLAP_NOTE_DIALECT_MIDI; o.preferred_dialect = CLAP_NOTE_DIALECT_CLAP; put(&mut o.name, "Keys"); true
}
static NP: clap_plugin_note_ports = clap_plugin_note_ports { count: Some(np_count), get: Some(np_get) };
unsafe extern "C" fn nn_count(p: *const clap_plugin) -> u32 { say!(me(p), "note names asked"); 3 }
unsafe extern "C" fn nn_get(p: *const clap_plugin, i: u32, o: *mut clap_note_name) -> bool {
    let o = &mut *o; o.port = -1; o.channel = -1; o.key = [12, 36, 95][i as usize]; put(&mut o.name, &format!("name {i} v{}", me(p).swaps)); true
}
static NN: clap_plugin_note_name = clap_plugin_note_name { count: Some(nn_count), get: Some(nn_get) };
unsafe extern "C" fn lat(p: *const clap_plugin) -> u32 { say!(me(p), "latency asked, answered 4800"); 4800 }
static LAT: clap_plugin_latency = clap_plugin_latency { get: Some(lat) };
unsafe extern "C" fn pa_count(p: *const clap_plugin) -> u32 { say!(me(p), "param count asked"); 4 }
unsafe extern "C" fn pa_info(p: *const clap_plugin, i: u32, o: *mut clap_param_info) -> bool {
    let odd = me(p).swaps % 2 == 1; let o = &mut *o; o.id = 10 * (i + 1); o.cookie = std::ptr::null_mut(); o.min_value = 0.0; o.max_value = 1.0; o.default_value = 0.5; o.flags = CLAP_PARAM_IS_AUTOMATABLE;
    let (n, m) = match (i, odd) { (0, false) => ("Drive", "Rig/1 Fuzz"), (0, true) => ("Feedback", "Rig/1 Echo"), (1, _) => ("Tone", "Rig/2 Amp"), (2, false) => ("Spare", "Rig/3 Empty"), (2, true) => ("Rate", "Rig/3 Phaser"), _ => ("Master", "Out") };
    if i == 2 && !odd { o.flags |= CLAP_PARAM_IS_HIDDEN }
    put(&mut o.name, n); put(&mut o.module, m); say!(me(p), "param info {i}: {n} ({m}) flags {:#x}", o.flags); true
}
unsafe extern "C" fn pa_value(p: *const clap_plugin, id: u32, v: *mut f64) -> bool { *v = me(p).values[(id / 10 - 1) as usize % 4]; if me(p).seen.lock().unwrap().insert(format!("get_value {id} s{}", me(p).swaps)) { say!(me(p), "get_value {id}") } true }
unsafe extern "C" fn pa_text(_: *const clap_plugin, _: u32, v: f64, o: *mut c_char, n: u32) -> bool { put(std::slice::from_raw_parts_mut(o, n as usize), &format!("{:.0} %", v * 100.0)); true }
unsafe extern "C" fn pa_parse(_: *const clap_plugin, _: u32, _: *const c_char, _: *mut f64) -> bool { false }
unsafe extern "C" fn pa_flush(p: *const clap_plugin, i: *const clap_input_events, _: *const clap_output_events) { say!(me(p), "flush"); events(me(p), i) }
static PA: clap_plugin_params = clap_plugin_params { count: Some(pa_count), get_info: Some(pa_info), get_value: Some(pa_value), value_to_text: Some(pa_text), text_to_value: Some(pa_parse), flush: Some(pa_flush) };
unsafe extern "C" fn st_save(p: *const clap_plugin, s: *const clap_ostream) -> bool { if me(p).seen.lock().unwrap().insert("save".into()) { say!(me(p), "state save (first)") } let b = [7u8; 4]; ((*s).write.unwrap())(s, b.as_ptr() as _, 4) == 4 }
unsafe extern "C" fn st_load(p: *const clap_plugin, s: *const clap_istream) -> bool { let mut b = [0u8; 8]; let n = ((*s).read.unwrap())(s, b.as_mut_ptr() as _, 8); say!(me(p), "state load {n} bytes"); true }
static ST: clap_plugin_state = clap_plugin_state { save: Some(st_save), load: Some(st_load) };

unsafe extern "C" fn ext(p: *const clap_plugin, id: *const c_char) -> *const c_void {
    let s = CStr::from_ptr(id).to_string_lossy().into_owned(); let m = me(p);
    let r: *const c_void = match s.as_str() { "clap.audio-ports" => &AP as *const _ as _, "clap.note-ports" if m.keys => &NP as *const _ as _, "clap.note-name" if m.keys => &NN as *const _ as _, "clap.latency" => &LAT as *const _ as _, "clap.params" => &PA as *const _ as _, "clap.state" => &ST as *const _ as _, _ => null() };
    if m.seen.lock().unwrap().insert(format!("ext {s}")) { say!(m, "host asks the plugin for {s}: {}", if r.is_null() { "not there" } else { "given" }) }
    r
}
// ---- life
unsafe extern "C" fn init(p: *const clap_plugin) -> bool {
    let m = me(p); let h = &*m.host; let get = h.get_extension.unwrap();
    say!(m, "init, host {:?} {:?}", CStr::from_ptr(h.name), CStr::from_ptr(h.version));
    let all = [c"clap.params", c"clap.state", c"clap.gui", c"clap.latency", c"clap.tail", c"clap.note-name", c"clap.note-ports", c"clap.audio-ports", c"clap.audio-ports-config", c"clap.log", c"clap.thread-check", c"clap.thread-pool", c"clap.timer-support", c"clap.posix-fd-support", c"clap.track-info/1", c"clap.track-info", c"clap.voice-info", c"clap.preset-load/2", c"clap.preset-load", c"clap.remote-controls/2", c"clap.remote-controls", c"clap.context-menu/1", c"clap.context-menu", c"clap.event-registry"];
    let (mut yes, mut no) = (vec![], vec![]);
    for e in all { if get(h, e.as_ptr()).is_null() { no.push(e.to_str().unwrap()) } else { yes.push(e.to_str().unwrap()) } }
    say!(m, "host offers {yes:?}"); say!(m, "host lacks {no:?}"); true
}
unsafe extern "C" fn destroy(p: *const clap_plugin) { say!(me(p), "destroy"); drop(Box::from_raw((*p).plugin_data as *mut P)); drop(Box::from_raw(p as *mut clap_plugin)) }
unsafe extern "C" fn activate(p: *const clap_plugin, r: f64, a: u32, b: u32) -> bool { me(p).rate = r; say!(me(p), "activate {r} Hz, {a}..{b} frames"); true }
unsafe extern "C" fn deactivate(p: *const clap_plugin) { say!(me(p), "deactivate") }
unsafe extern "C" fn startp(p: *const clap_plugin) -> bool { say!(me(p), "start_processing"); true }
unsafe extern "C" fn stopp(p: *const clap_plugin) { say!(me(p), "stop_processing") }
unsafe extern "C" fn reset(p: *const clap_plugin) { me(p).held = 0; say!(me(p), "reset") }
unsafe extern "C" fn main_thread(p: *const clap_plugin) {
    let m = me(p); m.swaps += 1; say!(m, "on_main_thread: names change (v{}), rescan(INFO|TEXT|VALUES) and note names changed", m.swaps);
    let e = ((*m.host).get_extension.unwrap())(m.host, CLAP_EXT_PARAMS.as_ptr()) as *const clap_host_params;
    if !e.is_null() { ((*e).rescan.unwrap())(m.host, CLAP_PARAM_RESCAN_INFO | CLAP_PARAM_RESCAN_TEXT | CLAP_PARAM_RESCAN_VALUES) }
    let e = ((*m.host).get_extension.unwrap())(m.host, CLAP_EXT_NOTE_NAME.as_ptr()) as *const clap_host_note_name;
    if !e.is_null() { ((*e).changed.unwrap())(m.host) }
}
unsafe fn events(m: &mut P, i: *const clap_input_events) {
    if i.is_null() { return } let n = ((*i).size.unwrap())(i);
    for k in 0..n {
        let h = ((*i).get.unwrap())(i, k); if h.is_null() { continue }
        let t = (*h).time;
        match (*h).type_ {
            0..=2 => { let e = &*(h as *const clap_event_note); m.held += match (*h).type_ { 0 => 1, _ => -1 }; m.held = m.held.max(0);
                say!(m, "@{t} beat {:.3} {} key {} vel {:.3} note_id {} chan {} port {} flags {}", m.beat, ["ON ", "OFF", "CHOKE"][(*h).type_ as usize], e.key, e.velocity, e.note_id, e.channel, e.port_index, (*h).flags) }
            CLAP_EVENT_PARAM_VALUE => { let e = &*(h as *const clap_event_param_value); m.values[(e.param_id / 10).wrapping_sub(1) as usize % 4] = e.value; say!(m, "@{t} beat {:.3} PARAM {} = {:.3}", m.beat, e.param_id, e.value) }
            CLAP_EVENT_MIDI => { let e = &*(h as *const clap_event_midi); say!(m, "@{t} beat {:.3} MIDI {:02x?}", m.beat, e.data) }
            CLAP_EVENT_NOTE_EXPRESSION => { let e = &*(h as *const clap_event_note_expression); say!(m, "@{t} EXPRESSION {} = {:.3} key {}", e.expression_id, e.value, e.key) }
            x => say!(m, "@{t} event type {x}"),
        }
    }
}
unsafe extern "C" fn process(p: *const clap_plugin, pr: *const clap_process) -> i32 {
    let (m, pr) = (me(p), &*pr); let n = pr.frames_count as usize;
    if !pr.transport.is_null() { let t = &*pr.transport; m.beat = t.song_pos_beats as f64 / (1i64 << 31) as f64;
        if t.flags != m.flags { m.flags = t.flags; say!(m, "transport flags {:#010b} tempo {} beat {:.3} loop {:.2}..{:.2} bar {} at {:.2} tsig {}/{}", t.flags, t.tempo, m.beat, t.loop_start_beats as f64 / 2147483648.0, t.loop_end_beats as f64 / 2147483648.0, t.bar_number, t.bar_start as f64 / 2147483648.0, t.tsig_num, t.tsig_denom) } }
    if m.blocks == 0 || pr.frames_count != m.frames { if m.asked < 12 { m.asked += 1; say!(m, "process {} frames, {} in, {} out, steady {}", n, pr.audio_inputs_count, pr.audio_outputs_count, pr.steady_time) } m.frames = pr.frames_count }
    m.blocks += 1; events(m, pr.in_events);
    let outs: &mut [clap_audio_buffer] = std::slice::from_raw_parts_mut(pr.audio_outputs, pr.audio_outputs_count as usize);
    if m.fx {
        if pr.audio_inputs_count > 0 && !outs.is_empty() { let i = &*pr.audio_inputs; for c in 0..i.channel_count.min(outs[0].channel_count) as usize {
            let (a, b) = (*i.data32.add(c), *outs[0].data32.add(c)); for k in 0..n { let v = *a.add(k); m.in_peak = m.in_peak.max(v.abs()); *b.add(k) = if m.held > 0 { 0.0 } else { v } } } }
        if m.last_say.elapsed().as_millis() > 1500 { say!(m, "input peak {:.4}, held {}", m.in_peak, m.held); m.in_peak = 0.0; m.last_say = Instant::now() }
    } else {
        for (o, b) in outs.iter_mut().enumerate() { for c in 0..b.channel_count as usize { let d = *b.data32.add(c); let mut ph = m.phase;
            for k in 0..n { ph += 1.0 / m.rate; *d.add(k) = if o == 1 && m.held > 0 { (0.4 * (ph * 880.0 * std::f64::consts::TAU).sin()) as f32 } else { 0.0 } } } }
        m.phase += n as f64 / m.rate;
    }
    if m.start.elapsed().as_secs() / 8 > m.swaps as u64 && m.seen.lock().unwrap().insert(format!("cb{}", m.swaps)) { ((*m.host).request_callback.unwrap())(m.host) }
    CLAP_PROCESS_CONTINUE
}
// ---- factory
unsafe extern "C" fn f_count(_: *const clap_plugin_factory) -> u32 { 3 }
unsafe extern "C" fn f_desc(_: *const clap_plugin_factory, i: u32) -> *const clap_plugin_descriptor { &D[i as usize] }
unsafe extern "C" fn f_new(_: *const clap_plugin_factory, h: *const clap_host, id: *const c_char) -> *const clap_plugin {
    let id = CStr::from_ptr(id); let keys = id != c"test.probe.fxn"; let fx = id != c"test.probe.synth";
    let now = Instant::now();
    let d = Box::new(P { fx, keys, host: h, rate: 44100.0, seen: Mutex::default(), start: now, swaps: 0, asked: 0, phase: 0.0, held: 0, flags: 0, blocks: 0, frames: 0, in_peak: 0.0, last_say: now, values: [0.5; 4], beat: 0.0 });
    Box::into_raw(Box::new(clap_plugin { desc: &D[fx as usize + !keys as usize], plugin_data: Box::into_raw(d) as _, init: Some(init), destroy: Some(destroy), activate: Some(activate), deactivate: Some(deactivate), start_processing: Some(startp), stop_processing: Some(stopp), reset: Some(reset), process: Some(process), get_extension: Some(ext), on_main_thread: Some(main_thread) }))
}
static FACTORY: clap_plugin_factory = clap_plugin_factory { get_plugin_count: Some(f_count), get_plugin_descriptor: Some(f_desc), create_plugin: Some(f_new) };
unsafe extern "C" fn e_init(_: *const c_char) -> bool { true }
unsafe extern "C" fn e_deinit() {}
unsafe extern "C" fn e_get(id: *const c_char) -> *const c_void { let s = CStr::from_ptr(id); log(format!("host asks the file for {s:?}")); if s == CLAP_PLUGIN_FACTORY_ID { &FACTORY as *const _ as _ } else { null() } }
#[no_mangle]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry { clap_version: CLAP_VERSION, init: Some(e_init), deinit: Some(e_deinit), get_factory: Some(e_get) };
