//! Calls into code that may panic.

use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Runs something and gives what it returned, or what it said when it panicked.
///
/// What it was working on may be left half done: the caller throws that away or can live with it. The song always
/// can: `Workspace` changes a copy and swaps it in when the change is complete.
pub fn guard<R>(call: impl FnOnce() -> R) -> Result<R, String> {
    catch_unwind(AssertUnwindSafe(call)).map_err(|panic| words(&*panic))
}

fn words(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| text.to_string()).or_else(|| panic.downcast_ref::<String>().cloned());
    // The first line is enough for the status line.
    let first = text.as_deref().and_then(|text| text.lines().next()).unwrap_or("").trim().to_owned();
    if first.is_empty() { "no reason given".into() } else { first }
}
