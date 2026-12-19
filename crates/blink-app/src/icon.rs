//! The tray icon and `assets/blink.ico`, both drawn by [`blink_ui::icon`].
//!
//! `assets/blink.ico`, which `build.rs` embeds for Explorer and the
//! installer, holds the drawing at several sizes; a test fails when it is
//! stale, and `just icon` regenerates it.

pub(crate) use blink_ui::icon::rgba;

/// Width and height of the tray icon in pixels.
pub(crate) const ICON_SIZE: u32 = 32;

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes in `assets/blink.ico`: the Windows shell's standard icon sizes.
    const ICO_SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

    const ICO_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/blink.ico");

    /// An ICO file holding the drawing at each of `ICO_SIZES` as a PNG image.
    fn ico() -> Vec<u8> {
        let images: Vec<(u32, Vec<u8>)> = ICO_SIZES.iter().map(|&size| (size, png(size))).collect();
        let count = u16::try_from(images.len()).unwrap();
        let header_len = 6 + 16 * u32::from(count);

        let mut file = Vec::new();
        // ICONDIR: reserved, type 1 (icon), image count.
        file.extend(0_u16.to_le_bytes());
        file.extend(1_u16.to_le_bytes());
        file.extend(count.to_le_bytes());
        let mut offset = header_len;
        for (size, data) in &images {
            let len = u32::try_from(data.len()).unwrap();
            // ICONDIRENTRY: a width and height of 0 mean 256.
            let side = u8::try_from(*size).unwrap_or(0);
            file.extend([side, side, 0, 0]);
            file.extend(1_u16.to_le_bytes());
            file.extend(32_u16.to_le_bytes());
            file.extend(len.to_le_bytes());
            file.extend(offset.to_le_bytes());
            offset += len;
        }
        for (_, data) in images {
            file.extend(data);
        }
        file
    }

    fn png(size: u32) -> Vec<u8> {
        let mut data = Vec::new();
        let mut encoder = png::Encoder::new(&mut data, size, size);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&rgba(size)).unwrap();
        writer.finish().unwrap();
        data
    }

    #[test]
    fn tray_icon_fills_its_rgba_buffer() {
        let side = usize::try_from(ICON_SIZE).unwrap();
        assert_eq!(rgba(ICON_SIZE).len(), side * side * 4);
    }

    #[test]
    fn ico_is_current() {
        let expected = ico();
        if std::env::var_os("BLINK_WRITE_ICON").is_some() {
            std::fs::write(ICO_PATH, &expected).unwrap();
        }
        let actual = std::fs::read(ICO_PATH).unwrap();
        assert!(
            actual == expected,
            "crates/blink-app/assets/blink.ico is out of date; run `just icon`"
        );
    }
}
