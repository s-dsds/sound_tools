//! The plugins' own windows. There are none yet: the crate that opens them is still being made.

use hum_song::MachineId;

pub(crate) fn has_editor(_machine: MachineId) -> bool {
    false
}

pub(crate) fn open(_machine: MachineId) -> Result<(), String> {
    Err("Hum cannot open the windows of plugins yet".to_owned())
}

pub(crate) fn close(_machine: MachineId) {}
