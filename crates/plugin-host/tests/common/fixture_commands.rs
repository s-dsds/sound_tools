//! What the fixture does on command: values of its parameter [`COMMAND`](super::COMMAND).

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
/// As if the user saved a sound in the editor.
pub const SAVE_SOUND: u32 = 18;
/// The same, without waiting for the callback. Only while it is not active.
pub const SAVE_SOUND_NOW: u32 = 19;
/// The meter, which can only be read, goes up by a quarter.
pub const METER: u32 = 20;
/// Its state cannot be saved until this is said again. It says that there is something to save only the first time.
pub const NO_SAVE: u32 = 21;
/// From then on it takes the beat of the song plus one for what comes in, or zero while the song stands still.
pub const SOUND_BEAT: u32 = 23;
/// It will not be activated any more.
pub const STAY_DOWN: u32 = 22;
