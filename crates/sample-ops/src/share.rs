//! Sharing long work out between threads. Each block of the result depends only on where it is, so
//! the result does not depend on how it was shared.

use crate::{Cancelled, Progress};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

const MAX_WORKERS: usize = 8;

/// Fills `out` in blocks of `block`: `work` gets the place of a block and the block. `progress` is
/// asked on this thread.
pub fn fill<T: Send>(
    out: &mut [T],
    block: usize,
    work: &(dyn Fn(usize, &mut [T]) + Sync),
    progress: Progress,
) -> Result<(), Cancelled> {
    let total = out.len();
    if total == 0 {
        return Ok(());
    }
    let block = block.max(1);
    let blocks = total.div_ceil(block);
    let workers = std::thread::available_parallelism().map_or(1, usize::from).min(MAX_WORKERS).min(blocks);
    let queue = Mutex::new(out.chunks_mut(block).enumerate());
    let (done, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
    let step = || {
        let next = queue.lock().unwrap_or_else(|e| e.into_inner()).next();
        let Some((i, chunk)) = next else { return false };
        work(i * block, chunk);
        done.fetch_add(1, Ordering::Relaxed);
        !stop.load(Ordering::Relaxed)
    };
    std::thread::scope(|scope| {
        for _ in 1..workers {
            scope.spawn(|| while step() {});
        }
        let ask = || {
            if !progress(done.load(Ordering::Relaxed) as f64 / blocks as f64) {
                stop.store(true, Ordering::Relaxed);
            }
        };
        let mut asked = false;
        while step() {
            ask();
            asked = true;
        }
        // On a busy machine the others may have been done before this thread had its first block.
        if !asked {
            ask();
        }
    });
    if stop.load(Ordering::Relaxed) {
        Err(Cancelled)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_is_filled_once_and_a_no_stops_it() {
        let mut out = vec![0usize; 10_007];
        let told = std::cell::Cell::new(0.0);
        let fine = fill(
            &mut out,
            100,
            &|at, block| block.iter_mut().enumerate().for_each(|(i, v)| *v += at + i + 1),
            &|p| {
                assert!(p >= told.get() && p <= 1.0);
                told.set(p);
                true
            },
        );
        assert_eq!(fine, Ok(()));
        assert!(out.iter().enumerate().all(|(i, v)| *v == i + 1));
        assert_eq!(fill(&mut out, 100, &|_, _| {}, &|_| false), Err(Cancelled));
        assert_eq!(fill(&mut out[..0], 100, &|_, _| {}, &|_| false), Ok(()));
    }
}
