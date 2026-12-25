//! Parameter changes made in the plugin's own window, on their way to the host.
//!
//! CLAP wants these reported as output events from `process` or `flush`, so the window queues
//! them here and whichever of the two runs next forwards them.

use clack_plugin::events::event_types::{ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent};
use clack_plugin::events::io::OutputEvents;
use clack_plugin::events::Pckn;
use clack_plugin::utils::ClapId;
use std::collections::VecDeque;
use std::sync::Mutex;

use crate::params::Params;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    /// The user grabbed the control.
    Begin,
    Value(f64),
    /// The user let go.
    End,
}

/// Queue of pending edits. Pushing may wait briefly; draining never waits.
pub struct Edits {
    queue: Mutex<VecDeque<(usize, Edit)>>,
}

impl Default for Edits {
    fn default() -> Self {
        Self { queue: Mutex::new(VecDeque::with_capacity(256)) }
    }
}

impl Edits {
    /// Sets the parameter now and queues the change for the host. Call from the UI side.
    pub fn push(&self, params: &Params, index: usize, edit: Edit) {
        if let Edit::Value(v) = edit {
            params.set(index, v);
        }
        if let Ok(mut q) = self.queue.lock() {
            // Without a host draining it (plugin not running), keep only the latest history.
            if q.len() >= 4096 {
                q.pop_front();
            }
            q.push_back((index, edit));
        }
    }

    /// Forwards everything queued to the host. A value goes out as the parameter is now, not as it
    /// was queued: a preset may have been loaded in between, and the host must not be left with
    /// the older one. Safe on the audio thread: if the UI happens to
    /// hold the lock, the edits simply go out with the next block.
    pub fn drain_into(&self, params: &Params, out: &mut OutputEvents, time: u32) {
        let Ok(mut q) = self.queue.try_lock() else { return };
        while let Some(&(index, edit)) = q.front() {
            let id = ClapId::new(params.def(index).id);
            let pushed = match edit {
                Edit::Begin => out.try_push(ParamGestureBeginEvent::new(time, id)),
                Edit::Value(_) => out.try_push(ParamValueEvent::new(time, id, Pckn::match_all(), params.get(index))),
                Edit::End => out.try_push(ParamGestureEndEvent::new(time, id)),
            };
            if pushed.is_err() {
                // Host buffer full; the rest goes out next time.
                break;
            }
            q.pop_front();
        }
    }

    pub fn is_empty(&self) -> bool {
        self.queue.lock().map_or(true, |q| q.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{ParamDef, Scale, Unit};
    use clack_plugin::events::io::EventBuffer;
    use clack_plugin::events::spaces::CoreEventSpace;

    static DEFS: [ParamDef; 1] = [ParamDef { id: 7, key: "a", name: "A", min: 0.0, max: 1.0, default: 0.0, unit: Unit::Percent, scale: Scale::Linear }];

    #[test]
    fn the_host_hears_the_value_as_it_is_and_whole_gestures() {
        let (params, edits) = (Params::new(&DEFS), Edits::default());
        edits.push(&params, 0, Edit::Begin);
        edits.push(&params, 0, Edit::Value(0.25));
        edits.push(&params, 0, Edit::End);
        // A preset comes before the host asks.
        params.set(0, 0.75);
        let mut buffer = EventBuffer::new();
        edits.drain_into(&params, &mut OutputEvents::from_buffer(&mut buffer), 0);
        let seen: Vec<_> = buffer
            .iter()
            .map(|e| match e.as_core_event() {
                Some(CoreEventSpace::ParamGestureBegin(_)) => "begin".to_owned(),
                Some(CoreEventSpace::ParamValue(e)) => e.value().to_string(),
                Some(CoreEventSpace::ParamGestureEnd(_)) => "end".to_owned(),
                _ => "?".to_owned(),
            })
            .collect();
        assert_eq!(seen, ["begin", "0.75", "end"]);
        assert!(edits.is_empty());
    }
}
