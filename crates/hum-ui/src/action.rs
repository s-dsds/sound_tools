use hum_ops::{Deed, RenderWhat};
use hum_screen::Font;
use hum_song::{LaneId, SampleId};
use sample_kit::raw::RawFormat;
use std::ops::Range;
use std::path::PathBuf;

/// The screens of Hum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Which {
    Pattern,
    Machines,
    Instruments,
    Samples,
    Arrange,
    Files,
    Song,
    Setup,
    Help,
    Messages,
}

/// Something the files screen is asked to get from the user.
#[derive(Clone, Debug, PartialEq)]
pub enum FileRequest {
    OpenSong,
    SaveSong,
    /// A sound file for the pool: as a new sample, or as new sound for an existing one; then perhaps also as a
    /// clip on a lane at a beat. With `raw` the screen offers any file and asks how to read its bytes.
    ImportSound { raw: bool, replace: Option<SampleId>, place: Option<(LaneId, f64)> },
    /// Where to write a sample, or a part of it, as a WAV file.
    ExportSound { sample: SampleId, frames: Option<Range<usize>> },
    /// Where to write a render.
    RenderFile { what: RenderWhat, point: hum_link::Point, tail: f64 },
}

/// How the screen looks; the setup screen asks for a change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// A name that `hum_screen::Theme::by_name` knows.
    pub theme: &'static str,
    /// Screen pixels are shown this many window pixels wide: 1 to 4.
    pub scale: u8,
    pub font: Font,
}

/// What a view asks of the program. Carried out in order after the view's call returns.
#[derive(Clone)]
pub enum Action {
    /// A line for the status bar and the message log.
    Say(String),
    /// Bring a screen to the front. Set the session first if it shall show something in particular.
    Show(Which),
    /// Back to the screen that was in front before this one.
    Back,
    /// Show the files screen for this request. Its answer is [`Action::Chosen`], or [`Action::Back`].
    Ask(FileRequest),
    /// The files screen's answer. The program turns it into the deed that the request stood for.
    Chosen { request: FileRequest, path: PathBuf, raw: Option<RawFormat> },
    /// Files, sounds, renders and recordings: see [`Deed`].
    Do(Deed),
    SetLook(Look),
    /// Leave the program; it asks first if the song has unsaved changes.
    Quit,
}
