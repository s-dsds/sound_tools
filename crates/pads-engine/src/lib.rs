//! Pads: an MPC-style drum instrument engine. 64 pads in four banks of sixteen; each pad stacks
//! up to eight layers of synthesized drums ([`drum_synth`]) or samples (whole files or slices),
//! each layer with its own velocity range, pitch, envelope, filter and drive. Pads have choke
//! groups, mono or poly voicing, round-robin and random layer choice, links to other pads, and
//! sixteen stereo outputs. The main output adds a drum room, bus glue, tape and a soft clipper.
//!
//! Everything here is host- and UI-independent so it can be rendered offline and unit tested.
//!
//! * [`kit`]: the kit, its pads and layers and their parameters; [`kits`]: the ready-made ones.
//! * [`engine`]: notes, voices, buses, the room and the main bus.

pub mod engine;
mod glue;
mod grit;
mod interp;
pub mod kit;
pub mod kits;
mod macros;
mod nap;
mod room;
mod rooms;
mod tools;
mod voice;

pub use engine::{Controls, Engine, PadTrim, Telemetry, MAX_GAIN, VOICES};
pub use kit::{
    layer_index, pad_index, Kit, Layer, Pad, Shape, Source, Spec, BANKS, BANK_PADS,
    CHOKE_GROUPS, FILTER_TYPES, LAYERS, LAYER_MODES, LAYER_PARAMS, LAYER_SPECS, OUTPUTS, PADS, PAD_PARAMS, PAD_SPECS,
    VOICE_MODES,
};
pub use macros::{MACROS, MACRO_NAMES};
pub use kits::{factory_kit, factory_pad_names, kit_named, synthetic_kit, BusSettings, ReadyKit};
pub use rooms::RoomKind;
pub use sample_kit::SampleData;
