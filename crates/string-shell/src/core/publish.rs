//! From the sound to the audio thread: parameter values, patterns and the rig, always of the same
//! sound.
//!
//! Patterns are plain data of fixed size. Whoever changes them writes the new ones into the mail
//! under its lock; the audio thread copies them from there into a copy of its own, and only ever
//! *tries* that lock: if the editor holds it right now, the change arrives with the next block.
//!
//! A rig has devices with big buffers. They are made here, from the rig the engine got last, and
//! lie in the mail as a [`RigChange`] until the engine has taken them: it may still be busy with the
//! change before, for some 10 ms. What it gives back stays in the mail as well, for [`Core::sweep`]
//! to drop. So the audio thread neither makes nor frees a device.

use super::{lock, Core};
use crate::sound::Devices;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::TryLockError;
use string_engine::params::{boxed, Values};
use string_engine::rig::{names, Unit, BOXES};
use string_engine::{Grooves, Patch, Rig, RigChange};

/// Room for old devices on their way back. What does not fit waits in the engine.
const BACK: usize = 2 * BOXES;

/// What the audio thread picks up before a block, and what it leaves there.
pub(super) struct Mail {
    grooves: Grooves,
    /// Counts the patterns put in here, so each reader knows whether it has seen them.
    posted: u64,
    /// The rig the host knows the names of.
    named: Rig,
    engine: Option<Attached>,
    /// The way from the rig the engine has to the one it is to get.
    change: Option<Box<RigChange>>,
    /// The engine took it: what is left in there is to be dropped.
    used: bool,
    /// Old devices.
    back: Vec<Unit>,
}

/// The engine that takes the mail.
#[derive(Clone, Copy)]
struct Attached {
    /// The rig it got last.
    rig: Rig,
    sample_rate: f64,
}

/// What is to be dropped once the mail is unlocked, so that the audio thread finds it open.
type Litter = (Option<Box<RigChange>>, Vec<Unit>);

impl Mail {
    pub(super) fn new(patch: &Patch) -> Self {
        Self {
            grooves: patch.grooves, posted: 1, named: patch.rig, engine: None, change: None, used: false,
            back: Vec::with_capacity(BACK),
        }
    }

    /// The rig the engine is about to get.
    fn on_its_way(&self) -> Option<&Rig> {
        self.change.as_ref().filter(|_| !self.used).map(|c| &c.rig)
    }
}

/// Whether two rigs sound the same: where the boxes are drawn makes no difference.
fn alike(a: &Rig, b: &Rig) -> bool {
    !names::differ(a, b) && a.cables == b.cables && a.hands == b.hands
}

/// Which parameters of each place a rig has a use for, as bits: the switch, then the knobs.
pub(super) fn in_use(rig: &Rig) -> [u16; BOXES] {
    std::array::from_fn(|place| rig.device(place).map_or(0, |m| (1 << (m.knobs.len() + 1)) - 1))
}

/// The audio thread's copy of the sound.
pub struct Sheet {
    pub values: Values,
    pub grooves: Grooves,
    seen: u64,
    /// The last [`Core::refresh`] brought nothing: the parameters of the boxes may already be those of
    /// a rig the engine does not have yet.
    pub(crate) behind: bool,
    /// There is something for [`Core::sweep`].
    pub(crate) litter: bool,
}

impl Sheet {
    /// Holds nothing of the sound yet: the first [`Core::refresh`] fills it.
    pub fn new() -> Self {
        Self {
            values: [0.0; string_engine::params::PARAMS],
            grooves: [string_engine::patch::Groove::empty(); string_engine::patch::GROOVES],
            seen: 0,
            behind: true,
            litter: false,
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
    /// The mail was in use, or the engine is not ready for the new rig: everything stays as it was
    /// until the next block.
    Later,
    /// The parameter values, as they are now.
    Values,
    /// The values, and patterns not seen before.
    Grooves,
}

impl Core {
    /// Hands the sound to the audio thread: the parameter `values` (index and value) and, if
    /// `doc_changed`, the patterns and the rig of `doc`. The caller holds the history, which orders
    /// publications: the last one is always of the latest sound.
    pub(super) fn publish(&self, doc: &Patch, doc_changed: bool, values: &[(usize, f64)]) {
        // A change that has been made, and the rig it starts from.
        let mut made: Option<(Rig, Box<RigChange>)> = None;
        let mut litter: Litter = (None, Vec::new());
        loop {
            // The audio thread takes everything under this lock, so it never plays one sound's
            // patterns or devices with another one's values.
            let mut mail = lock(&self.mail);
            if let Some(engine) = mail.engine.filter(|_| doc_changed) {
                if alike(&engine.rig, &doc.rig) {
                    // It has it already, whatever was on its way.
                    litter.0 = mail.change.take();
                    mail.used = false;
                } else if !mail.on_its_way().is_some_and(|rig| alike(rig, &doc.rig)) {
                    match made.take().filter(|(from, _)| !names::differ(from, &engine.rig)) {
                        Some((_, change)) => {
                            litter.0 = mail.change.replace(change);
                            mail.used = false;
                        }
                        None => {
                            // Making devices takes a while: not with the mail held. Should the engine
                            // take another rig meanwhile, this is done once more; then nothing else is
                            // on its way.
                            drop(mail);
                            let all = self.values_with(values);
                            made = Some((engine.rig, Box::new(RigChange::new(&engine.rig, &doc.rig, &all, engine.sample_rate))));
                            continue;
                        }
                    }
                }
            }
            for &(i, v) in values {
                self.params.set(i, v);
            }
            if doc_changed {
                if mail.grooves != doc.grooves {
                    mail.grooves = doc.grooves;
                    mail.posted += 1;
                }
                if names::differ(&mail.named, &doc.rig) {
                    self.names_changed.store(true, Ordering::Release);
                }
                mail.named = doc.rig;
                self.tell_use(&doc.rig);
            }
            break;
        }
        if !values.is_empty() {
            self.values_changed.store(true, Ordering::Release);
        }
        drop(litter);
        self.sweep();
    }

    /// The parameters with some of them changed.
    fn values_with(&self, changed: &[(usize, f64)]) -> Values {
        let mut all: Values = [0.0; string_engine::params::PARAMS];
        crate::params::read(&self.params, &mut all);
        changed.iter().for_each(|(i, v)| all[*i] = *v as f32);
        all
    }

    fn tell_use(&self, rig: &Rig) {
        for (used, now) in self.used.iter().zip(in_use(rig)) {
            used.store(now, Ordering::Relaxed);
        }
    }

    /// Whether parameter `index` does anything: the instrument has it, and if it belongs to a place of
    /// the rig, something with such a knob stands there. Any thread.
    pub fn in_use(&self, index: usize) -> bool {
        match boxed(index) {
            Some((place, offset)) => self.used[place].load(Ordering::Relaxed) >> offset & 1 == 1,
            None => crate::params::shows(self.kind, index),
        }
    }

    /// An engine at `sample_rate` takes the mail from now on. `load` gives it the whole sound, on this
    /// thread, which is not the audio thread; nothing changes the sound meanwhile.
    pub(crate) fn attach(&self, sample_rate: f64, load: impl FnOnce(&Patch)) {
        let history = lock(&self.history);
        let (patch, _) = self.read(&history);
        load(&patch);
        let old = {
            let mut mail = lock(&self.mail);
            mail.engine = Some(Attached { rig: patch.rig, sample_rate });
            mail.change.take()
        };
        drop(old);
    }

    /// The engine is gone: nobody waits for devices any more.
    pub(crate) fn detach(&self) {
        let old = {
            let mut mail = lock(&self.mail);
            mail.engine = None;
            mail.change.take()
        };
        drop(old);
        self.sweep();
    }

    /// Audio thread: brings `sheet` up to date with the sound, values and patterns together, and the
    /// devices of `sound` with them. Old devices go into the mail.
    pub fn refresh(&self, sheet: &mut Sheet, sound: &mut impl Devices) -> News {
        sheet.behind = true;
        let mut mail = match self.mail.try_lock() {
            Ok(mail) => mail,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return News::Later,
        };
        let Mail { change, used, engine, back, .. } = &mut *mail;
        // First, for the engine wants its hands free for the next change. Full: the rest stays there.
        while back.len() < back.capacity() {
            let Some(unit) = sound.retired() else { break };
            back.push(unit);
            sheet.litter = true;
        }
        if let Some(change) = change.as_deref_mut().filter(|_| !*used) {
            if !sound.set_rig(change) {
                return News::Later;
            }
            *used = true;
            sheet.litter = true;
            if let Some(engine) = engine {
                engine.rig = change.rig;
            }
        }
        sheet.behind = false;
        crate::params::read(&self.params, &mut sheet.values);
        if sheet.seen == mail.posted {
            return News::Values;
        }
        sheet.seen = mail.posted;
        sheet.grooves = mail.grooves;
        News::Grooves
    }

    /// Drops the devices the engine gave back. Any thread but the audio thread; it is called with
    /// every change of the sound, and when the audio thread asks for it.
    pub fn sweep(&self) {
        let mut litter: Litter = (None, Vec::with_capacity(BACK));
        let mut mail = lock(&self.mail);
        if mail.used {
            litter.0 = mail.change.take();
            mail.used = false;
        }
        std::mem::swap(&mut mail.back, &mut litter.1);
        drop(mail);
    }

    /// How many devices lie in the mail, old and new.
    #[cfg(test)]
    pub(crate) fn devices_in_the_mail(&self) -> usize {
        let mail = lock(&self.mail);
        mail.back.len() + mail.change.as_ref().map_or(0, |c| c.units())
    }
}

/// For [`Core`]: see [`in_use`].
pub(super) fn uses(rig: &Rig) -> [AtomicU16; BOXES] {
    in_use(rig).map(AtomicU16::new)
}
