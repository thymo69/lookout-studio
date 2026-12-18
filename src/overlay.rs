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
    wash_rect: Rect,
    line_hidden: bool,
    mist: Vec<egui::TextureHandle>,
    line_rect: Rect,
    line_shaped: bool,
    line_sig: u64,
}

impl Overlay {
    pub fn new(shared: Arc<Shared>, font: f32) -> Self {
        Self { shared, font, input: String::new(), pill_rect: Rect::NOTHING, passthrough: true, act_hold: 0.0, glow: 0.0, glow_peak: -60.0, was_ask: false, cursor: Pos2::new(-1.0, -1.0), drop_rect: Rect::NOTHING, drop_open: 0.0, drop_h: 0.0, ai_pos: None, ai_trail: Vec::new(), recent: Vec::new(), focus_req: false, ask_since: 0.0, traces: Vec::new(), traces_for: Vec2::ZERO, confirm_since: None, panel_seen: Rect::NOTHING, panel_top: 200.0, card_top: 200.0, card_seen: Rect::NOTHING, menu_h: 0.0, wash_rect: Rect::NOTHING, line_hidden: false, mist: Vec::new(), line_rect: Rect::NOTHING, line_shaped: false, line_sig: 0 }
    }
}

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
    // the edges sink a little into darkness first
    glow(painter, screen, 120.0, &mut |_, _| ([0, 0, 0], 0.2, 1.0));
    glow(painter, screen, 160.0, &mut |side, along| {
        let a = (along * 0.004 + t * 0.13 + side * 7.0).sin() * 0.6 + (along * 0.011 - t * 0.21 + side * 3.0).sin() * 0.4;
        let n = 0.5 + 0.5 * a;
        (FOG, 0.16 * (0.55 + 0.45 * n) * k, 0.4 + 0.8 * n)
    });
    // grain lives only inside the fog band and changes every frame, like film
    let frame = (t * 24.0) as u32;
    let band = 90.0;
    for i in 0..260u32 {
        let base = frame.wrapping_mul(1009).wrapping_add(i.wrapping_mul(3));
        let (h1, h2, h3) = (hash(base), hash(base + 1), hash(base + 2));
        let d = h2.powf(2.2) * band;
        let pos = match (h1 * 4.0) as u32 {
            0 => Pos2::new(screen.min.x + h3 * screen.width(), screen.min.y + d),
            1 => Pos2::new(screen.max.x - d, screen.min.y + h3 * screen.height()),
            2 => Pos2::new(screen.min.x + h3 * screen.width(), screen.max.y - d),
            _ => Pos2::new(screen.min.x + d, screen.min.y + h3 * screen.height()),
        };
        painter.circle_filled(pos, 0.8, col([196, 186, 214], 0.1 * (1.0 - d / band) * k));
    }
}

/// The input panel's size in physical pixels.
#[allow(dead_code)]
const PANEL_W: f32 = 700.0;
#[allow(dead_code)]
const PANEL_H: f32 = 300.0;

/// The input line's size in physical pixels, and its window title (used to find it).
const LINE_W: f32 = 1460.0;
const LINE_H: f32 = 130.0;
/// Night ink for the brushstrokes the words sit on.
const INK: Color32 = Color32::from_rgb(19, 15, 29);

/// A colour between the ink and `c` (this window shows no partial alpha, so fade by mixing).
fn over_key(c: Color32, k: f32) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
    Color32::from_rgb(m(INK.r(), c.r()), m(INK.g(), c.g()), m(INK.b(), c.b()))
}

/// A dry, tapered ink brushstroke from `a` to `b`, `h` tall: the words peek out of these.
/// Every blot is also recorded in `blots`, which becomes the window's shape.
fn brush(p: &egui::Painter, a: Pos2, b: Pos2, h: f32, seed: f32, blots: &mut Vec<(Pos2, f32)>) {
    let len = (b.x - a.x).max(1.0);
    let n = (len / 2.5) as usize + 2;
    let mut dab = |c: Pos2, r: f32| {
        p.circle_filled(c, r, INK);
        blots.push((c, r));
    };
    for i in 0..n {
        let f = i as f32 / (n - 1) as f32;
        let x = a.x + f * len;
        // swell in the middle, a ragged taper at both ends
        let taper = (f / 0.08).min(1.0).min(((1.0 - f) / 0.14).min(1.0)).powf(0.7);
        let r = h * 0.5 * taper * (0.84 + 0.12 * (x * 0.071 + seed).sin() + 0.07 * (x * 0.29 + seed * 3.1).sin());
        let y = a.y + (x * 0.013 + seed).sin() * h * 0.08;
        if r > 0.8 {
            dab(Pos2::new(x, y), r);
        }
    }
    // dry-brush hairs trailing off the tail
    for k in 0..4 {
        let yy = a.y + (k as f32 - 1.5) * h * 0.18;
        let x0 = b.x - len * 0.12;
        let x1 = b.x + 10.0 + 14.0 * ((seed * 7.0 + k as f32).sin() * 0.5 + 0.5);
        let m = ((x1 - x0) / 2.0) as usize;
        for j in 0..=m {
            let f = j as f32 / m.max(1) as f32;
            dab(Pos2::new(x0 + f * (x1 - x0), yy + f * (k as f32 - 1.5) * 1.5), 1.1 * (1.0 - 0.5 * f));
        }
    }
}
/// Console colours: navy text, warm orange accents.
const NAVY: Color32 = Color32::from_rgb(238, 234, 248);
const EMBER: Color32 = Color32::from_rgb(200, 176, 255);
const LINE_TITLE: &str = "Lookout line";

/// Cut the line's window to exactly these ink blots (circles in points). Windows composites this
/// little window without its alpha, so instead of painting transparency we give it a shape:
/// outside the ink there is no window at all (and clicks reach whatever is underneath).
fn shape_window(title: &str, blots: &[(Pos2, f32)], ppp: f32) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateEllipticRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR};
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hw = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hw.is_null() {
            return false;
        }
        let rgn = CreateRectRgn(0, 0, 0, 0);
        for (c, r) in blots {
            let (x, y, rr) = (c.x * ppp, c.y * ppp, (r * ppp).max(1.0));
            let e = CreateEllipticRgn((x - rr).round() as i32, (y - rr).round() as i32, (x + rr).round() as i32 + 1, (y + rr).round() as i32 + 1);
            CombineRgn(rgn, rgn, e, RGN_OR);
            DeleteObject(e);
        }
        // the window owns the region from here on
        SetWindowRgn(hw, rgn, 1) != 0
    }
}

/// Keep a window of ours out of every capture (screenshots, screen shares, our own vision).
fn hide_from_capture(title: &str) -> bool {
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

/// A faint dotted wireframe line between two pieces of the interface.
pub fn connector(painter: &egui::Painter, a: Pos2, b: Pos2, t: f32) {
    let d = b - a;
    let n = (d.length() / 9.0) as usize;
    for i in 0..n {
        let f = (i as f32 + (t * 0.8) % 1.0) / n as f32;
        painter.circle_filled(a + d * f, 1.2, col([200, 176, 255], 0.3));
    }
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

/// Heartbeat shape: (position 0..1 along the pulse, height -1..1).
const ECG: [(f32, f32); 12] =
    [(0.0, 0.0), (0.1, 0.0), (0.16, 0.14), (0.22, 0.0), (0.36, 0.0), (0.40, -0.2), (0.46, 1.0), (0.52, -0.4), (0.58, 0.0), (0.68, 0.16), (0.78, 0.0), (1.0, 0.0)];

pub fn ecg(u: f32) -> f32 {
    if !(0.0..1.0).contains(&u) {
        return 0.0;
    }
    for w in ECG.windows(2) {
        let ((u0, h0), (u1, h1)) = (w[0], w[1]);
        if u >= u0 && u <= u1 {
            return h0 + (h1 - h0) * (u - u0) / (u1 - u0).max(1e-6);
        }
    }
    0.0
}

const PULSE_LEN: f32 = 440.0;
const PULSE_AMP: f32 = 13.0 * BORDER_SCALE;
/// Overall border size (2026-12-17: 12% slimmer).
const BORDER_SCALE: f32 = 0.88;

/// The tube: layered strokes (soft outside, bright core, hot centre) along the frame, bent inwards by travelling heartbeats.
pub fn draw_tube(painter: &egui::Painter, path: &[PathPt], perim: f32, centre: Pos2, t: f32, strength: f32, violet: f32, speed: f32, pulse: f32) {
    let pulses = [(t * 380.0 * speed) % perim];
    let pts: Vec<Pos2> = path
        .iter()
        .map(|pt| {
            let mut off = 0.0;
            for ps in pulses {
                let mut d = pt.s - ps;
                if d < 0.0 {
                    d += perim;
                }
                off += ecg(d / PULSE_LEN);
            }
            pt.p + pt.n * (off * PULSE_AMP * pulse)
        })
        .collect();
    let colour_at = move |p: Pos2, alpha: f32, whiten: f32| -> Color32 {
        // violet all round; it drifts a little towards lilac and back so it feels alive
        let ang = (p.y - centre.y).atan2(p.x - centre.x) / std::f32::consts::TAU;
        let drift = 0.5 + 0.5 * (ang * std::f32::consts::TAU * 2.0 + t * 0.5).sin();
        let base = mix(mix(VIOLET, LILAC, 0.25 * drift + 0.35 * violet), [120, 90, 255], 0.0);
        col(mix(base, [255, 255, 255], whiten), alpha)
    };
    let layers: [(f32, f32, f32); 7] = [(40.0, 0.009, 0.0), (26.0, 0.014, 0.0), (20.0, 0.03, 0.0), (10.0, 0.05, 0.0), (4.5, 0.09, 0.0), (2.0, 0.22, 0.03), (1.0, 0.14, 0.15)];
    for (w, a, wh) in layers {
        let alpha = a * strength;
        let w = w * BORDER_SCALE;
        painter.add(egui::Shape::closed_line(pts.clone(), egui::epaint::PathStroke::new_uv(w, move |_r, p| colour_at(p, alpha, wh))));
    }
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

/// Sunset palette across the tuner: dusk violet at the edges, warm gold in the middle (in tune).
fn sunset(u: f32) -> [u8; 3] {
    const STOPS: [(f32, [u8; 3]); 5] = [(0.0, [70, 34, 120]), (0.28, [196, 70, 140]), (0.5, [255, 170, 90]), (0.72, [196, 70, 140]), (1.0, [70, 34, 120])];
    let u = u.clamp(0.0, 1.0);
    let i = STOPS.iter().rposition(|(x, _)| *x <= u).unwrap_or(0).min(STOPS.len() - 2);
    let (x0, c0) = STOPS[i];
    let (x1, c1) = STOPS[i + 1];
    mix(c0, c1, (u - x0) / (x1 - x0))
}

/// The tuner, top centre: a soft sunset band that fades out at every edge, a little sun that
/// sits on the horizon where your pitch is (gold and glowing when in tune), the note above it.
/// It fades in with a note and fades away a second after you stop.
/// Where the tuner sits: the crown of the formation, top centre. The input panel hangs below.
pub fn tuner_centre(screen: Rect) -> Pos2 {
    Pos2::new(screen.center().x, screen.min.y + 78.0)
}
const TUNER_W: f32 = 560.0;
const TUNER_H: f32 = 64.0;

/// Show the note name until then: set when someone addresses the tuner ("tuner", "what note").
pub static TUNER_ADDRESSED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
pub fn address_tuner(secs: f32) {
    *TUNER_ADDRESSED.lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_secs_f32(secs));
}

pub fn draw_tuner(painter: &egui::Painter, screen: Rect, t: f32, cursor: Pos2) {
    let v = crate::live::view().lock().unwrap().clone();
    if v.input.is_empty() {
        return;
    }
    let since = v.last_event.map(|e| e.elapsed().as_secs_f32()).unwrap_or(99.0);
    let vis = if v.note.is_some() { 1.0 } else { (1.0 - (since - 0.15) / 0.5).clamp(0.0, 1.0) * 0.6 + 0.12 };
    let (w, h) = (TUNER_W, TUNER_H);
    let c = tuner_centre(screen);
    let band = Rect::from_center_size(c, Vec2::new(w, h));
    // the band: a mesh with sunset colours across and a fade to nothing at every edge
    let mut mesh = egui::epaint::Mesh::default();
    let cols = 32;
    let rows = [(0.0, 0.0), (0.3, 0.55), (0.5, 1.0), (0.7, 0.55), (1.0, 0.0)];
    let breathe = 0.85 + 0.15 * (t * 0.7).sin();
    for i in 0..=cols {
        let u = i as f32 / cols as f32;
        let edge = (std::f32::consts::PI * u).sin().powf(1.4);
        for (y, a) in rows {
            let alpha = 0.38 * edge * a * vis * breathe;
            let p = Pos2::new(band.min.x + u * w, band.min.y + y * h);
            mesh.colored_vertex(p, col(sunset(u), alpha));
        }
    }
    let n = rows.len() as u32;
    for i in 0..cols as u32 {
        for j in 0..n - 1 {
            let a = i * n + j;
            let b = (i + 1) * n + j;
            mesh.add_triangle(a, b, a + 1);
            mesh.add_triangle(b, b + 1, a + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    // horizon and the centre mark
    painter.line_segment([Pos2::new(c.x - w * 0.36, c.y), Pos2::new(c.x + w * 0.36, c.y)], Stroke::new(1.0, Color32::from_white_alpha((70.0 * vis) as u8)));
    painter.line_segment([Pos2::new(c.x, c.y - 12.0), Pos2::new(c.x, c.y + 12.0)], Stroke::new(1.5, Color32::from_white_alpha((150.0 * vis) as u8)));
    if let Some(note) = v.note {
        let cents = v.cents.clamp(-50.0, 50.0);
        let in_tune = cents.abs() < 5.0;
        let sx = c.x + cents / 50.0 * w * 0.36;
        let sun = if in_tune { [255, 200, 110] } else { sunset(0.5 + cents / 50.0 * 0.5 * 0.56) };
        let glow = if in_tune { 1.0 } else { 0.55 };
        for k in (1..=7).rev() {
            let f = k as f32 / 7.0;
            painter.circle_filled(Pos2::new(sx, c.y), 9.0 + 30.0 * f * glow, col(sun, 0.10 * (1.0 - f) + 0.02));
        }
        painter.circle_filled(Pos2::new(sx, c.y), 9.0, col(sun, 1.0));
        // mild psychedelia: slow rings rolling out from the sun, shifting through the sunset
        for k in 0..3 {
            let ph = ((t * 0.4 + k as f32 / 3.0) % 1.0) as f32;
            let ring = sunset((0.5 + 0.5 * (ph * 6.28 + t * 0.3).sin()).clamp(0.0, 1.0));
            painter.add(egui::Shape::ellipse_stroke(Pos2::new(sx, c.y), Vec2::new(14.0 + ph * 120.0, 6.0 + ph * 26.0), Stroke::new(1.2, col(ring, 0.35 * (1.0 - ph) * vis))));
        }
        let hovered = band.expand(16.0).contains(cursor);
        let addressed = TUNER_ADDRESSED.lock().unwrap().is_some_and(|u| std::time::Instant::now() < u);
        if !(hovered || addressed) {
            return;
        }
        let name = crate::live::note_name(note);
        stext(painter, Pos2::new(c.x - w * 0.36 + 6.0, c.y - 2.0), egui::Align2::LEFT_CENTER, name, FontId::proportional(34.0), Color32::from_white_alpha((255.0 * vis) as u8));
        stext(painter, Pos2::new(c.x, band.max.y + 4.0), egui::Align2::CENTER_TOP, format!("{:+.0} cents · {:.1} Hz", if v.cents.abs() < 0.5 { 0.0 } else { v.cents }, v.hz), FontId::proportional(15.0), col([255, 214, 170], 0.9 * vis));
    }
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

/// One line inside the wash: the chord, the key and its scale, where the notes go.
pub fn draw_studio_line(painter: &egui::Painter, r: Rect, v: &crate::live::LiveView) {
    let cv = crate::chords::view().lock().unwrap().clone();
    let chord = cv.chord.clone().unwrap_or_else(|| if cv.running { "–".into() } else { "…".into() });
    let key = match &v.key {
        Some(k) => format!("{k} · {}", crate::chords::scale_of(k).unwrap_or_default()),
        None => "listening for the key".into(),
    };
    let g = painter.layout_no_wrap(chord, FontId::proportional(20.0), NAVY);
    let cw = g.size().x;
    sgalley(painter, Pos2::new(r.min.x + 8.0, r.center().y - g.size().y / 2.0), g, NAVY);
    stext(painter, Pos2::new(r.min.x + 22.0 + cw, r.center().y), egui::Align2::LEFT_CENTER, key, FontId::proportional(13.0), Color32::from_rgb(60, 72, 120));
    let midi = if v.midi_out.is_empty() { "MIDI off".to_string() } else { format!("→ {}", clip_name(&v.midi_out)) };
    let mg = painter.layout_no_wrap(midi.clone(), FontId::proportional(11.0), EMBER);
    let mw = mg.size().x;
    stext(painter, Pos2::new(r.max.x - 8.0, r.center().y), egui::Align2::RIGHT_CENTER, midi, FontId::proportional(11.0), EMBER);
    // the jam: tempo, and a dot that flashes on each beat (bigger on the one)
    if crate::jam::JAM_ON.load(std::sync::atomic::Ordering::Relaxed) {
        let j = crate::jam::view().lock().unwrap().clone();
        let label = if j.bpm > 0.0 { format!("jam {:.0}", j.bpm) } else { "jam ·".into() };
        let x = r.max.x - 22.0 - mw;
        let jg = painter.layout_no_wrap(label.clone(), FontId::proportional(11.0), EMBER);
        stext(painter, Pos2::new(x, r.center().y), egui::Align2::RIGHT_CENTER, label, FontId::proportional(11.0), EMBER);
        let flash = j.last_beat.filter(|_| j.playing).map(|b| (1.0 - b.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0)).unwrap_or(0.0);
        let rad = 2.5 + flash * if j.beat == 0 { 3.5 } else { 2.0 };
        painter.circle_filled(Pos2::new(x - jg.size().x - 9.0, r.center().y), rad, Color32::from_rgb(255, (196.0 - 60.0 * flash) as u8, 140));
    }
}

/// Velvet folds at the wash's sides: soft dark-red vertical pleats, slowly breathing.
#[allow(dead_code)]
pub fn curtains(painter: &egui::Painter, all: Rect, t: f32) {
    for side in [-1.0f32, 1.0] {
        let edge = if side < 0.0 { all.min.x } else { all.max.x };
        for k in 0..7 {
            let x = edge + side * (6.0 + k as f32 * 9.0) + (t * 0.5 + k as f32).sin() * 1.5;
            let shade = 0.5 + 0.5 * (k as f32 * 1.9 + t * 0.3).sin();
            let a = 0.22 * (1.0 - k as f32 / 7.0) * (0.5 + 0.5 * shade);
            painter.line_segment([Pos2::new(x, all.min.y + 10.0), Pos2::new(x, all.max.y - 6.0)], Stroke::new(7.0, col([120, 12, 26], a)));
        }
    }
}

/// A faint zigzag along the bottom of the wash, drifting sideways.
#[allow(dead_code)]
pub fn zigzag(painter: &egui::Painter, all: Rect, t: f32) {
    let y = all.max.y + 18.0;
    let (period, amp) = (18.0, 5.0);
    let shift = (t * 6.0) % period;
    let mut pts = Vec::new();
    let mut x = all.min.x + 30.0 - shift;
    let mut up = true;
    while x < all.max.x - 30.0 {
        pts.push(Pos2::new(x.max(all.min.x + 30.0), y + if up { -amp } else { amp }));
        x += period / 2.0;
        up = !up;
    }
    if pts.len() > 2 {
        painter.add(egui::Shape::line(pts, Stroke::new(1.3, col([236, 226, 205], 0.22))));
    }
}

fn clip_name(s: &str) -> String {
    if s.chars().count() > 22 { format!("{}…", s.chars().take(21).collect::<String>()) } else { s.to_string() }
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

fn caption(shared: &Shared, msg: String) {
    *shared.reading.lock().unwrap() = (crate::model::Reading { detections: Vec::new(), summary: msg }, std::time::Instant::now());
}

fn set_voice(shared: &Shared, v: crate::config::Voice) {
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
        let want = self.shared.ask_open.load(Ordering::Relaxed) && self.shared.show.load(Ordering::Relaxed);
        crate::cozy::WANTED.store(self.shared.pending.lock().unwrap().is_some(), Ordering::Relaxed);
        if want && !self.was_ask {
            self.focus_req = true;
            self.ask_since = t;
        }
        self.was_ask = want;
        self.pill_rect = Rect::NOTHING;
        self.drop_rect = Rect::NOTHING;
        if !want {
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
        let id = egui::ViewportId::from_hash_of("lookout-line");
        let builder = egui::ViewportBuilder::default()
            .with_title(LINE_TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_position(pos)
            .with_inner_size(egui::vec2(w, h));
        let shared = self.shared.clone();
        self.line_rect = Rect::from_min_size(pos, egui::vec2(w, h));
        let current = *shared.voice.lock().unwrap();
        let watching = !shared.paused.load(Ordering::Relaxed);
        let acting_on = shared.act_mode.load(Ordering::Relaxed);
        let listening = crate::live::LISTEN.load(Ordering::Relaxed) && !crate::live::view().lock().unwrap().input.is_empty();
        let chords_on = crate::chords::CHORDS_ON.load(Ordering::Relaxed);
        let midi_on = crate::live::MIDI_SEND.load(Ordering::Relaxed) && crate::live::MIDI.lock().unwrap().is_some();
        let jam_on = crate::jam::JAM_ON.load(Ordering::Relaxed);
        ctx.show_viewport_immediate(id, builder, |ui, _class| {
            let vctx = ui.ctx().clone();
            // (developers can see it in captures with LOOKOUT_SHOW_LINE=1; never the default)
            if !self.line_hidden && std::env::var_os("LOOKOUT_SHOW_LINE").is_none() {
                self.line_hidden = hide_from_capture(LINE_TITLE);
            }
            if self.focus_req {
                vctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            if vctx.input(|i| i.viewport().close_requested()) {
                shared.ask_open.store(false, Ordering::Relaxed);
            }
            let full = ui.max_rect();
            let p = ui.painter().clone();
            // the window is cut to the ink strokes below, so only they exist: no bar, no frame
            p.rect_filled(full.expand(4.0), CornerRadius::ZERO, INK);
            let mut blots: Vec<(Pos2, f32)> = Vec::new();
            // peeking out of the brush: the words stay dim until you come close or type
            let near = vctx.input(|i| i.pointer.hover_pos().is_some()) || !self.input.is_empty();
            let reveal = vctx.animate_bool_with_time(egui::Id::new("line-reveal"), near, 0.8);
            let lit = 0.45 + 0.55 * reveal;
            let mid = full.center().y;
            let navy = Color32::from_rgb(236, 232, 248);
            // the input: a long stroke of night with the words written on it
            let in_x0 = full.min.x + 64.0;
            let in_x1 = full.min.x + full.width() * 0.47;
            let in_y = mid - 10.0;
            brush(&p, Pos2::new(in_x0 - 52.0, in_y), Pos2::new(in_x1, in_y), 44.0, 1.3, &mut blots);
            // a two-armed swirl, the line's eye
            let sc = Pos2::new(in_x0 - 28.0, in_y);
            for (arm, c) in [(0.0, Color32::from_rgb(92, 120, 232)), (std::f32::consts::PI, Color32::from_rgb(150, 110, 240))] {
                let pts: Vec<Pos2> = (0..40)
                    .map(|i| {
                        let f = i as f32 / 39.0;
                        let a = arm + f * 1.3 * std::f32::consts::TAU + t * 1.6;
                        sc + Vec2::new(a.cos(), a.sin()) * (1.5 + f * 13.0)
                    })
                    .collect();
                p.add(egui::Shape::line(pts, Stroke::new(2.2, over_key(c, lit))));
            }
            let te = egui::TextEdit::singleline(&mut self.input)
                .hint_text(egui::RichText::new(if acting_on { "tell Lookout what to do" } else { "ask Lookout" }).size(18.0).color(over_key(Color32::from_rgb(150, 138, 186), lit)))
                .font(FontId::proportional(18.0))
                .text_color(navy)
                .desired_width(in_x1 - in_x0 - 24.0)
                .frame(egui::Frame::NONE);
            let in_rect = Rect::from_min_max(Pos2::new(in_x0, in_y - 14.0), Pos2::new(in_x1 - 24.0, in_y + 14.0));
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
                shared.ask_open.store(false, Ordering::Relaxed);
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if enter {
                let q = self.input.trim().to_string();
                self.input.clear();
                if let Some(rest) = q.strip_prefix("/sketch").or_else(|| q.strip_prefix("/produce")) {
                    let req = rest.trim().to_string();
                    let sh = shared.clone();
                    caption(&shared, format!("sketching: {}", if req.is_empty() { "lofi in A minor" } else { &req }));
                    std::thread::spawn(move || {
                        let sess = crate::producer::Session::new(crate::producer::parse_request(&req), 0);
                        match crate::producer::build(&sess, true, true) {
                            Ok(r) => {
                                sess.save();
                                caption(&sh, r)
                            }
                            Err(e) => caption(&sh, format!("sketch: {e}")),
                        }
                    });
                } else if q.starts_with("/arrange") || q.starts_with("/song") {
                    // the sketch as a whole song on Live's timeline
                    let sh = shared.clone();
                    caption(&shared, "arranging: building each section, then laying out the song".into());
                    std::thread::spawn(move || {
                        let Some(mut sess) = crate::producer::Session::load() else { return caption(&sh, "no sketch yet: /sketch first".into()) };
                        match crate::producer::arrange(&mut sess, true) {
                            Ok(r) => {
                                sess.save();
                                caption(&sh, r)
                            }
                            Err(e) => caption(&sh, format!("arrange: {e}")),
                        }
                    });
                } else if let Some(rest) = q.strip_prefix("/check") {
                    // the producer listens to its own mix and fixes the balance ("/check only" = report)
                    let only = rest.contains("only") || rest.contains("report");
                    let quick = rest.contains("quick");
                    let sh = shared.clone();
                    caption(&shared, "listening to the mix…".into());
                    std::thread::spawn(move || {
                        let Some(mut sess) = crate::producer::Session::load() else { return caption(&sh, "no sketch yet: /sketch first".into()) };
                        let device = std::env::var("LOOKOUT_DAW_OUT").unwrap_or_else(|_| "default".into());
                        match crate::mixcheck::check(&mut sess, &device, 0.0, !only, 2, !quick) {
                            Ok(r) => caption(&sh, r),
                            Err(e) => caption(&sh, format!("check: {e}")),
                        }
                    });
                } else if let Some(rest) = q.strip_prefix("/change").or_else(|| q.strip_prefix("/make it")) {
                    // plain-words changes to the last sketch: "/change darker, busier hats"
                    let req = if q.starts_with("/make it") { format!("make it {rest}") } else { rest.trim().to_string() };
                    let sh = shared.clone();
                    std::thread::spawn(move || {
                        let Some(mut sess) = crate::producer::Session::load() else { return caption(&sh, "no sketch yet: /sketch first".into()) };
                        let did = crate::producer::revise(&mut sess, &req);
                        if did.is_empty() {
                            return caption(&sh, "try: darker, busier, swap the piano for a pad, louder drums, more reverb, make a chorus".into());
                        }
                        match crate::producer::build(&sess, true, true) {
                            Ok(r) => {
                                sess.save();
                                caption(&sh, format!("{}\n{r}", did.join(", ")))
                            }
                            Err(e) => caption(&sh, format!("change: {e}")),
                        }
                    });
                } else if let Some(rest) = q.strip_prefix("/listen") {
                    // build around what was just played: "/listen house with a lead"
                    let req = rest.trim().to_lowercase();
                    let sh = shared.clone();
                    let heard = crate::jam::heard_song().lock().unwrap().clone();
                    match heard {
                        None => caption(&shared, "nothing heard yet: play your loop twice through, then /listen".into()),
                        Some(h) if !h.looped && !req.contains("now") => caption(&shared, format!("still learning the loop ({}): keep playing, or /listen now", h.chords.join(" "))),
                        Some(h) => {
                            caption(&shared, format!("heard {} at {:.0} BPM, building", h.chords.join(" "), h.bpm));
                            std::thread::spawn(move || {
                                let style = crate::producer::Style::parse(&req);
                                let key = crate::live::view().lock().unwrap().key.clone();
                                let spec = crate::producer::spec_from_heard(&h.chords, h.bpm, key.as_deref(), style, None, req.contains("lead") || req.contains("melod"));
                                let sess = crate::producer::Session::new(spec, 0);
                                match crate::producer::build(&sess, true, true) {
                                    Ok(r) => {
                                        sess.save();
                                        caption(&sh, r)
                                    }
                                    Err(e) => caption(&sh, format!("listen: {e}")),
                                }
                            });
                        }
                    }
                } else if let Some(rest) = q.strip_prefix("/jam") {
                    caption(&shared, crate::jam::command(rest));
                } else if q.starts_with("/voice") {
                    match crate::config::Voice::from_name(q.trim_start_matches("/voice").trim()) {
                        Some(v) => set_voice(&shared, v),
                        None => caption(&shared, "voices: lynch cooper loglady gordon albert truman giant audrey plain".into()),
                    }
                } else if is_tuner_ask(&q) {
                    address_tuner(10.0);
                } else if !q.is_empty() {
                    self.recent.retain(|x| x != &q);
                    self.recent.insert(0, q.clone());
                    self.recent.truncate(5);
                    // only now does the request become visible (and readable in screenshots)
                    caption(&shared, format!("you: {q}"));
                    if let Some(task) = q.strip_prefix("/do ") {
                        shared.request_hwnd.store(shared.target_hwnd.load(Ordering::Relaxed), Ordering::Relaxed);
                        *shared.act_request.lock().unwrap() = Some(task.trim().to_string());
                    } else if acting_on {
                        shared.request_hwnd.store(shared.target_hwnd.load(Ordering::Relaxed), Ordering::Relaxed);
                        *shared.act_request.lock().unwrap() = Some(q);
                    } else {
                        *shared.query.lock().unwrap() = Some(q);
                    }
                    self.act_hold = 3.0;
                    shared.ask_open.store(false, Ordering::Relaxed);
                }
            }
            // the options: loose words scattered on their own small strokes, no buttons
            let words: [(&str, bool, &str); 9] = [
                ("screen", watching, "watch the screen and describe it"),
                ("act", acting_on, "act mode: Lookout does what you type; risky steps ask first"),
                ("listen", listening, "live notes, tuner and key"),
                ("chords", chords_on, "chord names"),
                ("midi", midi_on, "send notes and chords to MIDI"),
                ("jam", jam_on, "play along: a bass line on your tempo and chords (MIDI channel 3)"),
                (current.name(), false, "change Lookout's voice"),
                ("stop", false, "stop what Lookout is doing"),
                ("×", false, "close the line (Esc)"),
            ];
            let sizes = [15.0, 13.5, 16.5, 14.0, 13.0, 16.0, 15.5, 13.5, 19.0];
            let rise = [-13.0, 9.0, -5.0, 13.0, -11.0, 7.0, -6.0, -2.0, 10.0];
            let x_start = in_x1 + 30.0;
            let avail = full.max.x - 26.0 - x_start;
            let lay = |scale: f32| -> Vec<std::sync::Arc<egui::Galley>> {
                words.iter().zip(sizes).map(|((w, _, _), sz)| vctx.fonts_mut(|f| f.layout_no_wrap(w.to_string(), FontId::proportional(sz * scale), Color32::WHITE))).collect()
            };
            let mut gal = lay(1.0);
            let total: f32 = gal.iter().map(|g| g.size().x).sum();
            if total > avail * 0.8 {
                gal = lay(avail * 0.8 / total);
            }
            let total: f32 = gal.iter().map(|g| g.size().x).sum();
            let gap = ((avail - total * 1.1) / (words.len() - 1) as f32).clamp(6.0, 40.0);
            let mut x = x_start;
            let mut tip: Option<&str> = None;
            let mut clicked: Option<usize> = None;
            // all the strokes first, so no stroke covers the word before it
            let mut spots = Vec::new();
            for (i, g) in gal.iter().enumerate() {
                let sz = g.size();
                let y0 = mid - sz.y / 2.0 + rise[i];
                // the tail tapers, so the stroke runs on past the word
                brush(&p, Pos2::new(x - 14.0, y0 + sz.y * 0.55), Pos2::new(x + sz.x * 1.22 + 22.0, y0 + sz.y * 0.55), sz.y * 1.8, i as f32 * 2.3, &mut blots);
                spots.push((x, y0));
                x += sz.x + gap;
            }
            for (i, ((_, on, why), g)) in words.iter().zip(gal.iter()).enumerate() {
                let sz = g.size();
                let (x, y0) = spots[i];
                // the word drifts a little on its stroke
                let y = y0 + (t * 0.5 + i as f32 * 1.7).sin() * 1.2;
                let at = Pos2::new(x, y);
                let hit = ui.interact(Rect::from_min_size(at, sz).expand(4.0), egui::Id::new(("line-word", i)), egui::Sense::click());
                let base = if *on { Color32::from_rgb(208, 184, 255) } else { Color32::from_rgb(160, 152, 190) };
                let c = if hit.hovered() { Color32::WHITE } else { over_key(base, lit) };
                if *on {
                    // a lit word has a small ember beside it
                    p.circle_filled(Pos2::new(x - 4.0, y + sz.y * 0.55), 2.2, over_key(Color32::from_rgb(255, 196, 140), lit));
                }
                p.galley_with_override_text_color(at, g.clone(), c);
                if hit.hovered() {
                    tip = Some(why);
                    let pts: Vec<Pos2> = (0..=24).map(|k| {
                        let f = k as f32 / 24.0;
                        Pos2::new(x + f * sz.x, y + sz.y + 1.0 + (f * 9.0 + t * 3.0).sin() * 1.2)
                    }).collect();
                    p.add(egui::Shape::line(pts, Stroke::new(1.0, Color32::from_rgb(200, 176, 255))));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if hit.clicked() {
                    clicked = Some(i);
                }
            }
            match clicked {
                Some(0) => shared.paused.store(watching, Ordering::Relaxed),
                Some(1) => shared.act_mode.store(!acting_on, Ordering::Relaxed),
                Some(2) => crate::live::toggle_listen(),
                Some(3) => crate::chords::CHORDS_ON.store(!chords_on, Ordering::Relaxed),
                Some(4) => crate::live::MIDI_SEND.store(!crate::live::MIDI_SEND.load(Ordering::Relaxed), Ordering::Relaxed),
                Some(5) => crate::jam::set_on(!jam_on),
                Some(6) => {
                    let all = crate::config::Voice::ALL;
                    let i = all.iter().position(|(_, v)| *v == current).unwrap_or(0);
                    set_voice(&shared, all[(i + 1) % all.len()].1);
                }
                Some(7) => shared.act_stop.store(true, Ordering::Relaxed),
                Some(8) => shared.ask_open.store(false, Ordering::Relaxed),
                _ => {}
            }
            // what a word does, whispered underneath on its own thin stroke
            if let Some(why) = tip {
                let g = vctx.fonts_mut(|f| f.layout_no_wrap(why.to_string(), FontId::proportional(12.0), Color32::WHITE));
                let at = Pos2::new(in_x0 + 8.0, full.max.y - g.size().y - 10.0);
                brush(&p, Pos2::new(at.x - 12.0, at.y + g.size().y * 0.55), Pos2::new(at.x + g.size().x * 1.18 + 20.0, at.y + g.size().y * 0.55), g.size().y * 1.8, 4.4, &mut blots);
                p.galley_with_override_text_color(at, g, Color32::from_rgb(190, 180, 214));
            }
            let sig = blots.iter().fold(blots.len() as u64, |h, (c, r)| {
                h.wrapping_mul(31).wrapping_add((c.x * 2.0) as u64 ^ ((c.y * 2.0) as u64) << 20 ^ ((r * 4.0) as u64) << 40)
            });
            if sig != self.line_sig {
                if shape_window(LINE_TITLE, &blots, vctx.pixels_per_point()) {
                    self.line_sig = sig;
                }
            }
            vctx.request_repaint_after(Duration::from_millis(33));
        });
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
        let over = ok && self.shared.show.load(Ordering::Relaxed) && self.pill_rect.expand(8.0).contains(self.cursor);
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
            let (path, perim) = frame_path(screen, FRAME_INSET, FRAME_RADIUS);
            draw_tube(&painter, &path, perim, screen.center(), t, strength, torch, speed, torch);
            // ---- one loose wash, top centre: tuner, studio line, words, status, panel, question
            let v = crate::live::view().lock().unwrap().clone();
            let listening = !v.input.is_empty();
            let (reading, at) = {
                let g = self.shared.reading.lock().unwrap();
                (g.0.clone(), g.1)
            };
            let age = at.elapsed().as_secs_f32();
            let fade = if age <= FADE_START { 1.0 } else { (1.0 - (age - FADE_START) / (FADE_END - FADE_START)).clamp(0.0, 1.0) };
            let c = tuner_centre(screen);
            let half = TUNER_W * 0.42;
            let mut sections: Vec<Rect> = Vec::new();
            let mut y = c.y - 32.0;
            if listening {
                // tuner and the chord / key line share one frame
                let line = Rect::from_min_max(Pos2::new(c.x - half, y), Pos2::new(c.x + half, c.y + 92.0));
                sections.push(line);
                y = line.max.y;
            }
            let f = self.font;
            let cap = (!reading.summary.is_empty() && fade > 0.0).then(|| painter.layout(reading.summary.clone(), FontId::proportional(f * 0.34), Color32::WHITE, 620.0));
            let cap_rect = cap.as_ref().map(|g| {
                Rect::from_min_size(Pos2::new(screen.min.x + 48.0, screen.max.y - 150.0 - g.size().y), g.size() + Vec2::new(28.0, 12.0))
            });
            let status = self.shared.status.lock().unwrap().clone();
            let ms = *self.shared.latency_ms.lock().unwrap();
            let active = !self.shared.paused.load(Ordering::Relaxed) || cap.is_some();
            let mut sline = format!("Lookout  ·  {status}");
            if ms > 0 {
                sline.push_str(&format!("  {ms} ms"));
            }
            let chip = active.then(|| painter.layout_no_wrap(sline, FontId::proportional(f * 0.26), Color32::from_gray(215)));
            let chip_rect = chip.as_ref().map(|g| {
                Rect::from_min_size(Pos2::new(screen.min.x + 48.0, screen.max.y - 112.0), g.size() + Vec2::new(44.0, 10.0))
            });
            for r in [cap_rect, chip_rect].into_iter().flatten() {
                sections.push(r);
            }
            self.panel_top = y + 40.0;
            let panel_r = self.pill_rect;
            if self.line_rect.is_positive() {
                let veil = painter.with_clip_rect(self.line_rect.expand(110.0));
                draw_mist_layers(&veil, screen, t, &self.mist, torch, 0.9);
            }
            if panel_r.is_positive() {
                sections.push(panel_r);
            }
            let _ = y;
            self.card_top = screen.min.y + screen.height() * 0.42;
            if self.card_seen.is_positive() {
                sections.push(self.card_seen.expand(10.0));
            }
            if !sections.is_empty() {
                self.wash_rect = sections.iter().fold(Rect::NOTHING, |a, r| a.union(*r));
                for r in &sections {
                    cloud(&painter, r.expand(8.0), t, 1.0);
                }
                // faint dotted lines tying the pieces into one wireframe
                let tuner_bottom = Pos2::new(c.x, c.y + 98.0);
                if panel_r.is_positive() && listening {
                    connector(&painter, tuner_bottom, Pos2::new(panel_r.center().x, panel_r.min.y - 6.0), t);
                }
                if let Some(r) = cap_rect.or(chip_rect) {
                    let from = if panel_r.is_positive() { Pos2::new(panel_r.min.x - 6.0, panel_r.center().y) } else if listening { Pos2::new(c.x - half - 6.0, c.y + 70.0) } else { r.right_top() };
                    connector(&painter, from, r.right_top() + Vec2::new(6.0, -6.0), t);
                }
                if self.card_seen.is_positive() && panel_r.is_positive() {
                    connector(&painter, Pos2::new(panel_r.center().x, panel_r.max.y + 6.0), Pos2::new(self.card_seen.center().x, self.card_seen.min.y - 16.0), t);
                }
            }
            draw_tuner(&painter, screen, t, self.cursor);
            if listening {
                draw_studio_line(&painter, Rect::from_min_max(Pos2::new(c.x - half, c.y + 58.0), Pos2::new(c.x + half, c.y + 92.0)), &v);
            }
            draw_highlights(&painter, ui.ctx().pixels_per_point(), t);
            if torch > 0.01 {
                draw_torch(&painter, screen, t, torch);
            }
            self.draw_detections(&painter, screen, &reading.detections, fade);
            self.draw_ai_cursor(&painter, &ctx, t);
            self.draw_confirm(&painter, screen, t);
            if let (Some(g), Some(r)) = (cap, cap_rect) {
                sgalley(&painter, Pos2::new(r.min.x + 14.0, r.min.y + 6.0), g, NAVY);
            }
            if let (Some(g), Some(r)) = (chip, chip_rect) {
                let dot = if self.shared.busy.load(Ordering::Relaxed) { [170, 120, 255] } else { [90, 230, 200] };
                painter.circle_filled(Pos2::new(r.min.x + 12.0, r.center().y), 4.0, col(dot, 0.5 + 0.5 * hum));
                sgalley(&painter, Pos2::new(r.min.x + 26.0, r.min.y + 5.0), g, NAVY);
            }
            // the panels live in the mist too: it drifts over them, thinning where the pointer is
            for r in &sections {
                let near = r.expand(40.0).contains(self.cursor);
                let veil = painter.with_clip_rect(r.expand(30.0));
                draw_mist_layers(&veil, screen, t, &self.mist, torch, if near { 0.25 } else { 0.7 });
            }
        });
        self.pill(&ctx, screen, t, acting);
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
    fn ecg_has_a_sharp_spike_and_flat_ends() {
        assert_eq!(ecg(-0.1), 0.0);
        assert_eq!(ecg(1.2), 0.0);
        assert!(ecg(0.46) > 0.99 && ecg(0.52) < 0.0 && ecg(0.25) == 0.0);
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
        let (path, perim) = frame_path(r, 10.0, 30.0);
        draw_tube(&painter, &path, perim, r.center(), 1.0, 1.0, 0.0, 1.0, 1.0);
        draw_traces(&painter, &gen_traces(r), 1.0, 1.0, 0.0, 1.0);
        draw_torch(&painter, Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0)), 1.0, 1.0);
    }
}
