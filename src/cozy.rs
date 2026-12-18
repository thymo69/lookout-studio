//! Cozy backlight: a quick, coarse sample of what's on screen around the top-centre panel,
//! turned into a soft, warm glow colour that sits well with whatever is behind it.
//! Lookout's own overlay is excluded from capture, so it samples the real background.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

pub static COLOUR: Mutex<[u8; 3]> = Mutex::new([150, 110, 190]);
/// Set while a panel or card is open, so the sampler only works when it's needed.
pub static WANTED: AtomicBool = AtomicBool::new(false);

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
        loop {
            std::thread::sleep(Duration::from_millis(500));
            if !WANTED.load(Ordering::Relaxed) {
                continue;
            }
            let Ok(img) = g.grab() else { continue };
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
