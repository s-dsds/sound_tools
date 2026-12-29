//! Devices of Hum's own that make no sound: knobs, and boxes that pass notes on.

use crate::values::Values;
use hum_graph::NodeDevice;
use plugin_host::{Block, Device, EventKind, Status};
use std::sync::Arc;

/// Holds the values of a macro's knobs. Where they lead to is the sequencer's business.
pub(crate) struct Knobs(pub Arc<Values>);

impl Device for Knobs {
    fn process(&mut self, block: &mut Block) -> Status {
        for event in block.events {
            if let EventKind::ParamValue { id, value } = event.kind {
                self.0.set(id, value);
            }
        }
        block.silence();
        Status::Sleep
    }

    fn reset(&mut self) {}
}

impl NodeDevice for Knobs {}

/// Whether it goes over a cable for notes.
pub(crate) fn is_played(kind: &EventKind) -> bool {
    use EventKind::{Midi, NoteChoke, NoteExpression, NoteOff, NoteOn};
    matches!(kind, NoteOn { .. } | NoteOff { .. } | NoteChoke { .. } | NoteExpression { .. } | Midi { .. })
}

/// Sends out the notes, expressions and MIDI messages it gets, as they are: the rules are on the cables that leave it.
pub(crate) struct Relay;

impl Device for Relay {
    fn process(&mut self, block: &mut Block) -> Status {
        for event in block.events {
            if is_played(&event.kind) {
                block.events_out.push(*event);
            }
        }
        block.silence();
        Status::Sleep
    }

    fn reset(&mut self) {}
}

impl NodeDevice for Relay {}
