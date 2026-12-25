//! Offbeat: a reggae and ska rhythm guitar. The plugin and its window are in
//! `crates/string-shell`, the sound in `crates/string-engine`.

use clack_plugin::prelude::SinglePluginEntry;
use string_shell::{Instrument, Kind, Look, StringPlugin};

pub struct Offbeat;

impl Instrument for Offbeat {
    const KIND: Kind = Kind::Offbeat;
    const ID: &'static str = "com.dsds.offbeat";
    const DESCRIPTION: &'static str = "A reggae and ska rhythm guitar: skanks, chops, scratches and a spring tank. No samples.";
    fn look() -> &'static Look {
        &string_shell::looks::OFFBEAT
    }
}

plugin_kit::export_entry!(SinglePluginEntry<StringPlugin<Offbeat>>);
