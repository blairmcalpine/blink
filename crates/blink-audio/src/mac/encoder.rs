//! `AudioToolbox` AAC-LC encoder for macOS.
//!
//! Converts 1024-frame 48 kHz stereo `i16` interleaved PCM chunks (from `Mix`)
//! into raw AAC-LC frames (no ADTS header) using Apple's system
//! `AudioConverter`.

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use blink_ring::media::{AudioFormat, PacketMeta, StreamKind, Timestamp};
use objc2_audio_toolbox::{
    AudioConverterDispose, AudioConverterFillComplexBuffer, AudioConverterNew, AudioConverterRef,
    AudioConverterSetProperty, kAudioConverterEncodeBitRate,
};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioStreamPacketDescription,
    kAudioFormatFlagIsPacked, kAudioFormatFlagIsSignedInteger, kAudioFormatLinearPCM,
    kAudioFormatMPEG4AAC,
};

use crate::asc;
use crate::{
    AacBitrate, AudioError, AudioSink, CHANNELS, FRAMES_PER_PACKET, PACKET_DURATION, SAMPLE_RATE,
};

/// Maximum bytes allocated for a single encoded AAC-LC frame.
const MAX_AAC_PACKET_BYTES: usize = 4096;

/// Wraps an `AudioConverterRef` configured for 48 kHz stereo `i16` → AAC-LC.
pub(super) struct AacEncoder {
    converter: AudioConverterRef,
    format: AudioFormat,
    output: Vec<u8>,
}

struct InputContext {
    data: *const u8,
    byte_len: u32,
    consumed: bool,
}

unsafe extern "C-unwind" fn supply_input(
    _converter: AudioConverterRef,
    io_number_data_packets: NonNull<u32>,
    io_data: NonNull<AudioBufferList>,
    _out_data_packet_description: *mut *mut AudioStreamPacketDescription,
    in_user_data: *mut c_void,
) -> i32 {
    // SAFETY: `in_user_data` points to the stack-allocated `InputContext` for
    // the duration of `AudioConverterFillComplexBuffer`.
    let Some(ctx) = (unsafe { in_user_data.cast::<InputContext>().as_mut() }) else {
        return -50;
    };
    if ctx.consumed {
        // SAFETY: `io_number_data_packets` is non-null and writable per Apple contract.
        unsafe { *io_number_data_packets.as_ptr() = 0 };
        return 0;
    }
    ctx.consumed = true;
    // SAFETY: `io_data` is non-null and writable with at least 1 buffer.
    let list = unsafe { io_data.as_ptr().as_mut() };
    let Some(list) = list else {
        return -50;
    };
    list.mNumberBuffers = 1;
    list.mBuffers[0] = AudioBuffer {
        mNumberChannels: u32::from(CHANNELS),
        mDataByteSize: ctx.byte_len,
        mData: ctx.data.cast_mut().cast(),
    };
    // SAFETY: `io_number_data_packets` is non-null and writable per Apple contract.
    unsafe { *io_number_data_packets.as_ptr() = FRAMES_PER_PACKET };
    0
}

impl AacEncoder {
    pub(super) fn new(bitrate: AacBitrate) -> Result<Self, AudioError> {
        let asc_bytes = asc::aac_lc(SAMPLE_RATE, CHANNELS)
            .ok_or_else(|| AudioError::InvalidAudioSpecificConfig(Vec::new()))?;
        let input_desc = AudioStreamBasicDescription {
            mSampleRate: f64::from(SAMPLE_RATE),
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
            mBytesPerPacket: u32::from(CHANNELS) * 2,
            mFramesPerPacket: 1,
            mBytesPerFrame: u32::from(CHANNELS) * 2,
            mChannelsPerFrame: u32::from(CHANNELS),
            mBitsPerChannel: 16,
            mReserved: 0,
        };
        let output_desc = AudioStreamBasicDescription {
            mSampleRate: f64::from(SAMPLE_RATE),
            mFormatID: kAudioFormatMPEG4AAC,
            mFormatFlags: 0,
            mBytesPerPacket: 0,
            mFramesPerPacket: FRAMES_PER_PACKET,
            mBytesPerFrame: 0,
            mChannelsPerFrame: u32::from(CHANNELS),
            mBitsPerChannel: 0,
            mReserved: 0,
        };
        let mut converter: AudioConverterRef = ptr::null_mut();
        // SAFETY: `input_desc`, `output_desc`, and `converter` are valid pointers.
        let status = unsafe {
            AudioConverterNew(
                NonNull::from(&input_desc),
                NonNull::from(&output_desc),
                NonNull::from(&mut converter),
            )
        };
        if status != 0 || converter.is_null() {
            return Err(AudioError::Mac {
                context: "create AAC AudioConverter",
                message: format!("OSStatus {status}"),
            });
        }
        let bitrate_bps = bitrate.kbps() * 1000;
        let prop_size = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
        // SAFETY: `converter` is valid and `bitrate_bps` lives for the call.
        let rate_status = unsafe {
            AudioConverterSetProperty(
                converter,
                kAudioConverterEncodeBitRate,
                prop_size,
                NonNull::from(&bitrate_bps).cast(),
            )
        };
        if rate_status != 0 {
            tracing::warn!(
                status = rate_status,
                bitrate_bps,
                "could not set AAC bitrate"
            );
        }
        Ok(Self {
            converter,
            format: AudioFormat {
                sample_rate: SAMPLE_RATE,
                channels: CHANNELS,
                audio_specific_config: asc_bytes.to_vec(),
            },
            output: vec![0; MAX_AAC_PACKET_BYTES],
        })
    }

    pub(super) const fn format(&self) -> &AudioFormat {
        &self.format
    }

    pub(super) fn encode(
        &mut self,
        pcm: &[i16],
        pts_ticks: i64,
        sink: &mut impl AudioSink,
    ) -> Result<(), AudioError> {
        let byte_len = std::mem::size_of_val(pcm);
        let byte_len_u32 =
            u32::try_from(byte_len).map_err(|_| AudioError::InvalidEncoderBuffer(byte_len))?;
        let mut ctx = InputContext {
            data: pcm.as_ptr().cast(),
            byte_len: byte_len_u32,
            consumed: false,
        };
        let mut out_packets: u32 = 1;
        let mut out_list = AudioBufferList {
            mNumberBuffers: 1,
            mBuffers: [AudioBuffer {
                mNumberChannels: u32::from(CHANNELS),
                mDataByteSize: u32::try_from(self.output.len()).unwrap_or(0),
                mData: self.output.as_mut_ptr().cast(),
            }],
        };
        let mut packet_desc = AudioStreamPacketDescription {
            mStartOffset: 0,
            mVariableFramesInPacket: 0,
            mDataByteSize: 0,
        };
        // SAFETY: `converter`, `out_list`, `packet_desc`, and `ctx` are all
        // valid for the duration of the synchronous encode call.
        let status = unsafe {
            AudioConverterFillComplexBuffer(
                self.converter,
                Some(supply_input),
                ptr::from_mut(&mut ctx).cast(),
                NonNull::from(&mut out_packets),
                NonNull::from(&mut out_list),
                ptr::from_mut(&mut packet_desc),
            )
        };
        if status != 0 {
            return Err(AudioError::Mac {
                context: "encode AAC packet",
                message: format!("OSStatus {status}"),
            });
        }
        let encoded_len = usize::try_from(out_list.mBuffers[0].mDataByteSize).unwrap_or(0);
        if out_packets > 0
            && encoded_len > 0
            && let Some(payload) = self.output.get(..encoded_len)
        {
            sink.packet(
                PacketMeta {
                    kind: StreamKind::Audio,
                    pts: Timestamp::from_ticks(pts_ticks),
                    duration: PACKET_DURATION,
                    keyframe: true,
                },
                payload,
            );
        }
        Ok(())
    }
}

impl Drop for AacEncoder {
    fn drop(&mut self) {
        // SAFETY: `converter` came from `AudioConverterNew` and is disposed once.
        unsafe {
            let _ = AudioConverterDispose(self.converter);
        }
    }
}
