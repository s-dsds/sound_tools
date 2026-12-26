//! The Linux backend: ALSA, which PipeWire and PulseAudio also answer to.
//!
//! The library is loaded when it is first needed instead of being linked. So the crate builds
//! without ALSA's development files, and a program using it starts on a machine without ALSA.

mod ffi;
mod input;
mod pcm;
mod seq;
mod stamps;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub use ffi::Address;
pub use input::Input;
pub use pcm::{devices, open};

use crate::error::Error;
use ffi::Api;
use std::ffi::{c_int, c_void, CStr};
use std::ptr::null_mut;
use std::sync::OnceLock;

/// The library, loaded once and kept until the program ends: its plugins start threads of their
/// own, so it could not be unloaded safely.
fn api() -> Result<&'static Api, Error> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(Api::load).as_ref().map_err(|why| Error::Unavailable(why.clone()))
}

/// The library's words for an error number.
pub fn explain(code: i32) -> String {
    let Ok(api) = api() else { return format!("error {code}") };
    // SAFETY: takes any number and returns a string that is never freed.
    unsafe { CStr::from_ptr((api.snd_strerror)(-code)) }.to_string_lossy().into_owned()
}

/// Turns the library's way of reporting (negative numbers are errors) into a `Result`.
fn check(action: &'static str, result: c_int) -> Result<c_int, Error> {
    if result >= 0 {
        Ok(result)
    } else {
        Err(Error::Device { action, code: -result, text: explain(-result) })
    }
}

/// One of the library's own structs, freed when dropped.
struct Params {
    pointer: *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
}

impl Params {
    fn new(malloc: unsafe extern "C" fn(*mut *mut c_void) -> c_int, free: unsafe extern "C" fn(*mut c_void)) -> Result<Self, Error> {
        let mut pointer = null_mut();
        // SAFETY: `pointer` receives the new set.
        check("allocate parameters", unsafe { malloc(&mut pointer) })?;
        Ok(Self { pointer, free })
    }
}

impl Drop for Params {
    fn drop(&mut self) {
        // SAFETY: allocated by the function that belongs to this one, and not used after this.
        unsafe { (self.free)(self.pointer) };
    }
}
