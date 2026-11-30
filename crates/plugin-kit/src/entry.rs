//! The library entry point, plus a layer that repairs what careless hosts send.
//!
//! `clack` validates everything a host passes in and refuses the whole call when something is
//! off. That is the right default, but some hosts get details wrong that plugins written in C
//! never look at, and a plugin that goes silent in such a host is worse than one that copes.
//! [`export_entry!`](crate::export_entry) exports the standard `clap_entry` symbol with the
//! repairs below applied in front of `clack`.
//!
//! Repairs:
//!
//! * **Transport header.** `clap_process.transport` points at a `clap_event_transport` whose
//!   event header must say "core event space, transport event". Hosts that fill in the tempo but
//!   leave the header blank made every `process` call fail. The header is rewritten on a copy and
//!   the transport data is used as given.

use clap_sys::events::{clap_event_header, clap_event_transport, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_TRANSPORT};
use clap_sys::factory::plugin_factory::{clap_plugin_factory, CLAP_PLUGIN_FACTORY_ID};
use clap_sys::host::clap_host;
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::process::{clap_process, clap_process_status, CLAP_PROCESS_ERROR};
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

#[doc(hidden)]
pub use clack_plugin::clack_entry;
#[doc(hidden)]
pub use clap_sys::entry::clap_plugin_entry;

type GetFactory = unsafe extern "C" fn(*const c_char) -> *const c_void;
type ProcessFn = unsafe extern "C" fn(*const clap_plugin, *const clap_process) -> clap_process_status;

/// Exports `clap_entry` for a `clack` entry type, with host repairs applied.
/// Use in place of `clack_plugin::clack_export_entry!`.
#[macro_export]
macro_rules! export_entry {
    ($entry_type:ty) => {
        #[allow(non_upper_case_globals, missing_docs)]
        #[unsafe(no_mangle)]
        pub static clap_entry: $crate::entry::clap_plugin_entry = {
            const INNER: $crate::entry::clap_plugin_entry = $crate::entry::clack_entry!($entry_type);

            unsafe extern "C" fn get_factory(id: *const ::core::ffi::c_char) -> *const ::core::ffi::c_void {
                // SAFETY: forwards the host's own arguments to the real entry.
                unsafe { $crate::entry::get_factory(INNER.get_factory, id) }
            }

            $crate::entry::clap_plugin_entry { get_factory: Some(get_factory), ..INNER }
        };
    };
}

/// The plugin factory `clack` made; ours forwards to it.
static INNER_FACTORY: AtomicPtr<clap_plugin_factory> = AtomicPtr::new(std::ptr::null_mut());

static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(get_plugin_count),
    get_plugin_descriptor: Some(get_plugin_descriptor),
    create_plugin: Some(create_plugin),
};

/// Entry-level `get_factory`: hands out [`FACTORY`] in place of the real plugin factory.
///
/// # Safety
/// `id` must be null or a valid C string, as CLAP guarantees for `clap_plugin_entry.get_factory`.
#[doc(hidden)]
pub unsafe fn get_factory(inner: Option<GetFactory>, id: *const c_char) -> *const c_void {
    let Some(inner) = inner else { return std::ptr::null() };
    // SAFETY: same contract as ours.
    let factory = unsafe { inner(id) };
    // SAFETY: `id` is a valid C string when not null.
    if factory.is_null() || id.is_null() || unsafe { CStr::from_ptr(id) } != CLAP_PLUGIN_FACTORY_ID {
        return factory;
    }
    INNER_FACTORY.store(factory.cast_mut().cast(), Ordering::Release);
    std::ptr::from_ref(&FACTORY).cast()
}

unsafe extern "C" fn get_plugin_count(_: *const clap_plugin_factory) -> u32 {
    let inner = INNER_FACTORY.load(Ordering::Acquire);
    // SAFETY: `inner` is null or the live factory stored by `get_factory`.
    match unsafe { inner.as_ref() }.and_then(|f| f.get_plugin_count) {
        Some(count) => unsafe { count(inner) },
        None => 0,
    }
}

unsafe extern "C" fn get_plugin_descriptor(_: *const clap_plugin_factory, index: u32) -> *const clap_plugin_descriptor {
    let inner = INNER_FACTORY.load(Ordering::Acquire);
    // SAFETY: as in `get_plugin_count`.
    match unsafe { inner.as_ref() }.and_then(|f| f.get_plugin_descriptor) {
        Some(descriptor) => unsafe { descriptor(inner, index) },
        None => std::ptr::null(),
    }
}

unsafe extern "C" fn create_plugin(_: *const clap_plugin_factory, host: *const clap_host, id: *const c_char) -> *const clap_plugin {
    let inner = INNER_FACTORY.load(Ordering::Acquire);
    // SAFETY: as in `get_plugin_count`; `host` and `id` are the host's own arguments.
    let plugin = match unsafe { inner.as_ref() }.and_then(|f| f.create_plugin) {
        Some(create) => unsafe { create(inner, host, id) },
        None => return std::ptr::null(),
    };
    if !plugin.is_null() {
        // SAFETY: `host` is the host's own pointer for this instance.
        unsafe { crate::trace::created(host) };
        // SAFETY: `clack` allocates the instance with `Box` and hands over the raw pointer; nobody
        // else has seen it yet, so it is ours to adjust before the host gets it.
        unsafe { install_process_shim(plugin.cast_mut()) };
    }
    plugin
}

/// One slot per distinct `process` function (one per plugin type in the library).
const SLOTS: usize = 4;
static ORIGINAL_PROCESS: [AtomicPtr<()>; SLOTS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; SLOTS];
const SHIMS: [ProcessFn; SLOTS] = [process::<0>, process::<1>, process::<2>, process::<3>];

/// Routes the instance's `process` through [`process`]. With more plugin types than slots the
/// extra ones simply run without repairs.
unsafe fn install_process_shim(plugin: *mut clap_plugin) {
    // SAFETY: the caller guarantees exclusive access to a valid instance.
    let Some(original) = (unsafe { (*plugin).process }) else { return };
    let original = original as *mut ();
    for (slot, shim) in ORIGINAL_PROCESS.iter().zip(SHIMS) {
        let claimed = match slot.compare_exchange(std::ptr::null_mut(), original, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => true,
            Err(current) => current == original,
        };
        if claimed {
            // SAFETY: as above.
            unsafe { (*plugin).process = Some(shim) };
            return;
        }
    }
}

unsafe extern "C" fn process<const SLOT: usize>(plugin: *const clap_plugin, process: *const clap_process) -> clap_process_status {
    let original = ORIGINAL_PROCESS[SLOT].load(Ordering::Acquire);
    if original.is_null() {
        return CLAP_PROCESS_ERROR;
    }
    // SAFETY: the slot only ever holds the `process` function this shim replaced.
    let original = unsafe { std::mem::transmute::<*mut (), ProcessFn>(original) };
    // SAFETY: the host passes a valid `clap_process`.
    if let Some(p) = unsafe { process.as_ref() } {
        unsafe { crate::trace::block(p) };
    }
    // SAFETY: as above; its `transport` is null or valid.
    if let Some(transport) = unsafe { process.as_ref().and_then(|p| p.transport.as_ref()) } {
        let header = transport.header;
        if header.space_id != CLAP_CORE_EVENT_SPACE_ID || header.type_ != CLAP_EVENT_TRANSPORT {
            report_bad_transport_header(&header);
            let repaired = clap_event_transport {
                header: clap_event_header {
                    size: std::mem::size_of::<clap_event_transport>() as u32,
                    time: 0,
                    space_id: CLAP_CORE_EVENT_SPACE_ID,
                    type_: CLAP_EVENT_TRANSPORT,
                    flags: 0,
                },
                ..*transport
            };
            // SAFETY: `process` was checked non-null above; the copy only swaps the transport
            // pointer for one that lives until `original` returns.
            let patched = clap_process { transport: &repaired, ..unsafe { *process } };
            return unsafe { original(plugin, &patched) };
        }
    }
    // SAFETY: the host's own arguments, untouched.
    unsafe { original(plugin, process) }
}

/// Says once, on stderr, what the host got wrong, so whoever maintains the host can fix it.
/// Printing is not real-time safe, hence only once per process.
fn report_bad_transport_header(header: &clap_event_header) {
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if !REPORTED.swap(true, Ordering::Relaxed) {
        eprintln!(
            "plugin-kit: the host passes clap_process.transport with an invalid event header \
             (space_id {}, type {}, size {}; expected space_id {}, type {}, size {}). \
             Using its tempo and position anyway.",
            header.space_id,
            header.type_,
            header.size,
            CLAP_CORE_EVENT_SPACE_ID,
            CLAP_EVENT_TRANSPORT,
            std::mem::size_of::<clap_event_transport>(),
        );
    }
}
