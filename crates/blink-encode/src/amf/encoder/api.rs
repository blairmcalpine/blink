//! Loading `amfrt64.dll` from System32 and initializing the AMF singleton
//! factory.

use core::ptr::null_mut;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{PCSTR, s, w};

use super::super::ffi::{
    AMF_FULL_VERSION, AMF_INIT_SYMBOL, AMF_MIN_REQUIRED_VERSION, AMF_OK, AMF_QUERY_VERSION_SYMBOL,
    AMFFactory, AmfInitFn, AmfQueryVersionFn,
};
use super::super::status::{AmfResult, AmfVersion};
use crate::EncodeError;

/// What `GetProcAddress` returns for a found export.
type RawProc = unsafe extern "system" fn() -> isize;

/// An owned `LoadLibraryExW` handle, freed on drop.
struct Library(HMODULE);

impl Library {
    fn load() -> Result<Self, EncodeError> {
        // SAFETY: the name is a static NUL-terminated wide string, no file
        // handle is passed, and LOAD_LIBRARY_SEARCH_SYSTEM32 prevents loading
        // an untrusted DLL placed beside the executable.
        let module =
            unsafe { LoadLibraryExW(w!("amfrt64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .map_err(EncodeError::NoAmdDriver)?;
        Ok(Self(module))
    }

    fn export(&self, name: PCSTR, display: &'static str) -> Result<RawProc, EncodeError> {
        // SAFETY: `self.0` is a loaded module not yet freed, and `name` is a
        // static NUL-terminated ANSI string.
        unsafe { GetProcAddress(self.0, name) }.ok_or(EncodeError::AmfMissingExport(display))
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: `self.0` came from `LoadLibraryExW` and is freed once, here,
        // after all AMF objects created from the factory have been dropped.
        if let Err(error) = unsafe { FreeLibrary(self.0) } {
            tracing::warn!(error = %error, "FreeLibrary(amfrt64.dll) failed");
        }
    }
}

/// Loaded AMF runtime and singleton factory.
///
/// Field order: `factory` is a singleton owned by the runtime DLL and is not
/// reference-counted; `_library` drops last so the DLL stays mapped until all
/// AMF contexts and components are released.
pub(super) struct Api {
    factory: *mut AMFFactory,
    _library: Library,
}

impl Api {
    /// Loads `amfrt64.dll`, checks the runtime version, and calls `AMFInit`.
    pub(super) fn load() -> Result<Self, EncodeError> {
        let library = Library::load()?;
        let query_raw = library.export(s!("AMFQueryVersion"), AMF_QUERY_VERSION_SYMBOL)?;
        let init_raw = library.export(s!("AMFInit"), AMF_INIT_SYMBOL)?;

        // SAFETY: `AMFQueryVersion` in `amfrt64.dll` has the C signature
        // `AMF_RESULT AMFQueryVersion(amf_uint64*)`.
        let query_version: AmfQueryVersionFn = unsafe { core::mem::transmute(query_raw) };
        // SAFETY: `AMFInit` in `amfrt64.dll` has the C signature
        // `AMF_RESULT AMFInit(amf_uint64, AMFFactory**)`.
        let init: AmfInitFn = unsafe { core::mem::transmute(init_raw) };

        let mut runtime_version: u64 = 0;
        // SAFETY: `runtime_version` is a valid writable `u64`.
        let status = unsafe { query_version(&raw mut runtime_version) };
        check("AMFQueryVersion", status)?;

        if runtime_version < AMF_MIN_REQUIRED_VERSION {
            let driver = AmfVersion::from_packed(runtime_version);
            let required = AmfVersion::from_packed(AMF_MIN_REQUIRED_VERSION);
            return Err(EncodeError::AmfDriverTooOld {
                driver_major: driver.major,
                driver_minor: driver.minor,
                driver_release: driver.release,
                required_major: required.major,
                required_minor: required.minor,
                required_release: required.release,
            });
        }

        let version_to_init = runtime_version.min(AMF_FULL_VERSION);
        let mut factory: *mut AMFFactory = null_mut();
        // SAFETY: `factory` is a valid writable out-pointer.
        let status = unsafe { init(version_to_init, &raw mut factory) };
        check("AMFInit", status)?;
        if factory.is_null() {
            return Err(EncodeError::NullOutput {
                call: "AMFInit",
                what: "AMFFactory",
            });
        }

        let driver = AmfVersion::from_packed(runtime_version);
        tracing::debug!(
            major = driver.major,
            minor = driver.minor,
            release = driver.release,
            build = driver.build,
            "loaded amfrt64.dll"
        );
        Ok(Self {
            factory,
            _library: library,
        })
    }

    /// Returns the raw singleton factory pointer, valid while `self` lives.
    pub(super) const fn factory(&self) -> *mut AMFFactory {
        self.factory
    }
}

/// Converts a raw `AMF_RESULT` into `Result<(), EncodeError>`.
pub(super) const fn check(call: &'static str, status: i32) -> Result<(), EncodeError> {
    if status == AMF_OK {
        Ok(())
    } else {
        Err(EncodeError::Amf {
            call,
            status: AmfResult::from_raw(status),
        })
    }
}
