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

    /// Forwards everything queued to the host. Safe on the audio thread: if the UI happens to
    /// hold the lock, the edits simply go out with the next block.
    pub fn drain_into(&self, params: &Params, out: &mut OutputEvents, time: u32) {
        let Ok(mut q) = self.queue.try_lock() else { return };
        while let Some(&(index, edit)) = q.front() {
            let id = ClapId::new(params.def(index).id);
            let pushed = match edit {
                Edit::Begin => out.try_push(ParamGestureBeginEvent::new(time, id)),
                Edit::Value(v) => out.try_push(ParamValueEvent::new(time, id, Pckn::match_all(), params.def(index).sanitize(v))),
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
