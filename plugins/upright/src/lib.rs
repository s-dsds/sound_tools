//! Upright: a double bass for jazz, funk and drum'n'bass. The plugin and its window are in
//! `crates/string-shell`, the sound in `crates/string-engine`.

use clack_plugin::prelude::SinglePluginEntry;
use string_shell::{Instrument, Kind, Look, StringPlugin};

pub struct Upright;

impl Instrument for Upright {
    const KIND: Kind = Kind::Upright;
    const ID: &'static str = "com.dsds.upright";
    const DESCRIPTION: &'static str = "A double bass played by somebody: jazz, funk, and the kind that sits under drum'n'bass breaks. No samples.";
    fn look() -> &'static Look {
        &string_shell::looks::UPRIGHT
    }
}

plugin_kit::export_entry!(SinglePluginEntry<StringPlugin<Upright>>);
