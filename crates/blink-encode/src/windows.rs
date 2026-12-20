//! Windows hardware H.264 encoder dispatch.
//!
//! Wraps the vendor-specific GPU encoder ([`EncoderBackend::Nvenc`] or
//! [`EncoderBackend::Amf`]) behind a single [`Encoder`] type so `blink-app`
//! drives capture and encode uniformly regardless of GPU vendor.

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};

use blink_ring::media::{PacketMeta, Timestamp, VideoFormat};

use crate::amf::AmfEncoder;
pub use crate::nvenc::MAX_REGISTERED_TEXTURES;
use crate::nvenc::NvencEncoder;
use crate::{EncodeError, EncoderConfig};

/// Which hardware H.264 encoder backend to open on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EncoderBackend {
    /// NVIDIA NVENC (`nvEncodeAPI64.dll`).
    Nvenc,
    /// AMD AMF (`amfrt64.dll`).
    Amf,
}

impl EncoderBackend {
    /// Short display name for logs and user-facing messages.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nvenc => "NVENC",
            Self::Amf => "AMF",
        }
    }
}

/// One encoded access unit, borrowed from the encoder until the next call.
#[derive(Debug, Clone, Copy)]
pub struct EncodedFrame<'a> {
    /// Ring metadata: video, the input timestamp as pts, `keyframe` when the
    /// encoder produced an IDR picture, and a nominal one-frame duration (the
    /// muxer derives real durations from the next packet's pts).
    pub meta: PacketMeta,
    /// The access unit in Annex B form (start codes included). IDR frames
    /// carry SPS and PPS in-band.
    pub data: &'a [u8],
}

enum Backend {
    Nvenc(NvencEncoder),
    Amf(AmfEncoder),
}

/// A hardware H.264 encoder session on a D3D11 device.
///
/// Not `Send`: vendor encoders hold COM interfaces and sessions bound to the
/// device whose immediate context the capture thread uses.
pub struct Encoder {
    backend: Backend,
}

impl Encoder {
    /// Opens a hardware H.264 encoder session for `backend` on `device`.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if the configuration is invalid, the driver is
    /// missing or too old, or session creation fails.
    pub fn new(
        device: &ID3D11Device,
        backend: EncoderBackend,
        config: EncoderConfig,
    ) -> Result<Self, EncodeError> {
        let backend = match backend {
            EncoderBackend::Nvenc => Backend::Nvenc(NvencEncoder::new(device, config)?),
            EncoderBackend::Amf => Backend::Amf(AmfEncoder::new(device, config)?),
        };
        Ok(Self { backend })
    }

    /// The active backend.
    #[must_use]
    pub const fn backend(&self) -> EncoderBackend {
        match &self.backend {
            Backend::Nvenc(_) => EncoderBackend::Nvenc,
            Backend::Amf(_) => EncoderBackend::Amf,
        }
    }

    /// Encodes one texture captured at `timestamp`.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if the texture does not match the encoder's
    /// size/format or if the driver call fails.
    pub fn encode(
        &mut self,
        texture: &ID3D11Texture2D,
        timestamp: Timestamp,
    ) -> Result<EncodedFrame<'_>, EncodeError> {
        match &mut self.backend {
            Backend::Nvenc(encoder) => encoder.encode(texture, timestamp),
            Backend::Amf(encoder) => encoder.encode(texture, timestamp),
        }
    }

    /// Encodes one texture captured at `timestamp` and also returns the active
    /// [`VideoFormat`] (with SPS/PPS populated once the first IDR arrives) so
    /// callers can publish the format and push the IDR atomically.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if the texture does not match the encoder's
    /// size/format or if the driver call fails.
    pub fn encode_with_format(
        &mut self,
        texture: &ID3D11Texture2D,
        timestamp: Timestamp,
    ) -> Result<(EncodedFrame<'_>, &VideoFormat), EncodeError> {
        match &mut self.backend {
            Backend::Nvenc(encoder) => encoder.encode_with_format(texture, timestamp),
            Backend::Amf(encoder) => encoder.encode_with_format(texture, timestamp),
        }
    }

    /// Makes the next encoded frame an IDR.
    pub const fn request_idr(&mut self) {
        match &mut self.backend {
            Backend::Nvenc(encoder) => encoder.request_idr(),
            Backend::Amf(encoder) => encoder.request_idr(),
        }
    }

    /// Whether a frame encoded at `now` would be forced to an IDR.
    #[must_use]
    pub fn idr_due(&self, now: Timestamp) -> bool {
        match &self.backend {
            Backend::Nvenc(encoder) => encoder.idr_due(now),
            Backend::Amf(encoder) => encoder.idr_due(now),
        }
    }

    /// Handles a capture mode change: releases cached textures and resizes
    /// the session when the dimensions changed. Returns `true` when the
    /// stream format changed.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError`] if the size is invalid or driver reconfiguration
    /// fails.
    pub fn reconfigure(&mut self, width: u32, height: u32) -> Result<bool, EncodeError> {
        match &mut self.backend {
            Backend::Nvenc(encoder) => encoder.reconfigure(width, height),
            Backend::Amf(encoder) => encoder.reconfigure(width, height),
        }
    }

    /// The current stream format: size, rate, SPS/PPS, and sample aspect ratio.
    #[must_use]
    pub const fn video_format(&self) -> &VideoFormat {
        match &self.backend {
            Backend::Nvenc(encoder) => encoder.video_format(),
            Backend::Amf(encoder) => encoder.video_format(),
        }
    }

    /// The current configuration, with the current encode size.
    #[must_use]
    pub const fn config(&self) -> &EncoderConfig {
        match &self.backend {
            Backend::Nvenc(encoder) => encoder.config(),
            Backend::Amf(encoder) => encoder.config(),
        }
    }

    /// Releases every cached input texture registration.
    pub fn release_textures(&mut self) {
        match &mut self.backend {
            Backend::Nvenc(encoder) => encoder.release_textures(),
            // AMF wraps and releases input surfaces per frame.
            Backend::Amf(_) => {}
        }
    }
}

impl core::fmt::Debug for Encoder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match &self.backend {
            Backend::Nvenc(encoder) => f.debug_tuple("Encoder").field(encoder).finish(),
            Backend::Amf(encoder) => f.debug_tuple("Encoder").field(encoder).finish(),
        }
    }
}
