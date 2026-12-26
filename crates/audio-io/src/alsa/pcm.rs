//! Playback devices: listing them, agreeing on a format, and writing to one.

use super::ffi::{self, Api};
use super::{api, check, Params};
use crate::error::Error;
use crate::format::SampleFormat;
use crate::output::{Negotiated, OutputConfig, OutputDevice};
use crate::pump::Card;
use std::ffi::{c_int, c_ulong, c_void, CStr, CString};
use std::ptr::{null_mut, NonNull};

/// The devices that ALSA's configuration knows by name.
pub fn devices() -> Result<Vec<OutputDevice>, Error> {
    let api = api()?;
    let mut hints: *mut *mut c_void = null_mut();
    // SAFETY: the strings end in a zero and `hints` receives the list; -1 stands for all cards.
    check("list the devices", unsafe { (api.snd_device_name_hint)(-1, c"pcm".as_ptr(), &mut hints) })?;
    let mut devices = Vec::new();
    let mut at = hints;
    // SAFETY: the list ends in a null pointer, and `at` does not go past it.
    while let Some(hint) = NonNull::new(unsafe { *at }) {
        // Without a direction the device goes both ways.
        if text(api, hint, c"IOID").is_none_or(|direction| direction == "Output") {
            if let Some(name) = text(api, hint, c"NAME") {
                let description = text(api, hint, c"DESC").unwrap_or_default().replace('\n', ", ");
                devices.push(OutputDevice { name, description });
            }
        }
        // SAFETY: the entry was not the last, so there is one more.
        at = unsafe { at.add(1) };
    }
    // SAFETY: the list came from `snd_device_name_hint` and is not used after this.
    unsafe { (api.snd_device_name_free_hint)(hints) };
    Ok(devices)
}

fn text(api: &Api, hint: NonNull<c_void>, field: &CStr) -> Option<String> {
    // SAFETY: the hint is an entry of a list that has not been freed.
    let found = NonNull::new(unsafe { (api.snd_device_name_get_hint)(hint.as_ptr(), field.as_ptr()) })?;
    // SAFETY: a string that ends in a zero and now belongs to us.
    let text = unsafe { CStr::from_ptr(found.as_ptr()) }.to_string_lossy().into_owned();
    // SAFETY: allocated by the library with `malloc`, and not used after this.
    unsafe { libc::free(found.as_ptr().cast()) };
    Some(text)
}

/// An open playback device.
pub struct Pcm {
    api: &'static Api,
    handle: *mut c_void,
    frame_bytes: usize,
}

// SAFETY: a device may be used from any thread, by one at a time, which owning it guarantees.
unsafe impl Send for Pcm {}

impl Drop for Pcm {
    fn drop(&mut self) {
        // SAFETY: the handle is open, and nobody uses it after this.
        unsafe {
            // Without this, closing would wait for the rest of the buffer to be played.
            (self.api.snd_pcm_drop)(self.handle);
            (self.api.snd_pcm_close)(self.handle);
        }
    }
}

/// Opens the device and agrees on a format with it. Nothing plays before the first write.
pub fn open(config: &OutputConfig) -> Result<(Pcm, Negotiated), Error> {
    let name = CString::new(config.device.as_str()).map_err(|_| Error::Invalid("the name of the device has a zero in it"))?;
    let api = api()?;
    let mut handle = null_mut();
    // Not waiting: a device that is taken says so at once, and no call can hang the audio thread.
    // SAFETY: the name ends in a zero, and `handle` receives the device.
    check("open the device", unsafe { (api.snd_pcm_open)(&mut handle, name.as_ptr(), ffi::PLAYBACK, ffi::NONBLOCK) })?;
    let mut pcm = Pcm { api, handle, frame_bytes: 0 };
    let negotiated = pcm.negotiate(config)?;
    pcm.frame_bytes = negotiated.channels as usize * negotiated.format.bytes();
    pcm.set_wake_up(&negotiated)?;
    // SAFETY: the device is open and set up.
    check("prepare the device", unsafe { (api.snd_pcm_prepare)(handle) })?;
    Ok((pcm, negotiated))
}

impl Pcm {
    fn negotiate(&self, config: &OutputConfig) -> Result<Negotiated, Error> {
        let (api, pcm) = (self.api, self.handle);
        let params = Params::new(api.snd_pcm_hw_params_malloc, api.snd_pcm_hw_params_free)?;
        let hw = params.pointer;
        let (mut channels, mut rate) = (config.channels, config.sample_rate);
        let mut period = c_ulong::from(config.period_frames);
        let mut direction: c_int = 0;
        // SAFETY: device and parameters are valid throughout, and every other pointer is to a local
        // variable that the call reads or writes.
        unsafe {
            check("read what the device can do", (api.snd_pcm_hw_params_any)(pcm, hw))?;
            check("set interleaved frames", (api.snd_pcm_hw_params_set_access)(pcm, hw, ffi::RW_INTERLEAVED))?;
            let accepts = |format: &SampleFormat| {
                let number = match format {
                    SampleFormat::F32 => ffi::FLOAT,
                    SampleFormat::I32 => ffi::S32,
                    SampleFormat::I16 => ffi::S16,
                };
                (api.snd_pcm_hw_params_set_format)(pcm, hw, number) >= 0
            };
            let format = SampleFormat::ALL.into_iter().find(accepts).ok_or(Error::Device {
                action: "agree on a sample format", code: libc::EINVAL, text: "it takes neither floats nor 32 or 16 bits".into(),
            })?;
            check("set the channels", (api.snd_pcm_hw_params_set_channels_near)(pcm, hw, &mut channels))?;
            check("set the sample rate", (api.snd_pcm_hw_params_set_rate_near)(pcm, hw, &mut rate, &mut direction))?;
            direction = 0;
            check("set the period", (api.snd_pcm_hw_params_set_period_size_near)(pcm, hw, &mut period, &mut direction))?;
            let mut buffer = period * c_ulong::from(config.periods);
            check("set the buffer", (api.snd_pcm_hw_params_set_buffer_size_near)(pcm, hw, &mut buffer))?;
            check("set up the device", (api.snd_pcm_hw_params)(pcm, hw))?;
            // What was settled in the end, which only now is certain.
            check("read the channels", (api.snd_pcm_hw_params_get_channels)(hw, &mut channels))?;
            check("read the sample rate", (api.snd_pcm_hw_params_get_rate)(hw, &mut rate, &mut direction))?;
            check("read the period", (api.snd_pcm_hw_params_get_period_size)(hw, &mut period, &mut direction))?;
            check("read the buffer", (api.snd_pcm_hw_params_get_buffer_size)(hw, &mut buffer))?;
            let (Ok(period_frames), Ok(buffer_frames)) = (u32::try_from(period), u32::try_from(buffer)) else {
                return Err(Error::Invalid("the device wants an impossibly long buffer"));
            };
            if period_frames == 0 || buffer_frames < period_frames || channels == 0 || rate == 0 {
                return Err(Error::Invalid("the device answered with a format that cannot be played"));
            }
            Ok(Negotiated { sample_rate: rate, channels, period_frames, buffer_frames, format })
        }
    }

    /// Wakes us for each period, and starts playing once the buffer has been filled.
    fn set_wake_up(&self, negotiated: &Negotiated) -> Result<(), Error> {
        let (api, pcm) = (self.api, self.handle);
        let params = Params::new(api.snd_pcm_sw_params_malloc, api.snd_pcm_sw_params_free)?;
        let period = c_ulong::from(negotiated.period_frames);
        // Whole periods only: with a buffer that is not a multiple, a full one is never reached.
        let full = c_ulong::from(negotiated.buffer_frames) / period * period;
        // SAFETY: device and parameters are valid throughout.
        unsafe {
            check("read the wake-up", (api.snd_pcm_sw_params_current)(pcm, params.pointer))?;
            check("set the start", (api.snd_pcm_sw_params_set_start_threshold)(pcm, params.pointer, full))?;
            check("set the wake-up", (api.snd_pcm_sw_params_set_avail_min)(pcm, params.pointer, period))?;
            check("set up the wake-up", (api.snd_pcm_sw_params)(pcm, params.pointer))?;
        }
        Ok(())
    }
}

/// How long a wait lasts at most, so that being told to stop is noticed even if the device is stuck.
const PATIENCE_MS: c_int = 100;

impl Card for Pcm {
    fn room(&mut self) -> Result<usize, i32> {
        // SAFETY: the device is open.
        let room = unsafe { (self.api.snd_pcm_avail_update)(self.handle) };
        usize::try_from(room).map_err(|_| -room as i32)
    }

    fn wait(&mut self) -> Result<bool, i32> {
        // SAFETY: the device is open.
        match unsafe { (self.api.snd_pcm_wait)(self.handle, PATIENCE_MS) } {
            // A signal is no reason to stop playing.
            code if code == -libc::EINTR => Ok(false),
            code if code < 0 => Err(-code),
            ready => Ok(ready > 0),
        }
    }

    fn write(&mut self, frames: &[u8]) -> Result<usize, i32> {
        let count = (frames.len() / self.frame_bytes) as c_ulong;
        // SAFETY: `frames` holds at least `count` whole frames in the format agreed on.
        let written = unsafe { (self.api.snd_pcm_writei)(self.handle, frames.as_ptr().cast(), count) };
        usize::try_from(written).map_err(|_| -written as i32)
    }

    fn recover(&mut self, code: i32) -> Result<(), i32> {
        // SAFETY: the device is open. The last argument keeps the library from printing.
        match unsafe { (self.api.snd_pcm_recover)(self.handle, -code, 1) } {
            code if code < 0 => Err(-code),
            _ => Ok(()),
        }
    }

    fn nap(&mut self, ns: u64) {
        std::thread::sleep(std::time::Duration::from_nanos(ns));
    }
}
