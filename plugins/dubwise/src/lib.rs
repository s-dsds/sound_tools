//! Dubwise: the rig of the string instruments as an effect of its own. The plugin and its window are in
//! `crates/string-shell`, the sound in `crates/string-engine`.

use clack_plugin::prelude::SinglePluginEntry;
use string_shell::{Instrument, Kind, Look, StringPlugin};

pub struct Dubwise;

impl Instrument for Dubwise {
    const KIND: Kind = Kind::Dubwise;
    const ID: &'static str = "com.dsds.dubwise";
    const DESCRIPTION: &'static str = "Dub effects for a track or a whole mix: tape echoes, spring tanks, plates and rooms, wired as you like. No samples.";
    fn look() -> &'static Look {
        &string_shell::looks::DUBWISE
    }
}

plugin_kit::export_entry!(SinglePluginEntry<StringPlugin<Dubwise>>);
