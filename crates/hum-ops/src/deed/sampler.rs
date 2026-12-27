//! Making a sampler machine for a sample: a machine of the sampler plugin, whose state is written here.

use crate::Workspace;
use hum_song::{MachineId, Note, Sample, Song};

pub(crate) struct Made {
    pub machine: MachineId,
    pub instrument: u8,
    /// The key of each slice, or of the whole sample if it has none.
    pub keys: Vec<u8>,
}

impl Made {
    pub fn line(&self, song: &Song) -> String {
        let name = song.machine(self.machine).map_or("?", |machine| &machine.name);
        format!("Instrument {:02X} \"{name}\" plays it on {}.", self.instrument, keys_words(&self.keys))
    }
}

/// `C-5`, or `C-3 to D#4`.
pub(crate) fn keys_words(keys: &[u8]) -> String {
    match keys {
        [] => "no key".to_owned(),
        [key] => Note::Key(*key).to_string(),
        [first, .., last] => format!("the keys {} to {}", Note::Key(*first), Note::Key(*last)),
    }
}

/// All that a new machine needs, made before the song is changed.
pub(crate) struct Prepared;

pub(crate) fn prepare(_ws: &mut Workspace, _sample: &Sample) -> Result<Prepared, String> {
    Err("The sampler plugin is not part of this Hum yet.".to_owned())
}

pub(crate) fn add(_song: &mut Song, _machine: Prepared) -> Result<Made, String> {
    Err("The sampler plugin is not part of this Hum yet.".to_owned())
}
