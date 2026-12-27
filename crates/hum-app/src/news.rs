//! What the engine noticed by itself, and what the song makes of it.

use crate::app::App;
use hum_link::Happened;
use hum_song::{MachineId, ParamTarget};

/// Seconds between two captures: a plugin may say many times in a row that its state changed.
const CAPTURE_EVERY: f64 = 0.5;

#[derive(Default)]
pub struct News {
    /// Parameters that a hand is on, in plugins' own windows.
    held: Vec<ParamTarget>,
    /// The label of the undo step for as long as any is held: a pad moves two of them in turn.
    gesture: Option<String>,
    /// A capture that is due, by its label.
    capture: Option<String>,
    captured: Option<f64>,
}

impl App {
    /// Asks the engine for news, does the program's part, and tells the screen in front.
    pub(crate) fn hear(&mut self) {
        let mut news = Vec::new();
        self.ws.link().happened(&mut news);
        for (at, what) in news.iter().enumerate() {
            if !overtaken(what, &news[at + 1..]) {
                self.take_in(what);
            }
        }
        self.capture_if_due();
        for what in &news {
            self.stale = true;
            self.front(|view, ctx| view.happened(ctx, what));
        }
    }

    fn take_in(&mut self, what: &Happened) {
        match what {
            Happened::ParamHeld { target, held } => self.held(*target, *held),
            Happened::ParamMoved { target, plain } => self.moved(*target, *plain),
            // One that was in the song only to be looked at still has its say when it is gone.
            Happened::StateChanged(machine) | Happened::ShapeChanged(machine) if self.ws.song().machine(*machine).is_none() => {}
            Happened::StateChanged(machine) => self.news.capture = Some(format!("Sound of {}", self.name_of(*machine))),
            Happened::ShapeChanged(machine) => self.news.capture = Some(format!("Parameters of {}", self.name_of(*machine))),
            Happened::MachineFailed { machine, why } => self.say(format!("{}: {why}", self.name_of(*machine))),
            Happened::SampleFailed { sample, why } => {
                let name = self.ws.song().sample(*sample).map_or_else(|| "A sample".to_owned(), |sample| sample.name.clone());
                self.say(format!("{name}: {why}"));
            }
            Happened::Message(text) => self.say(text.clone()),
            _ => {}
        }
    }

    fn held(&mut self, target: ParamTarget, held: bool) {
        // A machine that went away never lets go.
        let song = self.ws.song().clone();
        self.news.held.retain(|there| *there != target && song.machine(there.machine).is_some());
        if self.news.held.is_empty() {
            self.ws.settle();
            self.news.gesture = None;
        }
        if held {
            self.news.held.push(target);
        }
    }

    fn moved(&mut self, target: ParamTarget, plain: f64) {
        let Some(machine) = self.ws.song().machine(target.machine) else { return };
        let Some(param) = machine.params.iter().find(|param| param.id == target.param) else { return };
        if param.value == plain || !plain.is_finite() {
            return;
        }
        let label = self.news.gesture.clone().unwrap_or_else(|| format!("{} of {}", param.name, machine.name));
        if !self.news.held.is_empty() {
            self.news.gesture = Some(label.clone());
        }
        let changed = self.ws.edit_more(&label, |song| {
            let param = song.machine_mut(target.machine).and_then(|machine| machine.params.iter_mut().find(|p| p.id == target.param));
            param.map(|param| param.value = plain).ok_or_else(|| "no such parameter".to_owned())
        });
        if let Err(why) = changed {
            self.say(why);
        }
    }

    fn capture_if_due(&mut self) {
        // The first one at once; a plugin that goes on about it is heard twice a second.
        if self.news.capture.is_some() && self.news.captured.is_none_or(|at| self.now - at >= CAPTURE_EVERY) {
            if let Some(label) = self.news.capture.take() {
                self.ws.capture(&label);
                self.news.captured = Some(self.now);
                self.stale = true;
            }
        }
    }

    fn name_of(&self, machine: MachineId) -> String {
        self.ws.song().machine(machine).map_or_else(|| "A machine".to_owned(), |machine| machine.name.clone())
    }
}

/// A move that another one of the same parameter follows before a hand comes or goes: only the last is worth an edit.
fn overtaken(what: &Happened, later: &[Happened]) -> bool {
    let Happened::ParamMoved { target, .. } = what else { return false };
    let same_gesture = later.iter().take_while(|next| !matches!(next, Happened::ParamHeld { .. }));
    same_gesture.into_iter().any(|next| matches!(next, Happened::ParamMoved { target: again, .. } if again == target))
}
