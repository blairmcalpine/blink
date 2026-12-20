//! Minimal hand-written bindings for the AMD AMF C API.
//!
//! Transcribed from `GPUOpen-LibrariesAndSDKs/AMF` tag `v1.5.3`
//! (see `README.md`). Only the types, GUIDs, vtable slots, and H.264 property
//! constants that blink uses are declared.

use core::ffi::c_void;
use core::mem::offset_of;

// AMF result codes used directly by the encoder.
pub(crate) const AMF_OK: i32 = 0;
pub(crate) const AMF_NOT_SUPPORTED: i32 = 10;
pub(crate) const AMF_NOT_FOUND: i32 = 11;
pub(crate) const AMF_REPEAT: i32 = 24;
pub(crate) const AMF_INPUT_FULL: i32 = 25;
pub(crate) const AMF_CODEC_NOT_SUPPORTED: i32 = 30;
pub(crate) const AMF_ENCODER_NOT_PRESENT: i32 = 36;

// AMF SDK version this file was transcribed from.
pub(crate) const AMF_VERSION_MAJOR: u16 = 1;
pub(crate) const AMF_VERSION_MINOR: u16 = 5;
pub(crate) const AMF_VERSION_RELEASE: u16 = 3;
pub(crate) const AMF_VERSION_BUILD_NUM: u16 = 0;

/// Packs `(major, minor, release, build)` into AMF's 64-bit version word.
pub(crate) const fn make_full_version(major: u16, minor: u16, release: u16, build: u16) -> u64 {
    let [ma0, ma1] = major.to_le_bytes();
    let [mi0, mi1] = minor.to_le_bytes();
    let [r0, r1] = release.to_le_bytes();
    let [b0, b1] = build.to_le_bytes();
    u64::from_le_bytes([b0, b1, r0, r1, mi0, mi1, ma0, ma1])
}

#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_FULL_VERSION: u64 = make_full_version(
    AMF_VERSION_MAJOR,
    AMF_VERSION_MINOR,
    AMF_VERSION_RELEASE,
    AMF_VERSION_BUILD_NUM,
);

/// Minimum runtime version blink requires (`1.4.24`).
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_MIN_REQUIRED_VERSION: u64 = make_full_version(1, 4, 24, 0);

// AMF_DX_VERSION
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_DX11_0: i32 = 110;

// AMF_SURFACE_FORMAT
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_SURFACE_NV12: i32 = 1;
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_SURFACE_BGRA: i32 = 3;

// AMF_VARIANT_TYPE
pub(crate) const AMF_VARIANT_EMPTY: i32 = 0;
pub(crate) const AMF_VARIANT_BOOL: i32 = 1;
pub(crate) const AMF_VARIANT_INT64: i32 = 2;
pub(crate) const AMF_VARIANT_SIZE: i32 = 5;
pub(crate) const AMF_VARIANT_RATE: i32 = 7;
pub(crate) const AMF_VARIANT_RATIO: i32 = 8;
pub(crate) const AMF_VARIANT_INTERFACE: i32 = 12;

// AMF_VIDEO_CONVERTER_COLOR_PROFILE_ENUM
pub(crate) const AMF_VIDEO_CONVERTER_COLOR_PROFILE_709: i64 = 1;

// AMF_VIDEO_ENCODER_USAGE_ENUM
pub(crate) const AMF_VIDEO_ENCODER_USAGE_ULTRA_LOW_LATENCY: i64 = 1;

// AMF_VIDEO_ENCODER_PROFILE_ENUM
pub(crate) const AMF_VIDEO_ENCODER_PROFILE_HIGH: i64 = 100;

// AMF_VIDEO_ENCODER_RATE_CONTROL_METHOD_ENUM
pub(crate) const AMF_VIDEO_ENCODER_RATE_CONTROL_METHOD_CBR: i64 = 1;

// AMF_VIDEO_ENCODER_QUALITY_PRESET_ENUM
pub(crate) const AMF_VIDEO_ENCODER_QUALITY_PRESET_BALANCED: i64 = 0;
pub(crate) const AMF_VIDEO_ENCODER_QUALITY_PRESET_SPEED: i64 = 1;

// AMF_VIDEO_ENCODER_PICTURE_TYPE_ENUM
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_VIDEO_ENCODER_PICTURE_TYPE_IDR: i64 = 2;

// AMF_VIDEO_ENCODER_OUTPUT_DATA_TYPE_ENUM
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_VIDEO_ENCODER_OUTPUT_DATA_TYPE_IDR: i64 = 0;

/// `AMFGuid`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AMFGuid {
    pub(crate) data1: u32,
    pub(crate) data2: u16,
    pub(crate) data3: u16,
    pub(crate) data41: u8,
    pub(crate) data42: u8,
    pub(crate) data43: u8,
    pub(crate) data44: u8,
    pub(crate) data45: u8,
    pub(crate) data46: u8,
    pub(crate) data47: u8,
    pub(crate) data48: u8,
}

/// `IID_AMFBuffer`.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const IID_AMF_BUFFER: AMFGuid = AMFGuid {
    data1: 0xb04b_7248,
    data2: 0xb6f0,
    data3: 0x4321,
    data41: 0xb6,
    data42: 0x91,
    data43: 0xba,
    data44: 0xa4,
    data45: 0x74,
    data46: 0x0f,
    data47: 0x9f,
    data48: 0xcb,
};

/// `AMFSize`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AMFSize {
    pub(crate) width: i32,
    pub(crate) height: i32,
}

/// `AMFRate`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AMFRate {
    pub(crate) num: u32,
    pub(crate) den: u32,
}

/// `AMFRatio`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AMFRatio {
    pub(crate) num: u32,
    pub(crate) den: u32,
}

/// Payload union of `AMFVariantStruct`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union AMFVariantData {
    pub(crate) bool_value: u8,
    pub(crate) int64_value: i64,
    pub(crate) interface_value: *mut AMFInterface,
    pub(crate) size_value: AMFSize,
    pub(crate) rate_value: AMFRate,
    pub(crate) ratio_value: AMFRatio,
    /// Ensures the union matches `AMFFloatVector4D` (16 bytes, matching C ABI).
    pub(crate) _pad: [u32; 4],
}

/// `AMFVariantStruct`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct AMFVariantStruct {
    pub(crate) variant_type: i32,
    pub(crate) data: AMFVariantData,
}

impl AMFVariantStruct {
    pub(crate) const fn empty() -> Self {
        Self {
            variant_type: AMF_VARIANT_EMPTY,
            data: AMFVariantData { _pad: [0; 4] },
        }
    }

    pub(crate) const fn from_bool(value: bool) -> Self {
        Self {
            variant_type: AMF_VARIANT_BOOL,
            data: AMFVariantData {
                bool_value: if value { 1 } else { 0 },
            },
        }
    }

    pub(crate) const fn from_int64(value: i64) -> Self {
        Self {
            variant_type: AMF_VARIANT_INT64,
            data: AMFVariantData { int64_value: value },
        }
    }

    pub(crate) const fn from_size(width: i32, height: i32) -> Self {
        Self {
            variant_type: AMF_VARIANT_SIZE,
            data: AMFVariantData {
                size_value: AMFSize { width, height },
            },
        }
    }

    pub(crate) const fn from_rate(num: u32, den: u32) -> Self {
        Self {
            variant_type: AMF_VARIANT_RATE,
            data: AMFVariantData {
                rate_value: AMFRate { num, den },
            },
        }
    }

    pub(crate) const fn from_ratio(num: u32, den: u32) -> Self {
        Self {
            variant_type: AMF_VARIANT_RATIO,
            data: AMFVariantData {
                ratio_value: AMFRatio { num, den },
            },
        }
    }
}

const _: () = {
    assert!(size_of::<AMFGuid>() == 16);
    assert!(size_of::<AMFSize>() == 8);
    assert!(size_of::<AMFRate>() == 8);
    assert!(size_of::<AMFRatio>() == 8);
    assert!(size_of::<AMFVariantData>() == 16);
    assert!(size_of::<AMFVariantStruct>() == 24);
    assert!(offset_of!(AMFVariantStruct, data) == 8);
};

// Opaque C interface structs (each begins with a pointer to its vtable).

/// `AMFInterface`.
#[repr(C)]
pub(crate) struct AMFInterface {
    pub(crate) vtbl: *const AMFInterfaceVtbl,
}

/// `AMFInterfaceVtbl`.
#[repr(C)]
pub(crate) struct AMFInterfaceVtbl {
    pub(crate) acquire: unsafe extern "system" fn(*mut AMFInterface) -> i32,
    pub(crate) release: unsafe extern "system" fn(*mut AMFInterface) -> i32,
    pub(crate) query_interface:
        unsafe extern "system" fn(*mut AMFInterface, *const AMFGuid, *mut *mut c_void) -> i32,
}

/// `AMFFactory`.
#[repr(C)]
pub(crate) struct AMFFactory {
    pub(crate) vtbl: *const AMFFactoryVtbl,
}

/// `AMFFactoryVtbl`.
#[repr(C)]
pub(crate) struct AMFFactoryVtbl {
    pub(crate) create_context:
        unsafe extern "system" fn(*mut AMFFactory, *mut *mut AMFContext) -> i32,
    pub(crate) create_component: unsafe extern "system" fn(
        *mut AMFFactory,
        *mut AMFContext,
        *const u16,
        *mut *mut AMFComponent,
    ) -> i32,
    pub(crate) set_cache_folder: *const c_void,
    pub(crate) get_cache_folder: *const c_void,
    pub(crate) get_debug: *const c_void,
    pub(crate) get_trace: *const c_void,
    pub(crate) get_programs: *const c_void,
}

/// `AMFContext`.
#[repr(C)]
pub(crate) struct AMFContext {
    pub(crate) vtbl: *const AMFContextVtbl,
}

/// `AMFContextVtbl` (exact slot order from `core/Context.h`).
#[repr(C)]
pub(crate) struct AMFContextVtbl {
    // AMFInterface (0..3)
    pub(crate) acquire: unsafe extern "system" fn(*mut AMFContext) -> i32,
    pub(crate) release: unsafe extern "system" fn(*mut AMFContext) -> i32,
    pub(crate) query_interface:
        unsafe extern "system" fn(*mut AMFContext, *const AMFGuid, *mut *mut c_void) -> i32,
    // AMFPropertyStorage (3..13)
    pub(crate) _property_storage: [*const c_void; 10],
    // AMFContext cleanup (13)
    pub(crate) terminate: unsafe extern "system" fn(*mut AMFContext) -> i32,
    // DX9 (14..18)
    pub(crate) _dx9: [*const c_void; 4],
    // DX11 (18..22)
    pub(crate) init_dx11: unsafe extern "system" fn(*mut AMFContext, *mut c_void, i32) -> i32,
    pub(crate) _get_dx11_device: *const c_void,
    pub(crate) _lock_dx11: *const c_void,
    pub(crate) _unlock_dx11: *const c_void,
    // OpenCL (22..30)
    pub(crate) _opencl: [*const c_void; 8],
    // OpenGL (30..35)
    pub(crate) _opengl: [*const c_void; 5],
    // XV (35..39)
    pub(crate) _xv: [*const c_void; 4],
    // Gralloc (39..43)
    pub(crate) _gralloc: [*const c_void; 4],
    // Allocation (43..46)
    pub(crate) _alloc: [*const c_void; 3],
    // Wrap existing objects (46..50)
    pub(crate) _create_buffer_from_host_native: *const c_void,
    pub(crate) _create_surface_from_host_native: *const c_void,
    pub(crate) _create_surface_from_dx9_native: *const c_void,
    pub(crate) create_surface_from_dx11_native: unsafe extern "system" fn(
        *mut AMFContext,
        *mut c_void,
        *mut *mut AMFSurface,
        *mut c_void,
    ) -> i32,
    pub(crate) _trailing: [*const c_void; 5],
}

/// `AMFComponent`.
#[repr(C)]
pub(crate) struct AMFComponent {
    pub(crate) vtbl: *const AMFComponentVtbl,
}

/// `AMFComponentVtbl` (exact `_WIN32` slot order from `components/Component.h`).
#[repr(C)]
pub(crate) struct AMFComponentVtbl {
    // AMFInterface (0..3)
    pub(crate) acquire: unsafe extern "system" fn(*mut AMFComponent) -> i32,
    pub(crate) release: unsafe extern "system" fn(*mut AMFComponent) -> i32,
    pub(crate) query_interface:
        unsafe extern "system" fn(*mut AMFComponent, *const AMFGuid, *mut *mut c_void) -> i32,
    // AMFPropertyStorage (3..13)
    pub(crate) set_property:
        unsafe extern "system" fn(*mut AMFComponent, *const u16, AMFVariantStruct) -> i32,
    pub(crate) get_property:
        unsafe extern "system" fn(*mut AMFComponent, *const u16, *mut AMFVariantStruct) -> i32,
    pub(crate) _property_storage_rest: [*const c_void; 8],
    // AMFPropertyStorageEx (13..17) — MSVC reverses overloaded GetPropertyInfo/At
    pub(crate) _property_storage_ex: [*const c_void; 4],
    // AMFComponent (17..28)
    pub(crate) init: unsafe extern "system" fn(*mut AMFComponent, i32, i32, i32) -> i32,
    pub(crate) re_init: unsafe extern "system" fn(*mut AMFComponent, i32, i32) -> i32,
    pub(crate) terminate: unsafe extern "system" fn(*mut AMFComponent) -> i32,
    pub(crate) drain: unsafe extern "system" fn(*mut AMFComponent) -> i32,
    pub(crate) flush: unsafe extern "system" fn(*mut AMFComponent) -> i32,
    pub(crate) submit_input: unsafe extern "system" fn(*mut AMFComponent, *mut AMFData) -> i32,
    pub(crate) query_output: unsafe extern "system" fn(*mut AMFComponent, *mut *mut AMFData) -> i32,
    pub(crate) _get_context: *const c_void,
    pub(crate) _set_output_data_allocator_cb: *const c_void,
    pub(crate) _get_caps: *const c_void,
    pub(crate) _optimize: *const c_void,
}

/// `AMFData`.
#[repr(C)]
pub(crate) struct AMFData {
    pub(crate) vtbl: *const AMFDataVtbl,
}

/// `AMFDataVtbl` (exact slot order from `core/Data.h`).
#[repr(C)]
pub(crate) struct AMFDataVtbl {
    // AMFInterface (0..3)
    pub(crate) acquire: unsafe extern "system" fn(*mut AMFData) -> i32,
    pub(crate) release: unsafe extern "system" fn(*mut AMFData) -> i32,
    pub(crate) query_interface:
        unsafe extern "system" fn(*mut AMFData, *const AMFGuid, *mut *mut c_void) -> i32,
    // AMFPropertyStorage (3..13)
    pub(crate) set_property:
        unsafe extern "system" fn(*mut AMFData, *const u16, AMFVariantStruct) -> i32,
    pub(crate) get_property:
        unsafe extern "system" fn(*mut AMFData, *const u16, *mut AMFVariantStruct) -> i32,
    pub(crate) _property_storage_rest: [*const c_void; 8],
    // AMFData (13..23)
    pub(crate) _data_prefix: [*const c_void; 6],
    pub(crate) set_pts: unsafe extern "system" fn(*mut AMFData, i64),
    pub(crate) _get_pts: *const c_void,
    pub(crate) set_duration: unsafe extern "system" fn(*mut AMFData, i64),
    pub(crate) _get_duration: *const c_void,
}

/// `AMFSurface` (inherits `AMFData`).
#[repr(C)]
pub(crate) struct AMFSurface {
    pub(crate) vtbl: *const AMFDataVtbl,
}

/// `AMFBuffer`.
#[repr(C)]
pub(crate) struct AMFBuffer {
    pub(crate) vtbl: *const AMFBufferVtbl,
}

/// `AMFBufferVtbl` (exact slot order from `core/Buffer.h`).
#[repr(C)]
pub(crate) struct AMFBufferVtbl {
    // AMFInterface (0..3)
    pub(crate) acquire: unsafe extern "system" fn(*mut AMFBuffer) -> i32,
    pub(crate) release: unsafe extern "system" fn(*mut AMFBuffer) -> i32,
    pub(crate) query_interface:
        unsafe extern "system" fn(*mut AMFBuffer, *const AMFGuid, *mut *mut c_void) -> i32,
    // AMFPropertyStorage (3..13)
    pub(crate) _property_storage: [*const c_void; 10],
    // AMFData (13..23)
    pub(crate) _data: [*const c_void; 10],
    // AMFBuffer (23..28)
    pub(crate) _set_size: *const c_void,
    pub(crate) get_size: unsafe extern "system" fn(*mut AMFBuffer) -> usize,
    pub(crate) get_native: unsafe extern "system" fn(*mut AMFBuffer) -> *mut c_void,
    pub(crate) _add_observer: *const c_void,
    pub(crate) _remove_observer: *const c_void,
}

const _: () = {
    let ptr = size_of::<*const c_void>();
    assert!(offset_of!(AMFContextVtbl, terminate) == 13 * ptr);
    assert!(offset_of!(AMFContextVtbl, init_dx11) == 18 * ptr);
    assert!(offset_of!(AMFContextVtbl, create_surface_from_dx11_native) == 49 * ptr);
    assert!(offset_of!(AMFComponentVtbl, set_property) == 3 * ptr);
    assert!(offset_of!(AMFComponentVtbl, get_property) == 4 * ptr);
    assert!(offset_of!(AMFComponentVtbl, init) == 17 * ptr);
    assert!(offset_of!(AMFComponentVtbl, re_init) == 18 * ptr);
    assert!(offset_of!(AMFComponentVtbl, terminate) == 19 * ptr);
    assert!(offset_of!(AMFComponentVtbl, drain) == 20 * ptr);
    assert!(offset_of!(AMFComponentVtbl, flush) == 21 * ptr);
    assert!(offset_of!(AMFComponentVtbl, submit_input) == 22 * ptr);
    assert!(offset_of!(AMFComponentVtbl, query_output) == 23 * ptr);
    assert!(offset_of!(AMFDataVtbl, set_pts) == 19 * ptr);
    assert!(offset_of!(AMFDataVtbl, set_duration) == 21 * ptr);
    assert!(offset_of!(AMFBufferVtbl, get_size) == 24 * ptr);
    assert!(offset_of!(AMFBufferVtbl, get_native) == 25 * ptr);
};

// DLL entry-point signatures (AMF_CDECL_CALL).
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) type AmfInitFn =
    unsafe extern "C" fn(version: u64, factory: *mut *mut AMFFactory) -> i32;
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) type AmfQueryVersionFn = unsafe extern "C" fn(version: *mut u64) -> i32;

// Export names.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_INIT_SYMBOL: &str = "AMFInit";
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "used only by the Windows AMF encoder")
)]
pub(crate) const AMF_QUERY_VERSION_SYMBOL: &str = "AMFQueryVersion";

// Component IDs and H.264 encoder property names (UTF-16, NUL-terminated).
const fn wide<const N: usize>(bytes: &[u8]) -> [u16; N] {
    let mut out = [0_u16; N];
    let mut i = 0;
    while i < bytes.len() {
        out[i] = u16::from_le_bytes([bytes[i], 0]);
        i += 1;
    }
    out
}

pub(crate) const AMF_VIDEO_ENCODER_VCE_AVC: &[u16] = &wide::<23>(b"AMFVideoEncoderVCE_AVC");
pub(crate) const PROP_USAGE: &[u16] = &wide::<6>(b"Usage");
pub(crate) const PROP_PROFILE: &[u16] = &wide::<8>(b"Profile");
pub(crate) const PROP_QUALITY_PRESET: &[u16] = &wide::<14>(b"QualityPreset");
pub(crate) const PROP_RATE_CONTROL_METHOD: &[u16] = &wide::<18>(b"RateControlMethod");
pub(crate) const PROP_TARGET_BITRATE: &[u16] = &wide::<14>(b"TargetBitrate");
pub(crate) const PROP_PEAK_BITRATE: &[u16] = &wide::<12>(b"PeakBitrate");
pub(crate) const PROP_VBV_BUFFER_SIZE: &[u16] = &wide::<14>(b"VBVBufferSize");
pub(crate) const PROP_INITIAL_VBV_BUFFER_FULLNESS: &[u16] =
    &wide::<25>(b"InitialVBVBufferFullness");
pub(crate) const PROP_FRAMERATE: &[u16] = &wide::<10>(b"FrameRate");
pub(crate) const PROP_FRAMESIZE: &[u16] = &wide::<10>(b"FrameSize");
pub(crate) const PROP_ASPECT_RATIO: &[u16] = &wide::<12>(b"AspectRatio");
pub(crate) const PROP_B_PIC_PATTERN: &[u16] = &wide::<17>(b"BPicturesPattern");
pub(crate) const PROP_ENABLE_VBAQ: &[u16] = &wide::<11>(b"EnableVBAQ");
pub(crate) const PROP_PRE_ANALYSIS_ENABLE: &[u16] = &wide::<18>(b"EnablePreAnalysis");
pub(crate) const PROP_LOWLATENCY_MODE: &[u16] = &wide::<19>(b"LowLatencyInternal");
#[cfg(test)]
pub(crate) const PROP_INSERT_AUD: &[u16] = &wide::<10>(b"InsertAUD");
pub(crate) const PROP_INSERT_SPS: &[u16] = &wide::<10>(b"InsertSPS");
pub(crate) const PROP_INSERT_PPS: &[u16] = &wide::<10>(b"InsertPPS");
pub(crate) const PROP_IDR_PERIOD: &[u16] = &wide::<10>(b"IDRPeriod");
pub(crate) const PROP_HEADER_INSERTION_SPACING: &[u16] = &wide::<23>(b"HeaderInsertionSpacing");
pub(crate) const PROP_INPUT_COLOR_PROFILE: &[u16] = &wide::<15>(b"InColorProfile");
pub(crate) const PROP_INPUT_FULL_RANGE_COLOR: &[u16] = &wide::<20>(b"InputFullRangeColor");
pub(crate) const PROP_OUTPUT_COLOR_PROFILE: &[u16] = &wide::<16>(b"OutColorProfile");
pub(crate) const PROP_OUTPUT_FULL_RANGE_COLOR: &[u16] = &wide::<15>(b"FullRangeColor");
pub(crate) const PROP_EXTRADATA: &[u16] = &wide::<10>(b"ExtraData");
pub(crate) const PROP_FORCE_PICTURE_TYPE: &[u16] = &wide::<17>(b"ForcePictureType");
pub(crate) const PROP_OUTPUT_DATA_TYPE: &[u16] = &wide::<15>(b"OutputDataType");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_packing_round_trips() {
        let v = make_full_version(1, 5, 3, 7);
        assert_eq!((v >> 48) & 0xFFFF, 1);
        assert_eq!((v >> 32) & 0xFFFF, 5);
        assert_eq!((v >> 16) & 0xFFFF, 3);
        assert_eq!(v & 0xFFFF, 7);
        const { assert!(AMF_FULL_VERSION >= AMF_MIN_REQUIRED_VERSION) };
    }

    #[test]
    fn wide_strings_are_nul_terminated() {
        assert_eq!(AMF_VIDEO_ENCODER_VCE_AVC.last(), Some(&0));
        assert_eq!(PROP_USAGE.last(), Some(&0));
        assert_eq!(PROP_EXTRADATA.last(), Some(&0));
        assert_eq!(PROP_FORCE_PICTURE_TYPE.last(), Some(&0));
        assert_eq!(PROP_OUTPUT_DATA_TYPE.last(), Some(&0));
    }

    #[test]
    fn variant_constructors_tag_properly() {
        assert_eq!(AMFVariantStruct::empty().variant_type, AMF_VARIANT_EMPTY);
        assert_eq!(
            AMFVariantStruct::from_bool(true).variant_type,
            AMF_VARIANT_BOOL
        );
        assert_eq!(
            AMFVariantStruct::from_int64(42).variant_type,
            AMF_VARIANT_INT64
        );
        assert_eq!(
            AMFVariantStruct::from_size(1920, 1080).variant_type,
            AMF_VARIANT_SIZE
        );
        assert_eq!(
            AMFVariantStruct::from_rate(60, 1).variant_type,
            AMF_VARIANT_RATE
        );
        assert_eq!(
            AMFVariantStruct::from_ratio(4, 3).variant_type,
            AMF_VARIANT_RATIO
        );
    }
}
