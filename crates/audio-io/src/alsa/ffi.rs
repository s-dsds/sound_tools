//! The functions of `libasound.so.2` that are used, declared by hand after ALSA's documentation
//! of its C interface. Types the library keeps to itself are plain `c_void` here.

use libloading::Library;
use std::ffi::{c_char, c_int, c_long, c_short, c_uint, c_ulong, c_void};

macro_rules! functions {
    ($($(#[$when:meta])* $name:ident($($arg:ty),*) $(-> $result:ty)?;)*) => {
        /// One pointer per function. All of them stay valid: the library is never unloaded.
        pub struct Api {
            $($(#[$when])* pub $name: unsafe extern "C" fn($($arg),*) $(-> $result)?,)*
        }

        impl Api {
            pub fn load() -> Result<Self, String> {
                // SAFETY: loading runs the library's initialisers, which have no conditions.
                let library = unsafe { Library::new("libasound.so.2") }.map_err(|e| e.to_string())?;
                // Never unloaded, so that the pointers below may be copied out.
                let library: &'static Library = Box::leak(Box::new(library));
                Ok(Self {
                    // SAFETY: each type is the one in the library's documentation. Where a symbol has
                    // several versions the newest is found, which is the documented one.
                    $($(#[$when])* $name: *unsafe { library.get(concat!(stringify!($name), "\0").as_bytes()) }.map_err(|e| e.to_string())?,)*
                })
            }
        }
    };
}

type Out<T> = *mut T;

functions! {
    snd_strerror(c_int) -> *const c_char;

    snd_device_name_hint(c_int, *const c_char, Out<*mut *mut c_void>) -> c_int;
    snd_device_name_get_hint(*const c_void, *const c_char) -> *mut c_char;
    snd_device_name_free_hint(*mut *mut c_void) -> c_int;

    snd_pcm_open(Out<*mut c_void>, *const c_char, c_int, c_int) -> c_int;
    snd_pcm_close(*mut c_void) -> c_int;
    snd_pcm_prepare(*mut c_void) -> c_int;
    snd_pcm_drop(*mut c_void) -> c_int;
    snd_pcm_wait(*mut c_void, c_int) -> c_int;
    snd_pcm_avail_update(*mut c_void) -> c_long;
    snd_pcm_writei(*mut c_void, *const c_void, c_ulong) -> c_long;
    snd_pcm_recover(*mut c_void, c_int, c_int) -> c_int;

    snd_pcm_hw_params_malloc(Out<*mut c_void>) -> c_int;
    snd_pcm_hw_params_free(*mut c_void);
    snd_pcm_hw_params_any(*mut c_void, *mut c_void) -> c_int;
    snd_pcm_hw_params_set_access(*mut c_void, *mut c_void, c_int) -> c_int;
    snd_pcm_hw_params_set_format(*mut c_void, *mut c_void, c_int) -> c_int;
    snd_pcm_hw_params_set_channels_near(*mut c_void, *mut c_void, *mut c_uint) -> c_int;
    snd_pcm_hw_params_set_rate_near(*mut c_void, *mut c_void, *mut c_uint, *mut c_int) -> c_int;
    snd_pcm_hw_params_set_period_size_near(*mut c_void, *mut c_void, *mut c_ulong, *mut c_int) -> c_int;
    snd_pcm_hw_params_set_buffer_size_near(*mut c_void, *mut c_void, *mut c_ulong) -> c_int;
    snd_pcm_hw_params(*mut c_void, *mut c_void) -> c_int;
    snd_pcm_hw_params_get_channels(*const c_void, Out<c_uint>) -> c_int;
    snd_pcm_hw_params_get_rate(*const c_void, Out<c_uint>, Out<c_int>) -> c_int;
    snd_pcm_hw_params_get_period_size(*const c_void, Out<c_ulong>, Out<c_int>) -> c_int;
    snd_pcm_hw_params_get_buffer_size(*const c_void, Out<c_ulong>) -> c_int;

    snd_pcm_sw_params_malloc(Out<*mut c_void>) -> c_int;
    snd_pcm_sw_params_free(*mut c_void);
    snd_pcm_sw_params_current(*mut c_void, *mut c_void) -> c_int;
    snd_pcm_sw_params_set_start_threshold(*mut c_void, *mut c_void, c_ulong) -> c_int;
    snd_pcm_sw_params_set_avail_min(*mut c_void, *mut c_void, c_ulong) -> c_int;
    snd_pcm_sw_params(*mut c_void, *mut c_void) -> c_int;

    snd_seq_open(Out<*mut c_void>, *const c_char, c_int, c_int) -> c_int;
    snd_seq_close(*mut c_void) -> c_int;
    snd_seq_client_id(*mut c_void) -> c_int;
    snd_seq_set_client_name(*mut c_void, *const c_char) -> c_int;
    snd_seq_set_client_pool_input(*mut c_void, usize) -> c_int;
    snd_seq_poll_descriptors(*mut c_void, *mut libc::pollfd, c_uint, c_short) -> c_int;
    snd_seq_event_input(*mut c_void, Out<*mut Event>) -> c_int;
    #[cfg(test)]
    snd_seq_event_output_direct(*mut c_void, *mut Event) -> c_int;
    snd_seq_drain_output(*mut c_void) -> c_int;

    snd_seq_client_info_malloc(Out<*mut c_void>) -> c_int;
    snd_seq_client_info_free(*mut c_void);
    snd_seq_client_info_set_client(*mut c_void, c_int);
    snd_seq_client_info_get_client(*const c_void) -> c_int;
    snd_seq_client_info_get_name(*mut c_void) -> *const c_char;
    snd_seq_query_next_client(*mut c_void, *mut c_void) -> c_int;

    snd_seq_port_info_malloc(Out<*mut c_void>) -> c_int;
    snd_seq_port_info_free(*mut c_void);
    snd_seq_port_info_set_client(*mut c_void, c_int);
    snd_seq_port_info_set_port(*mut c_void, c_int);
    snd_seq_port_info_get_port(*const c_void) -> c_int;
    snd_seq_port_info_get_name(*const c_void) -> *const c_char;
    snd_seq_port_info_get_capability(*const c_void) -> c_uint;
    snd_seq_port_info_set_name(*mut c_void, *const c_char);
    snd_seq_port_info_set_capability(*mut c_void, c_uint);
    snd_seq_port_info_set_type(*mut c_void, c_uint);
    snd_seq_port_info_set_midi_channels(*mut c_void, c_int);
    snd_seq_port_info_set_timestamping(*mut c_void, c_int);
    snd_seq_port_info_set_timestamp_real(*mut c_void, c_int);
    snd_seq_port_info_set_timestamp_queue(*mut c_void, c_int);
    snd_seq_query_next_port(*mut c_void, *mut c_void) -> c_int;
    snd_seq_create_port(*mut c_void, *mut c_void) -> c_int;
    snd_seq_connect_from(*mut c_void, c_int, c_int, c_int) -> c_int;
    snd_seq_disconnect_from(*mut c_void, c_int, c_int, c_int) -> c_int;

    snd_seq_alloc_queue(*mut c_void) -> c_int;
    snd_seq_control_queue(*mut c_void, c_int, c_int, c_int, *mut Event) -> c_int;
    snd_seq_queue_status_malloc(Out<*mut c_void>) -> c_int;
    snd_seq_queue_status_free(*mut c_void);
    snd_seq_get_queue_status(*mut c_void, c_int, *mut c_void) -> c_int;
    snd_seq_queue_status_get_real_time(*const c_void) -> *const RealTime;
}

/// `snd_pcm_stream_t`: playback.
pub const PLAYBACK: c_int = 0;
/// Never wait inside the library, for playback and sequencer alike.
pub const NONBLOCK: c_int = 1;
/// `snd_pcm_access_t`: interleaved frames, written with `snd_pcm_writei`.
pub const RW_INTERLEAVED: c_int = 3;

/// `snd_pcm_format_t`, in this machine's byte order.
const BIG: c_int = cfg!(target_endian = "big") as c_int;
pub const S16: c_int = 2 + BIG;
pub const S32: c_int = 10 + BIG;
pub const FLOAT: c_int = 14 + BIG;

/// `snd_seq_real_time_t`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RealTime {
    pub seconds: c_uint,
    pub nanoseconds: c_uint,
}

impl RealTime {
    pub fn as_ns(self) -> u64 {
        u64::from(self.seconds) * 1_000_000_000 + u64::from(self.nanoseconds)
    }
}

/// `snd_seq_addr_t`: a client and one of its ports.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub client: u8,
    pub port: u8,
}

/// `snd_seq_event_t`. The time is a union of which only the real time is used, and the data is one
/// that is read according to `kind`: see [`Event::address`], [`Event::note`], [`Event::control`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Event {
    pub kind: u8,
    pub flags: u8,
    pub tag: u8,
    pub queue: u8,
    pub time: RealTime,
    pub source: Address,
    pub dest: Address,
    pub data: [u8; 12],
}

const _: () = assert!(std::mem::size_of::<Event>() == 28 && std::mem::align_of::<Event>() == 4);

impl Event {
    /// Channel, key and velocity (or pressure).
    pub fn note(&self) -> [u8; 3] {
        [self.data[0], self.data[1], self.data[2]]
    }

    /// Channel, number and value. After the channel come three unused bytes.
    pub fn control(&self) -> (u8, u32, i32) {
        let word = |at: usize| [self.data[at], self.data[at + 1], self.data[at + 2], self.data[at + 3]];
        (self.data[0], u32::from_ne_bytes(word(4)), i32::from_ne_bytes(word(8)))
    }

    /// Which client or port an announcement is about.
    pub fn address(&self) -> Address {
        Address { client: self.data[0], port: self.data[1] }
    }
}

/// `snd_seq_event_type`.
pub mod kind {
    pub const NOTE_ON: u8 = 6;
    pub const NOTE_OFF: u8 = 7;
    pub const KEY_PRESSURE: u8 = 8;
    pub const CONTROLLER: u8 = 10;
    pub const PROGRAM: u8 = 11;
    pub const CHANNEL_PRESSURE: u8 = 12;
    pub const PITCH_BEND: u8 = 13;
    pub const QUEUE_START: u8 = 30;
    pub const CLIENT_EXIT: u8 = 61;
    pub const CLIENT_CHANGE: u8 = 62;
    pub const PORT_START: u8 = 63;
    pub const PORT_EXIT: u8 = 64;
    pub const PORT_CHANGE: u8 = 65;
}

/// The time of the event is a real time, not a count of ticks.
pub const STAMPED_REAL: u8 = 1;

/// Input and output: starting a queue takes both.
pub const DUPLEX: c_int = 3;
/// The client `System` and its port that tells of clients and ports coming and going.
pub const ANNOUNCE: Address = Address { client: 0, port: 1 };

/// What a port allows.
pub mod capability {
    use std::ffi::c_uint;

    pub const READ: c_uint = 1 << 0;
    pub const WRITE: c_uint = 1 << 1;
    pub const SUBSCRIBE_READ: c_uint = 1 << 5;
    pub const SUBSCRIBE_WRITE: c_uint = 1 << 6;
    pub const NO_EXPORT: c_uint = 1 << 7;
    pub const INACTIVE: c_uint = 1 << 8;
    pub const UMP_ENDPOINT: c_uint = 1 << 9;
}

/// A generic MIDI port of an application.
pub const APPLICATION: c_uint = 1 << 1 | 1 << 20;
