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
//! * [`transport`]: the host's tempo and song position, on the audio thread and for the editor.
//! * [`latest`]: the latest telemetry from the audio thread, for the editor.
//! * [`sounds`]: a plugin's presets, for hosts that list and load them without its window.
//! * `gui` (feature `gui`): hosts a ui-kit editor through the CLAP GUI extension.
//! * `browser` (feature `gui`): an in-window file browser.
//! * `tape` (feature `gui`): draws the recent input of a tape effect.

pub mod audio;
#[cfg(feature = "gui")]
pub mod browser;
pub mod denormal;
pub mod edits;
pub mod entry;
pub mod trace;
#[cfg(feature = "gui")]
pub mod gui;
pub mod latest;
pub mod params;
pub mod retire;
pub mod sounds;
#[cfg(feature = "gui")]
pub mod tape;
pub mod transport;

pub use denormal::DenormalGuard;
pub use edits::{Edit, Edits};
pub use latest::Latest;
pub use params::{ParamDef, Params, Scale, Unit};
pub use retire::Retire;
