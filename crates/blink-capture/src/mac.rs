//! Zero-copy `ScreenCaptureKit` display capture for macOS.
//!
//! Configures an `SCStream` for the primary display outputting NV12
//! (`kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange`) `IOSurface`-backed
//! `CVPixelBuffer`s directly to `VideoToolbox`. No CPU readback and no color
//! conversion pass.

use std::ffi::c_void;
use std::num::NonZeroU32;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

use blink_ring::media::Timestamp;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained};
use objc2_core_graphics::{
    CGDisplayCopyDisplayMode, CGDisplayMode, CGMainDisplayID, CGPreflightScreenCaptureAccess,
    CGRequestScreenCaptureAccess,
};
use objc2_core_media::{CMSampleBuffer, CMTime, CMTimeFlags};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetWidth,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCFrameStatus, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType,
};

use crate::CaptureError;

/// Number of capture slots expected by `blink-encode`.
pub const TEXTURE_POOL_SIZE: usize = 1;

/// Metadata about the active GPU/display adapter.
#[derive(Debug, Clone)]
pub struct AdapterInfo {
    /// Human-readable description.
    pub description: String,
    /// Always `true` on macOS (hardware `VideoToolbox` check happens in `blink-encode`).
    pub hardware_encode: bool,
}

impl AdapterInfo {
    /// Kept for parity with the Windows capture API.
    #[must_use]
    pub const fn is_nvidia(&self) -> bool {
        self.hardware_encode
    }
}

/// Primary display handle obtained from macOS.
#[derive(Debug, Clone)]
pub struct CaptureDevice {
    /// Adapter summary.
    pub adapter: AdapterInfo,
    /// Primary `CGDirectDisplayID`.
    pub primary_output: u32,
}

/// Checks Screen Recording permission and locates the primary display.
///
/// # Errors
///
/// Returns [`CaptureError::PermissionDenied`] if Screen Recording permission
/// is not granted, or [`CaptureError::NoPrimaryDisplay`] if the main display
/// ID is invalid.
pub fn create_device() -> Result<CaptureDevice, CaptureError> {
    if !CGPreflightScreenCaptureAccess() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static REQUESTED: AtomicBool = AtomicBool::new(false);
        if !REQUESTED.swap(true, Ordering::Relaxed) {
            let _requested = CGRequestScreenCaptureAccess();
        }
        return Err(CaptureError::PermissionDenied);
    }
    let display_id = CGMainDisplayID();
    if display_id == 0 {
        return Err(CaptureError::NoPrimaryDisplay);
    }
    Ok(CaptureDevice {
        adapter: AdapterInfo {
            description: "Apple VideoToolbox".to_owned(),
            hardware_encode: true,
        },
        primary_output: display_id,
    })
}

/// A captured NV12 frame backed by a retained `CVPixelBuffer` (zero copy).
pub struct CapturedFrame {
    buffer: CFRetained<CVPixelBuffer>,
    timestamp: Timestamp,
    width: u32,
    height: u32,
}

impl CapturedFrame {
    /// Capture timestamp on the shared monotonic host clock (100 ns ticks).
    #[must_use]
    pub const fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    /// The underlying zero-copy `CVPixelBuffer` for `VideoToolbox`.
    #[must_use]
    pub fn texture(&self) -> &CVPixelBuffer {
        &self.buffer
    }

    /// Frame width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Frame height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }
}

/// Events produced by [`DesktopDuplicator::next_frame`].
pub enum CaptureEvent {
    /// Capture resolution changed (first frame or display mode change).
    ModeChanged {
        /// New width in pixels.
        width: u32,
        /// New height in pixels.
        height: u32,
    },
    /// A new frame arrived.
    Frame(CapturedFrame),
    /// Screen content did not change before the deadline.
    Unchanged {
        /// Timestamp of the check.
        timestamp: Timestamp,
    },
    /// No frame arrived within the caller's poll timeout.
    Timeout,
}

struct DelegateIvars {
    sender: SyncSender<CapturedFrame>,
    stopped: Arc<AtomicBool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "BlinkScreenCaptureOutput"]
    #[ivars = DelegateIvars]
    struct OutputDelegate;

    unsafe impl NSObjectProtocol for OutputDelegate {}

    unsafe impl SCStreamDelegate for OutputDelegate {
        #[unsafe(method(stream:didStopWithError:))]
        fn stream_did_stop_with_error(&self, _stream: &SCStream, error: &NSError) {
            tracing::warn!(error = %error.localizedDescription(), "ScreenCaptureKit stream stopped");
            self.ivars().stopped.store(true, Ordering::Release);
        }
    }

    unsafe impl SCStreamOutput for OutputDelegate {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn stream_did_output_sample_buffer_of_type(
            &self,
            _stream: &SCStream,
            sample_buffer: &CMSampleBuffer,
            output_type: SCStreamOutputType,
        ) {
            if output_type != SCStreamOutputType::Screen {
                return;
            }
            if !is_complete_frame(sample_buffer) {
                return;
            }
            // SAFETY: `sample_buffer` is a valid `CMSampleBuffer` reference
            // delivered by `ScreenCaptureKit`.
            let Some(image_buffer) = (unsafe { sample_buffer.image_buffer() }) else {
                return;
            };
            let buffer: CFRetained<CVPixelBuffer> = image_buffer;
            let width = u32::try_from(CVPixelBufferGetWidth(&buffer)).unwrap_or(0);
            let height = u32::try_from(CVPixelBufferGetHeight(&buffer)).unwrap_or(0);
            if width == 0 || height == 0 {
                return;
            }
            let timestamp = sample_pts(sample_buffer);
            let frame = CapturedFrame {
                buffer,
                timestamp,
                width,
                height,
            };
            // Never block the ScreenCaptureKit dispatch queue; drop the frame
            // if the encoder thread is temporarily behind.
            let _ = self.ivars().sender.try_send(frame);
        }
    }
);

impl OutputDelegate {
    fn new(sender: SyncSender<CapturedFrame>, stopped: Arc<AtomicBool>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateIvars { sender, stopped });
        // SAFETY: `NSObject`'s `init` initializes the superclass cleanly.
        unsafe { msg_send![super(this), init] }
    }
}

/// Converts a `CMSampleBuffer`'s presentation timestamp to 100 ns `Timestamp`
/// ticks on the shared host clock, falling back to `qpc_now` only if invalid.
fn sample_pts(sample: &CMSampleBuffer) -> Timestamp {
    // SAFETY: `sample` is a valid `CMSampleBuffer` reference.
    let pts = unsafe { sample.presentation_time_stamp() };
    if pts.flags.contains(CMTimeFlags::Valid) && pts.timescale > 0 {
        let ticks = i128::from(pts.value) * i128::from(Timestamp::TICKS_PER_SECOND)
            / i128::from(pts.timescale);
        if let Ok(ticks) = i64::try_from(ticks) {
            return Timestamp::from_ticks(ticks);
        }
    }
    blink_sys::qpc_now().unwrap_or(Timestamp::ZERO)
}

/// Returns the backing pixel dimensions of `display_id` (accounting for Retina
/// 2× scaling), falling back to `SCDisplay` points if unavailable.
fn display_pixel_size(display_id: u32, display: &SCDisplay) -> (usize, usize) {
    if let Some(mode) = CGDisplayCopyDisplayMode(display_id) {
        let pw = CGDisplayMode::pixel_width(Some(&mode));
        let ph = CGDisplayMode::pixel_height(Some(&mode));
        if pw > 0 && ph > 0 {
            return (pw, ph);
        }
    }
    // SAFETY: `display` is a valid `SCDisplay` reference.
    let w = usize::try_from(unsafe { display.width() }).unwrap_or(0);
    // SAFETY: `display` is a valid `SCDisplay` reference.
    let h = usize::try_from(unsafe { display.height() }).unwrap_or(0);
    (w, h)
}

/// Captures the primary display via `ScreenCaptureKit`.
pub struct DesktopDuplicator {
    stream: Retained<SCStream>,
    _delegate: Retained<OutputDelegate>,
    stopped: Arc<AtomicBool>,
    receiver: Receiver<CapturedFrame>,
    pending: Option<CapturedFrame>,
    current_size: Option<(u32, u32)>,
}

impl DesktopDuplicator {
    /// Starts capturing `display_id` at up to `fps` frames per second.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::ScreenCaptureKit`] or
    /// [`CaptureError::NoPrimaryDisplay`] if stream setup fails.
    pub fn new(display_id: u32, fps: NonZeroU32) -> Result<Self, CaptureError> {
        let display = fetch_display(display_id)?;
        let (width, height) = display_pixel_size(display_id, &display);

        let excluded: Retained<NSArray<objc2_screen_capture_kit::SCWindow>> = NSArray::new();
        // SAFETY: `display` and `excluded` are valid `ScreenCaptureKit` objects.
        let filter = unsafe {
            SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &excluded,
            )
        };

        // SAFETY: allocates and initializes a new `SCStreamConfiguration`.
        let config = unsafe { SCStreamConfiguration::new() };
        // SAFETY: sets capture width on a freshly created configuration.
        unsafe { config.setWidth(width) };
        // SAFETY: sets capture height on a freshly created configuration.
        unsafe { config.setHeight(height) };
        // SAFETY: sets pixel format to NV12 on the configuration.
        unsafe { config.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange) };
        // SAFETY: enables cursor rendering in captured frames.
        unsafe { config.setShowsCursor(true) };
        // SAFETY: sets bounded frame queue depth on the configuration.
        unsafe { config.setQueueDepth(3) };
        let frame_interval = CMTime {
            value: 1,
            timescale: i32::try_from(fps.get()).unwrap_or(60),
            flags: CMTimeFlags::Valid,
            epoch: 0,
        };
        // SAFETY: sets minimum frame interval corresponding to target FPS.
        unsafe { config.setMinimumFrameInterval(frame_interval) };

        let (sender, receiver) = mpsc::sync_channel(2);
        let stopped = Arc::new(AtomicBool::new(false));
        let delegate = OutputDelegate::new(sender, Arc::clone(&stopped));
        let queue = DispatchQueue::new("com.blink.capture", None);

        let delegate_proto = ProtocolObject::from_ref(&*delegate);
        // SAFETY: `filter`, `config`, and `delegate_proto` are valid and initialized.
        let stream = unsafe {
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &config,
                Some(delegate_proto),
            )
        };

        let output_obj = ProtocolObject::from_ref(&*delegate);
        // SAFETY: `output_obj` implements `SCStreamOutput` and `queue` is valid.
        unsafe {
            stream.addStreamOutput_type_sampleHandlerQueue_error(
                output_obj,
                SCStreamOutputType::Screen,
                Some(&queue),
            )
        }
        .map_err(|err| CaptureError::ScreenCaptureKit {
            context: "add stream output",
            message: err.localizedDescription().to_string(),
        })?;

        start_stream(&stream)?;

        tracing::info!(
            width,
            height,
            fps = fps.get(),
            "ScreenCaptureKit stream started"
        );
        Ok(Self {
            stream,
            _delegate: delegate,
            stopped,
            receiver,
            pending: None,
            current_size: None,
        })
    }

    /// Waits up to `timeout` for the next frame or mode change.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::ScreenCaptureKit`] if the stream stopped, or
    /// [`CaptureError::Clock`] if the system clock fails.
    pub fn next_frame(&mut self, timeout: Duration) -> Result<CaptureEvent, CaptureError> {
        if self.stopped.load(Ordering::Acquire) {
            return Err(CaptureError::ScreenCaptureKit {
                context: "receive frame",
                message: "ScreenCaptureKit stream stopped".to_owned(),
            });
        }
        let frame = if let Some(pending) = self.pending.take() {
            pending
        } else {
            match self.receiver.recv_timeout(timeout) {
                Ok(frame) => frame,
                Err(RecvTimeoutError::Timeout) => {
                    if self.stopped.load(Ordering::Acquire) {
                        return Err(CaptureError::ScreenCaptureKit {
                            context: "receive frame",
                            message: "ScreenCaptureKit stream stopped".to_owned(),
                        });
                    }
                    return Ok(CaptureEvent::Timeout);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(CaptureError::ScreenCaptureKit {
                        context: "receive frame",
                        message: "ScreenCaptureKit stream closed".to_owned(),
                    });
                }
            }
        };
        let size = (frame.width, frame.height);
        if self.current_size != Some(size) {
            self.current_size = Some(size);
            self.pending = Some(frame);
            return Ok(CaptureEvent::ModeChanged {
                width: size.0,
                height: size.1,
            });
        }
        Ok(CaptureEvent::Frame(frame))
    }
}

impl Drop for DesktopDuplicator {
    fn drop(&mut self) {
        let (tx, rx) = mpsc::channel::<()>();
        let handler = RcBlock::new(move |_err: *mut NSError| {
            let _ = tx.send(());
        });
        // SAFETY: `self.stream` is valid and `handler` stops delivery cleanly.
        unsafe {
            self.stream.stopCaptureWithCompletionHandler(Some(&handler));
        }
        let _ = rx.recv_timeout(Duration::from_secs(2));
    }
}

fn fetch_display(display_id: u32) -> Result<Retained<SCDisplay>, CaptureError> {
    let (tx, rx) = mpsc::sync_channel::<Result<Retained<SCDisplay>, CaptureError>>(1);
    let block = RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
        // SAFETY: `err` is either null or a valid `NSError` for this callback.
        if let Some(error) = unsafe { err.as_ref() } {
            let _ = tx.send(Err(CaptureError::ScreenCaptureKit {
                context: "get shareable content",
                message: error.localizedDescription().to_string(),
            }));
            return;
        }
        // SAFETY: `content` is valid when `err` is null (checked for null).
        let Some(content) = (unsafe { content.as_ref() }) else {
            let _ = tx.send(Err(CaptureError::NoPrimaryDisplay));
            return;
        };
        // SAFETY: `content` is a valid `SCShareableContent` reference.
        let displays = unsafe { content.displays() };
        let mut found = None;
        for display in displays {
            // SAFETY: `display` is a valid `SCDisplay` reference.
            if unsafe { display.displayID() } == display_id {
                found = Some(display);
                break;
            }
        }
        let result = found.ok_or(CaptureError::NoPrimaryDisplay);
        let _ = tx.send(result);
    });
    // SAFETY: invokes the `ScreenCaptureKit` completion callback asynchronously.
    unsafe {
        SCShareableContent::getShareableContentWithCompletionHandler(&block);
    }
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| CaptureError::ScreenCaptureKit {
            context: "get shareable content",
            message: "timed out waiting for ScreenCaptureKit".to_owned(),
        })?
}

fn start_stream(stream: &SCStream) -> Result<(), CaptureError> {
    let (tx, rx) = mpsc::sync_channel::<Result<(), CaptureError>>(1);
    let handler = RcBlock::new(move |err: *mut NSError| {
        // SAFETY: `err` is either null or a valid `NSError` for this callback.
        if let Some(error) = unsafe { err.as_ref() } {
            let _ = tx.send(Err(CaptureError::ScreenCaptureKit {
                context: "start capture",
                message: error.localizedDescription().to_string(),
            }));
        } else {
            let _ = tx.send(Ok(()));
        }
    });
    // SAFETY: `stream` is valid and `handler` reports completion.
    unsafe {
        stream.startCaptureWithCompletionHandler(Some(&handler));
    }
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| CaptureError::ScreenCaptureKit {
            context: "start capture",
            message: "timed out waiting for SCStream start".to_owned(),
        })?
}

fn is_complete_frame(sample: &CMSampleBuffer) -> bool {
    // SAFETY: `sample` is a valid `CMSampleBuffer` reference.
    let Some(attachments) = (unsafe { sample.sample_attachments_array(false) }) else {
        return false;
    };
    if attachments.is_empty() {
        return false;
    }
    // SAFETY: index 0 is in bounds because `attachments` is non-empty.
    let dict_ptr = unsafe { attachments.value_at_index(0) }.cast::<CFDictionary>();
    // SAFETY: CoreMedia guarantees attachment elements are `CFDictionary`.
    let Some(dict) = (unsafe { dict_ptr.as_ref() }) else {
        return false;
    };
    // SAFETY: static `CFString` constant.
    let key: *const c_void = ptr::from_ref(unsafe { SCStreamFrameInfoStatus }).cast();
    let mut val_ptr: *const c_void = ptr::null();
    // SAFETY: `dict` is valid, `key` is a static `CFString`, and `val_ptr` is writable.
    let present = unsafe { dict.value_if_present(key, &raw mut val_ptr) };
    if !present || val_ptr.is_null() {
        return false;
    }
    // SAFETY: `SCStreamFrameInfoStatus` holds an `NSNumber`/`CFNumber` status value.
    let number = unsafe { val_ptr.cast::<CFNumber>().as_ref() };
    let Some(number) = number else {
        return false;
    };
    let mut status: i64 = -1;
    // SAFETY: `number` is a valid `CFNumber` and `status` is writable for `SInt64Type`.
    let ok = unsafe {
        number.value(
            objc2_core_foundation::CFNumberType::SInt64Type,
            ptr::from_mut(&mut status).cast(),
        )
    };
    ok && status == i64::try_from(SCFrameStatus::Complete.0).unwrap_or(0)
}
