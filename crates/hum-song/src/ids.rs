//! Names for the parts of a song that other parts point at. An id is never used twice in one song.

use serde::{Deserialize, Serialize};

macro_rules! ids {
    ($($name:ident),*) => {$(
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u32);
    )*};
}

ids!(MachineId, CableId, PatternId, LaneId, ClipId, EnvelopeId, SampleId);
