//! The `VideoToolbox` hardware H.264 encoder for macOS.
//!
//! Encodes `CVPixelBuffer` frames (NV12 from `ScreenCaptureKit`, zero-copy)
//! directly on the hardware H.264 encoder, converting the length-prefixed AVCC
//! output into Annex B in a single reusable buffer so steady-state encoding
//! never allocates.

mod avcc;

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use blink_ring::media::{PacketMeta, StreamKind, Timestamp, VideoFormat};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
    kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks,
};
use objc2_core_media::{
    CMFormatDescription, CMSampleBuffer, CMTime,
    CMVideoFormatDescriptionGetH264ParameterSetAtIndex, kCMVideoCodecType_H264,
};
use objc2_core_video::{
    CVImageBuffer, CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetWidth,
    kCVImageBufferPixelAspectRatioHorizontalSpacingKey,
    kCVImageBufferPixelAspectRatioVerticalSpacingKey,
};
use objc2_video_toolbox::{
    VTCompressionSession, VTEncodeInfoFlags, VTSessionSetProperty,
    kVTCompressionPropertyKey_AllowFrameReordering, kVTCompressionPropertyKey_AverageBitRate,
    kVTCompressionPropertyKey_DataRateLimits,
    kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
    kVTCompressionPropertyKey_PixelAspectRatio, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_RealTime, kVTEncodeFrameOptionKey_ForceKeyFrame,
    kVTProfileLevel_H264_High_AutoLevel,
    kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder,
    kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
};

use self::avcc::append_avcc_as_annexb;
use crate::config::bitrate_bps;
use crate::idr::IdrScheduler;
use crate::{EncodeError, EncoderConfig};

/// Kept identical to the Windows encoder so `blink-app` can assert the pool
/// size contract uniformly.
pub const MAX_REGISTERED_TEXTURES: usize = 2;

/// Initial capacity of the reused Annex B output buffer.
const MIN_OUTPUT_CAPACITY: usize = 256 * 1024;

/// `kVTCompressionPropertyKey_AverageBitRate` / `CMTime` timescale matching
/// `blink_ring::media::Timestamp` (100 ns ticks = 10 MHz).
const TIMESCALE: i32 = 10_000_000;

/// One encoded access unit, borrowed from the encoder until the next call.
#[derive(Debug, Clone, Copy)]
pub struct EncodedFrame<'a> {
    /// Ring metadata: video, presentation timestamp, keyframe flag, and
    /// nominal one-frame duration.
    pub meta: PacketMeta,
    /// The access unit in Annex B form (start codes included). IDR frames
    /// carry SPS and PPS in-band.
    pub data: &'a [u8],
}

/// Heap-allocated sink passed to `VideoToolbox`'s output callback so its
/// address stays stable even if [`Encoder`] moves.
struct OutputSlot {
    annexb: Vec<u8>,
    scratch_avcc: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    keyframe: bool,
    status: i32,
    received: bool,
}

impl OutputSlot {
    fn new(capacity: usize) -> Self {
        Self {
            annexb: Vec::with_capacity(capacity),
            scratch_avcc: Vec::with_capacity(capacity),
            sps: Vec::new(),
            pps: Vec::new(),
            keyframe: false,
            status: 0,
            received: false,
        }
    }

    fn reset(&mut self) {
        self.annexb.clear();
        self.scratch_avcc.clear();
        self.keyframe = false;
        self.status = 0;
        self.received = false;
    }
}

/// `kVTCouldNotFindVideoEncoderErr` — no hardware H.264 encoder exists.
const VT_ERR_ENCODER_NOT_FOUND: i32 = -12908;

/// Hardware H.264 encoder backed by `VideoToolbox`.
pub struct Encoder {
    session: CFRetained<VTCompressionSession>,
    /// Owned via `Box::into_raw` so the pointer passed to `VideoToolbox` stays
    /// valid without being invalidated by moving `Encoder`. Reclaimed in `Drop`
    /// only after `VTCompressionSessionInvalidate` completes.
    output: *mut OutputSlot,
    /// Cached `{ kVTEncodeFrameOptionKey_ForceKeyFrame: true }` dictionary so
    /// forced IDRs never allocate.
    force_keyframe_props: CFRetained<CFDictionary>,
    config: EncoderConfig,
    video_format: VideoFormat,
    idr: IdrScheduler,
    frame_duration: Timestamp,
}

impl Encoder {
    /// Creates a new hardware H.264 `VideoToolbox` session.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::NoHardwareEncoder`] if no hardware H.264 encoder
    /// is available, [`EncodeError::Config`] for invalid parameters, or
    /// [`EncodeError::VideoToolbox`] if session setup fails.
    pub fn new(config: EncoderConfig) -> Result<Self, EncodeError> {
        config.validate()?;
        let bitrate = bitrate_bps(config.bitrate_kbps)?;
        let sample_aspect = config.sample_aspect()?;
        let capacity = usize::try_from(bitrate / 8)
            .unwrap_or(MIN_OUTPUT_CAPACITY)
            .max(MIN_OUTPUT_CAPACITY);
        let output = Box::into_raw(Box::new(OutputSlot::new(capacity)));
        let refcon: *mut c_void = output.cast();

        let session = match create_session(config.width, config.height, refcon) {
            Ok(session) => session,
            Err(error) => {
                // SAFETY: session creation failed so no callback holds `output`.
                unsafe {
                    drop(Box::from_raw(output));
                }
                return Err(error);
            }
        };
        if let Err(error) = configure_session(&session, bitrate, sample_aspect) {
            // SAFETY: invalidate stops any callbacks before reclaiming `output`.
            unsafe {
                session.invalidate();
            }
            // SAFETY: session is invalidated; `output` is owned exclusively here.
            unsafe {
                drop(Box::from_raw(output));
            }
            return Err(error);
        }
        let force_keyframe_props = match force_keyframe_dict() {
            Ok(dict) => dict,
            Err(error) => {
                // SAFETY: invalidate stops any callbacks before reclaiming `output`.
                unsafe {
                    session.invalidate();
                }
                // SAFETY: session is invalidated; `output` is owned exclusively here.
                unsafe {
                    drop(Box::from_raw(output));
                }
                return Err(error);
            }
        };

        let video_format = VideoFormat {
            width: config.width,
            height: config.height,
            fps: config.fps,
            sps: Vec::new(),
            pps: Vec::new(),
            sample_aspect,
        };
        let frame_duration = config.frame_duration();
        tracing::info!(
            width = config.width,
            height = config.height,
            fps = config.fps,
            bitrate_kbps = config.bitrate_kbps,
            ?sample_aspect,
            "VideoToolbox hardware H.264 encoder started"
        );
        Ok(Self {
            session,
            output,
            force_keyframe_props,
            config,
            video_format,
            idr: IdrScheduler::new(frame_duration),
            frame_duration,
        })
    }

    /// The active encoder configuration.
    #[must_use]
    pub const fn config(&self) -> &EncoderConfig {
        &self.config
    }

    /// The stream format (updated once SPS/PPS arrive on the first IDR).
    #[must_use]
    pub const fn video_format(&self) -> &VideoFormat {
        &self.video_format
    }

    /// Whether an IDR frame is due at `pts`.
    #[must_use]
    pub fn idr_due(&self, pts: Timestamp) -> bool {
        self.idr.due(pts)
    }

    /// Forces the next encoded frame to be an IDR.
    pub const fn request_idr(&mut self) {
        self.idr.request();
    }

    /// Reconfigures the encoder for a new frame size. Returns `true` when the
    /// session was rebuilt.
    ///
    /// # Errors
    ///
    /// Any error from [`Self::new`].
    pub fn reconfigure(&mut self, width: u32, height: u32) -> Result<bool, EncodeError> {
        if self.config.width == width && self.config.height == height {
            return Ok(false);
        }
        let mut next = self.config;
        next.width = width;
        next.height = height;
        next.max_width = next.max_width.max(width);
        next.max_height = next.max_height.max(height);
        *self = Self::new(next)?;
        Ok(true)
    }

    /// No-op on macOS: `CVPixelBuffer`s are reference-counted per frame rather
    /// than registered in a fixed encoder slot table.
    pub const fn release_textures(&mut self) {}

    /// Encodes one `CVPixelBuffer` and returns both the encoded frame and the
    /// active [`VideoFormat`] (with SPS/PPS populated once the first IDR is
    /// produced) so callers can install the format and push the IDR atomically.
    ///
    /// # Errors
    ///
    /// Any error from [`Self::encode`].
    pub fn encode_with_format(
        &mut self,
        buffer: &CVPixelBuffer,
        pts: Timestamp,
    ) -> Result<(EncodedFrame<'_>, &VideoFormat), EncodeError> {
        let meta = self.encode(buffer, pts)?.meta;
        // SAFETY: `self.encode` returned after `complete_frames`, so no
        // callback can access `self.output` while the returned slice lives.
        let data = unsafe { (*self.output).annexb.as_slice() };
        Ok((EncodedFrame { meta, data }, &self.video_format))
    }

    /// Encodes one `CVPixelBuffer` synchronously on the hardware encoder.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::NegativeTimestamp`] for negative PTS,
    /// [`EncodeError::TextureSizeMismatch`] if the pixel buffer size differs
    /// from the session size, or [`EncodeError::VideoToolbox`] if encoding
    /// fails.
    pub fn encode(
        &mut self,
        buffer: &CVPixelBuffer,
        pts: Timestamp,
    ) -> Result<EncodedFrame<'_>, EncodeError> {
        if pts.ticks() < 0 {
            return Err(EncodeError::NegativeTimestamp(pts.ticks()));
        }
        let buf_width = u32::try_from(CVPixelBufferGetWidth(buffer)).unwrap_or(0);
        let buf_height = u32::try_from(CVPixelBufferGetHeight(buffer)).unwrap_or(0);
        if buf_width != self.config.width || buf_height != self.config.height {
            return Err(EncodeError::TextureSizeMismatch {
                texture_width: buf_width,
                texture_height: buf_height,
                width: self.config.width,
                height: self.config.height,
            });
        }

        let force_idr = self.idr.due(pts);
        // SAFETY: no encode callback is in flight before `encode_frame`.
        unsafe { (*self.output).reset() };

        let frame_props = force_idr.then_some(self.force_keyframe_props.as_ref());
        let cm_pts = CMTime {
            value: pts.ticks(),
            timescale: TIMESCALE,
            flags: objc2_core_media::CMTimeFlags::Valid,
            epoch: 0,
        };
        let cm_duration = CMTime {
            value: self.frame_duration.ticks(),
            timescale: TIMESCALE,
            flags: objc2_core_media::CMTimeFlags::Valid,
            epoch: 0,
        };
        let image_buffer: &CVImageBuffer = buffer;
        let mut info_flags = VTEncodeInfoFlags(0);
        // SAFETY: `session`, `image_buffer`, and optional `frame_props` are
        // valid CoreFoundation objects for the duration of the call.
        let status = unsafe {
            self.session.encode_frame(
                image_buffer,
                cm_pts,
                cm_duration,
                frame_props,
                ptr::null_mut(),
                &raw mut info_flags,
            )
        };
        if status != 0 {
            return Err(EncodeError::VideoToolbox {
                call: "VTCompressionSessionEncodeFrame",
                status,
            });
        }

        // Complete the single frame synchronously so capture/encode stays
        // deterministic and matches NVENC's synchronous contract.
        let invalid = CMTime {
            value: 0,
            timescale: 0,
            flags: objc2_core_media::CMTimeFlags(0),
            epoch: 0,
        };
        // SAFETY: `session` is valid and `invalid` requests flushing all
        // pending frames synchronously.
        let complete = unsafe { self.session.complete_frames(invalid) };
        if complete != 0 {
            return Err(EncodeError::VideoToolbox {
                call: "VTCompressionSessionCompleteFrames",
                status: complete,
            });
        }
        // SAFETY: `complete_frames` returned, so no callback can access
        // `self.output` until the next `encode_frame`.
        let slot = unsafe { &*self.output };
        if !slot.received {
            return Err(EncodeError::NullOutput {
                call: "VTCompressionSessionEncodeFrame",
                what: "encoded sample buffer",
            });
        }
        if slot.status != 0 {
            return Err(EncodeError::VideoToolbox {
                call: "VideoToolbox output callback",
                status: slot.status,
            });
        }
        self.idr.observe(pts, slot.keyframe);
        if slot.keyframe && !slot.sps.is_empty() && !slot.pps.is_empty() {
            self.video_format.sps.clone_from(&slot.sps);
            self.video_format.pps.clone_from(&slot.pps);
        }
        Ok(EncodedFrame {
            meta: PacketMeta {
                kind: StreamKind::Video,
                pts,
                duration: self.frame_duration,
                keyframe: slot.keyframe,
            },
            data: &slot.annexb,
        })
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: invalidating the session stops callbacks before `output` is
        // reclaimed.
        unsafe {
            self.session.invalidate();
        }
        // SAFETY: session is invalidated, so `self.output` is uniquely owned
        // and no callback can dereference it again.
        unsafe {
            drop(Box::from_raw(self.output));
        }
    }
}

fn create_session(
    width: u32,
    height: u32,
    refcon: *mut c_void,
) -> Result<CFRetained<VTCompressionSession>, EncodeError> {
    let spec_keys: [*const c_void; 2] = [
        // SAFETY: static CFString constant.
        ptr::from_ref(unsafe {
            kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder
        })
        .cast(),
        // SAFETY: static CFString constant.
        ptr::from_ref(unsafe {
            kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder
        })
        .cast(),
    ];
    let true_val = CFBoolean::new(true);
    let spec_values: [*const c_void; 2] = [
        ptr::from_ref(true_val).cast(),
        ptr::from_ref(true_val).cast(),
    ];
    // SAFETY: both pointer arrays have length 2 and contain valid CF objects.
    let spec = unsafe {
        CFDictionary::new(
            None,
            spec_keys.as_ptr().cast_mut(),
            spec_values.as_ptr().cast_mut(),
            2,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    };
    let mut session_out: *mut VTCompressionSession = ptr::null_mut();
    let width_i32 = i32::try_from(width).map_err(|_| EncodeError::Invariant("width overflow"))?;
    let height_i32 =
        i32::try_from(height).map_err(|_| EncodeError::Invariant("height overflow"))?;
    // SAFETY: creates a compression session whose callback pointer stays valid
    // until `VTCompressionSessionInvalidate` runs in `Drop`.
    let status = unsafe {
        VTCompressionSession::create(
            None,
            width_i32,
            height_i32,
            kCMVideoCodecType_H264,
            spec.as_deref(),
            None,
            None,
            Some(output_callback),
            refcon,
            NonNull::from(&mut session_out),
        )
    };
    if status != 0 {
        return Err(if status == VT_ERR_ENCODER_NOT_FOUND {
            EncodeError::NoHardwareEncoder(status)
        } else {
            EncodeError::VideoToolbox {
                call: "VTCompressionSessionCreate",
                status,
            }
        });
    }
    let ptr = NonNull::new(session_out).ok_or(EncodeError::NullOutput {
        call: "VTCompressionSessionCreate",
        what: "compression session",
    })?;
    // SAFETY: `VTCompressionSessionCreate` follows the Create Rule (+1 retain).
    Ok(unsafe { CFRetained::from_raw(ptr) })
}

fn configure_session(
    session: &VTCompressionSession,
    bitrate_bps: u32,
    sample_aspect: Option<(u32, u32)>,
) -> Result<(), EncodeError> {
    let real_time = CFBoolean::new(true);
    set_property(
        session,
        // SAFETY: static CFString constant.
        unsafe { kVTCompressionPropertyKey_RealTime },
        Some(real_time.as_ref()),
        "RealTime",
    )?;
    let allow_reordering = CFBoolean::new(false);
    set_property(
        session,
        // SAFETY: static CFString constant.
        unsafe { kVTCompressionPropertyKey_AllowFrameReordering },
        Some(allow_reordering.as_ref()),
        "AllowFrameReordering",
    )?;
    set_property(
        session,
        // SAFETY: static CFString constant.
        unsafe { kVTCompressionPropertyKey_ProfileLevel },
        // SAFETY: static CFString constant.
        Some(unsafe { kVTProfileLevel_H264_High_AutoLevel }.as_ref()),
        "ProfileLevel",
    )?;
    let bitrate_i64 = i64::from(bitrate_bps);
    let bitrate_num = CFNumber::new_i64(bitrate_i64);
    set_property(
        session,
        // SAFETY: static CFString constant.
        unsafe { kVTCompressionPropertyKey_AverageBitRate },
        Some(bitrate_num.as_ref()),
        "AverageBitRate",
    )?;
    let max_bytes_per_sec = f64::from(bitrate_bps) / 8.0 * 1.5;
    let limit_bytes = CFNumber::new_f64(max_bytes_per_sec);
    let limit_window = CFNumber::new_f64(1.0);
    let limits_ptrs: [*const c_void; 2] = [
        CFRetained::as_ptr(&limit_bytes).as_ptr().cast(),
        CFRetained::as_ptr(&limit_window).as_ptr().cast(),
    ];
    // SAFETY: both pointers reference live `CFNumber` objects for the call.
    let limits = unsafe {
        CFArray::new(
            None,
            limits_ptrs.as_ptr().cast_mut(),
            2,
            &raw const objc2_core_foundation::kCFTypeArrayCallBacks,
        )
    };
    set_property(
        session,
        // SAFETY: static CFString constant.
        unsafe { kVTCompressionPropertyKey_DataRateLimits },
        limits.as_deref().map(AsRef::as_ref),
        "DataRateLimits",
    )?;
    let gop_secs = CFNumber::new_f64(1.0);
    set_property(
        session,
        // SAFETY: static CFString constant.
        unsafe { kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration },
        Some(gop_secs.as_ref()),
        "MaxKeyFrameIntervalDuration",
    )?;
    if let Some((sar_h, sar_v)) = sample_aspect {
        let h_num = CFNumber::new_i64(i64::from(sar_h));
        let v_num = CFNumber::new_i64(i64::from(sar_v));
        let keys: [*const c_void; 2] = [
            // SAFETY: static CFString constant.
            ptr::from_ref(unsafe { kCVImageBufferPixelAspectRatioHorizontalSpacingKey }).cast(),
            // SAFETY: static CFString constant.
            ptr::from_ref(unsafe { kCVImageBufferPixelAspectRatioVerticalSpacingKey }).cast(),
        ];
        let values: [*const c_void; 2] = [
            CFRetained::as_ptr(&h_num).as_ptr().cast(),
            CFRetained::as_ptr(&v_num).as_ptr().cast(),
        ];
        // SAFETY: both pointer arrays have length 2 and contain valid CF objects.
        let par = unsafe {
            CFDictionary::new(
                None,
                keys.as_ptr().cast_mut(),
                values.as_ptr().cast_mut(),
                2,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        };
        set_property(
            session,
            // SAFETY: static CFString constant.
            unsafe { kVTCompressionPropertyKey_PixelAspectRatio },
            par.as_deref().map(AsRef::as_ref),
            "PixelAspectRatio",
        )?;
    }
    // SAFETY: `session` is fully configured and ready to encode.
    let status = unsafe { session.prepare_to_encode_frames() };
    if status != 0 {
        return Err(EncodeError::VideoToolbox {
            call: "VTCompressionSessionPrepareToEncodeFrames",
            status,
        });
    }
    Ok(())
}

fn set_property(
    session: &VTCompressionSession,
    key: &CFString,
    value: Option<&CFType>,
    call: &'static str,
) -> Result<(), EncodeError> {
    // SAFETY: `session`, `key`, and optional `value` are valid CF objects.
    let status = unsafe { VTSessionSetProperty(session, key, value) };
    if status == 0 {
        Ok(())
    } else {
        Err(EncodeError::VideoToolbox { call, status })
    }
}

fn force_keyframe_dict() -> Result<CFRetained<CFDictionary>, EncodeError> {
    let key: *const c_void =
        // SAFETY: static CFString constant.
        ptr::from_ref(unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame }).cast();
    let val = CFBoolean::new(true);
    let val_ptr: *const c_void = ptr::from_ref(val).cast();
    // SAFETY: both pointer arrays have length 1 and contain valid CF objects.
    unsafe {
        CFDictionary::new(
            None,
            ptr::from_ref(&key).cast_mut(),
            ptr::from_ref(&val_ptr).cast_mut(),
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    }
    .ok_or(EncodeError::NullOutput {
        call: "CFDictionaryCreate",
        what: "force-keyframe dictionary",
    })
}

unsafe extern "C-unwind" fn output_callback(
    output_callback_ref_con: *mut c_void,
    _source_frame_ref_con: *mut c_void,
    status: i32,
    _info_flags: VTEncodeInfoFlags,
    sample_buffer: *mut CMSampleBuffer,
) {
    // SAFETY: `output_callback_ref_con` points to the heap-allocated
    // `OutputSlot` owned by `Encoder`, which stays alive until
    // `VTCompressionSessionInvalidate` completes in `Drop`.
    let Some(slot) = (unsafe { output_callback_ref_con.cast::<OutputSlot>().as_mut() }) else {
        return;
    };
    slot.received = true;
    slot.status = status;
    if status != 0 {
        return;
    }
    // SAFETY: `VideoToolbox` supplies a valid `CMSampleBuffer` pointer when
    // `status == 0` (or null, handled here).
    let Some(sample) = (unsafe { sample_buffer.as_ref() }) else {
        slot.status = -1;
        return;
    };
    let keyframe = is_keyframe(sample);
    slot.keyframe = keyframe;
    // SAFETY: `sample` is valid for the duration of the callback.
    if keyframe && let Some(format_desc) = unsafe { sample.format_description() } {
        read_parameter_sets(&format_desc, &mut slot.sps, &mut slot.pps);
    }
    // SAFETY: `sample` is valid for the duration of the callback.
    let Some(block) = (unsafe { sample.data_buffer() }) else {
        slot.status = -1;
        return;
    };
    // SAFETY: `block` is retained for the duration of this scope.
    let data_len = unsafe { block.data_length() };
    slot.scratch_avcc.resize(data_len, 0);
    // SAFETY: `scratch_avcc` was just resized to `data_len` bytes, so the
    // destination pointer is valid for `data_len` writable bytes.
    let copied = unsafe {
        block.copy_data_bytes(
            0,
            data_len,
            NonNull::new(slot.scratch_avcc.as_mut_ptr().cast()).unwrap_or_else(NonNull::dangling),
        )
    };
    if copied != 0 {
        slot.status = copied;
        return;
    }
    let ok = append_avcc_as_annexb(
        &mut slot.annexb,
        &slot.scratch_avcc,
        (!slot.sps.is_empty()).then_some(slot.sps.as_slice()),
        (!slot.pps.is_empty()).then_some(slot.pps.as_slice()),
        keyframe,
    );
    if !ok {
        slot.status = -1;
    }
}

fn is_keyframe(sample: &CMSampleBuffer) -> bool {
    // SAFETY: `sample` is a valid `CMSampleBuffer` reference.
    let Some(attachments) = (unsafe { sample.sample_attachments_array(false) }) else {
        return false;
    };
    if attachments.is_empty() {
        return false;
    }
    // SAFETY: index 0 is in bounds because `attachments` is non-empty.
    let dict_ptr = unsafe { attachments.value_at_index(0) }.cast::<CFDictionary>();
    // SAFETY: CoreMedia guarantees sample attachment array elements are
    // `CFDictionary` instances when non-null.
    let Some(dict) = (unsafe { dict_ptr.as_ref() }) else {
        return false;
    };
    // SAFETY: static CFString constant.
    let key: *const c_void =
        ptr::from_ref(unsafe { objc2_core_media::kCMSampleAttachmentKey_NotSync }).cast();
    let mut not_sync_ptr: *const c_void = ptr::null();
    // SAFETY: `dict` is valid, `key` is a static CFString, and `not_sync_ptr`
    // is writable.
    let present = unsafe { dict.value_if_present(key, &raw mut not_sync_ptr) };
    if !present || not_sync_ptr.is_null() {
        return true;
    }
    // SAFETY: CoreMedia defines `kCMSampleAttachmentKey_NotSync` values as
    // `CFBoolean`.
    let not_sync = unsafe { not_sync_ptr.cast::<CFBoolean>().as_ref() };
    not_sync.is_none_or(|b| !b.value())
}

fn read_parameter_sets(desc: &CMFormatDescription, sps: &mut Vec<u8>, pps: &mut Vec<u8>) {
    read_single_ps(desc, 0, sps);
    read_single_ps(desc, 1, pps);
}

fn read_single_ps(desc: &CMFormatDescription, index: usize, out: &mut Vec<u8>) {
    let mut ptr: *const u8 = ptr::null();
    let mut size: usize = 0;
    // SAFETY: `desc` is valid and `ptr`/`size` are writable out-parameters.
    let status = unsafe {
        CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            desc,
            index,
            &raw mut ptr,
            &raw mut size,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    if status != 0 || ptr.is_null() || size == 0 {
        return;
    }
    out.clear();
    // SAFETY: CoreMedia returned a valid buffer of `size` bytes borrowed from
    // `desc`, which stays alive for this call.
    let slice = unsafe { std::slice::from_raw_parts(ptr, size) };
    out.extend_from_slice(slice);
}
