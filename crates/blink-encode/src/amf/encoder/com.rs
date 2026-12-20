//! Minimal RAII wrappers over AMF C interface pointers.

use core::ffi::c_void;
use core::ptr::{NonNull, null_mut};

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::core::Interface;

use super::super::ffi::{
    AMF_DX11_0, AMF_INPUT_FULL, AMF_NOT_FOUND, AMF_NOT_SUPPORTED, AMF_OK, AMF_REPEAT,
    AMF_VARIANT_INTERFACE, AMF_VIDEO_ENCODER_VCE_AVC, AMFBuffer, AMFComponent, AMFContext, AMFData,
    AMFSurface, AMFVariantStruct, IID_AMF_BUFFER,
};
use super::api::{Api, check};
use crate::EncodeError;

/// Owned `AMFContext`. Terminates and releases on drop.
pub(super) struct Context {
    ptr: NonNull<AMFContext>,
    /// Keep the D3D11 device alive for as long as AMF holds a reference to it.
    _device: ID3D11Device,
}

impl Context {
    /// Creates an `AMFContext` via `api` and binds it to `device`.
    pub(super) fn new(api: &Api, device: &ID3D11Device) -> Result<Self, EncodeError> {
        let factory = api.factory();
        let mut raw: *mut AMFContext = null_mut();
        // SAFETY: `api` guarantees `factory` is a live `AMFFactory`.
        let vtbl = unsafe { (*factory).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFFactory`.
        let create_context = unsafe { (*vtbl).create_context };
        // SAFETY: `factory` and `raw` are valid for the call.
        let status = unsafe { create_context(factory, &raw mut raw) };
        check("AMFFactory::CreateContext", status)?;
        let ptr = NonNull::new(raw).ok_or(EncodeError::NullOutput {
            call: "AMFFactory::CreateContext",
            what: "AMFContext",
        })?;
        let context = Self {
            ptr,
            _device: device.clone(),
        };
        context.init_dx11(device)?;
        Ok(context)
    }

    fn init_dx11(&self, device: &ID3D11Device) -> Result<(), EncodeError> {
        // SAFETY: `self.ptr` is a live `AMFContext`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFContext`.
        let init_dx11 = unsafe { (*vtbl).init_dx11 };
        // SAFETY: `device` is a live `ID3D11Device` kept alive by `_device`.
        let status = unsafe { init_dx11(self.ptr.as_ptr(), device.as_raw(), AMF_DX11_0) };
        check("AMFContext::InitDX11", status)
    }

    pub(super) const fn as_ptr(&self) -> *mut AMFContext {
        self.ptr.as_ptr()
    }

    /// Wraps a D3D11 texture as a zero-copy `AMFSurface`.
    pub(super) fn wrap_dx11_texture(
        &self,
        texture: &ID3D11Texture2D,
    ) -> Result<Surface, EncodeError> {
        let mut raw: *mut AMFSurface = null_mut();
        // SAFETY: `self.ptr` is a live `AMFContext`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFContext`.
        let create = unsafe { (*vtbl).create_surface_from_dx11_native };
        // SAFETY: `texture` is a live `ID3D11Texture2D` on the bound device.
        let status = unsafe {
            create(
                self.ptr.as_ptr(),
                texture.as_raw(),
                &raw mut raw,
                null_mut(),
            )
        };
        check("AMFContext::CreateSurfaceFromDX11Native", status)?;
        let ptr = NonNull::new(raw).ok_or(EncodeError::NullOutput {
            call: "AMFContext::CreateSurfaceFromDX11Native",
            what: "AMFSurface",
        })?;
        Ok(Surface(ptr))
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: `self.ptr` is live and dropped once here.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFContext`.
        let terminate = unsafe { (*vtbl).terminate };
        // SAFETY: terminates the context before releasing it.
        let _status = unsafe { terminate(self.ptr.as_ptr()) };
        // SAFETY: `vtbl` is non-null for a live `AMFContext`.
        let release = unsafe { (*vtbl).release };
        // SAFETY: releases our owned reference.
        let _refs = unsafe { release(self.ptr.as_ptr()) };
    }
}

/// Owned `AMFComponent`. Terminates and releases on drop.
pub(super) struct Component {
    ptr: NonNull<AMFComponent>,
    initialized: bool,
}

impl Component {
    /// Creates an `AMFVideoEncoderVCE_AVC` component on `context`.
    pub(super) fn create_h264(api: &Api, context: &Context) -> Result<Self, EncodeError> {
        let factory = api.factory();
        let mut raw: *mut AMFComponent = null_mut();
        // SAFETY: `api` guarantees `factory` is a live `AMFFactory`.
        let vtbl = unsafe { (*factory).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFFactory`.
        let create = unsafe { (*vtbl).create_component };
        // SAFETY: `AMF_VIDEO_ENCODER_VCE_AVC` is a static NUL-terminated UTF-16
        // string; `context` is live; `raw` is writable.
        let status = unsafe {
            create(
                factory,
                context.as_ptr(),
                AMF_VIDEO_ENCODER_VCE_AVC.as_ptr(),
                &raw mut raw,
            )
        };
        check("AMFFactory::CreateComponent(VCE_AVC)", status)?;
        let ptr = NonNull::new(raw).ok_or(EncodeError::NullOutput {
            call: "AMFFactory::CreateComponent",
            what: "AMFComponent",
        })?;
        Ok(Self {
            ptr,
            initialized: false,
        })
    }

    pub(super) fn set_property(
        &self,
        name: &'static [u16],
        value: AMFVariantStruct,
        optional: bool,
    ) -> Result<(), EncodeError> {
        debug_assert_eq!(
            name.last(),
            Some(&0),
            "AMF property name must be NUL-terminated"
        );
        // SAFETY: `self.ptr` is a live `AMFComponent`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let set_prop = unsafe { (*vtbl).set_property };
        // SAFETY: callers pass NUL-terminated static UTF-16 property constants
        // and an initialized `AMFVariantStruct`.
        let status = unsafe { set_prop(self.ptr.as_ptr(), name.as_ptr(), value) };
        if optional && (status == AMF_NOT_SUPPORTED || status == AMF_NOT_FOUND) {
            tracing::debug!(
                property = %String::from_utf16_lossy(&name[..name.len().saturating_sub(1)]),
                status,
                "skipping unsupported optional AMF property"
            );
            return Ok(());
        }
        check("AMFComponent::SetProperty", status)
    }

    pub(super) fn get_property(
        &self,
        name: &'static [u16],
    ) -> Result<AMFVariantStruct, EncodeError> {
        debug_assert_eq!(
            name.last(),
            Some(&0),
            "AMF property name must be NUL-terminated"
        );
        let mut value = AMFVariantStruct::empty();
        // SAFETY: `self.ptr` is a live `AMFComponent`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let get_prop = unsafe { (*vtbl).get_property };
        // SAFETY: callers pass NUL-terminated static UTF-16 property constants
        // and a writable `AMFVariantStruct`.
        let status = unsafe { get_prop(self.ptr.as_ptr(), name.as_ptr(), &raw mut value) };
        check("AMFComponent::GetProperty", status)?;
        Ok(value)
    }

    pub(super) fn init(&mut self, format: i32, width: i32, height: i32) -> Result<(), EncodeError> {
        // SAFETY: `self.ptr` is a live `AMFComponent`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let init = unsafe { (*vtbl).init };
        // SAFETY: `self.ptr` is live and properties have been configured.
        let status = unsafe { init(self.ptr.as_ptr(), format, width, height) };
        check("AMFComponent::Init", status)?;
        self.initialized = true;
        Ok(())
    }

    pub(super) fn flush(&self) -> Result<(), EncodeError> {
        // SAFETY: `self.ptr` is a live `AMFComponent`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let flush = unsafe { (*vtbl).flush };
        // SAFETY: `self.ptr` is initialized.
        let status = unsafe { flush(self.ptr.as_ptr()) };
        check("AMFComponent::Flush", status)
    }

    pub(super) fn re_init(&self, width: i32, height: i32) -> Result<(), EncodeError> {
        // SAFETY: `self.ptr` is a live `AMFComponent`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let re_init = unsafe { (*vtbl).re_init };
        // SAFETY: `self.ptr` is initialized and flushed.
        let status = unsafe { re_init(self.ptr.as_ptr(), width, height) };
        check("AMFComponent::ReInit", status)
    }

    /// Submits a surface. Returns `Ok(true)` if accepted, `Ok(false)` on
    /// `AMF_INPUT_FULL`.
    pub(super) fn submit_input(&self, surface: &Surface) -> Result<bool, EncodeError> {
        // SAFETY: `self.ptr` is a live `AMFComponent`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let submit = unsafe { (*vtbl).submit_input };
        // SAFETY: `AMFSurface` inherits `AMFData` at offset 0.
        let status = unsafe { submit(self.ptr.as_ptr(), surface.0.as_ptr().cast::<AMFData>()) };
        if status == AMF_INPUT_FULL {
            return Ok(false);
        }
        check("AMFComponent::SubmitInput", status)?;
        Ok(true)
    }

    /// Queries one output packet. Returns `Ok(None)` on `AMF_REPEAT`.
    pub(super) fn query_output(&self) -> Result<Option<Data>, EncodeError> {
        let mut raw: *mut AMFData = null_mut();
        // SAFETY: `self.ptr` is a live `AMFComponent`.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let query = unsafe { (*vtbl).query_output };
        // SAFETY: `raw` is a writable out-pointer.
        let status = unsafe { query(self.ptr.as_ptr(), &raw mut raw) };
        if status == AMF_REPEAT {
            return Ok(None);
        }
        if status != AMF_OK {
            return Err(EncodeError::Amf {
                call: "AMFComponent::QueryOutput",
                status: super::super::status::AmfResult::from_raw(status),
            });
        }
        Ok(NonNull::new(raw).map(Data))
    }

    /// Extracts raw Annex B bytes from an `AMF_VARIANT_INTERFACE` property
    /// such as `ExtraData`. Returns an empty `Vec` if unavailable.
    pub(super) fn read_extradata(&self, name: &'static [u16]) -> Vec<u8> {
        let Ok(variant) = self.get_property(name) else {
            return Vec::new();
        };
        if variant.variant_type != AMF_VARIANT_INTERFACE {
            return Vec::new();
        }
        // SAFETY: `variant_type == AMF_VARIANT_INTERFACE`, so `interface_value`
        // is the active union arm.
        let iface = unsafe { variant.data.interface_value };
        let Some(iface) = NonNull::new(iface) else {
            return Vec::new();
        };
        let mut buf_ptr: *mut c_void = null_mut();
        // SAFETY: `iface` is a live `AMFInterface`.
        let vtbl = unsafe { (*iface.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFInterface`.
        let query = unsafe { (*vtbl).query_interface };
        let iid = IID_AMF_BUFFER;
        // SAFETY: queries `AMFBuffer` interface on `iface`.
        let status = unsafe { query(iface.as_ptr(), &raw const iid, &raw mut buf_ptr) };
        // SAFETY: `vtbl` is non-null for a live `AMFInterface`.
        let release = unsafe { (*vtbl).release };
        // SAFETY: releases the interface reference returned by `GetProperty`.
        let _refs = unsafe { release(iface.as_ptr()) };
        if status != AMF_OK {
            return Vec::new();
        }
        let Some(buffer) = NonNull::new(buf_ptr.cast::<AMFBuffer>()) else {
            return Vec::new();
        };
        let buffer = Buffer(buffer);
        buffer.as_slice().to_vec()
    }
}

impl Drop for Component {
    fn drop(&mut self) {
        // SAFETY: `self.ptr` is live and dropped once here.
        let vtbl = unsafe { (*self.ptr.as_ptr()).vtbl };
        if self.initialized {
            // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
            let terminate = unsafe { (*vtbl).terminate };
            // SAFETY: terminates the initialized component before releasing it.
            let _status = unsafe { terminate(self.ptr.as_ptr()) };
        }
        // SAFETY: `vtbl` is non-null for a live `AMFComponent`.
        let release = unsafe { (*vtbl).release };
        // SAFETY: releases our owned reference.
        let _refs = unsafe { release(self.ptr.as_ptr()) };
    }
}

/// Owned `AMFSurface`. Releases on drop.
pub(super) struct Surface(NonNull<AMFSurface>);

impl Surface {
    pub(super) fn set_pts(&self, pts_ticks: i64) {
        // SAFETY: `self.0` is a live `AMFSurface`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFSurface`.
        let set_pts = unsafe { (*vtbl).set_pts };
        // SAFETY: `AMFSurface` inherits `AMFData` at offset 0.
        unsafe { set_pts(self.0.as_ptr().cast::<AMFData>(), pts_ticks) };
    }

    pub(super) fn set_duration(&self, duration_ticks: i64) {
        // SAFETY: `self.0` is a live `AMFSurface`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFSurface`.
        let set_duration = unsafe { (*vtbl).set_duration };
        // SAFETY: `AMFSurface` inherits `AMFData` at offset 0.
        unsafe { set_duration(self.0.as_ptr().cast::<AMFData>(), duration_ticks) };
    }

    pub(super) fn set_property(
        &self,
        name: &'static [u16],
        value: AMFVariantStruct,
    ) -> Result<(), EncodeError> {
        debug_assert_eq!(
            name.last(),
            Some(&0),
            "AMF property name must be NUL-terminated"
        );
        // SAFETY: `self.0` is a live `AMFSurface`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFSurface`.
        let set_prop = unsafe { (*vtbl).set_property };
        // SAFETY: callers pass NUL-terminated static UTF-16 property constants
        // and an initialized `AMFVariantStruct`.
        let status = unsafe { set_prop(self.0.as_ptr().cast::<AMFData>(), name.as_ptr(), value) };
        check("AMFSurface::SetProperty", status)
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a live `AMFSurface`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFSurface`.
        let release = unsafe { (*vtbl).release };
        // SAFETY: releases our owned reference.
        let _refs = unsafe { release(self.0.as_ptr().cast::<AMFData>()) };
    }
}

/// Owned `AMFData`. Releases on drop.
pub(super) struct Data(NonNull<AMFData>);

impl Data {
    pub(super) fn get_property(
        &self,
        name: &'static [u16],
    ) -> Result<AMFVariantStruct, EncodeError> {
        debug_assert_eq!(
            name.last(),
            Some(&0),
            "AMF property name must be NUL-terminated"
        );
        let mut value = AMFVariantStruct::empty();
        // SAFETY: `self.0` is a live `AMFData`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFData`.
        let get_prop = unsafe { (*vtbl).get_property };
        // SAFETY: callers pass NUL-terminated static UTF-16 property constants
        // and a writable `AMFVariantStruct`.
        let status = unsafe { get_prop(self.0.as_ptr(), name.as_ptr(), &raw mut value) };
        check("AMFData::GetProperty", status)?;
        Ok(value)
    }

    pub(super) fn to_buffer(&self) -> Result<Buffer, EncodeError> {
        let mut raw: *mut c_void = null_mut();
        // SAFETY: `self.0` is a live `AMFData`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFData`.
        let query = unsafe { (*vtbl).query_interface };
        let iid = IID_AMF_BUFFER;
        // SAFETY: queries `AMFBuffer` on this output packet.
        let status = unsafe { query(self.0.as_ptr(), &raw const iid, &raw mut raw) };
        check("AMFData::QueryInterface(AMFBuffer)", status)?;
        let ptr = NonNull::new(raw.cast::<AMFBuffer>()).ok_or(EncodeError::NullOutput {
            call: "AMFData::QueryInterface(AMFBuffer)",
            what: "AMFBuffer",
        })?;
        Ok(Buffer(ptr))
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a live `AMFData`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFData`.
        let release = unsafe { (*vtbl).release };
        // SAFETY: releases our owned reference.
        let _refs = unsafe { release(self.0.as_ptr()) };
    }
}

/// Owned `AMFBuffer`. Releases on drop.
pub(super) struct Buffer(NonNull<AMFBuffer>);

impl Buffer {
    pub(super) fn as_slice(&self) -> &[u8] {
        // SAFETY: `self.0` is a live `AMFBuffer`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFBuffer`.
        let get_size = unsafe { (*vtbl).get_size };
        // SAFETY: returns the buffer's valid byte length.
        let len = unsafe { get_size(self.0.as_ptr()) };
        if len == 0 {
            return &[];
        }
        // SAFETY: `vtbl` is non-null for a live `AMFBuffer`.
        let get_native = unsafe { (*vtbl).get_native };
        // SAFETY: returns the host-readable pointer to the encoded bitstream.
        let ptr = unsafe { get_native(self.0.as_ptr()) }.cast::<u8>();
        if ptr.is_null() {
            return &[];
        }
        // SAFETY: `ptr` points to `len` initialized bytes owned by `self`
        // for as long as the returned slice borrows `self`.
        unsafe { core::slice::from_raw_parts(ptr, len) }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a live `AMFBuffer`.
        let vtbl = unsafe { (*self.0.as_ptr()).vtbl };
        // SAFETY: `vtbl` is non-null for a live `AMFBuffer`.
        let release = unsafe { (*vtbl).release };
        // SAFETY: releases our owned reference.
        let _refs = unsafe { release(self.0.as_ptr()) };
    }
}
