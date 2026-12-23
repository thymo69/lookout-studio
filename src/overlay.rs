//! The click-through overlay: a humming neon border glow, a small control notch at the top
//! middle, a violet torch flare while the model works, and optional detection outlines.

use crate::agent::Shared;
use crate::model::Detection;
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

pub struct Overlay {
    shared: Arc<Shared>,
    font: f32,
    input: String,
    pill_rect: Rect,
    passthrough: bool,
    act_hold: f32,
    /// the border glow's audio level, smoothed (fast up, slow down)
    glow: f32,
    /// the loudest recent level (dBFS), falling slowly: the glow's auto-gain
    glow_peak: f32,
    was_ask: bool,
    cursor: Pos2,
    drop_rect: Rect,
    #[allow(dead_code)]
    drop_open: f32,
    #[allow(dead_code)]
    drop_h: f32,
    ai_pos: Option<Pos2>,
    ai_trail: Vec<Pos2>,
    recent: Vec<String>,
    focus_req: bool,
    /// where the orb is this frame; hovering it opens the line
    orb_rect: Rect,
    /// the line was opened by hovering the orb (closes again when the pointer leaves)
    hover_open: bool,
    hover_left: Option<f32>,
    hover_focused: bool,
    ask_since: f32,
    traces: Vec<Trace>,
    traces_for: Vec2,
    confirm_since: Option<f32>,
    #[allow(dead_code)]
    panel_seen: Rect,
    panel_top: f32,
    card_top: f32,
    card_seen: Rect,
    #[allow(dead_code)]
    menu_h: f32,
    line_hidden: bool,
    mist: Vec<egui::TextureHandle>,
    line_rect: Rect,
    line_shaped: bool,
    line_sig: u64,
    /// the endless mix's window
    endless: crate::endless_view::Window,
}

impl Overlay {
    pub fn new(shared: Arc<Shared>, font: f32) -> Self {
        Self { shared, font, input: String::new(), pill_rect: Rect::NOTHING, passthrough: true, act_hold: 0.0, glow: 0.0, glow_peak: -60.0, was_ask: false, cursor: Pos2::new(-1.0, -1.0), drop_rect: Rect::NOTHING, drop_open: 0.0, drop_h: 0.0, ai_pos: None, ai_trail: Vec::new(), recent: Vec::new(), focus_req: false, orb_rect: Rect::NOTHING, hover_open: false, hover_left: None, hover_focused: false, ask_since: 0.0, traces: Vec::new(), traces_for: Vec2::ZERO, confirm_since: None, panel_seen: Rect::NOTHING, panel_top: 200.0, card_top: 200.0, card_seen: Rect::NOTHING, menu_h: 0.0, line_hidden: false, mist: Vec::new(), line_rect: Rect::NOTHING, line_shaped: false, line_sig: 0, endless: Default::default() }
    }
}

/// Started with --capturable: our windows may show in screenshots.
pub static CAPTURABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---------- glow ----------

const VIOLET: [u8; 3] = [132, 104, 196];
const LILAC: [u8; 3] = [170, 148, 208];
const FOG: [u8; 3] = [112, 100, 140];

#[allow(dead_code)]
const NEON: [[u8; 3]; 4] = [[72, 226, 255], [96, 150, 255], [150, 116, 255], [196, 150, 255]];

/// Smooth walk round the neon palette; `phase` wraps every 1.0.
#[allow(dead_code)]
pub fn neon(phase: f32) -> [u8; 3] {
    let p = phase.rem_euclid(1.0) * NEON.len() as f32;
    let i = p.floor() as usize % NEON.len();
    let f = p - p.floor();
    let (a, b) = (NEON[i], NEON[(i + 1) % NEON.len()]);
    std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * f) as u8)
}

fn mix(a: [u8; 3], b: [u8; 3], f: f32) -> [u8; 3] {
    std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * f.clamp(0.0, 1.0)) as u8)
}

fn col(c: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Fade profile from the screen edge inwards: (distance 0..1, strength 0..1).
const ROWS: [(f32, f32); 4] = [(0.0, 1.0), (0.16, 0.5), (0.5, 0.14), (1.0, 0.0)];

/// One glowing edge: a strip from `a` to `b`, bleeding `th` points inwards, built from
/// segments so the colour and strength can change along the edge.
#[allow(clippy::too_many_arguments)]
fn edge(mesh: &mut egui::Mesh, a: Pos2, b: Pos2, inward: Vec2, th: f32, seg: f32, mut at: impl FnMut(f32) -> ([u8; 3], f32, f32)) {
    let len = (b - a).length();
    let n = (len / seg).ceil().max(1.0) as usize;
    let dir = (b - a) / len.max(1.0);
    let mut prev: Option<[u32; 4]> = None;
    for k in 0..=n {
        let along = (k as f32 / n as f32) * len;
        let (c, alpha, depth) = at(along);
        let base = a + dir * along;
        let mut idx = [0u32; 4];
        for (r, (d, s)) in ROWS.iter().enumerate() {
            let pos = base + inward * (th * depth * d);
            idx[r] = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos, col(c, alpha * s));
        }
        if let Some(p) = prev {
            for r in 0..3 {
                mesh.add_triangle(p[r], p[r + 1], idx[r]);
                mesh.add_triangle(p[r + 1], idx[r + 1], idx[r]);
            }
        }
        prev = Some(idx);
    }
}

/// Four-sided glow. `at(side_phase, along)` gives colour, strength and depth factor.
fn glow(painter: &egui::Painter, s: Rect, th: f32, at: &mut dyn FnMut(f32, f32) -> ([u8; 3], f32, f32)) {
    let mut mesh = egui::Mesh::default();
    let (tl, tr, br, bl) = (s.left_top(), s.right_top(), s.right_bottom(), s.left_bottom());
    edge(&mut mesh, tl, tr, Vec2::new(0.0, 1.0), th, 48.0, |x| at(0.0, x));
    edge(&mut mesh, tr, br, Vec2::new(-1.0, 0.0), th, 48.0, |y| at(0.25, y + s.width()));
    edge(&mut mesh, br, bl, Vec2::new(0.0, -1.0), th, 48.0, |x| at(0.5, x + s.width() + s.height()));
    edge(&mut mesh, bl, tl, Vec2::new(1.0, 0.0), th, 48.0, |y| at(0.75, y + s.width() * 2.0 + s.height()));
    painter.add(egui::Shape::mesh(mesh));
}

/// Cheap repeatable noise, 0..1.
pub fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 0x0100_0000 as f32
}

/// A failing bulb: a faint electrical buzz, and every so often a short stutter of dips.
pub fn flicker(t: f32) -> f32 {
    let cycle = 29.0;
    let n = (t / cycle).floor().max(0.0) as u32;
    let start = 2.0 + hash(n.wrapping_mul(7).wrapping_add(1)) * 8.0;
    let local = t - n as f32 * cycle - start;
    let mut f = 1.0 - 0.015 * (t * 47.0).sin().abs();
    if (0.0..0.9).contains(&local) {
        let step = (local * 16.0) as u32;
        if hash(n.wrapping_mul(131).wrapping_add(step)) > 0.45 {
            f *= 0.6 + 0.15 * hash(n.wrapping_mul(17).wrapping_add(step));
        }
    }
    f.clamp(0.0, 1.0)
}

/// Fog creeping in unevenly from the screen edges over a slight darkening, with faint grain in it.
pub fn draw_fog(painter: &egui::Painter, screen: Rect, t: f32, k: f32) {
    // only a breath of darkness at the very edge; the clouds are the shader's
    let _ = (t, k);
    glow(painter, screen, 60.0, &mut |_, _| ([0, 0, 0], 0.06, 1.0));
}

/// The input panel's size in physical pixels.
#[allow(dead_code)]
const PANEL_W: f32 = 700.0;
#[allow(dead_code)]
const PANEL_H: f32 = 300.0;

/// The input line's size in physical pixels, and its window title (used to find it).
const LINE_W: f32 = 940.0;
const LINE_H: f32 = 88.0;

/// Console colours: navy text, warm orange accents.
const NAVY: Color32 = Color32::from_rgb(238, 234, 248);
const EMBER: Color32 = Color32::from_rgb(200, 176, 255);
const LINE_TITLE: &str = "Lookout line";

/// Cut a window of ours to nothing: it still takes the keyboard, but never shows or catches clicks.
fn empty_window(title: &str) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hw = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hw.is_null() {
            return false;
        }
        // the system owns the region from here on
        SetWindowRgn(hw, CreateRectRgn(0, 0, 0, 0), 1) != 0
    }
}

/// Keep a window of ours out of every capture (screenshots, screen shares, our own vision).
pub fn hide_from_capture(title: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE};
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = FindWindowW(std::ptr::null(), wide.as_ptr());
        !h.is_null() && SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) != 0
    }
}

/// The mist: four detailed fog layers (made locally with an image model, see assets/mist).
/// They cross-fade slowly and drift, and the whole veil breathes.
const MIST: [&[u8]; 4] = [
    include_bytes!("../assets/mist/mist1.png"),
    include_bytes!("../assets/mist/mist2.png"),
    include_bytes!("../assets/mist/mist3.png"),
    include_bytes!("../assets/mist/mist4.png"),
];

fn load_mist(ctx: &egui::Context) -> Vec<egui::TextureHandle> {
    MIST.iter()
        .enumerate()
        .filter_map(|(i, bytes)| {
            let img = image::load_from_memory(bytes).ok()?.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let ci = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            Some(ctx.load_texture(format!("mist-{i}"), ci, egui::TextureOptions::LINEAR))
        })
        .collect()
}

pub fn draw_mist_layers(painter: &egui::Painter, screen: Rect, t: f32, layers: &[egui::TextureHandle], energy: f32, alpha: f32) {
    if crate::smoke::ready() {
        // the whole screen gets the clear centre; small veils over panels and the line don't
        let edge = painter.clip_rect().contains_rect(screen.shrink(1.0));
        let c = painter.clip_rect();
        let feather = (c.width().min(c.height()) * 0.42).clamp(20.0, 110.0);
        crate::smoke::paint(painter, screen, t, energy, alpha, edge, if edge { 0.0 } else { feather });
        return;
    }
    let n = layers.len();
    if n == 0 {
        return;
    }
    let period = 11.0;
    let phase = t / period;
    let i = phase.floor() as usize % n;
    let j = (i + 1) % n;
    let f = phase.fract();
    let mix = f * f * (3.0 - 2.0 * f);
    // the breath: slow in-out of the whole veil, a little quicker while Lookout is busy
    let breath = 0.72 + 0.28 * (t * std::f32::consts::TAU / (7.0 - 2.5 * energy)).sin();
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    for (k, (idx, w)) in [(i, 1.0 - mix), (j, mix)].into_iter().enumerate() {
        if w <= 0.01 {
            continue;
        }
        // each layer drifts and swells on its own slow path
        let s = 1.06 + 0.04 * (t * 0.05 + k as f32 * 2.0 + idx as f32).sin();
        let off = Vec2::new((t * 0.031 + idx as f32 * 1.7).sin() * 40.0, (t * 0.023 + idx as f32).cos() * 24.0);
        let rect = Rect::from_center_size(screen.center() + off, screen.size() * s);
        let a = (w * breath * (0.9 + 0.3 * energy) * alpha).clamp(0.0, 1.0);
        painter.image(layers[idx].id(), rect, uv, Color32::WHITE.gamma_multiply(a));
    }
}

/// Falling-leaf drift for things that open: `p` goes 0..1. It comes down from above, swaying side
/// to side with a sway that dies out as it settles, then keeps a faint idle sway.
pub fn leaf(p: f32, t: f32, w: f32, h: f32) -> Vec2 {
    let e = 1.0 - (1.0 - p).powi(3);
    let fall = -(1.0 - e) * h * 0.22;
    let sway = (p * std::f32::consts::PI * 2.5).sin() * w * 0.025 * (1.0 - e);
    let idle = (t * 0.55).sin() * 1.5 * e;
    Vec2::new(sway + idle, fall + (t * 0.8).sin() * 1.0 * e)
}

/// Soft glow behind a rect, in the cozy colour.
#[allow(dead_code)]
pub fn backlight(painter: &egui::Painter, r: Rect, spread: f32, c: [u8; 3], a: f32) {
    for i in (1..=10).rev() {
        let k = i as f32 / 10.0;
        let alpha = 0.07 * (1.0 - k).powf(0.7) * a + 0.025 * a;
        painter.rect_filled(r.expand(spread * k * 1.6), CornerRadius::same((spread * (0.6 + k)).min(250.0) as u8), col(c, alpha));
    }
}

/// Pulsing mist: slow, soft blooms drifting along the edges, breathing with Lookout's activity.
#[allow(dead_code)]
pub fn draw_mist(painter: &egui::Painter, screen: Rect, t: f32, energy: f32) {
    let tint = mix(FOG, crate::cozy::get(), 0.35);
    for i in 0..9u32 {
        let speed = 0.03 + hash(i * 17) * 0.04;
        let u = (hash(i * 7 + 3) + t * speed) % 1.0;
        let perim = 2.0 * (screen.width() + screen.height());
        let d = u * perim;
        let inset = 30.0 + hash(i * 11) * 90.0;
        let p = if d < screen.width() {
            Pos2::new(screen.min.x + d, screen.min.y + inset)
        } else if d < screen.width() + screen.height() {
            Pos2::new(screen.max.x - inset, screen.min.y + d - screen.width())
        } else if d < 2.0 * screen.width() + screen.height() {
            Pos2::new(screen.max.x - (d - screen.width() - screen.height()), screen.max.y - inset)
        } else {
            Pos2::new(screen.min.x + inset, screen.max.y - (d - 2.0 * screen.width() - screen.height()))
        };
        let pulse = 0.5 + 0.5 * (t * (0.35 + hash(i * 5) * 0.3) + i as f32).sin();
        let size = 90.0 + 140.0 * hash(i * 23) + 60.0 * pulse;
        let a = (0.018 + 0.03 * pulse) * (0.7 + 0.8 * energy);
        for k in 1..=6 {
            let f = k as f32 / 6.0;
            painter.circle_filled(p, size * f, col(tint, a * (1.0 - f) * 0.9));
        }
    }
}

/// A nimbus: a dark, soft cloud filling `r`. A solid body for readable text, puffs that bulge out
/// past the edges and wobble a little, soft halos round each puff, and a faint warm lining on top.
pub fn cloud(painter: &egui::Painter, r: Rect, t: f32, a: f32) {
    if a <= 0.01 || !r.is_positive() {
        return;
    }
    // a pocket of dark smoke: feathered edges fading into the mist, a solid heart for the words,
    // and a faint violet rim that breathes
    let breathe = 0.8 + 0.2 * (t * 0.7 + r.min.y * 0.01).sin();
    let smoke = [14, 12, 20];
    for i in (1..=8).rev() {
        let k = i as f32 / 8.0;
        let rr = r.expand(4.0 + 26.0 * k);
        painter.rect_filled(rr, CornerRadius::same((18.0 + 22.0 * k) as u8), col(smoke, 0.11 * (1.0 - k).powf(0.6) * a));
    }
    let heart = if a > 0.97 { Color32::from_rgb(smoke[0], smoke[1], smoke[2]) } else { col(smoke, a) };
    painter.rect_filled(r, CornerRadius::same(18), heart);
    painter.rect_stroke(r.expand(1.0), CornerRadius::same(18), Stroke::new(1.0, col([176, 140, 255], 0.35 * breathe * a)), StrokeKind::Outside);
}

/// Text with a soft dark shadow, so it reads over anything on a clear overlay.
pub fn stext(painter: &egui::Painter, pos: Pos2, align: egui::Align2, text: impl ToString, font: FontId, color: Color32) {
    let text = text.to_string();
    for o in [Vec2::new(1.5, 1.5), Vec2::new(-1.2, 1.2), Vec2::new(1.2, -1.2), Vec2::new(-1.2, -1.2), Vec2::new(0.0, 2.0)] {
        painter.text(pos + o, align, &text, font.clone(), Color32::from_black_alpha(210));
    }
    painter.text(pos, align, text, font, color);
}

/// Same, for a laid-out galley (its own colour is replaced by `color`).
pub fn sgalley(painter: &egui::Painter, pos: Pos2, g: std::sync::Arc<egui::Galley>, color: Color32) {
    for o in [Vec2::new(1.5, 1.5), Vec2::new(-1.2, 1.2), Vec2::new(1.2, -1.2), Vec2::new(-1.2, -1.2), Vec2::new(0.0, 2.0)] {
        painter.galley_with_override_text_color(pos + o, g.clone(), Color32::from_black_alpha(210));
    }
    painter.galley_with_override_text_color(pos, g, color);
}

/// Violet torch flare, shown while the model is working or acting.
pub fn draw_torch(painter: &egui::Painter, screen: Rect, t: f32, amount: f32) {
    let perim = (screen.width() + screen.height()) * 2.0;
    let _ = perim;
    glow(painter, screen, 150.0, &mut |_, along| {
        let f1 = (along * 0.021 + t * 9.0).sin();
        let f2 = (along * 0.047 - t * 13.0).sin() * 0.6;
        let f3 = (along * 0.011 + t * 5.3).sin() * 0.4;
        let flick = (0.62 + 0.38 * (f1 + f2 + f3) / 2.0).clamp(0.1, 1.0);
        let c = mix([96, 60, 235], [176, 112, 255], flick);
        (c, amount * 0.8 * (0.5 + 0.5 * flick), 0.4 + 0.6 * flick)
    });
}


// ---------- neon tube frame, circuit traces and the ECG pulse ----------

const FRAME_INSET: f32 = 10.0;
const FRAME_RADIUS: f32 = 30.0;

#[derive(Clone, Copy, Debug)]
pub struct PathPt {
    pub p: Pos2,
    /// unit vector pointing into the screen
    pub n: Vec2,
    /// distance travelled along the frame
    pub s: f32,
}

/// Rounded rectangle just inside the screen edge, sampled every few points, clockwise from the top-left corner.
pub fn frame_path(screen: Rect, inset: f32, radius: f32) -> (Vec<PathPt>, f32) {
    let r = radius.min(screen.width().min(screen.height()) * 0.25);
    let (l, t, rt, b) = (screen.min.x + inset, screen.min.y + inset, screen.max.x - inset, screen.max.y - inset);
    let pi = std::f32::consts::PI;
    let corners = [
        (Pos2::new(l + r, t + r), pi, 1.5 * pi),
        (Pos2::new(rt - r, t + r), 1.5 * pi, 2.0 * pi),
        (Pos2::new(rt - r, b - r), 0.0, 0.5 * pi),
        (Pos2::new(l + r, b - r), 0.5 * pi, pi),
    ];
    let sides = [Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0)];
    let mut pts: Vec<(Pos2, Vec2)> = Vec::new();
    for k in 0..4 {
        let (c, a0, a1) = corners[k];
        for i in 0..=10 {
            let a = a0 + (a1 - a0) * i as f32 / 10.0;
            let p = Pos2::new(c.x + r * a.cos(), c.y + r * a.sin());
            pts.push((p, (c - p) / r));
        }
        // straight side towards the next corner
        let (nc, na0, _) = corners[(k + 1) % 4];
        let end = Pos2::new(nc.x + r * na0.cos(), nc.y + r * na0.sin());
        let start = *pts.last().map(|(p, _)| p).unwrap();
        let len = (end - start).length();
        let n = (len / 8.0).floor().max(1.0) as usize;
        for i in 1..n {
            pts.push((start + (end - start) * (i as f32 / n as f32), sides[k]));
        }
    }
    let mut out = Vec::with_capacity(pts.len());
    let mut s = 0.0;
    for i in 0..pts.len() {
        if i > 0 {
            s += (pts[i].0 - pts[i - 1].0).length();
        }
        out.push(PathPt { p: pts[i].0, n: pts[i].1, s });
    }
    let perim = s + (pts[0].0 - pts[pts.len() - 1].0).length();
    (out, perim)
}


/// Boxes the coding assistant points at ("this button", "that track"), with a label.
pub fn draw_highlights(painter: &egui::Painter, ppp: f32, t: f32) {
    let mut hs = crate::control::highlights().lock().unwrap();
    hs.retain(|h| h.until > std::time::Instant::now());
    for h in hs.iter() {
        let (x, y, w, hgt) = h.rect;
        let r = Rect::from_min_size(Pos2::new(x / ppp, y / ppp), Vec2::new(w / ppp, hgt / ppp));
        let pulse = 0.6 + 0.4 * (t * 4.0).sin().abs();
        painter.rect_stroke(r.expand(4.0), CornerRadius::same(6), Stroke::new(2.5, col(LILAC, pulse)), StrokeKind::Outside);
        if !h.label.is_empty() {
            let at = Pos2::new(r.min.x, (r.min.y - 10.0).max(14.0));
            let g = painter.layout_no_wrap(h.label.clone(), FontId::proportional(16.0), Color32::WHITE);
            let bg = Rect::from_min_size(Pos2::new(at.x - 6.0, at.y - g.size().y - 4.0), g.size() + Vec2::new(12.0, 8.0));
            painter.rect_filled(bg, CornerRadius::same(6), Color32::from_rgba_unmultiplied(40, 30, 70, 230));
            painter.galley(Pos2::new(at.x, at.y - g.size().y), g, Color32::WHITE);
        }
    }
}

/// Show the note name until then: set when someone addresses the tuner ("tuner", "what note").
pub static TUNER_ADDRESSED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
pub fn address_tuner(secs: f32) {
    *TUNER_ADDRESSED.lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_secs_f32(secs));
}

/// Where the orb floats: top centre, drifting slowly on a wide figure-eight.
/// How far below the top of the screen the orb floats (points).
pub const ORB_Y: f32 = 150.0;

pub fn orb_centre(screen: Rect, t: f32) -> Pos2 {
    Pos2::new(screen.center().x + 16.0 * (t * 0.11).sin(), screen.min.y + ORB_Y + 9.0 * (t * 0.17).sin() * (t * 0.07).cos())
}
pub const ORB_R: f32 = 26.0;

/// How the orb pulses: 0..1 swell right after a beat (bigger on the one), from the tempo Lookout
/// hears; a slow breath when there's no beat.
pub fn orb_pulse(t: f32) -> (f32, bool) {
    let j = crate::jam::view().lock().unwrap().clone();
    match j.last_beat {
        Some(b) if j.bpm > 0.0 && b.elapsed().as_secs_f32() < 4.0 * 60.0 / j.bpm => {
            let beat = 60.0 / j.bpm;
            let since = b.elapsed().as_secs_f32();
            ((1.0 - since / (beat * 0.6)).clamp(0.0, 1.0).powf(2.0) * if j.beat == 0 { 1.0 } else { 0.6 }, true)
        }
        _ => (0.5 + 0.5 * (t * std::f32::consts::TAU * 0.12).sin() * 0.3, false),
    }
}

/// The tuner as a floating, aethereal orb: a soft violet glow that turns gold as you come in tune,
/// its bright core leaning towards sharp or flat, swelling on every beat with ripples rolling out.
/// Hover (or ask "what note") to read the note, chord, key and tempo beside it.
pub fn draw_orb(painter: &egui::Painter, screen: Rect, t: f32, cursor: Pos2, busy: f32) -> Rect {
    let v = crate::live::view().lock().unwrap().clone();
    // the orb's size: its own scale, or (the wizard's view) grown to fill the middle of the screen
    let full = wizard_amount();
    let small = ORB_R * orb_scale();
    let big = (screen.width() * 0.25 / 5.8).min(screen.height() * 0.24 / 2.5);
    let base = small + (big - small) * full;
    let top = orb_centre(screen, t) + Vec2::new(0.0, (base * 2.5 * 1.1 + 24.0 - ORB_Y).max(0.0) * (1.0 - full));
    let c = top + (screen.center() - top) * full;
    if full > 0.01 {
        draw_wizard(painter, screen, c, base, t, cursor, full);
    }
    let (pulse, on_beat) = orb_pulse(t);
    let since = v.last_event.map(|e| e.elapsed().as_secs_f32()).unwrap_or(99.0);
    let heard = if v.note.is_some() { 1.0 } else { (1.0 - (since - 0.2) / 1.2).clamp(0.0, 1.0) };
    let presence = 0.45 + 0.55 * heard.max(if on_beat { 0.6 } else { 0.0 });
    let cents = if v.note.is_some() { v.cents.clamp(-50.0, 50.0) } else { 0.0 };
    let tune = if v.note.is_some() { 1.0 - (cents.abs() / 30.0).min(1.0) } else { 0.0 };
    // colour: dusk violet → rose → gold as the note comes in tune
    let hue = mix(mix([128, 96, 220], [214, 96, 170], heard * (1.0 - tune)), [255, 198, 110], tune * heard);
    let r = base * (1.0 + 0.32 * pulse);
    let level = match v.level_at {
        Some(at) if at.elapsed().as_secs_f32() < 0.4 => ((20.0 * (v.level + 1e-7).log10() + 60.0) / 50.0).clamp(0.0, 1.0),
        _ => 0.0,
    };
    // hovering the chronograph's ring (not the orb itself) brightens its aspect chords
    let rel = cursor - c;
    let on_ring = (rel.x / (base * 5.8 * 1.3)).powi(2) + (rel.y / (base * 2.5 * 1.8)).powi(2) <= 1.0 && rel.length() > base * 1.6;
    let fade = {
        use std::sync::atomic::{AtomicU32, Ordering};
        static FADE: AtomicU32 = AtomicU32::new(0);
        let f = f32::from_bits(FADE.load(Ordering::Relaxed));
        // LOOKOUT_SKY_LABELS=<body> ("moon") holds that body's label open, for screenshots
        let pinned = std::env::var("LOOKOUT_SKY_LABELS").is_ok_and(|v| !v.is_empty() && v != "0");
        let f = if on_ring || pinned { (f + 0.08).min(1.0) } else { (f - 0.04).max(0.0) };
        FADE.store(f.to_bits(), Ordering::Relaxed);
        f
    };
    draw_galaxy(painter, c, base, t, cents / 50.0, heard, level, pulse, fade, cursor);
    // halo: many faint discs, widest first
    for k in (1..=14).rev() {
        let f = k as f32 / 14.0;
        let rr = r * (1.0 + 2.6 * f);
        // (in the wizard's view the orb is big; its halo stays a halo, not a wash over the screen)
        painter.circle_filled(c, rr, col(hue, (0.05 * (1.0 - f) + 0.012) * presence * (1.0 - 0.7 * full)));
    }
    // the body: a shimmering rim (radius wobbles a little, like a soap bubble) filled soft
    let n = 72;
    let mut rim = Vec::with_capacity(n);
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let wob = 1.0 + 0.022 * (a * 3.0 + t * 1.3).sin() + 0.015 * (a * 5.0 - t * 0.9).sin() + 0.02 * busy * (a * 9.0 + t * 4.0).sin();
        // gravity: the body stretches towards the side it's off to (a teardrop when far off)
        rim.push(c + Vec2::new(a.cos(), a.sin()) * r * wob);
    }
    painter.add(egui::Shape::convex_polygon(rim.clone(), col(hue, 0.10 * presence), Stroke::NONE));
    // light filling the sphere from the middle, so the edge glows away instead of being drawn
    for k in (1..=10).rev() {
        let f = k as f32 / 10.0;
        painter.circle_filled(c, r * f, col(mix(hue, [236, 226, 255], 0.35 * (1.0 - f)), 0.035 * presence));
    }
    painter.add(egui::Shape::closed_line(rim, Stroke::new(1.0, col(mix(hue, [255, 255, 255], 0.5), 0.14 * presence))));
    // a faint highlight up and to the left: it reads as a sphere, not a disc
    let hi = c + Vec2::new(-r * 0.38, -r * 0.42);
    for k in (1..=5).rev() {
        let f = k as f32 / 5.0;
        painter.circle_filled(hi, r * 0.28 * f, Color32::from_white_alpha((14.0 * (1.0 - f) * presence + 2.0) as u8));
    }
    // the core, brighter in tune (the cents live in the galaxy around it)
    let core = c + Vec2::new(0.0, -r * 0.12);
    for k in (1..=8).rev() {
        let f = k as f32 / 8.0;
        painter.circle_filled(core, r * 0.55 * f, col(mix(hue, [255, 250, 240], 0.5 * (1.0 - f)), (0.10 + 0.25 * tune * heard) * (1.0 - f) * presence + 0.02));
    }
    // ripples: one rolls out on each beat; slow ones while Lookout works
    if on_beat {
        let w = 1.0 - pulse;
        painter.circle_stroke(c, r * (1.15 + 1.6 * w), Stroke::new(1.0, col(hue, 0.35 * pulse * presence)));
    }
    if busy > 0.01 {
        for k in 0..3 {
            let ph = (t * 0.35 + k as f32 / 3.0) % 1.0;
            painter.circle_stroke(c, r * (1.2 + 2.4 * ph), Stroke::new(1.0, col([170, 140, 255], 0.3 * (1.0 - ph) * busy)));
        }
    }
    let area = Rect::from_center_size(c, Vec2::splat(r * 3.0));
    // words only when asked for: hovering the orb, or "what note"
    let addressed = TUNER_ADDRESSED.lock().unwrap().is_some_and(|u| std::time::Instant::now() < u);
    if area.contains(cursor) || addressed {
        let soft = Color32::from_rgb(214, 204, 236);
        if let Some(note) = v.note {
            stext(painter, c + Vec2::new(r * 1.9, -8.0), egui::Align2::LEFT_CENTER, crate::live::note_name(note), FontId::proportional(30.0), Color32::from_white_alpha(240));
            stext(painter, c + Vec2::new(r * 1.9, 16.0), egui::Align2::LEFT_CENTER, format!("{:+.0} cents · {:.1} Hz", if v.cents.abs() < 0.5 { 0.0 } else { v.cents }, v.hz), FontId::proportional(13.0), soft);
        }
        let chord = crate::chords::view().lock().unwrap().chord.clone();
        let j = crate::jam::view().lock().unwrap().clone();
        let mut bits = Vec::new();
        if let Some(ch) = chord {
            bits.push(ch);
        }
        if let Some(k) = &v.key {
            bits.push(k.clone());
        }
        if j.bpm > 0.0 {
            bits.push(format!("{:.0} BPM", j.bpm));
        }
        if crate::jam::JAM_ON.load(std::sync::atomic::Ordering::Relaxed) {
            bits.push("jamming".into());
        }
        let sky = crate::sky::now();
        let mut near = format!("moon {:.0}%", sky.moon_lit * 100.0);
        if let Some((a, b, d)) = sky.conjunctions(10.0).into_iter().find(|(a, b, _)| *a != "moon" && *b != "moon") {
            near += &format!(" · {a}–{b} {d:.0}°");
        }
        // while the opus plays: the movement, and the night it has reached
        bits.push(crate::skyplay::movement().unwrap_or(near));
        if bits.is_empty() {
            bits.push(if v.input.is_empty() { "not listening".into() } else { "listening…".into() });
        }
        stext(painter, c + Vec2::new(-r * 1.9, 0.0), egui::Align2::RIGHT_CENTER, bits.join("  ·  "), FontId::proportional(15.0), soft);
    }
    area
}

/// A small galaxy around the orb: dim satellite orbs on two spiral arms, turning slowly (the
/// inner ones faster). They always answer the sound: each swells and brightens with the level and
/// the beat, with its own shimmer. They carry the cents: off pitch, the arms lean towards the off
/// side, and the satellites there catch the light like small lenses: a gold ring and glare when
/// sharp (right), a black well when flat (left). Never as bright as the main orb.
pub fn draw_galaxy(painter: &egui::Painter, c: Pos2, r: f32, t: f32, off: f32, heard: f32, level: f32, pulse: f32, labels: f32, cursor: Pos2) {
    use std::f32::consts::PI;
    let e = off.abs().clamp(0.0, 1.0) * heard;
    let dir = if off >= 0.0 { 0.0 } else { PI };
    let d = Vec2::new(dir.cos(), dir.sin());
    let sharp = off >= 0.0;
    let per_arm = 9;
    let mut arms: [Vec<Pos2>; 2] = [Vec::new(), Vec::new()];
    // each light is a part of the music: the spectrum spirals out from the orb, sub and kick
    // nearest, then bass, the body of the chords, voices and leads, snares, and hats and air at
    // the tips; the two arms take alternate bands, so both arms run low to high
    let parts = crate::bands::levels();
    for i in 0..per_arm * 2 {
        let arm = i % 2;
        let k = i / 2;
        let frac = k as f32 / (per_arm - 1) as f32;
        // a little fixed scatter per star, so the arms don't look drawn with a ruler
        let h = ((i as f32 * 12.9898).sin() * 43758.547).fract().abs();
        let ang = arm as f32 * PI + frac * 2.7 + (h - 0.5) * 0.25 + t * 0.10 / (1.0 + 2.0 * frac);
        let rad = r * (2.1 + 3.4 * frac) * (1.0 + 0.04 * (t * 0.7 + i as f32).sin());
        // each star is a point in four dimensions: the spiral in x-y, a little thickness in z and
        // its own offset along w; the whole galaxy turns slowly in the x-w and z-w planes (one
        // turn every ~2 and ~3 minutes), then is projected 4D → 3D → 2D, so stars swing through
        // the hidden axis, growing as they come near and dimming as they go.
        let (x, y) = (ang.cos() * rad, ang.sin() * rad);
        let z = rad * 0.22 * (h * std::f32::consts::TAU).sin();
        let w = rad * 0.45 * (h * std::f32::consts::TAU + frac * 3.0).cos();
        let (a1, a2) = (t * std::f32::consts::TAU / 125.0, t * std::f32::consts::TAU / 190.0);
        let (x, w) = (x * a1.cos() - w * a1.sin(), x * a1.sin() + w * a1.cos());
        let (z, w) = (z * a2.cos() - w * a2.sin(), z * a2.sin() + w * a2.cos());
        let s4 = 1.0 / (1.0 - w / (r * 16.0)).max(0.4);
        let (x, y, z) = (x * s4, y * s4, z * s4);
        // a tilted disc: y leans back into z
        let (y, z) = (y * 0.62 - z * 0.78, y * 0.78 + z * 0.62);
        let s3 = 1.0 / (1.0 - z / (r * 18.0)).max(0.4);
        let depth = (s4 * s3).clamp(0.55, 1.6);
        let mut p = c + Vec2::new(x, y) * s3;
        // gravity: off pitch, the galaxy leans towards the off side
        p += d * r * 0.5 * e * (1.0 - 0.4 * frac);
        arms[arm].push(p);
        let shimmer = 0.6 + 0.4 * (t * 2.3 + h * 9.0).sin();
        let part = parts[(k * 2 + arm).min(crate::bands::N - 1)];
        let react = (0.08 + 0.25 * level) * shimmer + 1.1 * part + 0.2 * pulse;
        // stars keep a star's size when the orb grows (the wizard's view)
        let size = (r.min(ORB_R * 1.6)) * (0.10 + 0.08 * h) * (1.0 + 0.7 * react) * (1.0 - 0.3 * frac) * depth;
        let side = ((p - c).normalized().dot(d)).max(0.0);
        let lit = e * side;
        let alpha = (0.08 + 0.36 * react).min(0.55) * (1.0 - 0.3 * frac) * depth.powf(1.5).min(1.1);
        // low parts glow a deeper violet, high parts a paler, cooler lilac; a lit part warms white
        let base = mix(mix([150, 110, 230], [200, 210, 255], frac), [220, 200, 255], h * 0.3);
        let base = mix(base, [250, 244, 255], 0.5 * part);
        let hue = if sharp { mix(base, [255, 196, 84], lit) } else { mix(base, [40, 30, 60], lit) };
        // a glow, not a point: many faint layers, widest first, so the light has no edge and
        // only gathers towards the middle
        for j in (1..=10).rev() {
            let f = j as f32 / 10.0;
            let hot = mix(hue, [255, 250, 255], 0.35 * (1.0 - f));
            painter.circle_filled(p, size * 3.4 * f, col(hot, alpha * 0.34 * (1.0 - f).powf(1.4)));
        }
        if lit > 0.05 {
            if sharp {
                // a small lens: gold ring and a glare along the axis
                painter.circle_stroke(p, size * (1.8 + 1.2 * lit), Stroke::new(0.8, col([255, 196, 84], 0.32 * lit)));
                let g = d * size * (2.0 + 6.0 * lit);
                painter.line_segment([p - g, p + g], Stroke::new(0.8, col([255, 210, 120], 0.22 * lit)));
            } else {
                // a shade, not a flat black: darkness pooling softly over the glow, deepest in
                // the middle and fading out with no edge, with a faint rim of bent light
                let shade = size * (1.2 + 1.2 * lit);
                for j in (1..=12).rev() {
                    let f = j as f32 / 12.0;
                    painter.circle_filled(p, shade * 2.4 * f, Color32::from_black_alpha((34.0 * lit * (1.0 - f).powf(1.2)) as u8));
                }
                painter.circle_stroke(p, shade * 1.25, Stroke::new(0.7, col([214, 196, 255], 0.16 * lit)));
            }
        }
    }
    // the chronosphere: the real sky, now (`crate::sky`). A faint ring of 24 sidereal-hour ticks
    // around the galaxy; on it the galactic centre, turning once per sidereal day (up = due south
    // at Greenwich), and every body at its true ecliptic longitude from it: the Sun (they meet in
    // mid-December), the Moon showing its phase, and the planets as tiny dim glows. The points
    // between the orbs glow where they face the galactic centre.
    let sky = crate::sky::shown();
    let (gc, sun_off) = sky_alignment_of(&sky);
    let ring = |a: f32, k: f32| c + Vec2::new(a.cos() * 5.8, a.sin() * 2.5) * r * k;
    for h in 0..24 {
        let a = h as f32 / 24.0 * std::f32::consts::TAU;
        let major = h % 6 == 0;
        painter.circle_filled(ring(a, 1.0), if major { 1.4 } else { 0.9 }, col([190, 170, 240], if major { 0.32 } else { 0.16 }));
    }
    let gc_a = gc - std::f32::consts::FRAC_PI_2;
    let sun_a = gc_a + sun_off;
    for (a, hue, size, al) in [(gc_a, [214, 196, 255], 3.0, 0.5), (sun_a, [255, 214, 130], 2.4, 0.55)] {
        let p = ring(a, 1.0);
        for j in (1..=6).rev() {
            let f = j as f32 / 6.0;
            painter.circle_filled(p, size * 3.0 * f, col(hue, al * 0.3 * (1.0 - f).powf(1.3)));
        }
    }
    let gc_lon = crate::sky::gc_lon(sky.d);
    // the signs: a tick where each 30° sector of the ecliptic begins (Aries 0° the brightest)
    for k in 0..12 {
        let a = gc_a + crate::sky::sep(k as f64 * 30.0, gc_lon).to_radians() as f32;
        let (p0, p1) = (ring(a, 0.94), ring(a, 1.06));
        painter.line_segment([p0, p1], Stroke::new(0.8, col([200, 184, 246], if k == 0 { 0.34 } else { 0.14 } + 0.18 * labels)));
    }
    // where each entity sits on the ring, for the aspect chords and the labels
    let mut at: Vec<(&'static str, Pos2, [u8; 3])> = vec![("gc", ring(gc_a, 1.0), [214, 196, 255]), ("sun", ring(sun_a, 1.0), [255, 214, 130])];
    for b in sky.bodies.iter().skip(1) {
        let a = gc_a + crate::sky::sep(b.lon, gc_lon).to_radians() as f32;
        // latitude nudges it off the ring a little (in or out)
        let p = ring(a, 1.0 + (b.lat as f32 / 90.0) * 0.25);
        let (hue, size, al): ([u8; 3], f32, f32) = match b.name {
            "moon" => ([236, 232, 250], 2.6, 0.5),
            "mercury" => ([200, 196, 210], 1.3, 0.35),
            "venus" => ([255, 244, 214], 1.8, 0.45),
            "mars" => ([255, 150, 110], 1.5, 0.4),
            "jupiter" => ([240, 214, 180], 1.9, 0.42),
            "saturn" => ([230, 210, 150], 1.7, 0.38),
            "uranus" => ([170, 230, 235], 1.2, 0.28),
            "neptune" => ([140, 170, 255], 1.2, 0.26),
            _ => ([190, 170, 160], 0.9, 0.2),
        };
        at.push((b.name, p, hue));
        // while the opus plays, a body glows as it sings
        let sung = crate::skyplay::sings(b.name);
        for j in (1..=8).rev() {
            let f = j as f32 / 8.0;
            painter.circle_filled(p, (5.0 + 9.0 * sung) * f, col(hue, 0.16 * sung * (1.0 - f)));
        }
        for j in (1..=5).rev() {
            let f = j as f32 / 5.0;
            painter.circle_filled(p, size * 2.6 * f, col(hue, al * 0.34 * (1.0 - f).powf(1.3)));
        }
        if b.name == "moon" {
            // the phase: a soft shade covers the unlit part, from the side away from the Sun
            let dark = 1.0 - sky.moon_lit as f32;
            let away = Vec2::new((a - sun_a).sin().signum() * if sky.moon_waxing { -1.0 } else { 1.0 }, 0.0);
            painter.circle_filled(p + away * size * 1.6 * (1.0 - dark), size * 1.3, Color32::from_black_alpha((150.0 * dark) as u8));
        }
    }
    draw_chronograph(painter, c, t, &at, labels, cursor);
    let gc_dir = Vec2::new(gc_a.cos(), gc_a.sin());
    for arm in arms {
        for w in arm.windows(2) {
            let m = w[0] + (w[1] - w[0]) * 0.5;
            let face = ((m - c).normalized().dot(gc_dir)).max(0.0).powi(4);
            painter.circle_filled(m, 1.1 + 1.2 * face, col([200, 180, 255], 0.06 + 0.06 * level + 0.32 * face));
        }
    }
}

/// The chronograph's aspect chords and labels. Bodies in a major aspect are joined by a faint chord
/// across the ring (gold: conjunct; blue: trine, sextile; red: square, opposite), stronger the
/// closer to exact, brighter with `labels` (hovering the ring). Only the dot under the pointer
/// shares its label, beside it in a misty, twinkling border: NAME with sign, degree and RX when retrograde;
/// what its position does (its strongest aspect; the Moon's phase and how it leans the music; the
/// Sun on the galactic centre); and how strongly, in % with the orb in degrees, over a gauge.
pub fn draw_chronograph(painter: &egui::Painter, c: Pos2, t: f32, at: &[(&'static str, Pos2, [u8; 3])], labels: f32, cursor: Pos2) {
    let (readings, aspects) = crate::sky::readings_now();
    let pos = |n: &str| at.iter().find(|x| x.0 == n).map(|x| x.1);
    for a in &aspects {
        let (Some(p), Some(q)) = (pos(a.a), pos(a.b)) else { continue };
        if a.kind == "conjunct" && (p - q).length() < 4.0 {
            continue;
        }
        let hue = match a.kind {
            "conjunct" => [255, 214, 130],
            "trine" | "sextile" => [140, 190, 255],
            _ => [255, 120, 120],
        };
        let s = a.strength as f32;
        painter.line_segment([p, q], Stroke::new(0.6 + 0.6 * s, col(hue, (0.04 + 0.08 * s) + 0.3 * s * labels)));
    }
    // one label at a time: only the dot under the pointer (the nearest, if two sit together)
    // tells its story, beside it, and the label stays while the pointer is on it
    let pinned = std::env::var("LOOKOUT_SKY_LABELS").unwrap_or_default();
    let line_h = 12.5;
    let bw = 168.0;
    let bh = line_h * 4.0 + 6.0;
    let place = |p: Pos2| -> (Rect, bool) {
        let dir = (p - c).normalized();
        let right = p.x >= c.x;
        let at = p + dir * 16.0 + Vec2::new(if right { 10.0 } else { -10.0 }, -bh * 0.5 + dir.y * 10.0);
        let min = Pos2::new(if right { at.x } else { at.x - bw }, at.y);
        (Rect::from_min_size(min, Vec2::new(bw, bh)), right)
    };
    let mut items: Vec<(&crate::sky::Reading, Pos2, [u8; 3])> = readings.iter().filter_map(|rd| at.iter().find(|x| x.0 == rd.name).map(|x| (rd, x.1, x.2))).collect();
    items.sort_by(|a, b| (a.1 - cursor).length().total_cmp(&(b.1 - cursor).length()));
    let held = HELD.lock().unwrap().clone();
    let chosen: Option<&'static str> = if !pinned.is_empty() && pinned != "0" {
        items.iter().find(|x| x.0.name == pinned).map(|x| x.0.name)
    } else if let Some(x) = items.first().filter(|x| (x.1 - cursor).length() < 11.0) {
        Some(x.0.name)
    } else {
        // still reading the label it opened
        held.and_then(|h| items.iter().find(|x| x.0.name == h && place(x.1).0.expand(6.0).contains(cursor)).map(|x| x.0.name))
    };
    *HELD.lock().unwrap() = chosen;
    for (rd, p, hue) in items {
        let h = label_hover(rd.name, chosen == Some(rd.name));
        if h <= 0.01 {
            continue;
        }
        let (back, right) = place(p);
        let x = if right { back.min.x + 6.0 } else { back.max.x - 6.0 };
        let y = back.min.y + 3.0;
        let align = if right { egui::Align2::LEFT_TOP } else { egui::Align2::RIGHT_TOP };
        let a = h;
        {
                let seed = rd.name.bytes().fold(0u32, |x, b| x.wrapping_mul(31).wrapping_add(b as u32)) as f32 % 97.0;
                // a slow, gentle shimmer: no blinking out, nothing faster than a breath (fast
                // flicker next to text reads as flashing)
                let blink = 1.0;
                let twinkle = 0.8 + 0.2 * (t * 0.7 + seed).sin();
                // the mist: soft layers, widest and faintest first, drifting a little
                let drift = Vec2::new((t * 0.8 + seed).sin(), (t * 0.6 + seed * 0.7).cos()) * 2.0;
                for k in (0..9).rev() {
                    let grow = 1.0 + k as f32 * 3.6;
                    let m = back.expand(grow).translate(drift * (k as f32 / 8.0));
                    let alpha = 0.13 * (1.0 - k as f32 / 9.0).powf(1.4) * h;
                    painter.rect_filled(m, CornerRadius::same((6.0 + grow) as u8), col(mix([24, 18, 48], hue, 0.22), alpha));
                }
                painter.rect_filled(back.shrink(2.0), CornerRadius::same(8), Color32::from_rgba_unmultiplied(12, 9, 26, (70.0 * h) as u8));
                // no hard edge: the rim is a haze of wide, faint strokes in the body's colour,
                // shimmering slowly
                let glow = mix(hue, [255, 255, 255], 0.2);
                for k in 0..5 {
                    let grow = 1.0 + k as f32 * 2.4;
                    let al = 0.09 * (1.0 - k as f32 / 5.0) * twinkle * h;
                    painter.rect_stroke(back.expand(grow), CornerRadius::same((7.0 + grow) as u8), Stroke::new(2.4, col(glow, al)), egui::StrokeKind::Outside);
                }
                // motes drifting round the edge, each fading in and out slowly on its own
                let e = back.expand(4.0);
                let per = 2.0 * (e.width() + e.height());
                for i in 0..7 {
                    let u = ((seed * 0.011 + i as f32 / 7.0 + t * 0.025) % 1.0) * per;
                    let q = if u < e.width() {
                        Pos2::new(e.min.x + u, e.min.y)
                    } else if u < e.width() + e.height() {
                        Pos2::new(e.max.x, e.min.y + u - e.width())
                    } else if u < 2.0 * e.width() + e.height() {
                        Pos2::new(e.max.x - (u - e.width() - e.height()), e.max.y)
                    } else {
                        Pos2::new(e.min.x, e.max.y - (u - 2.0 * e.width() - e.height()))
                    };
                    let on = (0.5 + 0.5 * (t * (0.35 + i as f32 * 0.05) + seed + i as f32 * 2.3).sin()) * 0.6 * blink * h;
                    if on > 0.02 {
                        for j in (1..=4).rev() {
                            let f = j as f32 / 4.0;
                            painter.circle_filled(q, 4.5 * f, col(glow, 0.5 * on * (1.0 - f).powf(1.2)));
                        }
                    }
                }
        }
        // the leader: a short line from the dot to its label, and a ring on the dot
        let anchor = Pos2::new(if right { back.min.x } else { back.max.x }, back.center().y);
        painter.line_segment([p, anchor], Stroke::new(0.7, col(hue, 0.45 * a)));
        painter.circle_stroke(p, 3.4, Stroke::new(0.9, col(hue, 0.7 * a)));
        stext(painter, Pos2::new(x, y), align, &rd.title, FontId::proportional(11.5), col(mix(hue, [255, 255, 255], 0.35), 0.95 * a));
        stext(painter, Pos2::new(x, y + line_h), align, &rd.effect, FontId::proportional(10.5), col([214, 204, 236], 0.85 * a));
        stext(painter, Pos2::new(x, y + line_h * 2.0), align, &rd.degree, FontId::proportional(10.5), col([255, 210, 130], 0.85 * a));
        // what it is to the opus ("play the sky"): the note it is singing, or its part
        let music = crate::skyplay::part_of(rd.name);
        stext(painter, Pos2::new(x, y + line_h * 3.0), align, music, FontId::proportional(10.5), col([170, 220, 255], 0.85 * a));
        // the gauge: a hairline track and the strength filled in
        let w = 72.0;
        let gx = if right { x } else { x - w };
        let gy = y + line_h * 4.0 + 1.0;
        painter.line_segment([Pos2::new(gx, gy), Pos2::new(gx + w, gy)], Stroke::new(1.0, col([120, 100, 170], 0.35 * a)));
        let fill = w * rd.strength.clamp(0.0, 1.0);
        let (f0, f1) = if right { (x, x + fill) } else { (x - fill, x) };
        painter.line_segment([Pos2::new(f0, gy), Pos2::new(f1, gy)], Stroke::new(2.0, col(hue, 0.8 * a)));
    }
}

/// The orb's own size (1 = as shipped), set in words: "orb bigger", "orb smaller", "orb size 2".
static ORB_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000); // 1.0
/// The wizard's view: asked for (on/off), and how far it has opened (eased each frame).
static WIZARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WIZARD_AT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn orb_scale() -> f32 {
    f32::from_bits(ORB_SCALE.load(std::sync::atomic::Ordering::Relaxed))
}
pub fn set_orb_scale(s: f32) -> f32 {
    let s = s.clamp(0.6, 3.0);
    ORB_SCALE.store(s.to_bits(), std::sync::atomic::Ordering::Relaxed);
    s
}
pub fn set_wizard(on: bool) {
    WIZARD.store(on, std::sync::atomic::Ordering::Relaxed);
}
/// 0..1: how open the wizard's view is, easing towards what was asked each frame.
/// `LOOKOUT_WIZARD=1` opens it from the start (for screenshots).
fn wizard_amount() -> f32 {
    use std::sync::atomic::Ordering;
    let want = WIZARD.load(Ordering::Relaxed) || std::env::var("LOOKOUT_WIZARD").is_ok_and(|v| v == "1");
    let f = f32::from_bits(WIZARD_AT.load(Ordering::Relaxed));
    let f = if want { (f + 0.035).min(1.0) } else { (f - 0.05).max(0.0) };
    WIZARD_AT.store(f.to_bits(), Ordering::Relaxed);
    f * f * (3.0 - 2.0 * f)
}

/// Words about the orb's size and the wizard's view: what was done, or None.
pub fn orb_words(q: &str) -> Option<String> {
    let l = q.trim().to_lowercase();
    if ["wizard view", "wizard mode", "orb full", "full orb", "orb fullscreen", "fullscreen orb", "open the orb", "inspect the instruments", "show the instruments"].iter().any(|w| l.contains(w)) {
        set_wizard(true);
        return Some("the wizard's view: every instrument round the orb (\"close the orb\" to leave)".into());
    }
    if ["close the orb", "leave the orb", "orb small", "orb normal", "wizard off", "exit wizard", "close wizard"].iter().any(|w| l.contains(w)) {
        set_wizard(false);
        return Some("the orb goes back to its place".into());
    }
    let about = l.starts_with("orb ") || l.starts_with("sky ") || l.starts_with("make the orb") || l.starts_with("make the sky");
    if !about {
        return None;
    }
    let now = orb_scale();
    let to = if l.contains("bigger") || l.contains("larger") || l.contains("grow") {
        now * 1.25
    } else if l.contains("smaller") || l.contains("shrink") {
        now / 1.25
    } else if let Some(n) = l.split_whitespace().find_map(|w| w.trim_end_matches(['x', '×']).parse::<f32>().ok()) {
        n
    } else if l.contains("reset") || l.contains("default") {
        1.0
    } else {
        return None;
    };
    Some(format!("orb size {:.2}×", set_orb_scale(to)))
}

/// The wizard's view: the screen falls into a dark veil, the orb and its sky grow into the middle,
/// and every instrument of the song stands round it on its own plate: its name, its sound, its
/// fader, pan and reverb as small arcs, muted or not, and a glow that rises and falls with the
/// part of the spectrum it lives in. Read from the producer's session (no calls to Live).
pub fn draw_wizard(painter: &egui::Painter, screen: Rect, c: Pos2, r: f32, t: f32, cursor: Pos2, open: f32) {
    use std::f32::consts::{PI, TAU};
    // the veil, deepest at the edges
    painter.rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha((205.0 * open) as u8));
    for k in 0..10 {
        let f = k as f32 / 10.0;
        painter.circle_filled(c, screen.width().max(screen.height()) * (0.75 - 0.05 * k as f32), col([10, 6, 22], 0.04 * open * f));
    }
    // the outer circle of the instruments: an ellipse beyond the sky's ring, with faint runes
    // between the sky's ring and the screen's edge, with room for the plates outside it
    let (rx, ry) = ((screen.width() * 0.5 - 230.0).max(r * 5.8 * 1.15), (screen.height() * 0.5 - 70.0).max(r * 2.5 * 1.3));
    let ring = |a: f32| c + Vec2::new(a.cos() * rx, a.sin() * ry);
    let n = 96;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU + t * 0.01;
        let major = i % 8 == 0;
        let (p, q) = (ring(a), c + (ring(a) - c) * if major { 1.035 } else { 1.015 });
        painter.line_segment([p, q], Stroke::new(if major { 1.2 } else { 0.7 }, col([190, 170, 240], if major { 0.35 } else { 0.16 } * open)));
    }
    let Some(sess) = wizard_session() else {
        stext(painter, c + Vec2::new(0.0, ry + 40.0), egui::Align2::CENTER_CENTER, "no instruments yet: \"make a song\" and they gather here", FontId::proportional(15.0), col([214, 204, 236], 0.9 * open));
        return;
    };
    let style = sess.spec.style;
    let parts: Vec<&str> = ["drums", "break", "bass", "chords", "lead", "sky"].into_iter().filter(|p| *p != "break" || sess.spec.breaks).collect();
    let levels = crate::bands::levels();
    let band = |lo: usize, hi: usize| levels[lo.min(crate::bands::N - 1)..=hi.min(crate::bands::N - 1)].iter().copied().fold(0.0f32, f32::max);
    stext(painter, c + Vec2::new(0.0, -ry - 30.0), egui::Align2::CENTER_CENTER, format!("{} · {} · {:.0} BPM", style.name().to_uppercase(), sess.spec.key_name().to_uppercase(), sess.spec.bpm), FontId::proportional(16.0), col([236, 226, 255], 0.9 * open));
    for (i, part) in parts.iter().enumerate() {
        // plates spaced round the outer circle, starting at the lower left and going over the top
        let a = PI * 0.75 + i as f32 / parts.len() as f32 * TAU;
        let anchor = ring(a);
        let right = anchor.x >= c.x;
        let sound = if *part == "sky" {
            "Ethereal Brushed Bells".to_string()
        } else {
            sess.sounds.get(*part).map(|x| x.split_once(':').map(|y| y.1).unwrap_or(x).to_string()).unwrap_or_else(|| crate::producer::sounds(style, part).1.first().copied().unwrap_or("").to_string())
        };
        let mix = {
            let b = crate::producer::base_mix(style, part);
            let d = sess.mix.get(*part).copied().unwrap_or([0.0; 3]);
            [(b[0] + d[0]).clamp(0.0, 1.0), (b[1] + d[1]).clamp(-1.0, 1.0), (b[2] + d[2]).clamp(0.0, 1.0)]
        };
        let muted = sess.muted.contains(*part);
        let glow = match *part {
            "drums" | "break" => band(0, 2).max(band(13, 17)),
            "bass" => band(1, 4),
            "chords" => band(6, 10),
            "lead" => band(10, 14),
            _ => band(14, 17),
        } * if muted { 0.2 } else { 1.0 };
        let hue: [u8; 3] = match *part {
            "drums" => [255, 170, 120],
            "break" => [255, 140, 170],
            "bass" => [150, 130, 255],
            "chords" => [190, 160, 255],
            "lead" => [140, 210, 255],
            _ => [206, 198, 255],
        };
        let w = 190.0;
        let h = 74.0;
        let min = Pos2::new(if right { anchor.x + 14.0 } else { anchor.x - 14.0 - w }, anchor.y - h * 0.5);
        let plate = Rect::from_min_size(min, Vec2::new(w, h));
        let hover = plate.expand(6.0).contains(cursor);
        // the plate: mist that swells with its sound, a hazy rim (brighter under the pointer)
        for k in (0..7).rev() {
            let grow = 1.0 + k as f32 * 3.4;
            painter.rect_filled(plate.expand(grow), CornerRadius::same((8.0 + grow) as u8), col(mix3([18, 12, 36], hue, 0.18 + 0.5 * glow), (0.10 + 0.10 * glow) * (1.0 - k as f32 / 7.0).powf(1.4) * open));
        }
        painter.rect_filled(plate, CornerRadius::same(8), Color32::from_rgba_unmultiplied(12, 9, 26, (150.0 * open) as u8));
        let rim = if hover { 0.55 } else { 0.18 + 0.3 * glow };
        painter.rect_stroke(plate.expand(1.5), CornerRadius::same(9), Stroke::new(1.8, col(hue, rim * open)), egui::StrokeKind::Outside);
        // the tether to the sky
        let from = Pos2::new(if right { plate.min.x } else { plate.max.x }, plate.center().y);
        painter.line_segment([anchor, from], Stroke::new(0.8, col(hue, 0.35 * open)));
        painter.circle_filled(anchor, 2.5 + 3.0 * glow, col(hue, (0.5 + 0.5 * glow) * open));
        let tx = plate.min.x + 10.0;
        stext(painter, Pos2::new(tx, plate.min.y + 8.0), egui::Align2::LEFT_TOP, format!("{}{}", part.to_uppercase(), if muted { "  · MUTED" } else { "" }), FontId::proportional(14.0), col(mix3(hue, [255, 255, 255], 0.4), 0.95 * open));
        stext(painter, Pos2::new(tx, plate.min.y + 26.0), egui::Align2::LEFT_TOP, sound, FontId::proportional(11.5), col([214, 204, 236], 0.85 * open));
        // three gauges: fader, pan (from the middle), reverb
        for (k, (label, v, centred)) in [("VOL", mix[0], false), ("PAN", mix[1], true), ("VERB", mix[2], false)].into_iter().enumerate() {
            let gx = tx + k as f32 * 58.0;
            let gy = plate.min.y + 54.0;
            stext(painter, Pos2::new(gx, gy - 9.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(9.0), col([170, 160, 200], 0.8 * open));
            let gw = 48.0;
            painter.line_segment([Pos2::new(gx, gy + 4.0), Pos2::new(gx + gw, gy + 4.0)], Stroke::new(1.0, col([110, 96, 160], 0.4 * open)));
            let (a0, a1) = if centred { (gx + gw * 0.5, gx + gw * 0.5 + gw * 0.5 * v) } else { (gx, gx + gw * v) };
            painter.line_segment([Pos2::new(a0.min(a1), gy + 4.0), Pos2::new(a0.max(a1), gy + 4.0)], Stroke::new(2.4, col(hue, 0.85 * open)));
        }
    }
    stext(painter, Pos2::new(c.x, screen.max.y - 40.0), egui::Align2::CENTER_CENTER, "say \"close the orb\" to leave · \"play the sky\" to hear it", FontId::proportional(12.0), col([170, 160, 200], 0.6 * open));
}

fn mix3(a: [u8; 3], b: [u8; 3], f: f32) -> [u8; 3] {
    mix(a, b, f)
}

/// The producer's session for the wizard's view, read at most every two seconds.
fn wizard_session() -> Option<crate::producer::Session> {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::time::Instant, Option<crate::producer::Session>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap();
    if let Some((at, s)) = c.as_ref() {
        if at.elapsed().as_secs_f32() < 2.0 {
            return s.clone();
        }
    }
    let s = crate::producer::Session::load();
    *c = Some((std::time::Instant::now(), s.clone()));
    s
}

/// Where the Moon's shadow ends across a row of its disc: the terminator's x (disc radius 1,
/// centre 0, x towards the lit limb) at height `y` (-1..1) for a Moon `lit` (0..1) lit. New: the
/// terminator sits on the lit limb (all shadow); half: straight down the middle; full: on the far
/// limb (no shadow). The shadow is everything between the far limb and this.
pub fn terminator_x(lit: f32, y: f32) -> f32 {
    (1.0 - 2.0 * lit.clamp(0.0, 1.0)) * (1.0 - y * y).max(0.0).sqrt()
}

/// The Moon's phase as a shadow reaching into a corner of the screen. The Moon is a huge disc
/// centred just beyond the top corner, almost all of it off the page; its unlit part falls across
/// the corner as a soft darkness shaped by the true terminator: a thin crescent of shade near
/// full, a deep pool near new, nothing at all at full. Waxing (lit from the west after sunset) it
/// hangs at the top right and its dark limb reaches in leftwards; waning, the top left, reaching
/// right. The terminator is feathered and shimmers a little; the whole shade breathes slowly.
pub fn draw_moon_shadow(painter: &egui::Painter, screen: Rect, t: f32) {
    let sky = crate::sky::shown();
    let lit = sky.moon_lit as f32;
    if lit > 0.985 {
        return;
    }
    let big = screen.height() * 0.62;
    // waxing: top right, shadow towards the left (-x); waning: top left, shadow towards the right
    let (centre, toward) = if sky.moon_waxing {
        (Pos2::new(screen.max.x + big * 0.18, screen.min.y - big * 0.22), -1.0f32)
    } else {
        (Pos2::new(screen.min.x - big * 0.18, screen.min.y - big * 0.22), 1.0f32)
    };
    let breath = 0.92 + 0.08 * (t * 0.21).sin();
    let deep = 0.46 * breath;
    let rows = 72;
    let cols = 28;
    let mut mesh = egui::Mesh::default();
    for i in 0..=rows {
        let y = -1.0 + 2.0 * i as f32 / rows as f32;
        // the far (dark) limb and the terminator, measured along `toward`
        let limb = (1.0 - y * y).max(0.0).sqrt();
        let shimmer = 0.018 * ((y * 9.0 + t * 0.35).sin() + 0.6 * (y * 23.0 - t * 0.5).sin());
        let term = -terminator_x(lit, y) + shimmer; // flipped: positive = into the dark side
        for j in 0..=cols {
            let u = j as f32 / cols as f32;
            // from the terminator out to the far limb
            let d = term + (limb - term) * u;
            let p = centre + Vec2::new(toward * d * big, y * big);
            // feathered: no edge at the terminator (fades in over its first fifth), none at the
            // limb either, and the shade thins towards the top and bottom of the disc
            let feather_in = (u / 0.35).clamp(0.0, 1.0);
            let feather_out = ((1.0 - u) / 0.12).clamp(0.0, 1.0);
            let a = deep * feather_in.powf(1.6) * feather_out * (1.0 - y.abs().powf(3.0));
            let a = if limb <= term { 0.0 } else { a };
            mesh.colored_vertex(p, Color32::from_black_alpha((a * 255.0) as u8));
        }
    }
    let w = (cols + 1) as u32;
    for i in 0..rows as u32 {
        for j in 0..cols as u32 {
            let k = i * w + j;
            mesh.add_triangle(k, k + 1, k + w);
            mesh.add_triangle(k + 1, k + w + 1, k + w);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    // moonlight: a pale haze on the lit side of the terminator, brightest at the edge and gone a
    // quarter of the way to the lit limb, so the curve of the phase reads on a dark screen too
    let mut glow = egui::Mesh::default();
    let bands = 14;
    for i in 0..=rows {
        let y = -1.0 + 2.0 * i as f32 / rows as f32;
        let limb = (1.0 - y * y).max(0.0).sqrt();
        let shimmer = 0.018 * ((y * 9.0 + t * 0.35).sin() + 0.6 * (y * 23.0 - t * 0.5).sin());
        let term = -terminator_x(lit, y) + shimmer;
        for j in 0..=bands {
            let u = j as f32 / bands as f32;
            // from the terminator back towards the lit limb (never past it)
            let d = (term - 0.28 * u).max(-limb);
            let p = centre + Vec2::new(toward * d * big, y * big);
            let a = 0.10 * breath * (1.0 - u).powf(2.2) * (u / 0.08).clamp(0.0, 1.0).max(0.35) * (1.0 - y.abs().powf(3.0));
            let a = if limb <= term { 0.0 } else { a };
            glow.colored_vertex(p, Color32::from_rgba_unmultiplied(206, 198, 255, (a * 255.0) as u8));
        }
    }
    let w = (bands + 1) as u32;
    for i in 0..rows as u32 {
        for j in 0..bands as u32 {
            let k = i * w + j;
            glow.add_triangle(k, k + 1, k + w);
            glow.add_triangle(k + 1, k + w + 1, k + w);
        }
    }
    painter.add(egui::Shape::mesh(glow));
}

/// The chronograph label the pointer opened, kept while the pointer reads it.
static HELD: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);

/// How far each chronograph label's border has faded in (0..1): in while hovered, out after.
fn label_hover(name: &'static str, over: bool) -> f32 {
    use std::sync::Mutex;
    static FADES: Mutex<Vec<(&'static str, f32)>> = Mutex::new(Vec::new());
    let mut v = FADES.lock().unwrap();
    let i = match v.iter().position(|x| x.0 == name) {
        Some(i) => i,
        None => {
            v.push((name, 0.0));
            v.len() - 1
        }
    };
    let f = &mut v[i].1;
    *f = if over { (*f + 0.12).min(1.0) } else { (*f - 0.05).max(0.0) };
    *f
}

/// The galactic centre's hour angle (radians, 0 = due south at Greenwich) and the Sun's longitude
/// minus the galactic centre's (radians, -π..π), from a computed sky.
pub fn sky_alignment_of(sky: &crate::sky::Sky) -> (f32, f32) {
    (sky.gc_hour_angle as f32, crate::sky::sep(sky.bodies[0].lon, crate::sky::gc_lon(sky.d)).to_radians() as f32)
}

/// "tuner", "/tuner", "what note", "which note am I playing": show the note for a while.
pub fn is_tuner_ask(s: &str) -> bool {
    let l = s.trim().to_lowercase();
    l == "tuner" || l == "/tuner" || l.contains("what note") || l.contains("which note") || l.starts_with("tune ")
}

/// A dyslexia-friendly font: OpenDyslexic, Atkinson Hyperlegible or Lexend if one is placed in a
/// `fonts` folder next to the program; otherwise Verdana from Windows (recommended in the
/// British Dyslexia Association style guide). Nothing is bundled.
pub fn install_font(ctx: &egui::Context) -> Option<String> {
    // every font found, best first: OpenDyslexic, Atkinson Hyperlegible, Lexend, then Verdana.
    // Later ones fill in any glyphs the first one lacks.
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("fonts"))) {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            files.extend(rd.flatten().map(|e| e.path()).filter(|p| {
                let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                (n.ends_with(".ttf") || n.ends_with(".otf")) && !n.contains("bold") && !n.contains("italic")
            }));
        }
    }
    let rank = |p: &std::path::PathBuf| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if n.contains("dyslex") { 0 } else if n.contains("atkinson") || n.contains("hyperleg") { 1 } else if n.contains("lexend") { 2 } else { 3 }
    };
    files.sort_by_key(rank);
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let verdana = std::path::Path::new(&windir).join("Fonts").join("verdana.ttf");
    if verdana.exists() {
        files.push(verdana);
    }
    let mut fonts = egui::FontDefinitions::default();
    let mut names = Vec::new();
    for (i, path) in files.iter().enumerate() {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let name = path.file_stem()?.to_string_lossy().to_string();
        fonts.font_data.insert(name.clone(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(i, name.clone());
        names.push(name);
    }
    if names.is_empty() {
        return None;
    }
    ctx.set_fonts(fonts);
    Some(names.join(", "))
}

/// A circuit trace: starts at the tube, runs inwards in right angles, ends in a node.
#[derive(Clone, Debug)]
pub struct Trace {
    pub pts: Vec<Pos2>,
    pub len: f32,
    pub speed: f32,
    pub offset: f32,
    pub s_frac: f32,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32) / (1u64 << 31) as f32
    }
}

pub fn gen_traces(screen: Rect) -> Vec<Trace> {
    let (path, perim) = frame_path(screen, FRAME_INSET, FRAME_RADIUS);
    let mut rng = Rng(0x5eed_1234_abcd);
    let mut out = Vec::new();
    let mut s = 30.0;
    while s < perim {
        let idx = path.partition_point(|p| p.s < s).min(path.len() - 1);
        let base = path[idx];
        s += 70.0 + rng.next() * 90.0;
        if base.n.x.abs() != 1.0 && base.n.y.abs() != 1.0 {
            continue; // skip the rounded corners
        }
        let tangent = Vec2::new(-base.n.y, base.n.x);
        let mut p = base.p + base.n * 5.0;
        let mut pts = vec![p];
        let legs = 2;
        let mut depth = 5.0;
        for k in 0..legs * 2 - 1 {
            if k % 2 == 0 {
                let l = 14.0 + rng.next() * 30.0;
                if depth + l > 95.0 {
                    break;
                }
                p += base.n * l;
                depth += l;
            } else {
                let sign = if rng.next() < 0.5 { -1.0 } else { 1.0 };
                p += tangent * sign * (8.0 + rng.next() * 24.0);
            }
            pts.push(p);
        }
        if pts.len() < 2 {
            continue;
        }
        let len: f32 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        out.push(Trace { pts, len, speed: 40.0 + rng.next() * 60.0, offset: rng.next() * 400.0, s_frac: base.s / perim });
    }
    out
}

impl Trace {
    pub fn at(&self, dist: f32) -> Pos2 {
        let mut d = dist.clamp(0.0, self.len);
        for w in self.pts.windows(2) {
            let l = (w[1] - w[0]).length();
            if d <= l {
                return w[0] + (w[1] - w[0]) * (d / l.max(1e-6));
            }
            d -= l;
        }
        *self.pts.last().unwrap()
    }
}

pub fn draw_traces(painter: &egui::Painter, traces: &[Trace], t: f32, strength: f32, violet: f32, speed: f32) {
    for tr in traces {
        let c = mix(VIOLET, LILAC, 0.3 + 0.3 * (tr.s_frac * 6.0 + t * 0.4).sin().abs() * (1.0 + violet * 0.0));
        painter.add(egui::Shape::line(tr.pts.clone(), Stroke::new(0.9, col(c, 0.2 * strength))));
        let end = *tr.pts.last().unwrap();
        painter.circle_filled(end, 1.9, col(c, 0.65 * strength));
        painter.circle_stroke(end, 4.0, Stroke::new(0.8, col(c, 0.22 * strength)));
        // a spark travelling from the tube to the node, then a short rest
        let cycle = tr.len + 70.0;
        let d = (t * tr.speed * speed + tr.offset) % cycle;
        if d < tr.len {
            for k in 0..5 {
                let dd = d - k as f32 * 5.0;
                if dd < 0.0 {
                    break;
                }
                let fade = 1.0 - k as f32 / 5.0;
                let q = tr.at(dd);
                if k == 0 {
                    painter.circle_filled(q, 5.0, col(c, 0.1 * strength));
                }
                painter.circle_filled(q, 1.7 * fade + 0.5, col(mix(c, [255, 255, 255], 0.6), 0.9 * fade * strength));
            }
        }
    }
}

/// Put a short message where the user will see it, even while the agent is idle.
pub fn caption_pub(shared: &Shared, msg: String) {
    caption(shared, msg);
}

/// Do a studio request on its own thread, with progress in the captions.
fn start_studio(shared: &std::sync::Arc<Shared>, i: crate::studio::Intent) {
    let sh = shared.clone();
    shared.busy.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        if let Some(r) = crate::studio::run(i, &|m| caption(&sh, m)) {
            caption(&sh, r);
        }
        sh.busy.store(false, Ordering::Relaxed);
    });
}

fn caption(shared: &Shared, msg: String) {
    *shared.reading.lock().unwrap() = (crate::model::Reading { detections: Vec::new(), summary: msg }, std::time::Instant::now());
}

pub fn set_voice(shared: &Shared, v: crate::config::Voice) {
    *shared.voice.lock().unwrap() = v;
    caption(shared, format!("voice: {}", v.name()));
}

/// A full-width list row that lights up softly in violet under the pointer.
#[allow(dead_code)]
fn highlight_row(ui: &mut egui::Ui, text: &str, f: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), f * 0.95), egui::Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same((f * 0.25) as u8), col(VIOLET, 0.2));
        p.rect_filled(Rect::from_min_size(rect.min + egui::vec2(0.0, f * 0.2), egui::vec2((f * 0.05).max(2.0), rect.height() - f * 0.4)), CornerRadius::same(2), col(LILAC, 0.9));
    }
    let shown: String = if text.chars().count() > 80 { text.chars().take(77).chain("...".chars()).collect() } else { text.to_string() };
    p.text(rect.left_center() + egui::vec2(f * 0.3, 0.0), egui::Align2::LEFT_CENTER, shown, FontId::proportional(f * 0.6), Color32::from_gray(if resp.hovered() { 240 } else { 200 }));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Boxes start fading after this many seconds and are gone after FADE_END.
const FADE_START: f32 = 6.0;
const FADE_END: f32 = 10.0;

impl Overlay {
    fn draw_detections(&self, painter: &egui::Painter, screen: Rect, dets: &[Detection], fade: f32) {
        if fade <= 0.0 {
            return;
        }
        for d in dets {
            let rect = Rect::from_min_max(
                Pos2::new(screen.min.x + d.x0 * screen.width(), screen.min.y + d.y0 * screen.height()),
                Pos2::new(screen.min.x + d.x1 * screen.width(), screen.min.y + d.y1 * screen.height()),
            );
            let c = d.category.rgb();
            painter.rect_filled(rect, CornerRadius::same(4), col(c, 0.035 * fade));
            // corner brackets only: light, precise, never hides the content
            let arm = (rect.width().min(rect.height()) * 0.3).clamp(6.0, 18.0);
            let corners = [
                (rect.left_top(), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)),
                (rect.right_top(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)),
                (rect.right_bottom(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, -1.0)),
                (rect.left_bottom(), Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0)),
            ];
            for (p, h, v) in corners {
                painter.add(egui::Shape::line(vec![p + h * arm, p, p + v * arm], Stroke::new(5.0, col(c, 0.1 * fade))));
                painter.add(egui::Shape::line(vec![p + h * arm, p, p + v * arm], Stroke::new(1.8, col(c, 0.95 * fade))));
            }
            let text = if d.label.is_empty() { d.category.name().to_string() } else { d.label.clone() };
            let f = self.font;
            let galley = painter.layout_no_wrap(text, FontId::proportional(f * 0.32), Color32::from_gray(235));
            let size = galley.size() + egui::vec2(f * 0.45, f * 0.15);
            let mut tag_min = Pos2::new(rect.min.x, rect.min.y - size.y - 4.0);
            if tag_min.y < screen.min.y {
                tag_min.y = rect.min.y + 4.0;
            }
            let tag = Rect::from_min_size(tag_min, size);
            let r = CornerRadius::same((f * 0.18) as u8);
            painter.rect_filled(tag, r, Color32::from_rgba_unmultiplied(12, 14, 22, (210.0 * fade) as u8));
            painter.rect_stroke(tag, r, Stroke::new(0.8, col(c, 0.5 * fade)), StrokeKind::Inside);
            painter.circle_filled(Pos2::new(tag.min.x + f * 0.2, tag.center().y), f * 0.06, col(c, fade));
            painter.galley(Pos2::new(tag.min.x + f * 0.33, tag.min.y + f * 0.075), galley, Color32::from_gray(235));
        }
    }

    /// Lookout's own cursor: a violet arrow with a soft glow and a fading trail. It glides to each target.
    fn draw_ai_cursor(&mut self, painter: &egui::Painter, ctx: &egui::Context, t: f32) {
        let target = *self.shared.ai_cursor.lock().unwrap();
        let Some((px, py)) = target else {
            self.ai_pos = None;
            self.ai_trail.clear();
            return;
        };
        let ppp = ctx.pixels_per_point();
        let goal = Pos2::new(px / ppp, py / ppp);
        let pos = match self.ai_pos {
            Some(p) => p + (goal - p) * 0.22,
            None => goal,
        };
        self.ai_pos = Some(pos);
        self.ai_trail.push(pos);
        if self.ai_trail.len() > 14 {
            self.ai_trail.remove(0);
        }
        let s = (self.font / 68.0).clamp(0.6, 2.0);
        let n = self.ai_trail.len();
        for (i, p) in self.ai_trail.iter().enumerate() {
            let a = (i as f32 + 1.0) / n as f32;
            painter.circle_filled(*p, 3.0 * s * a, col(VIOLET, 0.25 * a));
        }
        let pulse = 0.75 + 0.25 * (t * 5.0).sin();
        painter.circle_filled(pos, 22.0 * s, col(VIOLET, 0.08 * pulse));
        painter.circle_filled(pos, 11.0 * s, col(LILAC, 0.16 * pulse));
        let arrow = vec![
            pos,
            pos + egui::vec2(0.0, 26.0 * s),
            pos + egui::vec2(7.0 * s, 19.0 * s),
            pos + egui::vec2(12.0 * s, 29.0 * s),
            pos + egui::vec2(16.0 * s, 27.0 * s),
            pos + egui::vec2(11.5 * s, 17.5 * s),
            pos + egui::vec2(20.0 * s, 17.5 * s),
        ];
        painter.add(egui::Shape::closed_line(arrow.clone(), Stroke::new(6.0 * s, col(VIOLET, 0.25))));
        painter.add(egui::Shape::Path(egui::epaint::PathShape {
            points: arrow,
            closed: true,
            fill: col([46, 30, 80], 0.92),
            stroke: egui::epaint::PathStroke::new(1.8 * s, col(LILAC, 0.95)),
        }));
        ctx.request_repaint();
    }

    /// A risky Act step waits here for the user's yes.
    fn draw_confirm(&mut self, painter: &egui::Painter, screen: Rect, t: f32) {
        let Some(what) = self.shared.pending.lock().unwrap().clone() else {
            self.confirm_since = None;
            self.card_seen = Rect::NOTHING;
            return;
        };
        let f = self.font;
        let title = painter.layout(format!("Lookout wants to: {what}"), FontId::proportional(f * 0.36), Color32::WHITE, 620.0);
        let keys = painter.layout_no_wrap("Ctrl+Alt+Y  yes        Ctrl+Alt+N  no".into(), FontId::proportional(f * 0.3), col(LILAC, 1.0));
        let w = title.size().x.max(keys.size().x) + f * 0.9;
        let h = title.size().y + keys.size().y + f * 0.9;
        let since = *self.confirm_since.get_or_insert(t);
        let p = ((t - since) / 0.3).clamp(0.0, 1.0);
        let card = Rect::from_min_size(Pos2::new(screen.center().x - w / 2.0, self.card_top), egui::vec2(w, h)).translate(leaf(p, t, w, h));
        self.card_seen = card;
        let ty = card.min.y + f * 0.35;
        sgalley(painter, Pos2::new(card.min.x + f * 0.45, ty), title.clone(), NAVY);
        sgalley(painter, Pos2::new(card.min.x + f * 0.45, ty + title.size().y + f * 0.2), keys, EMBER);
    }

    /// The input line: the request and every option squeezed into one slim, glossy, console-style
    /// bar. It lives in its own little window that Windows leaves out of every screenshot (screen
    /// shares, Lookout's own vision, test captures), so what you type is only seen once it's sent.
    #[allow(deprecated)]
    fn pill(&mut self, ctx: &egui::Context, screen: Rect, t: f32, _acting: bool) {
        // clicking the orb opens the line ready to type, like the hotkey: it stays until sent or
        // closed (hovering still only peeks)
        let clicked = ctx.input(|i| i.pointer.primary_pressed());
        if clicked && self.shared.show.load(Ordering::Relaxed) && self.orb_rect.expand(6.0).contains(self.cursor) {
            self.shared.ask_open.store(true, Ordering::Relaxed);
            self.hover_open = false;
            self.hover_left = None;
            self.focus_req = true;
        }
        let want = self.shared.ask_open.load(Ordering::Relaxed) && self.shared.show.load(Ordering::Relaxed);
        crate::cozy::WANTED.store(self.shared.pending.lock().unwrap().is_some(), Ordering::Relaxed);
        if want && !self.was_ask {
            // opened by the hotkey: type at once. Opened by hovering the orb: the line takes the
            // keyboard only when the pointer moves onto it, so a passing glance doesn't pull focus
            // away from Ableton.
            if !self.hover_open {
                self.focus_req = true;
            }
            self.ask_since = t;
        }
        self.was_ask = want;
        self.pill_rect = Rect::NOTHING;
        self.drop_rect = Rect::NOTHING;
        if !want {
            *crate::cozy::LINE_AREA.lock().unwrap() = None;
            self.line_hidden = false;
            self.line_shaped = false;
            self.line_sig = 0;
            self.line_rect = Rect::NOTHING;
            return;
        }
        let ppp = ctx.pixels_per_point();
        let (w, h) = (LINE_W / ppp, LINE_H / ppp);
        let top = self.panel_top.max(screen.min.y + 24.0);
        let pos = Pos2::new(screen.center().x - w / 2.0, top);
        // a click on the line (caught by the overlay, see update_passthrough) gives it the keys;
        // Windows lets a click move focus where a mere hover often can't
        if clicked && self.line_rect.expand(10.0).contains(self.cursor) {
            self.focus_req = true;
            self.hover_focused = true;
        }
        let id = egui::ViewportId::from_hash_of("lookout-line");
        let builder = egui::ViewportBuilder::default()
            .with_title(LINE_TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            // appearing (on hover) must not take the keyboard from Ableton; focus comes on request
            .with_active(false)
            .with_resizable(false)
            .with_position(pos)
            .with_inner_size(egui::vec2(w, h));
        let shared = self.shared.clone();
        self.line_rect = Rect::from_min_size(pos, egui::vec2(w, h));
        *crate::cozy::LINE_AREA.lock().unwrap() = Some([(pos.x * ppp) as i32, (pos.y * ppp) as i32, ((pos.x + w) * ppp) as i32, ((pos.y + h) * ppp) as i32]);
        ctx.show_viewport_immediate(id, builder, |ui, _class| {
            let vctx = ui.ctx().clone();
            // (developers can see it in captures with LOOKOUT_SHOW_LINE=1; never the default)
            if !self.line_hidden && std::env::var_os("LOOKOUT_SHOW_LINE").is_none() {
                self.line_hidden = hide_from_capture(LINE_TITLE);
            }
            if self.hover_open && !self.hover_focused && self.line_rect.contains(self.cursor) {
                self.focus_req = true;
                self.hover_focused = true;
            }
            if self.focus_req {
                vctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            if vctx.input(|i| i.viewport().close_requested()) {
                shared.ask_open.store(false, Ordering::Relaxed);
            }
            // this window only takes the keys: it is cut to nothing, so it never shows (Windows
            // won't blend a second window here). The overlay draws the mist and the words.
            if !self.line_shaped {
                self.line_shaped = empty_window(LINE_TITLE);
            }
            let full = ui.max_rect();
            let in_rect = Rect::from_center_size(full.center(), egui::vec2(full.width() * 0.86, 30.0));
            let te = egui::TextEdit::singleline(&mut self.input)
                .font(FontId::proportional(20.0))
                .text_color(Color32::TRANSPARENT)
                .desired_width(in_rect.width())
                .frame(egui::Frame::NONE);
            let resp = ui.put(in_rect, te);
            if self.focus_req {
                resp.request_focus();
                self.focus_req = false;
            }
            if resp.has_focus() && self.input.is_empty() && ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                if let Some(q) = self.recent.first() {
                    self.input = q.clone();
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                // Esc means never mind: close and forget the draft
                self.input.clear();
                shared.ask_open.store(false, Ordering::Relaxed);
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if enter {
                let q = self.input.trim().to_string();
                self.input.clear();
                if !q.is_empty() {
                    self.recent.retain(|x| x != &q);
                    self.recent.insert(0, q.clone());
                    self.recent.truncate(5);
                    // only now does the request become visible (and readable in screenshots)
                    caption(&shared, format!("you: {q}"));
                    shared.ask_open.store(false, Ordering::Relaxed);
                }
                use crate::studio::Intent;
                // the orb's size and the wizard's view, done here (not studio intents)
                let orb_said = if q.is_empty() { None } else { orb_words(&q) };
                match crate::studio::route(&q, crate::producer::Session::load().is_some()) {
                    _ if q.is_empty() => {}
                    _ if orb_said.is_some() => caption(&shared, orb_said.clone().unwrap_or_default()),
                    Intent::Tuner => address_tuner(10.0),
                    Intent::Voice(name) => match crate::config::Voice::from_name(&name) {
                        Some(v) => set_voice(&shared, v),
                        None => caption(&shared, "voices: lynch cooper loglady gordon albert truman giant audrey plain".into()),
                    },
                    Intent::Watch(on) => {
                        let v = on.unwrap_or(shared.paused.load(Ordering::Relaxed));
                        shared.paused.store(!v, Ordering::Relaxed);
                        caption(&shared, format!("watching the screen {}", if v { "on" } else { "off" }));
                    }
                    Intent::Do(task) => {
                        shared.request_hwnd.store(shared.target_hwnd.load(Ordering::Relaxed), Ordering::Relaxed);
                        *shared.act_request.lock().unwrap() = Some(task);
                        self.act_hold = 3.0;
                    }
                    Intent::Chat(q) => {
                        *shared.query.lock().unwrap() = Some(q);
                        self.act_hold = 3.0;
                    }
                    Intent::Stop => {
                        shared.act_stop.store(true, Ordering::Relaxed);
                        start_studio(&shared, Intent::Stop);
                    }
                    i => start_studio(&shared, i),
                }
            }
            vctx.request_repaint_after(Duration::from_millis(33));
        });
    }

    /// The input line as the overlay draws it: frosted mist in the background's own colour,
    /// thickest in the middle and gone at the edges, and the words centred on it, each letter in
    /// the inverse of what is behind it. Empty, it shows only a still caret: no suggestions.
    fn draw_line(&self, p: &egui::Painter, t: f32) {
        let full = self.line_rect;
        let behind = crate::cozy::BEHIND.lock().unwrap().clone();
        let cols = if behind.1.is_empty() { vec![[24u8, 20, 34]; crate::cozy::LINE_COLS] } else { behind.1 };
        let avg = {
            let mut a = [0u32; 3];
            for c in &cols {
                for i in 0..3 {
                    a[i] += c[i] as u32;
                }
            }
            [0, 1, 2].map(|i| (a[i] / cols.len() as u32) as u8)
        };
        let mid = full.center();
        for k in (1..=14).rev() {
            let f = k as f32 / 14.0;
            let r = Rect::from_center_size(mid, egui::vec2(full.width() * (0.30 + 0.66 * f), full.height() * (0.35 + 0.6 * f)));
            p.rect_filled(r, CornerRadius::same((r.height() / 2.0).min(255.0) as u8), col(avg, 0.15 * (1.0 - f).powf(0.8) + 0.02));
        }
        for k in 0..5 {
            let ph = t * 0.15 + k as f32 * 1.3;
            let c = mid + Vec2::new(ph.sin() * full.width() * 0.28, (ph * 1.7).cos() * full.height() * 0.12);
            for j in (1..=6).rev() {
                let f = j as f32 / 6.0;
                p.circle_filled(c, full.height() * 0.42 * f, col(mix(avg, [200, 190, 230], 0.2), 0.035 * (1.0 - f)));
            }
        }
        let ppp = p.ctx().pixels_per_point();
        let col_at = |x: f32| -> Color32 {
            let [x0, _, x1, _] = behind.0;
            let i = if x1 > x0 { (((x * ppp - x0 as f32) / (x1 - x0) as f32) * cols.len() as f32) as isize } else { 0 };
            let c = crate::cozy::inverse_text(cols[i.clamp(0, cols.len() as isize - 1) as usize]);
            Color32::from_rgb(c[0], c[1], c[2])
        };
        let font = FontId::proportional(20.0);
        let text = self.input.clone();
        let hint = false;
        let plain = p.layout_no_wrap(text.clone(), font.clone(), Color32::WHITE);
        let left = mid.x - plain.size().x / 2.0;
        let top = mid.y - plain.size().y / 2.0;
        let mut job = egui::text::LayoutJob::default();
        let xs: Vec<f32> = plain.rows.first().map(|r| r.glyphs.iter().map(|g| g.pos.x + g.advance_width / 2.0).collect()).unwrap_or_default();
        for (i, ch) in text.chars().enumerate() {
            let c = col_at(left + xs.get(i).copied().unwrap_or(0.0));
            let c = if hint { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 140) } else { c };
            job.append(&ch.to_string(), 0.0, egui::TextFormat { font_id: font.clone(), color: c, ..Default::default() });
        }
        let g = p.layout_job(job);
        p.galley(Pos2::new(left, top), g, Color32::WHITE);
        // a still caret at the end of what's typed (in the middle when nothing is): no blinking
        let x = left + plain.size().x + 3.0;
        let (y0, y1) = if text.is_empty() { (mid.y - 9.0, mid.y + 9.0) } else { (top + 3.0, top + plain.size().y - 3.0) };
        p.line_segment([Pos2::new(x, y0), Pos2::new(x, y1)], Stroke::new(1.2, col_at(x)));
    }

    /// Hovering the orb brings the line up; it goes again 1.5 s after the pointer leaves both, as
    /// long as nothing has been typed. A line opened with the hotkey stays until closed.
    fn orb_opens_line(&mut self, t: f32) {
        let open = self.shared.ask_open.load(Ordering::Relaxed);
        if !open {
            self.hover_open = false;
            self.hover_focused = false;
        }
        let over_orb = self.orb_rect.expand(6.0).contains(self.cursor);
        if over_orb && !open && self.shared.show.load(Ordering::Relaxed) {
            self.hover_open = true;
            self.hover_focused = false;
            self.shared.ask_open.store(true, Ordering::Relaxed);
        }
        if !(self.hover_open && open) {
            self.hover_left = None;
            return;
        }
        let over_line = self.line_rect.expand(12.0).contains(self.cursor);
        if over_orb || over_line || !self.input.is_empty() {
            self.hover_left = None;
        } else if t - *self.hover_left.get_or_insert(t) > 1.5 {
            self.shared.ask_open.store(false, Ordering::Relaxed);
            self.hover_open = false;
            self.hover_left = None;
        }
    }

    /// The overlay is click-through except while the pointer is over the notch.
    fn update_passthrough(&mut self, ctx: &egui::Context) {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
        if hwnd == 0 {
            return;
        }
        let mut pt = POINT { x: 0, y: 0 };
        let ok = unsafe { GetCursorPos(&mut pt) != 0 && ScreenToClient(hwnd as _, &mut pt) != 0 };
        let ppp = ctx.pixels_per_point();
        self.cursor = if ok { Pos2::new(pt.x as f32 / ppp, pt.y as f32 / ppp) } else { Pos2::new(-1.0, -1.0) };
        // the line's own window is cut to nothing (it only takes keys), so while the line is open
        // the overlay catches the pointer over it: a click there is a click on the line, not on
        // Ableton underneath
        let line_open = self.shared.ask_open.load(Ordering::Relaxed) && self.line_rect.is_positive();
        let over = ok
            && self.shared.show.load(Ordering::Relaxed)
            && (self.pill_rect.expand(8.0).contains(self.cursor)
                || self.orb_rect.expand(6.0).contains(self.cursor)
                || (line_open && self.line_rect.expand(10.0).contains(self.cursor)));
        let want = !over;
        if want != self.passthrough {
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(want));
            self.passthrough = want;
        }
    }
}

#[allow(deprecated)]
impl eframe::App for Overlay {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.shared.quit.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let t = ctx.input(|i| i.time) as f32;
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let show = self.shared.show.load(Ordering::Relaxed);
        if self.shared.busy.load(Ordering::Relaxed) {
            self.act_hold = 1.2;
        } else {
            self.act_hold = (self.act_hold - dt).max(0.0);
        }
        // the torch eases in and out instead of snapping
        let acting = self.act_hold > 0.0;
        let torch_on = ctx.animate_bool_with_time_and_easing(egui::Id::new("torch"), acting, 0.5, egui::emath::easing::quadratic_in_out);
        // analog: every action by the assistant adds energy that bleeds away, so the glow and the
        // heartbeat speed track how busy it is, not just on/off
        let torch = torch_on.max(crate::control::activity().min(1.0));
        // the violet border glow follows what Lookout hears, with an auto-gain: the loudest recent
        // level is full glow and 30 dB below it is none, so a quiet loopback (after Windows'
        // volume) moves it as much as a hot interface does
        let db = {
            let v = crate::live::view().lock().unwrap();
            match v.level_at {
                Some(at) if at.elapsed().as_secs_f32() < 0.4 => Some(20.0 * (v.level + 1e-7).log10()),
                _ => None,
            }
        };
        self.glow_peak = (self.glow_peak - dt * 2.0).max(-75.0);
        let target = match db {
            Some(db) if db > -90.0 => {
                self.glow_peak = self.glow_peak.max(db);
                ((db - (self.glow_peak - 30.0)) / 30.0).clamp(0.0, 1.0).powf(1.5)
            }
            _ => 0.0,
        };
        let k = if target > self.glow { 1.0 - (-dt * 18.0).exp() } else { 1.0 - (-dt * 2.5).exp() };
        self.glow += (target - self.glow) * k;
        crate::smoke::set_glow(self.glow);
        // seconds since the last beat heard (while a beat is going), for the gusts in the mist
        let since_beat = {
            let j = crate::jam::view().lock().unwrap();
            match j.last_beat {
                Some(b) if j.bpm > 0.0 && b.elapsed().as_secs_f32() < 4.0 * 60.0 / j.bpm => b.elapsed().as_secs_f32(),
                _ => 100.0,
            }
        };
        crate::smoke::set_beat(since_beat);
        if std::env::var("LOOKOUT_GLOW_DEBUG").is_ok() && (t * 2.0).fract() < dt * 2.0 {
            eprintln!("glow {:.2} level {:?} dB peak {:.1}", self.glow, db, self.glow_peak);
        }
        let mut screen = Rect::NOTHING;
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            screen = ui.max_rect();
            if !show {
                return;
            }
            let painter = ui.painter().clone();
            if (self.traces_for - screen.size()).length() > 1.0 {
                self.traces = gen_traces(screen);
                self.traces_for = screen.size();
            }
            // quiet by default: a dim, slow breath; it brightens only while Lookout is acting
            let hum = 0.5 + 0.5 * (t * std::f32::consts::TAU * 0.2).sin();
            let calm = 0.55 + 0.35 * torch;
            let strength = (0.92 + 0.08 * hum) * calm * flicker(t);
            let lamp = flicker(t) * (0.5 + 0.5 * torch);
            draw_fog(&painter, screen, t, lamp * 1.5 + 0.3 * hum);
            if self.mist.is_empty() {
                self.mist = load_mist(&ctx);
            }
            draw_mist_layers(&painter, screen, t, &self.mist, torch, 1.0);
            let speed = 0.6 + 1.4 * torch;
            // circuit traces and the heartbeat only wake up while the model is working
            if torch > 0.01 {
                draw_traces(&painter, &self.traces, t, strength * torch, torch, speed);
            }
            // (no neon frame round the screen: the fog and the glow mark the edge on their own)
            // ---- the orb (tuner, beat, key at a glance), the one line below it, captions under that
            let (reading, at) = {
                let g = self.shared.reading.lock().unwrap();
                (g.0.clone(), g.1)
            };
            let age = at.elapsed().as_secs_f32();
            let fade = if age <= FADE_START { 1.0 } else { (1.0 - (age - FADE_START) / (FADE_END - FADE_START)).clamp(0.0, 1.0) };
            draw_moon_shadow(&painter, screen, t);
            let orb = draw_orb(&painter, screen, t, self.cursor, torch);
            self.orb_rect = orb;
            // the line sits just under the orb's lowest reach, so it doesn't follow its drift
            self.panel_top = screen.min.y + ORB_Y + 9.0 + ORB_R * 1.32 * 1.5 + 4.0;
            if self.line_rect.is_positive() {
                self.draw_line(&painter, t);
            }
            let f = self.font;
            if !reading.summary.is_empty() && fade > 0.0 {
                let g = painter.layout(reading.summary.clone(), FontId::proportional(f * 0.3), Color32::WHITE, 640.0);
                let top = if self.line_rect.is_positive() { self.line_rect.max.y + 8.0 } else { orb.max.y + 14.0 };
                let r = Rect::from_min_size(Pos2::new(screen.center().x - g.size().x / 2.0 - 14.0, top), g.size() + Vec2::new(28.0, 12.0));
                cloud(&painter, r.expand(8.0), t, fade);
                sgalley(&painter, Pos2::new(r.min.x + 14.0, r.min.y + 6.0), g, Color32::from_white_alpha((240.0 * fade) as u8));
                let near = r.expand(40.0).contains(self.cursor);
                let veil = painter.with_clip_rect(r.expand(30.0));
                draw_mist_layers(&veil, screen, t, &self.mist, torch, if near { 0.2 } else { 0.55 });
            }
            self.card_top = screen.min.y + screen.height() * 0.42;
            draw_highlights(&painter, ui.ctx().pixels_per_point(), t);
            if torch > 0.01 {
                draw_torch(&painter, screen, t, torch);
            }
            self.draw_detections(&painter, screen, &reading.detections, fade);
            self.draw_ai_cursor(&painter, &ctx, t);
            self.draw_confirm(&painter, screen, t);
        });
        self.orb_opens_line(t);
        self.pill(&ctx, screen, t, acting);
        if show && screen.is_positive() {
            self.endless.show(&ctx, screen, t, &self.mist, !CAPTURABLE.load(Ordering::Relaxed));
        }
        self.update_passthrough(&ctx);
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_path_is_a_closed_loop_with_inward_normals() {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 600.0));
        let (path, perim) = frame_path(screen, 10.0, 30.0);
        assert!(path.len() > 200 && perim > 3000.0 && perim < 3300.0);
        for pt in &path {
            assert!((pt.n.length() - 1.0).abs() < 1e-3);
            // stepping along the normal moves towards the screen centre
            assert!((pt.p + pt.n * 5.0 - screen.center()).length() < (pt.p - screen.center()).length() + 1e-3);
        }
        assert!(path.windows(2).all(|w| w[1].s > w[0].s));
    }

    #[test]
    fn words_size_the_orb_and_open_the_wizards_view() {
        assert!(orb_words("make a song").is_none());
        assert!(orb_words("orb size 2").unwrap().contains("2.00"));
        assert!(orb_words("orb bigger").unwrap().contains("2.50"));
        assert!(orb_words("orb size 9").unwrap().contains("3.00"), "clamped");
        assert!(orb_words("orb reset").unwrap().contains("1.00"));
        assert!(orb_words("wizard view").is_some() && WIZARD.load(std::sync::atomic::Ordering::Relaxed));
        assert!(orb_words("close the orb").is_some() && !WIZARD.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn the_moons_shadow_follows_its_phase() {
        // new: the terminator is on the lit limb, so the shadow spans the whole disc
        assert!((terminator_x(0.0, 0.0) - 1.0).abs() < 1e-6);
        // half: straight down the middle
        assert!(terminator_x(0.5, 0.3).abs() < 1e-6);
        // full: on the far limb, no shadow; gibbous: a crescent of shade on the far side
        assert!((terminator_x(1.0, 0.0) + 1.0).abs() < 1e-6);
        let g = terminator_x(0.72, 0.0);
        assert!(g < 0.0 && g > -1.0);
        // the shadow's width across the middle row is the unlit share of the diameter
        assert!(((1.0 + g) / 2.0 - 0.28).abs() < 1e-5);
    }

    #[test]
    fn the_orb_floats_near_the_top_and_breathes_gently() {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1700.0, 1000.0));
        for i in 0..200 {
            let t = i as f32 * 0.37;
            let c = orb_centre(screen, t);
            assert!((c.x - 850.0).abs() <= 16.0 && (c.y - ORB_Y).abs() <= 9.0);
            let (p, _) = orb_pulse(t);
            assert!((0.0..=1.0).contains(&p));
        }
        let ctx = egui::Context::default();
        let painter = egui::Painter::new(ctx, egui::LayerId::background(), screen);
        let area = draw_orb(&painter, screen, 1.0, Pos2::new(-1.0, -1.0), 0.5);
        assert!(area.contains(orb_centre(screen, 1.0)));
    }

    #[test]
    fn traces_stay_near_the_edge_and_inside_the_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 1000.0));
        let tr = gen_traces(screen);
        assert!(tr.len() > 40);
        for t in &tr {
            assert!(t.len > 10.0);
            for p in &t.pts {
                assert!(screen.expand(1.0).contains(*p), "{p:?}");
            }
            assert!(t.at(0.0).distance(t.pts[0]) < 0.01 && t.at(t.len + 9.0).distance(*t.pts.last().unwrap()) < 0.01);
        }
    }

    #[test]
    fn flicker_stays_in_range_and_mostly_steady() {
        let mut dips = 0;
        for i in 0..20000 {
            let f = flicker(i as f32 * 0.01);
            assert!((0.0..=1.0).contains(&f));
            if f < 0.8 {
                dips += 1;
            }
        }
        // a few short stutters, not a strobe
        assert!(dips > 0 && dips < 1500, "{dips}");
    }

    #[test]
    fn neon_palette_wraps_and_stays_in_range() {
        assert_eq!(neon(0.0), NEON[0]);
        assert_eq!(neon(1.0), neon(0.0));
        assert_eq!(neon(-0.5), neon(0.5));
    }

    #[test]
    fn glow_mesh_has_geometry_and_fades_to_clear() {
        let ctx = egui::Context::default();
        let painter = egui::Painter::new(ctx, egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0)));
        draw_fog(&painter, Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0)), 1.0, 1.0);
        let r = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        draw_traces(&painter, &gen_traces(r), 1.0, 1.0, 0.0, 1.0);
        draw_torch(&painter, Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0)), 1.0, 1.0);
    }
}
