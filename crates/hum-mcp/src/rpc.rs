//! The protocol of one connection: a line in, a line out, and the calls in between.

use crate::message::{self, Asked, Call, Offer, Step};
use crate::tools::{guarded, Reply, Tools};
use serde_json::Value;
use std::collections::VecDeque;

/// Calls of one connection that may wait at a time.
const MOST_CALLS: usize = 20;

/// One connection's side of the protocol. It opens no files and no sockets and knows no time.
#[derive(Default)]
pub struct Rpc {
    greeted: bool,
    groups: Groups,
    queue: VecDeque<(u64, Call)>,
    working: Vec<Working>,
    out: VecDeque<String>,
    /// The user stopped the call that was carried out last.
    gave_up: bool,
}

/// A call whose tool answered "later".
struct Working {
    group: u64,
    call: Call,
    ticket: u64,
}

impl Rpc {
    pub fn new() -> Rpc {
        Rpc::default()
    }

    /// For a way in where the handshake happened somewhere else, or cannot be remembered.
    pub fn already_greeted() -> Rpc {
        Rpc { greeted: true, ..Rpc::default() }
    }

    /// Takes one line and gives the line to send back, if there is one now. A call that is put off is answered by
    /// [`more`](Rpc::more).
    pub fn line(&mut self, text: &str, tools: &mut dyn Tools) -> Option<String> {
        if text.trim().is_empty() {
            return None;
        }
        self.take(text.as_bytes(), tools);
        while self.work(tools) {}
        self.out.pop_front()
    }

    /// The next answer that became ready since. Call it until it gives nothing.
    pub fn more(&mut self, tools: &mut dyn Tools) -> Option<String> {
        self.look(tools);
        self.out.pop_front()
    }

    /// The connection is gone: whatever it still waited for is stopped.
    pub fn leave(&mut self, tools: &mut dyn Tools) {
        self.queue.clear();
        for work in self.working.drain(..) {
            let _ = guarded(|| tools.cancel(work.ticket));
        }
    }

    /// Whether a call is still to be answered.
    pub fn is_busy(&self) -> bool {
        !self.queue.is_empty() || !self.working.is_empty()
    }

    /// Calls are waiting and there is no room for another.
    pub(crate) fn is_full(&self) -> bool {
        !self.queue.is_empty() && self.queue.len() + self.working.len() >= MOST_CALLS
    }

    /// Answers a line, except for its calls: those wait for [`work`](Rpc::work), so that a cancellation that comes
    /// right behind them still finds them.
    pub(crate) fn take(&mut self, line: &[u8], tools: &mut dyn Tools) {
        let greeted = &mut self.greeted;
        let asked = guarded(|| {
            let offer = Offer { tools: tools.list(), instructions: tools.instructions() };
            message::read(line, greeted, offer)
        });
        let Asked { array, steps } = asked.unwrap_or_else(|_| Asked {
            array: false,
            steps: vec![Step::Answer(message::nameless(message::INTERNAL, "Internal error"))],
        });
        let group = self.groups.open(array, steps.len());
        for step in steps {
            match step {
                Step::Answer(answer) => self.close(group, Some(answer)),
                Step::Nothing => self.close(group, None),
                Step::Cancel(id) => {
                    self.stop(&id, tools);
                    self.close(group, None);
                }
                Step::Call(call) if self.queue.len() + self.working.len() >= MOST_CALLS => {
                    let reply = Reply::error(
                        "Too many calls are waiting. Nothing was done. Wait for the answers, then call this again.",
                    );
                    self.close(group, Some(call.answer(&reply)));
                }
                Step::Call(call) => self.queue.push_back((group, call)),
            }
        }
    }

    pub(crate) fn refuse(&mut self, answer: Value) {
        self.out.push_back(answer.to_string());
    }

    /// Carries out the call that waited longest. False if none did.
    pub(crate) fn work(&mut self, tools: &mut dyn Tools) -> bool {
        let Some((group, call)) = self.queue.pop_front() else { return false };
        let reply = guarded(|| tools.call(call.name(), &call.arguments())).unwrap_or_else(|failure| failure);
        self.gave_up = reply.gave_up;
        match reply.later {
            Some(ticket) => self.working.push(Working { group, call, ticket }),
            None => self.close(group, Some(call.answer(&reply))),
        }
        if self.gave_up {
            self.turn_away();
        }
        true
    }

    /// Whether the user stopped the last call. What was sent while it went on has not been read yet and waits as well:
    /// whoever reads it has it [turned away](Rpc::turn_away). Says so once.
    pub(crate) fn was_given_up(&mut self) -> bool {
        std::mem::take(&mut self.gave_up)
    }

    /// Refuses every call that waits.
    pub(crate) fn turn_away(&mut self) {
        let reply = Reply::error(
            "The user gave up the work of the call before this one, so this one was not begun. Nothing was done. Ask \
             the user before you go on.",
        );
        while let Some((group, call)) = self.queue.pop_front() {
            self.close(group, Some(call.answer(&reply)));
        }
    }

    /// Asks after the calls that were put off.
    pub(crate) fn look(&mut self, tools: &mut dyn Tools) {
        let mut at = 0;
        while at < self.working.len() {
            let ticket = self.working[at].ticket;
            match guarded(|| tools.later(ticket)).unwrap_or_else(Some) {
                // Put off once more, perhaps with another number.
                Some(Reply { later: Some(ticket), .. }) => {
                    self.working[at].ticket = ticket;
                    at += 1;
                }
                Some(reply) => {
                    let done = self.working.remove(at);
                    self.close(done.group, Some(done.call.answer(&reply)));
                }
                None => at += 1,
            }
        }
    }

    pub(crate) fn next_out(&mut self) -> Option<String> {
        self.out.pop_front()
    }

    fn stop(&mut self, id: &Value, tools: &mut dyn Tools) {
        if let Some(at) = self.queue.iter().position(|(_, call)| call.id == *id) {
            if let Some((group, _)) = self.queue.remove(at) {
                self.close(group, None);
            }
        } else if let Some(at) = self.working.iter().position(|w| w.call.id == *id) {
            let work = self.working.remove(at);
            let _ = guarded(|| tools.cancel(work.ticket));
            self.close(work.group, None);
        }
    }

    fn close(&mut self, group: u64, answer: Option<Value>) {
        self.out.extend(self.groups.close(group, answer));
    }
}

/// The messages of a line belong together: if they came as an array, their answers go back as one.
#[derive(Default)]
pub(crate) struct Groups {
    next: u64,
    open: Vec<Group>,
}

struct Group {
    key: u64,
    array: bool,
    left: usize,
    answers: Vec<Value>,
}

impl Groups {
    pub fn open(&mut self, array: bool, messages: usize) -> u64 {
        self.next += 1;
        self.open.push(Group { key: self.next, array, left: messages, answers: Vec::new() });
        self.next
    }

    /// One message of the group is dealt with. Gives the line to send once all are, if there is anything to say.
    pub fn close(&mut self, key: u64, answer: Option<Value>) -> Option<String> {
        let at = self.open.iter().position(|g| g.key == key)?;
        let group = &mut self.open[at];
        group.answers.extend(answer);
        group.left = group.left.saturating_sub(1);
        if group.left > 0 {
            return None;
        }
        let mut group = self.open.remove(at);
        match group.array {
            true => (!group.answers.is_empty()).then(|| Value::Array(group.answers).to_string()),
            false => group.answers.pop().map(|a| a.to_string()),
        }
    }
}
