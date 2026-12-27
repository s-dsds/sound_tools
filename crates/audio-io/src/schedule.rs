//! Getting a thread to run when it has to.

/// What the system allowed a thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheduling {
    /// Real time (`SCHED_FIFO`): runs before every ordinary thread.
    Realtime { priority: i32 },
    /// An ordinary thread that is preferred to others: the nice level, below zero.
    Preferred { nice: i32 },
    /// An ordinary thread like any other. Blocks may come late when the machine is busy.
    Normal,
}

/// Below the threads of the kernel that serve the sound card (50) nothing would be gained; far
/// above them nothing either.
pub(crate) const AUDIO: i32 = 60;
/// After the audio: its events carry their time, so being a little later does no harm.
#[cfg(target_os = "linux")]
pub(crate) const MIDI: i32 = 55;

/// Gives the calling thread what an [`Output`](crate::Output) gives its audio thread, as far as the system lets it, and
/// says what that is. For threads that the audio thread may have to wait for. If it is refused nothing changes.
pub fn raise_like_audio() -> Scheduling {
    raise(AUDIO)
}

/// Raises the calling thread as far as the system lets it, up to `priority`.
///
/// Without a limit set for the user (`rtprio` in `/etc/security/limits.d`) this ends at `Normal`.
/// Desktop systems grant real time through RealtimeKit over D-Bus, which is not asked here yet.
#[cfg(target_os = "linux")]
pub(crate) fn raise(priority: i32) -> Scheduling {
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: only writes to the struct it is given.
    let known = unsafe { libc::getrlimit(libc::RLIMIT_RTPRIO, &mut limit) } == 0;
    let allowed = if known { limit.rlim_cur.min(priority as libc::rlim_t) as i32 } else { 0 };
    // The full priority first: a privileged process may take it whatever the limit says.
    for priority in [priority, allowed] {
        // SAFETY: all fields of the struct are numbers, for which zero is a value.
        let mut param: libc::sched_param = unsafe { std::mem::zeroed() };
        param.sched_priority = priority;
        // SAFETY: reads the struct; 0 is the calling thread.
        if priority > 0 && unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) } == 0 {
            return Scheduling::Realtime { priority };
        }
    }
    for nice in [-15, -11, -5, -1] {
        // SAFETY: takes numbers only; on Linux 0 is the calling thread, not the whole process.
        if unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) } == 0 {
            return Scheduling::Preferred { nice };
        }
    }
    Scheduling::Normal
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn raise(_priority: i32) -> Scheduling {
    Scheduling::Normal
}
