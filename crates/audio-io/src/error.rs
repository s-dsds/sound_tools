//! What can go wrong with a device.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// This system has no sound library we can use: it is missing, or there is no backend for it.
    Unavailable(String),
    /// The request itself makes no sense (no channels, a period of zero frames).
    Invalid(&'static str),
    /// The system refused: what was being done, its error number, and its own words.
    Device { action: &'static str, code: i32, text: String },
    /// The device says that all is well, but it has taken no sound for seconds. The output has ended.
    Stuck,
    /// The callback panicked. The output has ended.
    CallbackPanicked,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unavailable(why) => write!(f, "no sound system: {why}"),
            Error::Invalid(what) => f.write_str(what),
            Error::Device { action, code, text } => write!(f, "cannot {action}: {text} ({code})"),
            Error::Stuck => f.write_str("it takes no sound any more"),
            Error::CallbackPanicked => f.write_str("the audio callback panicked"),
        }
    }
}

impl std::error::Error for Error {}
