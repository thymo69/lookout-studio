//! Cozy backlight: a quick, coarse sample of what's on screen around the top-centre panel,
//! turned into a soft, warm glow colour that sits well with whatever is behind it.
//! Lookout's own overlay is excluded from capture, so it samples the real background.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

pub static COLOUR: Mutex<[u8; 3]> = Mutex::new([150, 110, 190]);
/// Set while a panel or card is open, so the sampler only works when it's needed.
pub static WANTED: AtomicBool = AtomicBool::new(false);
/// While the input line is open: its screen rectangle in physical pixels (x0, y0, x1, y1).
pub static LINE_AREA: Mutex<Option<[i32; 4]>> = Mutex::new(None);
/// What is behind the line: the average colour of each of `LINE_COLS` vertical slices, left to
/// right, for the line's rectangle as it was when sampled (empty until the first sample).
pub static BEHIND: Mutex<([i32; 4], Vec<[u8; 3]>)> = Mutex::new(([0; 4], Vec::new()));
pub const LINE_COLS: usize = 96;

/// Text over a background colour: its inverse, pushed away from the background's brightness so it
/// always reads (a mid-grey's inverse is mid-grey too).
pub fn inverse_text(bg: [u8; 3]) -> [u8; 3] {
    let lum = 0.2126 * bg[0] as f32 + 0.7152 * bg[1] as f32 + 0.0722 * bg[2] as f32;
    let inv = [255 - bg[0], 255 - bg[1], 255 - bg[2]];
    // the nearer mid-grey, the harder the push towards black or white
    let k = 0.5 + 0.4 * (1.0 - (lum - 128.0).abs() / 128.0);
    let to = if lum > 128.0 { 0.0 } else { 255.0 };
    [0, 1, 2].map(|i| (inv[i] as f32 * (1.0 - k) + to * k).round() as u8)
}

/// Sample the columns of `area` from a screen grab.
fn sample_line(img: &image::RgbaImage, area: [i32; 4]) -> Vec<[u8; 3]> {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let [x0, y0, x1, y1] = [area[0].clamp(0, w - 1), area[1].clamp(0, h - 1), area[2].clamp(1, w), area[3].clamp(1, h)];
    if x1 <= x0 || y1 <= y0 {
        return Vec::new();
    }
    (0..LINE_COLS)
        .map(|c| {
            let xa = x0 + (x1 - x0) * c as i32 / LINE_COLS as i32;
            let xb = (x0 + (x1 - x0) * (c as i32 + 1) / LINE_COLS as i32).max(xa + 1);
            let mut sum = [0u32; 3];
            let mut n = 0u32;
            for y in (y0..y1).step_by(((y1 - y0) / 6).max(1) as usize) {
                for x in (xa..xb).step_by(((xb - xa) / 3).max(1) as usize) {
                    let p = img.get_pixel(x as u32, y as u32).0;
                    for i in 0..3 {
                        sum[i] += p[i] as u32;
                    }
                    n += 1;
                }
            }
            [0, 1, 2].map(|i| (sum[i] / n.max(1)) as u8)
        })
        .collect()
}

#[allow(dead_code)]
pub fn get() -> [u8; 3] {
    *COLOUR.lock().unwrap()
}

/// Average colour -> cozy glow: keep the hue, give it some colour but not too much, a medium
/// brightness so it glows on dark and light screens, and a touch of warm amber.
pub fn cozy(avg: [f32; 3]) -> [u8; 3] {
    let (r, g, b) = (avg[0] / 255.0, avg[1] / 255.0, avg[2] / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = if d < 1e-4 {
        0.75 // grey screens get a soft violet
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s0 = if max > 0.0 { d / max } else { 0.0 };
    let s = (s0 * 1.4).clamp(0.3, 0.65);
    let v = 0.72;
    if d < 1e-4 {
        h = 0.75;
    }
    let (r, g, b) = hsv(h, s, v);
    let warm = [255.0, 176.0, 120.0];
    let m = |c: f32, w: f32| (c * 255.0 * 0.75 + w * 0.25).round().clamp(0.0, 255.0) as u8;
    [m(r, warm[0]), m(g, warm[1]), m(b, warm[2])]
}

fn hsv(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// Background sampler: twice a second while wanted, average a coarse grid over the top-centre
/// third of the screen (where the panel and cards appear) and ease the colour towards it.
pub fn spawn() {
    std::thread::spawn(|| {
        let Ok(g) = crate::capture::Grabber::new(0) else { return };
        let mut tick = 0u32;
        loop {
            // four times a second while the line is open (its text follows what's behind it),
            // twice a second for the glow
            std::thread::sleep(Duration::from_millis(250));
            tick += 1;
            let line = *LINE_AREA.lock().unwrap();
            let glow = WANTED.load(Ordering::Relaxed) && tick % 2 == 0;
            if line.is_none() && !glow {
                continue;
            }
            let Ok(img) = g.grab() else { continue };
            if let Some(area) = line {
                *BEHIND.lock().unwrap() = (area, sample_line(&img, area));
            }
            if !glow {
                continue;
            }
            let (w, h) = (img.width(), img.height());
            let (x0, x1) = (w / 4, w * 3 / 4);
            let y1 = h / 2;
            let mut sum = [0f32; 3];
            let mut n = 0f32;
            for y in (0..y1).step_by(24) {
                for x in (x0..x1).step_by(24) {
                    let p = img.get_pixel(x, y).0;
                    sum[0] += p[0] as f32;
                    sum[1] += p[1] as f32;
                    sum[2] += p[2] as f32;
                    n += 1.0;
                }
            }
            if n == 0.0 {
                continue;
            }
            let target = cozy([sum[0] / n, sum[1] / n, sum[2] / n]);
            let mut c = COLOUR.lock().unwrap();
            for i in 0..3 {
                c[i] = (c[i] as f32 * 0.5 + target[i] as f32 * 0.5) as u8;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::cozy;
    #[test]
    fn text_inverts_and_always_reads() {
        let lum = |c: [u8; 3]| 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
        for bg in [[0, 0, 0], [255, 255, 255], [128, 128, 128], [30, 30, 40], [230, 200, 120], [60, 140, 220]] {
            let t = super::inverse_text(bg);
            assert!((lum(t) - lum(bg)).abs() > 90.0, "{bg:?} -> {t:?}");
        }
    }

    #[test]
    fn cozy_colours_are_soft_and_warm() {
        for avg in [[0.0, 0.0, 0.0], [255.0, 255.0, 255.0], [20.0, 40.0, 200.0], [200.0, 30.0, 30.0], [30.0, 160.0, 60.0]] {
            let c = cozy(avg);
            let max = *c.iter().max().unwrap() as f32;
            let min = *c.iter().min().unwrap() as f32;
            assert!(max > 120.0 && max < 240.0, "{avg:?} -> {c:?}");
            assert!(max - min > 30.0, "{avg:?} -> {c:?} has no colour");
        }
    }
}
