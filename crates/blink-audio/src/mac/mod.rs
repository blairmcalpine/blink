//! macOS audio capture: `ScreenCaptureKit` system audio (macOS 13+) fed into
//! the portable [`Mix`] / [`Timeline`] and encoded with `AudioToolbox` AAC-LC.

mod devices;
mod encoder;
mod mic;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use blink_ring::media::AudioFormat;
use blink_sys::ThreadPriority;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_graphics::{CGMainDisplayID, CGPreflightScreenCaptureAccess};
use objc2_core_media::{CMSampleBuffer, CMTimeFlags};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamOutput, SCStreamOutputType,
};

use self::encoder::AacEncoder;
use crate::mix::{Gains, Mix};
use crate::pcm::SampleFormat;
use crate::timeline::{Event, Packet};
use crate::{
    AudioConfig, AudioDevice, AudioDeviceKind, AudioError, AudioSink, CHANNELS, MicState,
    SAMPLE_RATE,
};

/// Sleep between polls when no audio packets are queued.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Lists active macOS audio endpoints for `--settings` via `CoreAudio`.
///
/// # Errors
///
/// Returns [`AudioError::Mac`] if `CoreAudio` fails to query the device list.
pub fn list_devices(kind: AudioDeviceKind) -> Result<Vec<AudioDevice>, AudioError> {
    devices::list_devices(kind)
}

/// A running macOS audio capture thread.
pub struct AudioCapture {
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    mic_state: Arc<AtomicU8>,
    format: AudioFormat,
    thread: Option<JoinHandle<Result<(), AudioError>>>,
}

impl AudioCapture {
    /// Starts system audio capture and AAC encoding on a dedicated thread.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::Mac`] if `ScreenCaptureKit` or `AudioToolbox`
    /// fails to initialize, or [`AudioError::Spawn`] if the thread cannot be
    /// started.
    pub fn start<S, F>(config: AudioConfig, make_sink: F) -> Result<Self, AudioError>
    where
        S: AudioSink,
        F: FnOnce(&AudioFormat) -> S + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let mic_state = Arc::new(AtomicU8::new(0));

        let thread_stop = Arc::clone(&stop);
        let thread_finished = Arc::clone(&finished);
        let thread_mic_state = Arc::clone(&mic_state);
        let (started_tx, started_rx) = mpsc::sync_channel::<Result<AudioFormat, AudioError>>(1);

        let handle = thread::Builder::new()
            .name("blink-audio".to_owned())
            .spawn(move || {
                let result = run_thread(
                    &config,
                    make_sink,
                    &thread_stop,
                    &thread_mic_state,
                    &started_tx,
                );
                thread_finished.store(true, Ordering::Release);
                result
            })
            .map_err(AudioError::Spawn)?;

        let format = started_rx.recv().map_err(|_| AudioError::StartupLost)??;
        Ok(Self {
            stop,
            finished,
            mic_state,
            format,
            thread: Some(handle),
        })
    }

    /// Format of the AAC stream.
    #[must_use]
    pub const fn audio_format(&self) -> &AudioFormat {
        &self.format
    }

    /// Whether the audio thread has exited.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    /// Current microphone state.
    #[must_use]
    pub fn mic_state(&self) -> MicState {
        match self.mic_state.load(Ordering::Acquire) {
            1 => MicState::Recording,
            2 => MicState::Unavailable,
            3 => MicState::BluetoothSkipped,
            _ => MicState::Off,
        }
    }

    /// Stops capture and joins the audio thread.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::ThreadPanicked`] or the thread's exit error.
    pub fn stop(mut self) -> Result<(), AudioError> {
        self.stop.store(true, Ordering::Release);
        match self.thread.take() {
            Some(handle) => handle.join().map_err(|_| AudioError::ThreadPanicked)?,
            None => Ok(()),
        }
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

struct AudioChunk {
    bytes: Vec<u8>,
    pts_ticks: i64,
}

struct DelegateIvars {
    sender: SyncSender<AudioChunk>,
    stopped: Arc<AtomicBool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "BlinkAudioCaptureOutput"]
    #[ivars = DelegateIvars]
    struct AudioDelegate;

    unsafe impl NSObjectProtocol for AudioDelegate {}

    unsafe impl SCStreamDelegate for AudioDelegate {
        #[unsafe(method(stream:didStopWithError:))]
        fn stream_did_stop_with_error(&self, _stream: &SCStream, error: &NSError) {
            tracing::warn!(error = %error.localizedDescription(), "ScreenCaptureKit audio stream stopped");
            self.ivars().stopped.store(true, Ordering::Release);
        }
    }

    unsafe impl SCStreamOutput for AudioDelegate {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn stream_did_output_sample_buffer_of_type(
            &self,
            _stream: &SCStream,
            sample_buffer: &CMSampleBuffer,
            output_type: SCStreamOutputType,
        ) {
            if output_type != SCStreamOutputType::Audio {
                return;
            }
            let Some(bytes) = extract_f32_stereo_bytes(sample_buffer) else {
                return;
            };
            let pts_ticks = sample_pts_ticks(sample_buffer);
            let _ = self
                .ivars()
                .sender
                .try_send(AudioChunk { bytes, pts_ticks });
        }
    }
);

impl AudioDelegate {
    fn new(sender: SyncSender<AudioChunk>, stopped: Arc<AtomicBool>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateIvars { sender, stopped });
        // SAFETY: `NSObject`'s `init` initializes the superclass cleanly.
        unsafe { msg_send![super(this), init] }
    }
}

fn sample_pts_ticks(sample: &CMSampleBuffer) -> i64 {
    // SAFETY: `sample` is a valid `CMSampleBuffer` reference.
    let pts = unsafe { sample.presentation_time_stamp() };
    if pts.flags.contains(CMTimeFlags::Valid) && pts.timescale > 0 {
        let ticks = i128::from(pts.value) * 10_000_000 / i128::from(pts.timescale);
        if let Ok(ticks) = i64::try_from(ticks) {
            return ticks;
        }
    }
    blink_sys::qpc_now().map_or(0, blink_ring::media::Timestamp::ticks)
}

fn run_thread<S, F>(
    config: &AudioConfig,
    make_sink: F,
    stop: &AtomicBool,
    mic_state: &AtomicU8,
    started_tx: &SyncSender<Result<AudioFormat, AudioError>>,
) -> Result<(), AudioError>
where
    S: AudioSink,
    F: FnOnce(&AudioFormat) -> S,
{
    if let Err(error) = blink_sys::set_current_thread_priority(ThreadPriority::BelowNormal) {
        tracing::warn!(error = %blink_sys::ErrorChain(&error), "could not lower audio thread priority");
    }
    let mut encoder = match AacEncoder::new(config.bitrate) {
        Ok(encoder) => encoder,
        Err(error) => {
            let _ = started_tx.send(Err(error));
            return Ok(());
        }
    };
    let (sender, receiver) = mpsc::sync_channel(64);
    let stream_stopped = Arc::new(AtomicBool::new(false));
    let (stream, _delegate) = match start_audio_stream(sender, Arc::clone(&stream_stopped)) {
        Ok(pair) => pair,
        Err(error) => {
            let _ = started_tx.send(Err(error));
            return Ok(());
        }
    };
    let format = encoder.format().clone();
    let mut sink = make_sink(&format);
    let _ = started_tx.send(Ok(format));

    let gains = Gains::from_volumes(config.output_volume, config.mic_volume);
    let mut mix = Mix::with_gains(blink_sys::qpc_now()?.ticks(), gains);
    let mic = if config.microphone && config.mic_volume.percent() > 0 {
        if config.mic_device.is_none() && devices::default_input_is_bluetooth() {
            tracing::warn!(
                "skipping default Bluetooth microphone to preserve stereo playback quality"
            );
            mic_state.store(3, Ordering::Release);
            None
        } else {
            match mic::MicCapture::start() {
                Ok(capture) => {
                    mix.open_mic();
                    mic_state.store(1, Ordering::Release);
                    Some(capture)
                }
                Err(error) => {
                    tracing::warn!(error = %blink_sys::ErrorChain(&error), "microphone unavailable; recording system audio only");
                    mic_state.store(2, Ordering::Release);
                    None
                }
            }
        }
    } else {
        mic_state.store(0, Ordering::Release);
        None
    };
    let pump_result = pump_loop(
        stop,
        &stream_stopped,
        &receiver,
        mic.as_ref(),
        &mut mix,
        &mut encoder,
        &mut sink,
    );
    mic_state.store(0, Ordering::Release);

    let (tx, rx) = mpsc::channel::<()>();
    let handler = RcBlock::new(move |_err: *mut NSError| {
        let _ = tx.send(());
    });
    // SAFETY: stops the `ScreenCaptureKit` audio stream cleanly.
    unsafe {
        stream.stopCaptureWithCompletionHandler(Some(&handler));
    }
    let _ = rx.recv_timeout(Duration::from_secs(2));
    pump_result
}

fn pump_loop(
    stop: &AtomicBool,
    stream_stopped: &AtomicBool,
    receiver: &Receiver<AudioChunk>,
    mic: Option<&mic::MicCapture>,
    mix: &mut Mix,
    encoder: &mut AacEncoder,
    sink: &mut impl AudioSink,
) -> Result<(), AudioError> {
    let mut emit = |event: Event<'_>| -> Result<(), std::convert::Infallible> {
        if let Event::Chunk(chunk) = event
            && let Err(error) = encoder.encode(chunk.pcm, chunk.pts.ticks(), sink)
        {
            tracing::warn!(error = %blink_sys::ErrorChain(&error), "failed to encode AAC packet");
        }
        Ok(())
    };
    while !stop.load(Ordering::Acquire) {
        if stream_stopped.load(Ordering::Acquire) {
            return Err(AudioError::Mac {
                context: "receive system audio",
                message: "ScreenCaptureKit audio stream stopped".to_owned(),
            });
        }
        let now = blink_sys::qpc_now()?.ticks();
        while let Ok(chunk) = receiver.try_recv() {
            let packet = Packet::Pcm {
                format: SampleFormat::F32,
                data: &chunk.bytes,
            };
            let Ok(_) = mix.push_desktop(packet, Some(chunk.pts_ticks), false, &mut emit);
        }
        if let Some(mic) = mic {
            while let Some(chunk) = mic.try_recv() {
                let packet = Packet::Pcm {
                    format: SampleFormat::F32,
                    data: &chunk.bytes,
                };
                let _ = mix.push_mic(packet, Some(chunk.pts_ticks), false);
            }
        }
        let Ok(_) = mix.tick(now, &mut emit);
        thread::sleep(POLL_INTERVAL);
    }
    Ok(())
}

fn start_audio_stream(
    sender: SyncSender<AudioChunk>,
    stopped: Arc<AtomicBool>,
) -> Result<(Retained<SCStream>, Retained<AudioDelegate>), AudioError> {
    if !CGPreflightScreenCaptureAccess() {
        return Err(AudioError::Mac {
            context: "start audio capture",
            message: "waiting for Screen Recording permission".to_owned(),
        });
    }
    let display_id = CGMainDisplayID();
    let display = fetch_display(display_id)?;
    let excluded: Retained<NSArray<objc2_screen_capture_kit::SCWindow>> = NSArray::new();
    // SAFETY: `display` and `excluded` are valid `ScreenCaptureKit` objects.
    let filter = unsafe {
        SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            &display,
            &excluded,
        )
    };
    // SAFETY: creates a fresh `SCStreamConfiguration`.
    let config = unsafe { SCStreamConfiguration::new() };
    // SAFETY: enables system audio capture on macOS 13+.
    unsafe { config.setCapturesAudio(true) };
    // SAFETY: requests 48 kHz system audio.
    unsafe { config.setSampleRate(isize::try_from(SAMPLE_RATE).unwrap_or(48_000)) };
    // SAFETY: requests stereo system audio.
    unsafe { config.setChannelCount(isize::try_from(CHANNELS).unwrap_or(2)) };

    let delegate = AudioDelegate::new(sender, stopped);
    let queue = DispatchQueue::new("com.blink.audio", None);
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
            SCStreamOutputType::Audio,
            Some(&queue),
        )
    }
    .map_err(|err| AudioError::Mac {
        context: "add audio stream output",
        message: err.localizedDescription().to_string(),
    })?;

    let (tx, rx) = mpsc::sync_channel::<Result<(), AudioError>>(1);
    let handler = RcBlock::new(move |err: *mut NSError| {
        // SAFETY: `err` is either null or a valid `NSError` for this callback.
        if let Some(error) = unsafe { err.as_ref() } {
            let _ = tx.send(Err(AudioError::Mac {
                context: "start audio capture",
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
        .map_err(|_| AudioError::Mac {
            context: "start audio capture",
            message: "timed out waiting for SCStream audio start".to_owned(),
        })??;
    Ok((stream, delegate))
}

fn fetch_display(display_id: u32) -> Result<Retained<SCDisplay>, AudioError> {
    let (tx, rx) = mpsc::sync_channel::<Result<Retained<SCDisplay>, AudioError>>(1);
    let block = RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
        // SAFETY: `err` is either null or a valid `NSError`.
        if let Some(error) = unsafe { err.as_ref() } {
            let _ = tx.send(Err(AudioError::Mac {
                context: "get shareable content for audio",
                message: error.localizedDescription().to_string(),
            }));
            return;
        }
        // SAFETY: `content` is valid when non-null.
        let Some(content) = (unsafe { content.as_ref() }) else {
            let _ = tx.send(Err(AudioError::Mac {
                context: "get shareable content for audio",
                message: "no content returned".to_owned(),
            }));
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
        let _ = tx.send(found.ok_or_else(|| AudioError::Mac {
            context: "find primary display for audio",
            message: format!("display {display_id} not found"),
        }));
    });
    // SAFETY: invokes the `ScreenCaptureKit` completion callback.
    unsafe {
        SCShareableContent::getShareableContentWithCompletionHandler(&block);
    }
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| AudioError::Mac {
            context: "get shareable content for audio",
            message: "timed out waiting for ScreenCaptureKit".to_owned(),
        })?
}

/// Converts a `ScreenCaptureKit` non-interleaved 32-bit float PCM
/// `CMSampleBuffer` into interleaved stereo LE `f32` bytes for [`Mix`].
fn extract_f32_stereo_bytes(sample: &CMSampleBuffer) -> Option<Vec<u8>> {
    // SAFETY: `sample` is a valid `CMSampleBuffer` reference.
    let block = unsafe { sample.data_buffer() }?;
    // SAFETY: `block` is retained for this scope.
    let byte_len = unsafe { block.data_length() };
    if byte_len < 8 {
        return None;
    }
    let mut bytes = vec![0_u8; byte_len];
    // SAFETY: `bytes` has `byte_len` writable bytes.
    let status = unsafe {
        block.copy_data_bytes(
            0,
            byte_len,
            std::ptr::NonNull::new(bytes.as_mut_ptr().cast())?,
        )
    };
    if status != 0 {
        return None;
    }
    let float_count = byte_len / 4;
    let half = float_count / 2;
    let mut out = Vec::with_capacity(half * 8);
    // ScreenCaptureKit delivers non-interleaved float32 stereo (L plane then R plane).
    for i in 0..half {
        let l_start = i * 4;
        let r_start = (half + i) * 4;
        if let (Some(l), Some(r)) = (
            bytes.get(l_start..l_start + 4),
            bytes.get(r_start..r_start + 4),
        ) {
            out.extend_from_slice(l);
            out.extend_from_slice(r);
        }
    }
    Some(out)
}
