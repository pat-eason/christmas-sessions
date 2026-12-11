//! Numbered badges on screenshots, for the user guide.
//!
//! `christmas-sessions --annotate in.png out.png 300,822,1 525,822,2`

use anyhow::{Context, Result};
use image::RgbaImage;

const GOLD: [f32; 3] = [235.0, 181.0, 99.0];
const INK: [f32; 3] = [34.0, 20.0, 10.0];

/// Digits on a 5 by 7 grid, one row per byte, high bit on the left.
const DIGITS: [[u8; 7]; 10] = [
    [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
    [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
    [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
    [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
    [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
    [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
    [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
    [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
    [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
    [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
];

pub fn run(args: &[String]) -> Result<()> {
    let [input, output, marks @ ..] = args else { anyhow::bail!("--annotate IN OUT x,y,n ...") };
    let mut img = image::open(input).with_context(|| format!("reading {input}"))?.to_rgba8();
    for m in marks {
        let v: Vec<u32> = m.split(',').map(str::parse).collect::<Result<_, _>>().with_context(|| format!("bad mark {m}"))?;
        let [x, y, n] = v[..] else { anyhow::bail!("marks are x,y,number: {m}") };
        badge(&mut img, x as f32, y as f32, n);
    }
    img.save(output)?;
    Ok(())
}

fn blend(img: &mut RgbaImage, x: i32, y: i32, c: [f32; 3], a: f32) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 || a <= 0.0 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    for k in 0..3 {
        p.0[k] = (p.0[k] as f32 * (1.0 - a) + c[k] * a).round() as u8;
    }
}

fn badge(img: &mut RgbaImage, cx: f32, cy: f32, n: u32) {
    let text = n.to_string();
    let scale = 3.0;
    let width = text.len() as f32 * 6.0 * scale - scale;
    let r = (width * 0.5 + 9.0).max(17.0);
    // Shadow, dark ring, gold face; four samples per pixel for smooth edges.
    for y in (cy - r - 6.0) as i32..=(cy + r + 6.0) as i32 {
        for x in (cx - r - 6.0) as i32..=(cx + r + 6.0) as i32 {
            let cover = |radius: f32, dy: f32| {
                [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                    .iter()
                    .filter(|(ox, oy)| ((x as f32 + ox - cx).powi(2) + (y as f32 + oy - cy - dy).powi(2)).sqrt() < radius)
                    .count() as f32
                    / 4.0
            };
            blend(img, x, y, [0.0; 3], cover(r + 3.0, 2.5) * 0.35);
            blend(img, x, y, INK, cover(r + 2.0, 0.0));
            blend(img, x, y, GOLD, cover(r, 0.0));
        }
    }
    let x0 = cx - width * 0.5;
    let y0 = cy - 3.5 * scale;
    for (i, ch) in text.chars().enumerate() {
        let rows = DIGITS[ch.to_digit(10).unwrap_or(0) as usize];
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) != 0 {
                    let (px, py) = (x0 + (i as f32 * 6.0 + col as f32) * scale, y0 + row as f32 * scale);
                    for dy in 0..scale as i32 {
                        for dx in 0..scale as i32 {
                            blend(img, px as i32 + dx, py as i32 + dy, INK, 1.0);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn badges_land_where_asked_and_nowhere_else() {
        let mut img = RgbaImage::from_pixel(200, 100, Rgba([10, 10, 10, 255]));
        badge(&mut img, 50.0, 50.0, 7);
        let gold = |x, y| img.get_pixel(x, y).0[0] > 150;
        assert!(gold(50 - 14, 50), "face of the badge");
        assert!(!gold(150, 50), "far away is untouched");
        assert!(!gold(50, 50) || !gold(51, 46), "a digit is drawn in the middle");
    }
}
