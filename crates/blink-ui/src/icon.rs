//! The blink icon, drawn in code so the binaries carry no image file or
//! decoder: a closed eye in flat amber on a transparent background. Strokes
//! are 2 px wide at the 16 px tray size.

use eframe::egui::Color32;

/// The icon's only color.
pub const AMBER: Color32 = Color32::from_rgb(0xF5, 0xA6, 0x23);

/// Samples per pixel along each axis.
const SUPERSAMPLE: u32 = 8;

/// Radius of the circle the eyelid is an arc of, as a fraction of the side.
const LID_RADIUS: f32 = 0.42;
/// How far the eyelid runs either side of straight down, in radians.
const LID_HALF_ANGLE: f32 = 64.0_f32.to_radians();
/// Width of every stroke.
const STROKE: f32 = 0.125;
/// Angle of the outer lashes either side of the middle one, in radians.
const LASH_ANGLE: f32 = 30.0_f32.to_radians();
/// How far lashes reach past the eyelid's centerline.
const LASH_LENGTH: f32 = 0.16;

/// The icon, `size` pixels square, as row-major non-premultiplied RGBA:
/// [`AMBER`] everywhere, with coverage in alpha. `size` is at most 8191.
#[must_use]
pub fn rgba(size: u32) -> Vec<u8> {
    let eye = Eye::new();
    let samples = SUPERSAMPLE * SUPERSAMPLE;
    let span = f32::from(u16::try_from(size * SUPERSAMPLE).unwrap_or(u16::MAX));
    let at = |pixel: u32, sub: u32| {
        let index = u16::try_from(pixel * SUPERSAMPLE + sub).unwrap_or(u16::MAX);
        (f32::from(index) + 0.5) / span
    };
    let [r, g, b, _] = AMBER.to_array();
    let mut pixels = Vec::with_capacity(usize::try_from(size * size * 4).unwrap_or(0));
    for y in 0..size {
        for x in 0..size {
            let mut covered = 0;
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    if eye.contains(at(x, sx), at(y, sy)) {
                        covered += 1;
                    }
                }
            }
            let alpha = u8::try_from(covered * 255 / samples).unwrap_or(u8::MAX);
            pixels.extend([r, g, b, alpha]);
        }
    }
    pixels
}

/// The eye's geometry in `0..1` across the icon, centered vertically.
struct Eye {
    /// Center of the eyelid's circle, above the icon.
    center: (f32, f32),
}

impl Eye {
    fn new() -> Self {
        let top = LID_RADIUS.mul_add(LID_HALF_ANGLE.cos(), -STROKE / 2.0);
        let bottom = LID_RADIUS + LASH_LENGTH + STROKE / 2.0;
        Self {
            center: (0.5, 0.5 - f32::midpoint(top, bottom)),
        }
    }

    /// The point `radius` from the circle's center at `angle` from straight
    /// down, positive to the right.
    fn polar(&self, angle: f32, radius: f32) -> (f32, f32) {
        let (cx, cy) = self.center;
        (
            radius.mul_add(angle.sin(), cx),
            radius.mul_add(angle.cos(), cy),
        )
    }

    fn contains(&self, x: f32, y: f32) -> bool {
        let (dx, dy) = (x - self.center.0, y - self.center.1);
        let lid = if dx.atan2(dy).abs() <= LID_HALF_ANGLE {
            (dx.hypot(dy) - LID_RADIUS).abs()
        } else {
            let end = |side: f32| distance((x, y), self.polar(side * LID_HALF_ANGLE, LID_RADIUS));
            end(1.0).min(end(-1.0))
        };
        lid <= STROKE / 2.0
            || [0.0, LASH_ANGLE, -LASH_ANGLE].into_iter().any(|angle| {
                let from = self.polar(angle, LID_RADIUS);
                let to = self.polar(angle, LID_RADIUS + LASH_LENGTH);
                segment_distance((x, y), from, to) <= STROKE / 2.0
            })
    }
}

fn distance((x0, y0): (f32, f32), (x1, y1): (f32, f32)) -> f32 {
    (x1 - x0).hypot(y1 - y0)
}

/// Distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (px, py) = (p.0 - a.0, p.1 - a.1);
    let (bx, by) = (b.0 - a.0, b.1 - a.1);
    let t = (px.mul_add(bx, py * by) / bx.mul_add(bx, by * by)).clamp(0.0, 1.0);
    distance(p, (bx.mul_add(t, a.0), by.mul_add(t, a.1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(pixels: &[u8], size: u32, x: u32, y: u32) -> u8 {
        pixels[usize::try_from((y * size + x) * 4 + 3).unwrap()]
    }

    #[test]
    fn is_an_amber_eye_on_a_transparent_square() {
        let size = 64;
        let pixels = rgba(size);
        assert_eq!(pixels.len(), 64 * 64 * 4);
        assert!(
            pixels
                .chunks(4)
                .all(|pixel| pixel[..3] == AMBER.to_array()[..3])
        );
        for (x, y) in [(0, 0), (63, 0), (0, 63), (63, 63), (32, 8), (32, 26)] {
            assert_eq!(alpha(&pixels, size, x, y), 0, "clear at ({x}, {y})");
        }
        // The middle lash hangs straight down from the bottom of the lid.
        let (lid, lash) = (0..size)
            .filter(|&y| alpha(&pixels, size, 31, y) == 255)
            .fold((size, 0), |(first, last), y| (first.min(y), last.max(y)));
        assert!(lash > lid + 8, "lid at {lid}, lash to {lash}");
        let edge = (0..size)
            .map(|x| alpha(&pixels, size, x, 32))
            .find(|&a| a > 0);
        assert!(
            edge.is_some_and(|a| a < 255),
            "antialiased edge, got {edge:?}"
        );
    }

    #[test]
    fn tray_size_strokes_are_two_pixels_wide() {
        let pixels = rgba(16);
        let lash: Vec<u8> = (0..16).map(|x| alpha(&pixels, 16, x, 10)).collect();
        assert_eq!(lash[6..10], [0, 255, 255, 0], "{lash:?}");
    }
}
