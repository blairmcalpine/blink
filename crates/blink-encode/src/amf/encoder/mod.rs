//! The AMD AMF H.264 encoder (`AMFVideoEncoderVCE_AVC`).

mod api;
mod com;

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{D3D11_TEXTURE2D_DESC, ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12};

use blink_ring::h264::{nal_type, nal_units};
use blink_ring::media::{PacketMeta, StreamKind, Timestamp, VideoFormat};

/// H.264 NAL unit type for coded slice of an IDR picture.
const NAL_IDR: u8 = 5;

use self::api::Api;
use self::com::{Buffer, Component, Context};
use super::ffi::{
    AMF_SURFACE_BGRA, AMF_SURFACE_NV12, AMF_VARIANT_INT64, AMF_VIDEO_ENCODER_OUTPUT_DATA_TYPE_IDR,
    AMF_VIDEO_ENCODER_PICTURE_TYPE_IDR, AMFVariantStruct, PROP_EXTRADATA, PROP_FORCE_PICTURE_TYPE,
    PROP_FRAMESIZE, PROP_INSERT_PPS, PROP_INSERT_SPS, PROP_OUTPUT_DATA_TYPE,
};
use super::params::initial_properties;
use crate::annexb::parameter_sets;
use crate::idr::IdrScheduler;
use crate::{EncodeError, EncodedFrame, EncoderConfig};

/// Maximum time to poll `QueryOutput` synchronously for a single frame.
const OUTPUT_TIMEOUT: Duration = Duration::from_millis(500);

/// Number of `thread::yield_now()` polls before sleeping for `POLL_BACKOFF`.
const YIELD_POLLS: u32 = 8;

/// Sleep backoff between `AMF_REPEAT` polls after yielding.
const POLL_BACKOFF: Duration = Duration::from_micros(250);

/// An AMD AMF H.264 session encoding NV12 (or BGRA) D3D11 textures.
///
/// Not `Send`: it holds COM interfaces and an AMF context bound to the D3D11
/// device whose immediate context the capture thread uses.
pub(crate) struct Encoder {
    // Field order: `last_buffer` and `component` drop first, then `context`,
    // then `api` (which unloads `amfrt64.dll` last).
    last_buffer: Option<Buffer>,
    component: Option<Component>,
    context: Context,
    api: Api,
    /// The `AMF_SURFACE_FORMAT` the component is currently initialized with.
    surface_format: i32,
    settings: EncoderConfig,
    format: VideoFormat,
    frame_duration: Timestamp,
    idr: IdrScheduler,
    idr_ignored: bool,
}

impl Encoder {
    /// Loads `amfrt64.dll`, creates an `AMFContext` on `device`, and
    /// initializes `AMFVideoEncoderVCE_AVC`.
    pub(crate) fn new(device: &ID3D11Device, config: EncoderConfig) -> Result<Self, EncodeError> {
        config.validate()?;
        let api = Api::load()?;
        let context = Context::new(&api, device)?;
        let surface_format = AMF_SURFACE_NV12;
        let component = build_component(&api, &context, &config, surface_format)?;
        let format = read_format(&component, &config)?;
        let encoder = Self {
            last_buffer: None,
            component: Some(component),
            context,
            api,
            surface_format,
            settings: config,
            format,
            frame_duration: config.frame_duration(),
            idr: IdrScheduler::new(config.frame_duration()),
            idr_ignored: false,
        };
        tracing::info!(
            width = config.width,
            height = config.height,
            max_width = config.max_width,
            max_height = config.max_height,
            fps = config.fps,
            bitrate_kbps = config.bitrate_kbps,
            preset = ?config.preset,
            stretch_to = ?config.stretch_to,
            "AMF H.264 encoder ready"
        );
        Ok(encoder)
    }

    /// Encodes one texture captured at `timestamp` synchronously, borrowing
    /// directly from the owned `AMFBuffer` to avoid an extra bitstream copy.
    pub(crate) fn encode(
        &mut self,
        texture: &ID3D11Texture2D,
        timestamp: Timestamp,
    ) -> Result<EncodedFrame<'_>, EncodeError> {
        if timestamp.ticks() < 0 {
            return Err(EncodeError::NegativeTimestamp(timestamp.ticks()));
        }
        // Release the previous frame's AMF buffer before submitting the next.
        self.last_buffer = None;

        let surface_format = self.check_texture(texture)?;
        if surface_format != self.surface_format {
            // Drop the old component first so devices with a single-session
            // limit never see two concurrent AVC encoders.
            self.component = None;
            let component =
                build_component(&self.api, &self.context, &self.settings, surface_format)?;
            self.format = read_format(&component, &self.settings)?;
            self.component = Some(component);
            self.surface_format = surface_format;
            self.idr.reset();
        }

        let Some(component) = self.component.as_ref() else {
            return Err(EncodeError::Invariant("AMF component is missing"));
        };

        let force_idr = self.idr.due(timestamp);
        let surface = self.context.wrap_dx11_texture(texture)?;
        surface.set_pts(timestamp.ticks());
        surface.set_duration(self.frame_duration.ticks());
        if force_idr {
            surface.set_property(
                PROP_FORCE_PICTURE_TYPE,
                AMFVariantStruct::from_int64(AMF_VIDEO_ENCODER_PICTURE_TYPE_IDR),
            )?;
            if let Err(error) =
                surface.set_property(PROP_INSERT_SPS, AMFVariantStruct::from_bool(true))
            {
                tracing::debug!(error = %error, "AMF surface InsertSPS rejected");
            }
            if let Err(error) =
                surface.set_property(PROP_INSERT_PPS, AMFVariantStruct::from_bool(true))
            {
                tracing::debug!(error = %error, "AMF surface InsertPPS rejected");
            }
        }

        let deadline = Instant::now() + OUTPUT_TIMEOUT;
        let mut polls: u32 = 0;
        while !component.submit_input(&surface)? {
            if Instant::now() >= deadline {
                return Err(EncodeError::AmfTimeout {
                    call: "AMFComponent::SubmitInput",
                });
            }
            if let Some(stale) = component.query_output()? {
                drop(stale);
                // Dropping a queued output can break P-frame references.
                self.idr.request();
            } else {
                wait_poll(&mut polls);
            }
        }

        polls = 0;
        let data = loop {
            if let Some(data) = component.query_output()? {
                break data;
            }
            if Instant::now() >= deadline {
                return Err(EncodeError::AmfTimeout {
                    call: "AMFComponent::QueryOutput",
                });
            }
            wait_poll(&mut polls);
        };

        let buffer = data.to_buffer()?;
        let keyframe = is_idr(&data, buffer.as_slice());

        if (self.format.sps.is_empty() || self.format.pps.is_empty())
            && keyframe
            && let Ok((sps, pps)) = parameter_sets(buffer.as_slice())
        {
            self.format.sps = sps.to_vec();
            self.format.pps = pps.to_vec();
        }

        self.idr.observe(timestamp, keyframe);
        let ignored = force_idr && !keyframe;
        if ignored && !self.idr_ignored {
            tracing::warn!("AMF ignored a forced IDR; retrying on every frame until one lands");
        }
        self.idr_ignored = ignored;

        let stored = self.last_buffer.insert(buffer);
        Ok(EncodedFrame {
            meta: PacketMeta {
                kind: StreamKind::Video,
                pts: timestamp,
                duration: self.frame_duration,
                keyframe,
            },
            data: stored.as_slice(),
        })
    }

    pub(crate) fn encode_with_format(
        &mut self,
        texture: &ID3D11Texture2D,
        timestamp: Timestamp,
    ) -> Result<(EncodedFrame<'_>, &VideoFormat), EncodeError> {
        let meta = self.encode(texture, timestamp)?.meta;
        let data = self.last_buffer.as_ref().map_or(&[][..], Buffer::as_slice);
        Ok((EncodedFrame { meta, data }, &self.format))
    }

    pub(crate) const fn request_idr(&mut self) {
        self.idr.request();
    }

    pub(crate) fn idr_due(&self, now: Timestamp) -> bool {
        self.idr.due(now)
    }

    /// Reconfigures the AMF encoder for a new frame size. Flushes and uses
    /// `ReInit` when only the resolution changed; drops and recreates the
    /// component if the sample aspect ratio changed or `ReInit` fails.
    pub(crate) fn reconfigure(&mut self, width: u32, height: u32) -> Result<bool, EncodeError> {
        if (width, height) == (self.settings.width, self.settings.height) {
            return Ok(false);
        }
        let next = EncoderConfig {
            width,
            height,
            ..self.settings
        };
        next.validate()?;

        self.last_buffer = None;
        let width_i32 =
            i32::try_from(width).map_err(|_| EncodeError::Invariant("width overflow"))?;
        let height_i32 =
            i32::try_from(height).map_err(|_| EncodeError::Invariant("height overflow"))?;
        let sar_changed = next.sample_aspect()? != self.settings.sample_aspect()?;

        let reinit_ok = if sar_changed {
            None
        } else {
            self.component.as_ref().map(|component| {
                component
                    .flush()
                    .and_then(|()| {
                        component.set_property(
                            PROP_FRAMESIZE,
                            AMFVariantStruct::from_size(width_i32, height_i32),
                            false,
                        )
                    })
                    .and_then(|()| component.re_init(width_i32, height_i32))
            })
        };

        if !matches!(reinit_ok, Some(Ok(()))) {
            if let Some(Err(error)) = reinit_ok {
                tracing::warn!(
                    error = %error,
                    width,
                    height,
                    "AMF ReInit failed; recreating encoder component"
                );
            }
            // Drop old component first so we never hold two AVC sessions.
            self.component = None;
            let component = build_component(&self.api, &self.context, &next, self.surface_format)?;
            self.component = Some(component);
        }

        self.settings = next;
        self.idr.reset();
        let Some(component) = self.component.as_ref() else {
            return Err(EncodeError::Invariant("AMF component is missing"));
        };
        self.format = read_format(component, &self.settings)?;
        tracing::info!(
            width,
            height,
            sample_aspect = ?self.format.sample_aspect,
            "AMF encoder reconfigured"
        );
        Ok(true)
    }

    pub(crate) const fn video_format(&self) -> &VideoFormat {
        &self.format
    }

    pub(crate) const fn config(&self) -> &EncoderConfig {
        &self.settings
    }

    fn check_texture(&self, texture: &ID3D11Texture2D) -> Result<i32, EncodeError> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is a live interface and `desc` is writable.
        unsafe { texture.GetDesc(&raw mut desc) };
        let format = match desc.Format {
            DXGI_FORMAT_NV12 => AMF_SURFACE_NV12,
            DXGI_FORMAT_B8G8R8A8_UNORM => AMF_SURFACE_BGRA,
            other => return Err(EncodeError::UnsupportedTextureFormat(other.0)),
        };
        if desc.ArraySize != 1 || desc.MipLevels != 1 || desc.SampleDesc.Count != 1 {
            return Err(EncodeError::UnsupportedTextureLayout {
                array_size: desc.ArraySize,
                mip_levels: desc.MipLevels,
                sample_count: desc.SampleDesc.Count,
            });
        }
        if (desc.Width, desc.Height) != (self.settings.width, self.settings.height) {
            return Err(EncodeError::TextureSizeMismatch {
                texture_width: desc.Width,
                texture_height: desc.Height,
                width: self.settings.width,
                height: self.settings.height,
            });
        }
        Ok(format)
    }
}

impl core::fmt::Debug for Encoder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AmfEncoder")
            .field("config", &self.settings)
            .field("surface_format", &self.surface_format)
            .finish_non_exhaustive()
    }
}

fn wait_poll(polls: &mut u32) {
    if *polls < YIELD_POLLS {
        *polls = polls.saturating_add(1);
        std::thread::yield_now();
    } else {
        std::thread::sleep(POLL_BACKOFF);
    }
}

fn is_idr(data: &com::Data, bytes: &[u8]) -> bool {
    if let Ok(variant) = data.get_property(PROP_OUTPUT_DATA_TYPE)
        && variant.variant_type == AMF_VARIANT_INT64
    {
        // SAFETY: `variant_type == AMF_VARIANT_INT64`.
        let kind = unsafe { variant.data.int64_value };
        return kind == AMF_VIDEO_ENCODER_OUTPUT_DATA_TYPE_IDR;
    }
    nal_units(bytes).any(|nal| nal_type(nal) == Some(NAL_IDR))
}

fn build_component(
    api: &Api,
    context: &Context,
    config: &EncoderConfig,
    surface_format: i32,
) -> Result<Component, EncodeError> {
    let mut component = Component::create_h264(api, context)?;
    for prop in initial_properties(config, surface_format)? {
        component.set_property(prop.name, prop.value, prop.optional)?;
    }
    let width =
        i32::try_from(config.width).map_err(|_| EncodeError::Invariant("width overflow"))?;
    let height =
        i32::try_from(config.height).map_err(|_| EncodeError::Invariant("height overflow"))?;
    component.init(surface_format, width, height)?;
    Ok(component)
}

fn read_format(
    component: &Component,
    settings: &EncoderConfig,
) -> Result<VideoFormat, EncodeError> {
    let extradata = component.read_extradata(PROP_EXTRADATA);
    let (sps, pps) = if extradata.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        match parameter_sets(&extradata) {
            Ok((sps, pps)) => (sps.to_vec(), pps.to_vec()),
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    "AMF ExtraData lacked valid SPS/PPS; waiting for first IDR"
                );
                (Vec::new(), Vec::new())
            }
        }
    };
    Ok(VideoFormat {
        width: settings.width,
        height: settings.height,
        fps: settings.fps,
        sps,
        pps,
        sample_aspect: settings.sample_aspect()?,
    })
}
