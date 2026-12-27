use std::fmt::{Display, Formatter};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file is missing, is no plugin file, or did not start.
    File(String),
    /// The scan of a file in a process of its own crashed or gave no answer.
    Child(String),
    /// Nothing came back from the scan within its time.
    TimedOut,
    /// No plugin with this id in the file, or it could not be made.
    Create(String),
    /// Something this plugin does not have: state, an editor …
    NotOffered(&'static str),
    /// The plugin has it and refused.
    Refused(&'static str),
    UnknownParam(u32),
    ReadOnlyParam(u32),
    /// There is no sound at this place of the list.
    UnknownSound(usize),
    /// Not possible with that sample rate or block size.
    BadConfiguration,
    /// Only possible while the plugin is not active, or after its processor has been given back.
    StillActive,
    /// Only possible while the plugin is active.
    NotActive,
    /// The processor belongs to another plugin.
    WrongProcessor,
    /// Reading or writing the catalog.
    Catalog(String),
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::File(why) => write!(f, "the plugin file could not be loaded: {why}"),
            Error::Child(why) => write!(f, "the scan failed: {why}"),
            Error::TimedOut => f.write_str("the scan took too long"),
            Error::Create(why) => write!(f, "the plugin could not be started: {why}"),
            Error::NotOffered(what) => write!(f, "the plugin does not offer {what}"),
            Error::Refused(what) => write!(f, "the plugin refused {what}"),
            Error::UnknownParam(id) => write!(f, "the plugin has no parameter {id}"),
            Error::ReadOnlyParam(id) => write!(f, "parameter {id} can only be read"),
            Error::UnknownSound(index) => write!(f, "the plugin has no sound {index}"),
            Error::BadConfiguration => f.write_str("not a possible sample rate or block size"),
            Error::StillActive => f.write_str("the plugin is still active"),
            Error::NotActive => f.write_str("the plugin is not active"),
            Error::WrongProcessor => f.write_str("the processor belongs to another plugin"),
            Error::Catalog(why) => write!(f, "the list of plugins: {why}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
