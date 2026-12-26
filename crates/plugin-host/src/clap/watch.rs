//! Timers and file descriptors that a plugin wants looked after, mostly for its editor on Linux.

#[cfg(unix)]
use clack_extensions::posix_fd::FdFlags;
use std::time::{Duration, Instant};

/// A file descriptor the plugin waits for. When it is ready, [`Plugin::poll`](crate::Plugin::poll) should be called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FdWatch {
    pub fd: i32,
    pub read: bool,
    pub write: bool,
    pub error: bool,
}

/// Shorter periods are made this long. Enough for a hundred pictures a second.
const SHORTEST: Duration = Duration::from_millis(10);

struct Timer {
    id: u32,
    period: Duration,
    next: Instant,
}

#[derive(Default)]
pub(super) struct Watches {
    timers: Vec<Timer>,
    last_id: u32,
    pub fds: Vec<FdWatch>,
    /// Timers or file descriptors came, went or changed.
    pub changed: bool,
}

impl Watches {
    pub fn add_timer(&mut self, period_ms: u32, now: Instant) -> u32 {
        let period = Duration::from_millis(period_ms.into()).max(SHORTEST);
        self.last_id += 1;
        self.timers.push(Timer { id: self.last_id, period, next: now + period });
        self.changed = true;
        self.last_id
    }

    pub fn remove_timer(&mut self, id: u32) -> bool {
        let before = self.timers.len();
        self.timers.retain(|timer| timer.id != id);
        self.changed |= self.timers.len() != before;
        self.timers.len() != before
    }

    pub fn next_timer(&self) -> Option<Instant> {
        self.timers.iter().map(|timer| timer.next).min()
    }

    /// The timers whose time has come. One that is late by several periods fires once.
    pub fn due(&mut self, now: Instant) -> Vec<u32> {
        let due = self.timers.iter_mut().filter(|timer| timer.next <= now);
        due.map(|timer| {
            timer.next += timer.period;
            if timer.next <= now {
                timer.next = now + timer.period;
            }
            timer.id
        })
        .collect()
    }

    /// Not removed by a timer that fired just before.
    pub fn has_timer(&self, id: u32) -> bool {
        self.timers.iter().any(|timer| timer.id == id)
    }
}

#[cfg(unix)]
impl Watches {
    pub fn add_fd(&mut self, fd: i32, flags: FdFlags) -> bool {
        let new = fd >= 0 && self.fds.iter().all(|watch| watch.fd != fd);
        if new {
            self.fds.push(watch(fd, flags));
            self.changed = true;
        }
        new
    }

    pub fn change_fd(&mut self, fd: i32, flags: FdFlags) -> bool {
        let known = self.fds.iter_mut().find(|watch| watch.fd == fd);
        self.changed |= known.is_some();
        known.map(|known| *known = watch(fd, flags)).is_some()
    }

    pub fn remove_fd(&mut self, fd: i32) -> bool {
        let before = self.fds.len();
        self.fds.retain(|watch| watch.fd != fd);
        self.changed |= self.fds.len() != before;
        self.fds.len() != before
    }
}

#[cfg(unix)]
fn watch(fd: i32, flags: FdFlags) -> FdWatch {
    let has = |flag| flags.contains(flag);
    FdWatch { fd, read: has(FdFlags::READ), write: has(FdFlags::WRITE), error: has(FdFlags::ERROR) }
}

/// Which of these are ready, and for what. Does not wait.
#[cfg(unix)]
pub(super) fn ready(watches: &[FdWatch]) -> Vec<(i32, FdFlags)> {
    use std::ffi::{c_int, c_short};
    #[repr(C)]
    struct PollFd {
        fd: c_int,
        events: c_short,
        revents: c_short,
    }
    #[cfg(target_os = "linux")]
    type Count = std::ffi::c_ulong;
    #[cfg(not(target_os = "linux"))]
    type Count = std::ffi::c_uint;
    // From the C library, which the standard library links anyway.
    extern "C" {
        fn poll(fds: *mut PollFd, count: Count, timeout: c_int) -> c_int;
    }
    const IN: c_short = 1;
    const OUT: c_short = 4;
    /// Error, hang-up, and a descriptor that is not open. They are reported whether asked for or not.
    const TROUBLE: c_short = 8 | 16 | 32;

    if watches.is_empty() {
        return Vec::new();
    }
    let asked = |watch: &FdWatch| if watch.read { IN } else { 0 } | if watch.write { OUT } else { 0 };
    let mut fds: Vec<PollFd> = watches.iter().map(|w| PollFd { fd: w.fd, events: asked(w), revents: 0 }).collect();
    // SAFETY: as many entries as it is told, and it does not keep them.
    if unsafe { poll(fds.as_mut_ptr(), fds.len() as Count, 0) } <= 0 {
        return Vec::new();
    }
    let ready = fds.iter().zip(watches).map(|(fd, watch)| {
        let mut flags = FdFlags::empty();
        flags.set(FdFlags::READ, fd.revents & IN != 0);
        flags.set(FdFlags::WRITE, fd.revents & OUT != 0);
        flags.set(FdFlags::ERROR, fd.revents & TROUBLE != 0);
        // Somebody who only reads learns from reading that the other side is gone.
        flags.set(FdFlags::READ, flags.contains(FdFlags::READ) || watch.read && fd.revents & TROUBLE != 0);
        (watch.fd, flags)
    });
    ready.filter(|(_, flags)| !flags.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_timer_fires_once_and_then_keeps_its_period() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut watches = Watches::default();
        let slow = watches.add_timer(100, start);
        let fast = watches.add_timer(1, start);
        assert_eq!(watches.next_timer(), Some(after(10)), "not more often than sensible");
        assert_eq!(watches.due(after(9)), [0u32; 0]);
        assert_eq!(watches.due(after(12)), [fast]);
        assert_eq!(watches.next_timer(), Some(after(20)), "no drift");
        assert_eq!(watches.due(after(350)), [slow, fast]);
        assert_eq!(watches.due(after(351)), [0u32; 0]);
        assert!(watches.remove_timer(fast));
        assert!(!watches.remove_timer(fast));
        assert_eq!(watches.next_timer(), Some(after(450)));
    }
}
