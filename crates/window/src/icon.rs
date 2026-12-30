//! The icon next to the clock, drawn here for places that do not take it from a
//! theme: a remote control, struck through when phones control nothing.

/// What the icon lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    /// White on a square: blue, or grey when paused. Fits any background.
    #[cfg_attr(windows, allow(dead_code))]
    Square,
    /// Only the shape, in white for a dark taskbar.
    #[cfg_attr(not(windows), allow(dead_code))]
    White,
    /// The same in black for a light one.
    #[cfg_attr(not(windows), allow(dead_code))]
    Black,
}

/// Red, green, blue and opacity of each point of a square.
pub fn draw(size: usize, running: bool, look: Look) -> Vec<u8> {
    const FINE: usize = 4;
    // Without a square around it the shape may be larger.
    let zoom = if look == Look::Square { 512.0 } else { 384.0 };
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0u32; 4];
            for part in 0..FINE * FINE {
                let at = |n: usize, part: usize| {
                    ((n as f32 + (part as f32 + 0.5) / FINE as f32) / size as f32 - 0.5) * zoom
                };
                if let Some(color) = color(at(x, part % FINE), at(y, part / FINE), running, look) {
                    (0..3).for_each(|i| sum[i] += u32::from(color[i]));
                    sum[3] += 1;
                }
            }
            let inside = sum[3].max(1);
            out.extend(sum[..3].iter().map(|s| (s / inside) as u8));
            out.push((sum[3] * 255 / (FINE * FINE) as u32) as u8);
        }
    }
    out
}

/// The color at a place from -256 to 256.
fn color(x: f32, y: f32, running: bool, look: Look) -> Option<[u8; 3]> {
    let (shape, ground) = match look {
        Look::Square => ([255; 3], Some(if running { [0x25, 0x63, 0xd9] } else { [0x6b, 0x6e, 0x75] })),
        Look::White => ([255; 3], None),
        Look::Black => ([0; 3], None),
    };
    // The stroke runs across the remote control, with a gap on both sides.
    let (along, across) = ((x + y) / 2f32.sqrt(), (x - y).abs() / 2f32.sqrt());
    let struck = !running && across <= 18.0 && along.abs() <= 215.0;
    let gap = !running && across <= 46.0;
    if struck || !gap && is_remote(x, y) {
        return Some(shape);
    }
    ground.filter(|_| rounded(x, y, 256.0, 256.0, 100.0))
}

/// `icon.svg` of the web client.
fn is_remote(x: f32, y: f32) -> bool {
    let (sin, cos) = 38f32.to_radians().sin_cos();
    let (x, y) = (x * cos + y * sin, y * cos - x * sin);
    rounded(x, y, 80.0, 172.0, 80.0) && x.hypot(y + 84.0) > 46.0 && !rounded(x, y - 58.0, 20.0, 46.0, 20.0)
}

/// Within a rectangle around the middle with round corners.
fn rounded(x: f32, y: f32, half_width: f32, half_height: f32, round: f32) -> bool {
    let away = |v: f32, half: f32| (v.abs() - half + round).max(0.0);
    away(x, half_width).hypot(away(y, half_height)) <= round
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_differ_and_have_round_corners() {
        let at = |icon: &[u8], x: usize, y: usize| -> [u8; 4] {
            icon[(y * 64 + x) * 4..][..4].try_into().unwrap()
        };
        let (on, off) = (draw(64, true, Look::Square), draw(64, false, Look::Square));
        assert_eq!(on.len(), 64 * 64 * 4);
        assert_eq!(at(&on, 0, 0)[3], 0);
        assert_eq!((at(&on, 8, 32), at(&off, 8, 32)), ([0x25, 0x63, 0xd9, 255], [0x6b, 0x6e, 0x75, 255]));
        // The body between the two holes, and the upper hole.
        assert_eq!(at(&on, 32, 32), [255; 4]);
        assert_eq!(at(&on, 38, 24), [0x25, 0x63, 0xd9, 255]);
        let white = draw(64, true, Look::White);
        assert_eq!((at(&white, 2, 32)[3], at(&white, 32, 32)), (0, [255; 4]));
        assert_eq!(at(&draw(64, true, Look::Black), 32, 32), [0, 0, 0, 255]);
        assert_ne!(white, draw(64, false, Look::White));
    }
}
