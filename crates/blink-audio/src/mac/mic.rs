//! macOS microphone capture using `AudioToolbox` `AudioQueueNewInput`.
//!
//! Captures 48 kHz stereo 32-bit float interleaved PCM (`CoreAudio` converts
//! mono / 44.1 kHz devices automatically) and sends chunks over a bounded
//! channel so the real-time audio queue callback never blocks.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::mpsc::{self, Receiver, SyncSender};

use blink_ring::media::Timestamp;
use objc2_audio_toolbox::{
    AudioQueueAllocateBuffer, AudioQueueBuffer, AudioQueueDispose, AudioQueueEnqueueBuffer,
    AudioQueueNewInput, AudioQueueRef, AudioQueueStart, AudioQueueStop,
};
use objc2_core_audio_types::{
    AudioStreamBasicDescription, AudioStreamPacketDescription, AudioTimeStamp, AudioTimeStampFlags,
    kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM,
};

use crate::{AudioError, CHANNELS, SAMPLE_RATE};

/// Number of rotating input buffers enqueued on the `AudioQueue`.
const BUFFER_COUNT: usize = 3;

/// Buffer size in bytes: ~20 ms (960 frames) of 48 kHz stereo `f32` PCM.
const BUFFER_BYTES: u32 = 960 * 2 * 4;

/// A captured microphone chunk on the shared host clock.
pub(super) struct MicChunk {
    pub(super) bytes: Vec<u8>,
    pub(super) pts_ticks: i64,
}

/// Heap-allocated context shared with the `AudioQueue` input callback.
struct MicContext {
    sender: SyncSender<MicChunk>,
}

/// Converts a Mach `mHostTime` value to 100 ns `Timestamp` ticks using
/// `mach_timebase_info`.
fn host_time_to_ticks(host_time: u64) -> Option<i64> {
    use std::sync::OnceLock;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MachTimebaseInfo {
        numerator: u32,
        denom: u32,
    }

    unsafe extern "C" {
        fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
    }

    static TIMEBASE: OnceLock<(u64, u64)> = OnceLock::new();
    let &(numerator, denom) = TIMEBASE.get_or_init(|| {
        let mut info = MachTimebaseInfo {
            numerator: 1,
            denom: 1,
        };
        // SAFETY: `info` is a valid writable `MachTimebaseInfo` struct.
        let status = unsafe { mach_timebase_info(&raw mut info) };
        if status == 0 && info.denom > 0 {
            (u64::from(info.numerator), u64::from(info.denom))
        } else {
            (1, 1)
        }
    });
    let nanos = u128::from(host_time) * u128::from(numerator) / u128::from(denom);
    let ticks = nanos / 100;
    i64::try_from(ticks).ok()
}

unsafe extern "C-unwind" fn input_callback(
    in_user_data: *mut c_void,
    in_aq: AudioQueueRef,
    in_buffer: *mut AudioQueueBuffer,
    in_start_time: NonNull<AudioTimeStamp>,
    _in_num_packets: u32,
    _in_packet_descs: *const AudioStreamPacketDescription,
) {
    // SAFETY: `in_user_data` was produced by `Box::into_raw` and remains valid
    // until `AudioQueueDispose` finishes in `MicCapture::drop`.
    let Some(ctx) = (unsafe { in_user_data.cast::<MicContext>().as_ref() }) else {
        return;
    };
    // SAFETY: `in_buffer` is a valid buffer owned by `in_aq` when non-null.
    let Some(buf) = (unsafe { in_buffer.as_ref() }) else {
        return;
    };
    let len = usize::try_from(buf.mAudioDataByteSize).unwrap_or(0);
    if len > 0 {
        // SAFETY: `in_start_time` is non-null per the `AudioQueue` contract.
        let start = unsafe { in_start_time.as_ref() };
        let pts_ticks = if start.mFlags.contains(AudioTimeStampFlags::HostTimeValid) {
            host_time_to_ticks(start.mHostTime)
                .unwrap_or_else(|| blink_sys::qpc_now().map_or(0, Timestamp::ticks))
        } else {
            blink_sys::qpc_now().map_or(0, Timestamp::ticks)
        };
        let mut bytes = vec![0_u8; len];
        // SAFETY: `buf.mAudioData` holds `len` readable bytes from `AudioQueue`.
        let src = unsafe { std::slice::from_raw_parts(buf.mAudioData.as_ptr().cast::<u8>(), len) };
        bytes.copy_from_slice(src);
        let _ = ctx.sender.try_send(MicChunk { bytes, pts_ticks });
    }
    // SAFETY: re-enqueues the buffer onto the running queue.
    let _ = unsafe { AudioQueueEnqueueBuffer(in_aq, in_buffer, 0, ptr::null()) };
}

/// An active macOS microphone capture stream.
pub(super) struct MicCapture {
    queue: AudioQueueRef,
    /// Owned via `Box::into_raw` so moving `MicCapture` never invalidates the
    /// pointer given to `AudioQueue`. Reclaimed in `Drop` after dispose.
    context: *mut MicContext,
    receiver: Receiver<MicChunk>,
}

// SAFETY: `MicCapture` owns `context` exclusively and only drops it after
// `AudioQueueStop` + `AudioQueueDispose` complete.
unsafe impl Send for MicCapture {}

impl MicCapture {
    /// Starts capturing the default microphone at 48 kHz stereo `f32`.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::Mac`] if `AudioQueue` setup or start fails.
    pub(super) fn start() -> Result<Self, AudioError> {
        let (sender, receiver) = mpsc::sync_channel(32);
        let context = Box::into_raw(Box::new(MicContext { sender }));
        let format = AudioStreamBasicDescription {
            mSampleRate: f64::from(SAMPLE_RATE),
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
            mBytesPerPacket: u32::from(CHANNELS) * 4,
            mFramesPerPacket: 1,
            mBytesPerFrame: u32::from(CHANNELS) * 4,
            mChannelsPerFrame: u32::from(CHANNELS),
            mBitsPerChannel: 32,
            mReserved: 0,
        };
        let mut queue: AudioQueueRef = ptr::null_mut();
        // SAFETY: `format`, `context`, and `queue` are valid pointers; `context`
        // stays alive until `AudioQueueDispose` runs in `Drop`.
        let status = unsafe {
            AudioQueueNewInput(
                NonNull::from(&format),
                Some(input_callback),
                context.cast(),
                None,
                None,
                0,
                NonNull::from(&mut queue),
            )
        };
        if status != 0 || queue.is_null() {
            // SAFETY: queue creation failed so no callback holds `context`.
            unsafe {
                drop(Box::from_raw(context));
            }
            return Err(AudioError::Mac {
                context: "create microphone AudioQueue",
                message: format!("OSStatus {status}"),
            });
        }
        for _ in 0..BUFFER_COUNT {
            let mut buffer: *mut AudioQueueBuffer = ptr::null_mut();
            // SAFETY: `queue` is valid and `buffer` is writable.
            let alloc_status = unsafe {
                AudioQueueAllocateBuffer(queue, BUFFER_BYTES, NonNull::from(&mut buffer))
            };
            if alloc_status != 0 || buffer.is_null() {
                // SAFETY: cleans up partially initialized queue on error.
                unsafe {
                    let _ = AudioQueueDispose(queue, true);
                }
                // SAFETY: queue is disposed; reclaim `context`.
                unsafe {
                    drop(Box::from_raw(context));
                }
                return Err(AudioError::Mac {
                    context: "allocate microphone AudioQueue buffer",
                    message: format!("OSStatus {alloc_status}"),
                });
            }
            // SAFETY: `buffer` was just allocated by `queue`.
            let enqueue_status = unsafe { AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null()) };
            if enqueue_status != 0 {
                // SAFETY: cleans up queue on error.
                unsafe {
                    let _ = AudioQueueDispose(queue, true);
                }
                // SAFETY: queue is disposed; reclaim `context`.
                unsafe {
                    drop(Box::from_raw(context));
                }
                return Err(AudioError::Mac {
                    context: "enqueue microphone AudioQueue buffer",
                    message: format!("OSStatus {enqueue_status}"),
                });
            }
        }
        // SAFETY: `queue` is initialized with enqueued buffers.
        let start_status = unsafe { AudioQueueStart(queue, ptr::null()) };
        if start_status != 0 {
            // SAFETY: cleans up queue on start failure.
            unsafe {
                let _ = AudioQueueDispose(queue, true);
            }
            // SAFETY: queue is disposed; reclaim `context`.
            unsafe {
                drop(Box::from_raw(context));
            }
            return Err(AudioError::Mac {
                context: "start microphone AudioQueue",
                message: format!("OSStatus {start_status}"),
            });
        }
        tracing::info!("macOS microphone capture started");
        Ok(Self {
            queue,
            context,
            receiver,
        })
    }

    pub(super) fn try_recv(&self) -> Option<MicChunk> {
        self.receiver.try_recv().ok()
    }
}

impl Drop for MicCapture {
    fn drop(&mut self) {
        // SAFETY: stops the queue before disposing and reclaiming `context`.
        unsafe {
            let _ = AudioQueueStop(self.queue, true);
        }
        // SAFETY: `self.queue` is owned by `self` and disposed exactly once.
        unsafe {
            let _ = AudioQueueDispose(self.queue, true);
        }
        // SAFETY: queue is disposed, so no callback can access `self.context`.
        unsafe {
            drop(Box::from_raw(self.context));
        }
    }
}
