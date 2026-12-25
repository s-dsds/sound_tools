//! From the sound to the audio thread: parameter values and patterns, always of the same sound.
//!
//! Patterns are plain data of fixed size. Whoever changes them writes the new ones into the mail
//! under its lock; the audio thread copies them from there into a copy of its own, and only ever
//! *tries* that lock: if the editor holds it right now, the change arrives with the next block.

use super::{lock, Core};
use std::sync::atomic::Ordering;
use std::sync::TryLockError;
use string_engine::params::Values;
use string_engine::{Grooves, Patch};

/// What the audio thread picks up before a block.
pub(super) struct Mail {
    grooves: Grooves,
    /// Counts the patterns put in here, so each reader knows whether it has seen them.
    posted: u64,
}

impl Mail {
    pub(super) fn new(grooves: Grooves) -> Self {
        Self { grooves, posted: 1 }
    }
}

/// The audio thread's copy of the sound.
pub struct Sheet {
    pub values: Values,
    pub grooves: Grooves,
    seen: u64,
}

impl Sheet {
    /// Holds nothing of the sound yet: the first [`Core::refresh`] fills it.
    pub fn new() -> Self {
        Self {
            values: [0.0; string_engine::params::PARAMS],
            grooves: [string_engine::patch::Groove::empty(); string_engine::patch::GROOVES], seen: 0,
        }
    }
}

impl Default for Sheet {
    fn default() -> Self {
        Self::new()
    }
}

/// What [`Core::refresh`] brought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The mail was in use: everything stays as it was until the next block.
    Later,
    /// The parameter values, as they are now.
    Values,
    /// The values, and patterns not seen before.
    Grooves,
}

impl Core {
    /// Hands the sound to the audio thread: the parameter `values` (index and value) and, if
    /// `doc_changed`, the patterns of `doc`. The caller holds the history, which orders
    /// publications: the last one is always of the latest sound.
    pub(super) fn publish(&self, doc: &Patch, doc_changed: bool, values: &[(usize, f64)]) {
        {
            // The audio thread takes patterns and values under this lock, so it never plays one
            // sound's patterns with another one's values.
            let mut mail = lock(&self.mail);
            for &(i, v) in values {
                self.params.set(i, v);
            }
            if doc_changed && mail.grooves != doc.grooves {
                mail.grooves = doc.grooves;
                mail.posted += 1;
            }
        }
        if !values.is_empty() {
            self.values_changed.store(true, Ordering::Release);
        }
    }

    /// Audio thread: brings `sheet` up to date with the sound, values and patterns together.
    pub fn refresh(&self, sheet: &mut Sheet) -> News {
        let mail = match self.mail.try_lock() {
            Ok(mail) => mail,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return News::Later,
        };
        crate::params::read(&self.params, &mut sheet.values);
        if sheet.seen == mail.posted {
            return News::Values;
        }
        sheet.seen = mail.posted;
        sheet.grooves = mail.grooves;
        News::Grooves
    }
}
