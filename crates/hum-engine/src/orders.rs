//! What the main thread tells the one that plays, and what it hears back.

use crate::ring::{ring, Reader, Writer};
use hum_seq::Plan;
use hum_song::{MachineId, ParamTarget, PatternId};
use plugin_host::EventKind;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed, Ordering::Release, Ordering::Acquire};
use std::sync::Arc;

const ORDERS: usize = 1024;

/// Carried out between two blocks, one after the other.
pub(crate) enum Order {
    /// The song after an edit. The plan before it goes back.
    Plan(Arc<Plan>),
    PlaySong { from: f64 },
    PlayPattern { pattern: PatternId, from_row: u32, looped: bool },
    Stop,
    Seek(f64),
    /// A parameter moved by hand or by an edit; control cables follow. Without `itself` only they do: the plugin moved
    /// the parameter and has its value already.
    Set { target: ParamTarget, value: f64, itself: bool },
    /// Straight to a machine, for what is played by hand.
    Send { machine: MachineId, kind: EventKind },
    /// Where a cable's fader stands while no envelope moves it.
    Fader { cable: hum_song::CableId, gain: f32 },
    /// All that sounds ends at once.
    Hush,
}

/// Where the song is, for whoever wants to show it. Written after every block.
pub(crate) struct Dial {
    pub playing: AtomicBool,
    pub beat: AtomicU64,
    pub tempo: AtomicU64,
    /// Of a pattern that plays by itself, else [`NO_PATTERN`].
    pub pattern: AtomicU32,
    pub row: AtomicU64,
    /// The number of the last order that has been carried out, and heard by the plugins.
    pub obeyed: AtomicU64,
    /// Things that found no room in the sequencer.
    pub lost: AtomicU32,
}

pub(crate) const NO_PATTERN: u32 = u32::MAX;

impl Dial {
    fn new() -> Self {
        Self {
            playing: AtomicBool::new(false),
            beat: AtomicU64::new(0),
            tempo: AtomicU64::new(125.0f64.to_bits()),
            pattern: AtomicU32::new(NO_PATTERN),
            row: AtomicU64::new(0),
            obeyed: AtomicU64::new(0),
            lost: AtomicU32::new(0),
        }
    }

    pub fn beat(&self) -> f64 {
        f64::from_bits(self.beat.load(Relaxed))
    }

    pub fn tempo(&self) -> f64 {
        f64::from_bits(self.tempo.load(Relaxed))
    }

    pub fn audition(&self) -> Option<(PatternId, f64)> {
        let pattern = Some(self.pattern.load(Relaxed)).filter(|pattern| *pattern != NO_PATTERN)?;
        Some((PatternId(pattern), f64::from_bits(self.row.load(Relaxed))))
    }
}

/// The main thread's end. Nothing here fails or waits: what finds no room is kept and sent by
/// [`send_on`](Self::send_on).
pub(crate) struct Orders {
    orders: Writer<Order>,
    waiting: VecDeque<Order>,
    worn: Reader<Arc<Plan>>,
    sent: u64,
    pub dial: Arc<Dial>,
}

/// The audio thread's end.
pub(crate) struct Inbox {
    orders: Reader<Order>,
    worn: Writer<Arc<Plan>>,
    taken: u64,
    pub dial: Arc<Dial>,
}

pub(crate) fn orders() -> (Orders, Inbox) {
    let ((orders, orders_out), (worn_in, worn)) = (ring(ORDERS), ring(ORDERS));
    let dial = Arc::new(Dial::new());
    let main = Orders { orders, waiting: VecDeque::new(), worn, sent: 0, dial: dial.clone() };
    (main, Inbox { orders: orders_out, worn: worn_in, taken: 0, dial })
}

impl Orders {
    /// Returns the order's number.
    pub fn send(&mut self, order: Order) -> u64 {
        self.waiting.push_back(order);
        self.sent += 1;
        self.send_on();
        self.sent
    }

    /// Sends what had to wait, and drops what is worn out. To be called regularly.
    pub fn send_on(&mut self) {
        while let Some(order) = self.waiting.pop_front() {
            if let Err(order) = self.orders.push(order) {
                self.waiting.push_front(order);
                break;
            }
        }
        while self.worn.pop().is_some() {}
    }

    pub fn obeyed(&self) -> u64 {
        self.dial.obeyed.load(Acquire)
    }

    /// Everything that was sent has been carried out.
    pub fn is_done(&self) -> bool {
        self.obeyed() == self.sent
    }
}

impl Inbox {
    pub fn next(&mut self) -> Option<Order> {
        // A plan takes the place of another one, which has to have somewhere to go.
        if matches!(self.orders.peek(), Some(Order::Plan(_))) && self.worn.free() == 0 {
            return None;
        }
        let order = self.orders.pop();
        self.taken += u64::from(order.is_some());
        order
    }

    pub fn give_back(&mut self, plan: Arc<Plan>) {
        if let Err(plan) = self.worn.push(plan) {
            // Cannot happen, see `next`. If it does, losing memory is better than freeing it here.
            std::mem::forget(plan);
        }
    }

    /// The plugins have been through a block since the last order was taken.
    pub fn report_done(&self) {
        self.dial.obeyed.store(self.taken, Release);
    }
}
