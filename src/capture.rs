//! Screen capture, downscaling and a cheap "did anything change" check.

use image::{imageops::FilterType, RgbaImage};

pub struct Grabber {
    monitor: xcap::Monitor,
}

pub struct ScreenInfo {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Grabber {
    pub fn new(index: usize) -> anyhow::Result<Self> {
        let mut all = xcap::Monitor::all()?;
        if all.is_empty() {
            anyhow::bail!("no monitor found");
        }
        let i = index.min(all.len() - 1);
        Ok(Self { monitor: all.swap_remove(i) })
    }

    /// Monitor position and size in logical points (what the window system uses).
    pub fn info(&self) -> ScreenInfo {
        let scale = self.monitor.scale_factor().unwrap_or(1.0).max(0.5);
        ScreenInfo {
            x: self.monitor.x().unwrap_or(0) as f32 / scale,
            y: self.monitor.y().unwrap_or(0) as f32 / scale,
            width: self.monitor.width().unwrap_or(1920) as f32 / scale,
            height: self.monitor.height().unwrap_or(1080) as f32 / scale,
        }
    }

    pub fn grab(&self) -> anyhow::Result<RgbaImage> {
        Ok(self.monitor.capture_image()?)
    }
}

pub fn downscale(img: &RgbaImage, max_w: u32) -> RgbaImage {
    if img.width() <= max_w || max_w == 0 {
        return img.clone();
    }
    let h = (img.height() as f32 * max_w as f32 / img.width() as f32).round().max(1.0) as u32;
    image::imageops::resize(img, max_w, h, FilterType::Triangle)
}

pub const THUMB_W: u32 = 64;
pub const THUMB_H: u32 = 36;

/// 64x36 grey thumbnail used only for change detection.
pub fn thumb(img: &RgbaImage) -> Vec<u8> {
    let small = image::imageops::resize(img, THUMB_W, THUMB_H, FilterType::Triangle);
    small
        .pixels()
        .map(|p| ((p[0] as u32 * 30 + p[1] as u32 * 59 + p[2] as u32 * 11) / 100) as u8)
        .collect()
}

/// Mean absolute brightness difference between two thumbnails (0..255).
pub fn change_amount(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 255.0;
    }
    let sum: u32 = a.iter().zip(b).map(|(x, y)| (*x as i32 - *y as i32).unsigned_abs()).sum();
    sum as f32 / a.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_images_have_zero_change() {
        let img = RgbaImage::from_pixel(200, 120, image::Rgba([10, 20, 30, 255]));
        let t = thumb(&img);
        assert_eq!(change_amount(&t, &t), 0.0);
    }

    #[test]
    fn different_images_change() {
        let a = thumb(&RgbaImage::from_pixel(200, 120, image::Rgba([0, 0, 0, 255])));
        let b = thumb(&RgbaImage::from_pixel(200, 120, image::Rgba([200, 200, 200, 255])));
        assert!(change_amount(&a, &b) > 150.0);
    }

    #[test]
    fn downscale_keeps_aspect() {
        let img = RgbaImage::new(2000, 1000);
        let s = downscale(&img, 1000);
        assert_eq!((s.width(), s.height()), (1000, 500));
        assert_eq!(downscale(&img, 4000).width(), 2000);
    }
}
