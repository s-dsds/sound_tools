//! The small plugin of plugin-host's tests as a file: its second output is a tenth of the velocity for as long as a note
//! lasts, to the sample, and its first one is its input times its gain. See `crates/plugin-host/tests/common`.
//!
//! It says that it is late by 32 frames. There that is only talk, here it is true.

#[path = "../../plugin-host/tests/common/fixture.rs"]
mod fixture;
#[path = "../../plugin-host/tests/common/voice.rs"]
mod prompt;

mod voice {
    use super::{fixture::LATENCY, prompt};

    const LATE: usize = LATENCY as usize;

    /// The sound of the fixture, that much later.
    pub struct Sound {
        sound: prompt::Sound,
        late: [[f32; 7]; LATE],
        at: usize,
    }

    impl Sound {
        pub fn new(rate: f64) -> Self {
            Self { sound: prompt::Sound::new(rate), late: [[0.0; 7]; LATE], at: 0 }
        }

        pub fn is_playing(&self) -> bool {
            self.sound.is_playing() || self.late.iter().any(|frame| frame[..4] != [0.0; 4])
        }

        pub fn frame(&mut self, input: [f32; 2], gain: f32, voice: f32) -> [f32; 7] {
            let now = self.sound.frame(input, gain, voice);
            self.at = (self.at + 1) % LATE;
            std::mem::replace(&mut self.late[self.at], now)
        }
    }

    impl std::ops::Deref for Sound {
        type Target = prompt::Sound;

        fn deref(&self) -> &prompt::Sound {
            &self.sound
        }
    }

    impl std::ops::DerefMut for Sound {
        fn deref_mut(&mut self) -> &mut prompt::Sound {
            &mut self.sound
        }
    }
}

clack_plugin::clack_export_entry!(fixture::FixtureEntry);
