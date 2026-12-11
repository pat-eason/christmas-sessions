//! Turns a square picture on black into a macOS app icon: the black goes, the
//! tile gets a clean rounded outline, a thin gold rim and a soft shadow.
//!
//! `christmas-sessions --make-icon assets/icon-source.png assets/icon.png`

use anyhow::{Context, Result, bail};
use image::{Rgba, RgbaImage};
use std::collections::VecDeque;

/// Canvas and tile size from Apple's icon grid.
const CANVAS: u32 = 1024;
const TILE: f32 = 824.0;
/// Width of the gold band, in canvas pixels.
const RIM: f32 = 9.0;

pub fn run(args: &[String]) -> Result<()> {
    let [input, output] = args else { bail!("--make-icon IN OUT") };
    let src = image::open(input).with_context(|| format!("reading {input}"))?.to_rgba8();
    let mask = background(&src);
    let (x0, y0, x1, y1) = extent(&mask, src.width()).context("the picture is all background")?;
    let shape = fit(&mask, src.width(), (x0, y0, x1, y1));
    log::info!("tile {}x{} at {x0},{y0}, corner exponent {shape:.2}", x1 - x0, y1 - y0);
    let icon = compose(&src, (x0, y0, x1, y1), shape);
    icon.save(output)?;
    Ok(())
}

/// Near-black pixels connected to the border. Dark parts inside the picture
/// (a night window, a shadow) are not connected, so they stay.
fn background(img: &RgbaImage) -> Vec<bool> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let dark = |x: usize, y: usize| {
        let p = img.get_pixel(x as u32, y as u32).0;
        p[0].max(p[1]).max(p[2]) < 24
    };
    let mut bg = vec![false; w * h];
    let mut todo: VecDeque<(usize, usize)> = VecDeque::new();
    for x in 0..w {
        todo.extend([(x, 0), (x, h - 1)]);
    }
    for y in 0..h {
        todo.extend([(0, y), (w - 1, y)]);
    }
    while let Some((x, y)) = todo.pop_front() {
        if bg[y * w + x] || !dark(x, y) {
            continue;
        }
        bg[y * w + x] = true;
        if x > 0 { todo.push_back((x - 1, y)) }
        if y > 0 { todo.push_back((x, y - 1)) }
        if x + 1 < w { todo.push_back((x + 1, y)) }
        if y + 1 < h { todo.push_back((x, y + 1)) }
    }
    bg
}

fn extent(bg: &[bool], w: u32) -> Option<(u32, u32, u32, u32)> {
    let h = bg.len() as u32 / w;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if !bg[(y * w + x) as usize] {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    (x0 < x1).then_some((x0, y0, x1, y1))
}

/// Superellipse |x|^n + |y|^n = 1, 0 at the centre and 1 on the outline.
fn squircle(u: f32, v: f32, n: f32) -> f32 {
    (u.abs().powf(n) + v.abs().powf(n)).powf(1.0 / n)
}

/// Picks the corner shape that best matches the tile as drawn.
fn fit(bg: &[bool], w: u32, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> f32 {
    let (cx, cy) = ((x0 + x1) as f32 * 0.5, (y0 + y1) as f32 * 0.5);
    let (hx, hy) = ((x1 - x0) as f32 * 0.5, (y1 - y0) as f32 * 0.5);
    let score = |n: f32| {
        let mut wrong = 0;
        for y in (y0..y1).step_by(3) {
            for x in (x0..x1).step_by(3) {
                let inside = squircle((x as f32 + 0.5 - cx) / hx, (y as f32 + 0.5 - cy) / hy, n) < 1.0;
                wrong += (inside == bg[(y * w + x) as usize]) as u32;
            }
        }
        wrong
    };
    (0..60).map(|i| 2.5 + i as f32 * 0.25).min_by_key(|n| score(*n)).unwrap_or(5.0)
}

fn compose(src: &RgbaImage, (x0, y0, x1, y1): (u32, u32, u32, u32), n: f32) -> RgbaImage {
    let mut out = RgbaImage::from_pixel(CANVAS, CANVAS, Rgba([0, 0, 0, 0]));
    let c = CANVAS as f32 * 0.5;
    let half = TILE * 0.5;
    let (sw, sh) = ((x1 - x0) as f32, (y1 - y0) as f32);
    // Sample the picture slightly inside its own edge, so no black fringe
    // from the original outline survives.
    let inset = 0.985;
    let sample = |u: f32, v: f32| -> [f32; 4] {
        let sx = x0 as f32 + (u * inset * 0.5 + 0.5) * sw - 0.5;
        let sy = y0 as f32 + (v * inset * 0.5 + 0.5) * sh - 0.5;
        let (ix, iy) = (sx.floor().max(0.0) as u32, sy.floor().max(0.0) as u32);
        let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
        let px = |x: u32, y: u32| src.get_pixel(x.min(src.width() - 1), y.min(src.height() - 1)).0.map(|v| v as f32);
        let (a, b, cc, d) = (px(ix, iy), px(ix + 1, iy), px(ix, iy + 1), px(ix + 1, iy + 1));
        std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (cc[k] * (1.0 - fx) + d[k] * fx) * fy)
    };
    for y in 0..CANVAS {
        for x in 0..CANVAS {
            // Four samples per pixel keep the outline and rim smooth.
            let mut acc = [0f32; 4];
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (u, v) = ((x as f32 + ox - c) / half, (y as f32 + oy - c) / half);
                let r = squircle(u, v, n);
                // Soft shadow below the tile, as macOS icons carry.
                let shadow_r = squircle(u, v - 0.035, n);
                let shadow = (1.0 - ((shadow_r - 0.97) / 0.06).clamp(0.0, 1.0)).powi(2) * 0.42;
                if r >= 1.0 {
                    acc[3] += shadow * 255.0;
                    continue;
                }
                let mut px = sample(u, v);
                // Distance in from the outline, in canvas pixels (roughly).
                let depth = (1.0 - r) * half;
                if depth < RIM {
                    // Brushed gold: brighter towards the top-left, a fine
                    // highlight along the outer edge, darker where it meets the picture.
                    let t = depth / RIM;
                    let light = 0.5 + 0.5 * (-(u + v) * 0.7).tanh();
                    let edge = (1.0 - (depth / 2.2).min(1.0)) * 0.45;
                    let inner = ((t - 0.75) / 0.25).clamp(0.0, 1.0) * 0.35;
                    let base = [178.0, 124.0, 46.0];
                    let shine = [246.0, 204.0, 118.0];
                    let k = (0.35 + 0.65 * light + edge - inner).clamp(0.0, 1.3);
                    let gold: [f32; 3] = std::array::from_fn(|i| (base[i] + (shine[i] - base[i]) * (k - 0.35).max(0.0)) * k.min(1.0).max(0.55));
                    // A whisper of the picture under the rim keeps it from looking pasted on.
                    for i in 0..3 {
                        px[i] = gold[i] * 0.9 + px[i] * 0.1;
                    }
                } else if depth < RIM + 3.0 {
                    // Thin dark line where the rim meets the picture.
                    let t = (depth - RIM) / 3.0;
                    for v in px.iter_mut().take(3) {
                        *v *= 0.55 + 0.45 * t;
                    }
                }
                px[3] = 255.0;
                for i in 0..4 {
                    acc[i] += px[i];
                }
            }
            let a = acc[3] / 4.0;
            let p = if a > 0.0 {
                // Colour is averaged over covered samples only; shadow samples are black.
                let covered = acc[3] / 255.0;
                let rgb: [f32; 3] = std::array::from_fn(|i| acc[i] / covered.max(1e-3));
                [rgb[0], rgb[1], rgb[2], a]
            } else {
                [0.0; 4]
            };
            out.put_pixel(x, y, Rgba(p.map(|v| v.round().clamp(0.0, 255.0) as u8)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_is_removed_but_dark_detail_inside_stays() {
        // A light tile on black, with a black square in its middle.
        let mut img = RgbaImage::from_pixel(100, 100, Rgba([0, 0, 0, 255]));
        for y in 10..90 {
            for x in 10..90 {
                let inner = (40..60).contains(&x) && (40..60).contains(&y);
                img.put_pixel(x, y, if inner { Rgba([0, 0, 0, 255]) } else { Rgba([200, 120, 60, 255]) });
            }
        }
        let bg = background(&img);
        assert!(bg[0] && bg[5 * 100 + 50], "border black is background");
        assert!(!bg[50 * 100 + 50], "black inside the tile is kept");
        assert_eq!(extent(&bg, 100), Some((10, 10, 90, 90)));
    }

    #[test]
    fn the_icon_is_transparent_outside_and_gold_at_the_edge() {
        let mut img = RgbaImage::from_pixel(200, 200, Rgba([0, 0, 0, 255]));
        for y in 0..200u32 {
            for x in 0..200u32 {
                if squircle((x as f32 - 100.0) / 80.0, (y as f32 - 100.0) / 80.0, 5.0) < 1.0 {
                    img.put_pixel(x, y, Rgba([40, 90, 160, 255]));
                }
            }
        }
        let bg = background(&img);
        let ext = extent(&bg, 200).unwrap();
        let n = fit(&bg, 200, ext);
        assert!((n - 5.0).abs() < 0.8, "fitted corner exponent {n}");
        let icon = compose(&img, ext, n);
        assert_eq!(icon.get_pixel(5, 5).0[3], 0, "corner is clear");
        assert_eq!(icon.get_pixel(512, 512).0, [40, 90, 160, 255], "middle is the picture");
        let rim = icon.get_pixel(512, (512.0 - TILE / 2.0 + 3.0) as u32).0;
        assert!(rim[0] > rim[2] + 60 && rim[3] == 255, "top edge is gold: {rim:?}");
    }
}
