//! The host's tempo and song position: read on the audio thread, reported to the editor.
//!
//! * [`HostTransport`]: what the audio thread last heard from the host, and the song position at
//!   any frame of the block.
//! * [`LiveTransport`]: what the audio thread last used, for the editor to show.

use clack_plugin::events::event_types::{TransportEvent, TransportFlags};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Where the host's song is, tied to a tape position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SongPosition {
    /// Tape position the beat refers to.
    pub head: u64,
    /// Song position in beats at that tape position.
    pub beat: f64,
}

/// The audio thread's view of the host transport.
///
/// Reads only the transport block's flags and values, never its event header: some hosts pass a
/// transport whose header was never filled in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostTransport {
    /// The host's tempo, as of its last transport report.
    host_bpm: Option<f64>,
    /// Song position in beats at a frame of the current block, while the host plays.
    position: Option<(usize, f64)>,
}

impl HostTransport {
    /// Takes the tempo and song position from a transport report that applies from frame `at`.
    pub fn read(&mut self, transport: &TransportEvent, at: usize) {
        let flags = transport.flags;
        self.host_bpm = flags.contains(TransportFlags::HAS_TEMPO).then_some(transport.tempo);
        let rolling = flags.contains(TransportFlags::IS_PLAYING | TransportFlags::HAS_BEATS_TIMELINE);
        self.position = rolling.then(|| (at, transport.song_pos_beats.to_float())).filter(|(_, beat)| beat.is_finite());
    }

    /// A block without a transport: the host is not playing and gives no tempo, as far as we know.
    pub fn forget(&mut self) {
        self.host_bpm = None;
        self.position = None;
    }

    /// The host's tempo, if it reported one (not necessarily usable: check it is finite).
    pub fn host_bpm(&self) -> Option<f64> {
        self.host_bpm
    }

    /// Song position at frame `frame` of the current block, moving at `bpm`, if the host plays.
    pub fn beat_at(&self, frame: usize, bpm: f64, sample_rate: f64) -> Option<f64> {
        let (at, beat) = self.position?;
        Some(beat + (frame as f64 - at as f64) * bpm / 60.0 / sample_rate)
    }
}

/// The tempo and song position the audio thread last used, for the editor.
pub struct LiveTransport {
    /// Tempo (f64 bits) the audio thread last passed to the engine.
    bpm: AtomicU64,
    from_host: AtomicBool,
    /// [`SongPosition`] as last reported; the beat is NaN when unknown.
    song_head: AtomicU64,
    song_beat: AtomicU64,
}

impl LiveTransport {
    /// Starts at `bpm`, not from the host, with no song position.
    pub fn new(bpm: f64) -> Self {
        Self {
            bpm: AtomicU64::new(bpm.to_bits()),
            from_host: AtomicBool::new(false),
            song_head: AtomicU64::new(0),
            song_beat: AtomicU64::new(f64::NAN.to_bits()),
        }
    }

    /// Audio thread: records the tempo in use, and whether it is the host's.
    pub fn set_bpm(&self, bpm: f64, from_host: bool) {
        self.bpm.store(bpm.to_bits(), Ordering::Relaxed);
        self.from_host.store(from_host, Ordering::Relaxed);
    }

    pub fn bpm(&self) -> f64 {
        f64::from_bits(self.bpm.load(Ordering::Relaxed))
    }

    pub fn from_host(&self) -> bool {
        self.from_host.load(Ordering::Relaxed)
    }

    /// Audio thread: where the host's song is, or `None` when the host is not playing or does
    /// not say.
    pub fn set_song_position(&self, position: Option<SongPosition>) {
        let (head, beat) = position.map_or((0, f64::NAN), |p| (p.head, p.beat));
        self.song_beat.store(beat.to_bits(), Ordering::Relaxed);
        self.song_head.store(head, Ordering::Relaxed);
    }

    pub fn song_position(&self) -> Option<SongPosition> {
        let beat = f64::from_bits(self.song_beat.load(Ordering::Relaxed));
        beat.is_finite().then(|| SongPosition { head: self.song_head.load(Ordering::Relaxed), beat })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap_sys::events::{
        clap_event_header, clap_event_transport, CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_BEATS_TIMELINE,
        CLAP_TRANSPORT_HAS_TEMPO, CLAP_TRANSPORT_IS_PLAYING,
    };
    use clap_sys::fixedpoint::CLAP_BEATTIME_FACTOR;

    fn transport(flags: u32, tempo: f64, beat: f64) -> TransportEvent {
        // SAFETY: the struct is plain numbers; all-zero is a valid value.
        let mut raw: clap_event_transport = unsafe { std::mem::zeroed() };
        raw.header = clap_event_header {
            size: std::mem::size_of::<clap_event_transport>() as u32,
            time: 0,
            space_id: 0,
            type_: CLAP_EVENT_TRANSPORT,
            flags: 0,
        };
        raw.flags = flags;
        raw.tempo = tempo;
        raw.song_pos_beats = (beat * CLAP_BEATTIME_FACTOR as f64) as i64;
        TransportEvent::from_raw(&raw)
    }

    #[test]
    fn reads_tempo_and_position_only_when_reported() {
        let mut t = HostTransport::default();
        assert_eq!((t.host_bpm(), t.beat_at(0, 120.0, 48_000.0)), (None, None));
        let playing = CLAP_TRANSPORT_HAS_TEMPO | CLAP_TRANSPORT_IS_PLAYING | CLAP_TRANSPORT_HAS_BEATS_TIMELINE;
        t.read(&transport(playing, 128.0, 8.0), 100);
        assert_eq!(t.host_bpm(), Some(128.0));
        assert_eq!(t.beat_at(100, 120.0, 48_000.0), Some(8.0));
        assert_eq!(t.beat_at(100 + 24_000, 120.0, 48_000.0), Some(9.0), "half a second at 120 bpm is a beat");
        assert_eq!(t.beat_at(0, 120.0, 48_000.0), Some(8.0 - 100.0 / 24_000.0));
        // Stopped: the tempo stays, the position goes.
        t.read(&transport(CLAP_TRANSPORT_HAS_TEMPO, 90.0, 8.0), 0);
        assert_eq!((t.host_bpm(), t.beat_at(0, 90.0, 48_000.0)), (Some(90.0), None));
        t.read(&transport(playing, 90.0, 4.0), 0);
        t.forget();
        assert_eq!((t.host_bpm(), t.beat_at(0, 90.0, 48_000.0)), (None, None), "no transport, no tempo");
        t.read(&transport(0, 0.0, 0.0), 0);
        assert_eq!(t.host_bpm(), None);
    }

    #[test]
    fn the_live_transport_reports_what_was_set() {
        let live = LiveTransport::new(120.0);
        assert_eq!((live.bpm(), live.from_host(), live.song_position()), (120.0, false, None));
        live.set_bpm(128.0, true);
        assert_eq!((live.bpm(), live.from_host()), (128.0, true));
        live.set_song_position(Some(SongPosition { head: 480, beat: 3.5 }));
        assert_eq!(live.song_position(), Some(SongPosition { head: 480, beat: 3.5 }));
        live.set_song_position(None);
        assert_eq!(live.song_position(), None);
    }
}
