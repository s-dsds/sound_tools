//! In place of a backend, on systems that have none yet: everything says so.

use crate::error::Error;
use crate::midi::{MidiReceiver, Source, SourceId};
use crate::midi_input::{MidiInputConfig, Stamping};
use crate::output::{Negotiated, OutputConfig, OutputDevice};
use crate::pump::Card;

fn missing<T>() -> Result<T, Error> {
    Err(Error::Unavailable("there is no backend for this system yet".into()))
}

/// Cannot exist, so its methods need no answer.
pub enum NoCard {}

impl Card for NoCard {
    fn room(&mut self) -> Result<usize, i32> {
        match *self {}
    }

    fn wait(&mut self) -> Result<bool, i32> {
        match *self {}
    }

    fn write(&mut self, _frames: &[u8]) -> Result<usize, i32> {
        match *self {}
    }

    fn recover(&mut self, _code: i32) -> Result<(), i32> {
        match *self {}
    }

    fn nap(&mut self, _ns: u64) {
        match *self {}
    }
}

pub fn devices() -> Result<Vec<OutputDevice>, Error> {
    missing()
}

pub fn open(_config: &OutputConfig) -> Result<(NoCard, Negotiated), Error> {
    missing()
}

pub fn explain(code: i32) -> String {
    format!("error {code}")
}

/// Cannot exist either.
pub enum Input {}

impl Input {
    pub fn open(
        _config: &MidiInputConfig, _on_change: Box<dyn FnMut(&[Source]) + Send>, _kernel_time: bool,
    ) -> Result<(Self, MidiReceiver), Error> {
        missing()
    }

    pub fn sources(&self) -> Vec<Source> {
        match *self {}
    }

    pub fn set_connected(&self, _id: SourceId, _connected: bool) -> Result<(), Error> {
        match *self {}
    }

    pub fn stamping(&self) -> Stamping {
        match *self {}
    }

    pub fn is_listening(&self) -> bool {
        match *self {}
    }
}
