//! Plumbing shared by every plugin in this repo.
//!
//! Deliberately thin: plugins talk to CLAP through `clack` directly and use this crate only for
//! the parts that are identical everywhere.
//!
//! * [`params`]: a parameter table with lock-free values and the CLAP glue for it.
//! * [`audio`]: an effect's stereo pair, ready to process in place.
//! * [`entry`]: the exported entry point, tolerant of hosts that get details wrong.
//! * [`edits`]: parameter changes made in the plugin's own window, on their way to the host.
//! * [`retire`]: keeps the audio thread from ever freeing memory.
//! * [`denormal`]: flush-to-zero guard for the audio thread.
//! * `gui` (feature `gui`): hosts a ui-kit editor through the CLAP GUI extension.

pub mod audio;
pub mod denormal;
pub mod edits;
pub mod entry;
pub mod trace;
#[cfg(feature = "gui")]
pub mod gui;
pub mod params;
pub mod retire;

pub use denormal::DenormalGuard;
pub use edits::{Edit, Edits};
pub use params::{ParamDef, Params, Scale, Unit};
pub use retire::Retire;
