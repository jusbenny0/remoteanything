//! The icon next to the clock, drawn here: a mouse on blue, or two bars on grey
//! when phones control nothing.

/// Red, green, blue and opacity of each point of a square.
pub fn draw(size: usize, running: bool) -> Vec<u8> {
    const FINE: usize = 4;
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0u32; 4];
            for part in 0..FINE * FINE {
                let at = |n: usize, part: usize| (n as f32 + (part as f32 + 0.5) / FINE as f32) / size as f32;
                if let Some(color) = color(at(x, part % FINE), at(y, part / FINE), running) {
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

/// The color at a place from 0 to 1.
fn color(x: f32, y: f32, running: bool) -> Option<[u8; 3]> {
    const WHITE: [u8; 3] = [255; 3];
    let within = |left: f32, top: f32, right: f32, bottom: f32, round: f32| {
        let away = |v: f32, low: f32, high: f32| (low + round - v).max(v - high + round).max(0.0);
        away(x, left, right).hypot(away(y, top, bottom)) <= round
    };
    if !within(0.02, 0.02, 0.98, 0.98, 0.2) {
        return None;
    }
    Some(match running {
        true if !within(0.29, 0.14, 0.71, 0.86, 0.21) => [0x1f, 0x60, 0xb8],
        // The left button.
        true if x < 0.47 && y < 0.45 => [0x9c, 0xc3, 0xf5],
        true => WHITE,
        false if within(0.27, 0.25, 0.43, 0.75, 0.04) || within(0.57, 0.25, 0.73, 0.75, 0.04) => WHITE,
        false => [0x6b, 0x6e, 0x75],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_icons_differ_and_have_round_corners() {
        let (on, off) = (draw(32, true), draw(32, false));
        assert_eq!((on.len(), off.len()), (32 * 32 * 4, 32 * 32 * 4));
        let at = |icon: &[u8], x: usize, y: usize| -> [u8; 4] {
            icon[(y * 32 + x) * 4..][..4].try_into().unwrap()
        };
        assert_eq!(at(&on, 0, 0)[3], 0);
        assert_eq!(at(&on, 16, 24), [255; 4]);
        assert_eq!(at(&on, 4, 16), [0x1f, 0x60, 0xb8, 255]);
        assert_eq!(at(&off, 4, 16), [0x6b, 0x6e, 0x75, 255]);
    }
}
