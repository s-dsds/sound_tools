//! Long work beside the screen: on a thread of its own, with its progress and a way to stop it.

use sample_ops::{Cancelled, Progress};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

pub struct Job<T> {
    /// In thousandths.
    done: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    result: Receiver<T>,
}

/// How a job stands.
#[derive(Debug, PartialEq)]
pub enum Now<T> {
    Working,
    Done(T),
    /// It was stopped, or it broke.
    Gone,
}

impl<T: Send + 'static> Job<T> {
    pub fn start(work: impl FnOnce(Progress) -> Result<T, Cancelled> + Send + 'static) -> Self {
        let (done, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (send, result) = channel();
        let (told, stopped) = (done.clone(), stop.clone());
        std::thread::spawn(move || {
            let progress = |share: f64| {
                told.store((share.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
                !stopped.load(Ordering::Relaxed)
            };
            if let Ok(result) = work(&progress) {
                // Nobody waits for it any more if this fails.
                let _ = send.send(result);
            }
        });
        Self { done, stop, result }
    }

    pub fn percent(&self) -> u32 {
        self.done.load(Ordering::Relaxed) / 10
    }

    pub fn poll(&mut self) -> Now<T> {
        match self.result.try_recv() {
            Ok(result) => Now::Done(result),
            Err(TryRecvError::Empty) => Now::Working,
            Err(TryRecvError::Disconnected) => Now::Gone,
        }
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn wait<T: Send + 'static>(job: &mut Job<T>) -> Now<T> {
        loop {
            match job.poll() {
                Now::Working => std::thread::sleep(Duration::from_millis(1)),
                now => return now,
            }
        }
    }

    #[test]
    fn a_job_gives_its_result_once() {
        let mut job = Job::start(|progress| {
            progress(0.5);
            Ok(7)
        });
        assert_eq!(wait(&mut job), Now::Done(7));
        assert_eq!(job.percent(), 50);
        assert_eq!(wait(&mut job), Now::Gone);
    }

    #[test]
    fn a_job_that_is_dropped_is_told_to_stop() {
        let (send, heard) = channel();
        let job: Job<()> = Job::start(move |progress| {
            while progress(0.0) {
                std::thread::sleep(Duration::from_millis(1));
            }
            send.send("stopped").unwrap();
            Err(Cancelled)
        });
        drop(job);
        assert_eq!(heard.recv_timeout(Duration::from_secs(10)), Ok("stopped"));
    }
}
