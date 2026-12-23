//! The endless mix's window: a small night sky of its own, in the overlay's colours. At the top
//! the song playing, as an orbit with a light travelling round it; under it the queue, a line to
//! each idea with a text box and its buttons; at the bottom a box for ideas of your own.
//!
//! It is a real window with a solid night behind it (Windows won't blend a second see-through
//! one), so it can be typed in and dragged. Everything that moves, moves slowly.

use crate::endless::{self, clock, Row, Tweak, View};
use crate::overlay::{backlight, hash, stext};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

pub const TITLE: &str = "Lookout endless";
const SIZE: Vec2 = Vec2::new(880.0, 800.0);
const LILAC: [u8; 3] = [206, 192, 246];
const GOLD: [u8; 3] = [255, 214, 130];
const BLUE: [u8; 3] = [170, 214, 255];
const DIM: [u8; 3] = [150, 140, 184];

#[derive(Default)]
pub struct Window {
    /// what is typed on each line, by its id
    drafts: HashMap<u32, String>,
    idea: String,
    /// how lit each line is by the pointer, eased
    lit: HashMap<u32, f32>,
    shaped: bool,
    hidden: bool,
    did: Vec<Do>,
}

fn col(c: [u8; 3], a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Soft corners for a solid window, and out of screen captures like the rest of the overlay.
fn shape_window(size: [i32; 2], round: i32) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide: Vec<u16> = TITLE.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hw = FindWindowW(std::ptr::null(), wide.as_ptr());
        // the system owns the region from here on
        !hw.is_null() && SetWindowRgn(hw, CreateRoundRectRgn(0, 0, size[0] + 1, size[1] + 1, round, round), 1) != 0
    }
}

/// A word to press: haze behind it that gathers under the pointer.
fn word(ui: &mut egui::Ui, text: &str, hue: [u8; 3], base: f32) -> bool {
    let font = FontId::proportional(12.0);
    let g = ui.painter().layout_no_wrap(text.into(), font.clone(), Color32::WHITE);
    let (r, resp) = ui.allocate_exact_size(g.size() + Vec2::new(13.0, 9.0), Sense::click());
    let on = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.25);
    let p = ui.painter();
    for k in 0..4 {
        let grow = k as f32 * 2.4;
        p.rect_filled(r.expand(grow - 1.0), CornerRadius::same((11.0 + grow) as u8), col(hue, (0.045 + 0.07 * on) * (1.0 - k as f32 / 4.0)));
    }
    p.text(r.center(), Align2::CENTER_CENTER, text, font, col(hue, base + (1.0 - base) * on));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp.clicked()
}

/// A text box: a dark pool with a hazy line under it. Returns what was sent with Enter.
fn pool(ui: &mut egui::Ui, id: egui::Id, draft: &mut String, hint: &str, width: f32) -> Option<String> {
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    let has = ui.ctx().memory(|m| m.has_focus(id));
    let on = ui.ctx().animate_bool_with_time(id.with("lit"), has, 0.3);
    ui.painter().rect_filled(r, CornerRadius::same(8), Color32::from_black_alpha(90));
    for k in 0..3 {
        ui.painter().line_segment([Pos2::new(r.min.x + 8.0, r.max.y - 1.0), Pos2::new(r.max.x - 8.0, r.max.y - 1.0)], Stroke::new(1.0 + 2.0 * k as f32, col(LILAC, (0.16 + 0.3 * on) / (1.0 + 2.0 * k as f32))));
    }
    let te = egui::TextEdit::singleline(draft)
        .id(id)
        .font(FontId::proportional(14.0))
        .text_color(col([236, 230, 252], 1.0))
        .hint_text(egui::RichText::new(hint).color(col(DIM, 0.75)))
        .frame(egui::Frame::NONE);
    let resp = ui.put(r.shrink2(Vec2::new(10.0, 4.0)), te);
    let sent = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !draft.trim().is_empty();
    sent.then(|| std::mem::take(draft).trim().to_string())
}

/// What was pressed or sent in the window.
#[derive(Debug, Clone, PartialEq)]
enum Do {
    Skip,
    Hold,
    Last(bool),
    Stop,
    Hide,
    Add(String),
    First(u32),
    Remove(u32),
    Tweak(u32, Tweak),
    Say(u32, String),
}

impl Do {
    fn run(self) {
        match self {
            Do::Skip => drop(endless::skip()),
            Do::Hold => drop(endless::hold()),
            Do::Last(on) => drop(endless::last_song(on)),
            Do::Stop => drop(endless::stop()),
            Do::Hide => endless::WINDOW.store(false, Ordering::Relaxed),
            Do::First(id) => endless::first(id),
            Do::Remove(id) => endless::remove(id),
            // writing a song down takes a moment: never on the window's own thread
            Do::Add(w) => drop(std::thread::spawn(move || endless::add(&w))),
            Do::Tweak(id, t) => drop(std::thread::spawn(move || endless::tweak(id, t))),
            Do::Say(id, w) => drop(std::thread::spawn(move || endless::say(id, &w))),
        }
    }
}

/// The night behind it all: deep violet falling to black, a few still stars, and slow mist.
fn night(p: &egui::Painter, full: Rect, t: f32, mist: &[egui::TextureHandle]) {
    let mut m = egui::Mesh::default();
    for (pos, c) in [(full.left_top(), [30, 22, 54]), (full.right_top(), [20, 16, 42]), (full.right_bottom(), [8, 6, 18]), (full.left_bottom(), [12, 9, 26])] {
        m.colored_vertex(pos, Color32::from_rgb(c[0], c[1], c[2]));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    for i in 0..70u32 {
        let at = full.min + Vec2::new(hash(i * 3) * full.width(), hash(i * 3 + 1) * full.height());
        let breath = 0.75 + 0.25 * (t * 0.25 + i as f32).sin();
        p.circle_filled(at, 0.5 + 0.8 * hash(i * 3 + 2), col(LILAC, 0.30 * hash(i * 7 + 5) * breath));
    }
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    for (k, tex) in mist.iter().take(2).enumerate() {
        let drift = Vec2::new((t * 0.03 + k as f32 * 2.0).sin() * 50.0, (t * 0.022 + k as f32).cos() * 30.0);
        p.image(tex.id(), Rect::from_center_size(full.center() + drift, full.size() * 1.25), uv, Color32::WHITE.gamma_multiply(0.10));
    }
    // the edges fall away into the dark
    for k in 0..10 {
        let f = k as f32 / 10.0;
        p.rect_stroke(full.shrink(k as f32 * 2.0), CornerRadius::same(16), Stroke::new(2.4, Color32::from_black_alpha((70.0 * (1.0 - f).powf(1.6)) as u8)), egui::StrokeKind::Inside);
    }
}

/// The song playing: the orb, and a light travelling its orbit from the top, past a mark for
/// each section.
fn orbit(p: &egui::Painter, c: Pos2, t: f32, v: &View) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let ring = |x: f32| c + Vec2::new((x * TAU - FRAC_PI_2).cos() * 66.0, (x * TAU - FRAC_PI_2).sin() * 38.0);
    let level = crate::bands::levels().iter().copied().fold(0.0f32, f32::max).clamp(0.0, 1.0);
    let r = 15.0 + 1.0 * (t * 0.8).sin();
    for k in (1..=10).rev() {
        let f = k as f32 / 10.0;
        p.circle_filled(c, r * (0.5 + 1.9 * f), col([150, 118, 240], (0.10 + 0.08 * level) * (1.0 - f).powf(1.2) + 0.008));
    }
    p.circle_filled(c, r * 0.42, col([226, 214, 255], 0.55));
    for i in 0..72 {
        let x = i as f32 / 72.0;
        p.circle_filled(ring(x), 0.9, col(LILAC, if x <= v.at { 0.62 } else { 0.16 }));
    }
    for (_, x) in &v.sections {
        p.circle_filled(ring(*x), 2.0, col(LILAC, if *x <= v.at { 0.85 } else { 0.4 }));
    }
    if !v.sections.is_empty() {
        for k in (1..=5).rev() {
            let f = k as f32 / 5.0;
            p.circle_filled(ring(v.at), 9.0 * f, col(GOLD, 0.26 * (1.0 - f) + 0.02));
        }
        p.circle_filled(ring(v.at), 2.6, col(GOLD, 0.95));
    }
}

impl Window {
    /// Show it while it's wanted. `keep_out`: leave it out of screen captures.
    pub fn show(&mut self, ctx: &egui::Context, screen: Rect, t: f32, mist: &[egui::TextureHandle], keep_out: bool) {
        let v = if endless::WINDOW.load(Ordering::Relaxed) { endless::view() } else { None };
        let Some(v) = v else {
            (self.shaped, self.hidden) = (false, false);
            return;
        };
        self.drafts.retain(|id, _| v.rows.iter().any(|r| r.id == *id));
        self.lit.retain(|id, _| v.rows.iter().any(|r| r.id == *id));
        let size = Vec2::new(SIZE.x.min(screen.width() - 40.0), SIZE.y.min(screen.height() - 80.0));
        let builder = egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            // it opens without taking the keyboard from Ableton; a click gives it the keys
            .with_active(false)
            .with_resizable(false)
            .with_position(Pos2::new(screen.max.x - size.x - 36.0, screen.center().y - size.y / 2.0))
            .with_inner_size(size);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("lookout-endless"), builder, |ui, _| {
            let vctx = ui.ctx().clone();
            if !self.shaped {
                let k = vctx.pixels_per_point();
                self.shaped = shape_window([(size.x * k) as i32, (size.y * k) as i32], (32.0 * k) as i32);
            }
            if keep_out && !self.hidden {
                self.hidden = crate::overlay::hide_from_capture(TITLE);
            }
            if vctx.input(|i| i.viewport().close_requested()) {
                endless::WINDOW.store(false, Ordering::Relaxed);
            }
            self.draw(ui, t, &v, mist);
            self.did.drain(..).for_each(Do::run);
            vctx.request_repaint_after(std::time::Duration::from_millis(33));
        });
    }

    fn draw(&mut self, ui: &mut egui::Ui, t: f32, v: &View, mist: &[egui::TextureHandle]) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        night(&p, full, t, mist);
        // the top is what it hangs by: drag it anywhere
        let head = Rect::from_min_size(full.min, Vec2::new(full.width(), 158.0));
        if ui.interact(head, egui::Id::unique("endless-drag"), Sense::drag()).drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        orbit(&p, full.min + Vec2::new(98.0, 78.0), t, v);
        let left = full.min.x + 190.0;
        let y = full.min.y;
        let title = if v.title.is_empty() { "The first song is on its way" } else { &v.title };
        stext(&p, Pos2::new(left, y + 24.0), Align2::LEFT_TOP, title, FontId::proportional(23.0), col([240, 234, 255], 1.0));
        let (line, hue) = match &v.mixing {
            Some((from, x)) => (format!("mixing out of {from}, {:.0}%", x * 100.0), GOLD),
            None if v.title.is_empty() => (String::new(), DIM),
            None if v.ending => (format!("the last song, {} left", clock(v.left)), GOLD),
            None => {
                let now = v.sections.iter().rfind(|s| s.1 <= v.at + 0.001).map(|s| s.0.as_str()).unwrap_or("");
                (format!("{now}, {} until the next song", clock(v.left)), GOLD)
            }
        };
        stext(&p, Pos2::new(left, y + 55.0), Align2::LEFT_TOP, &v.detail, FontId::proportional(14.0), col(LILAC, 0.9));
        stext(&p, Pos2::new(left, y + 75.0), Align2::LEFT_TOP, line, FontId::proportional(14.0), col(hue, 0.9));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(left - 4.0, y + 104.0), Vec2::new(full.max.x - left - 16.0, 30.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        bar.spacing_mut().item_spacing.x = 10.0;
        if word(&mut bar, "mix now", GOLD, 0.85) {
            self.did.push(Do::Skip);
        }
        if word(&mut bar, "keep this going", LILAC, 0.85) {
            self.did.push(Do::Hold);
        }
        if word(&mut bar, if v.ending { "don't stop" } else { "make it the last" }, LILAC, 0.85) {
            self.did.push(Do::Last(!v.ending));
        }
        if word(&mut bar, "stop now", [240, 160, 170], 0.75) {
            self.did.push(Do::Stop);
        }
        let mut x = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(full.max.x - 66.0, y + 14.0), Vec2::new(56.0, 26.0))));
        if word(&mut x, "hide", DIM, 0.8) {
            self.did.push(Do::Hide);
        }
        // the queue
        let foot = 92.0;
        let body = Rect::from_min_max(Pos2::new(full.min.x + 20.0, y + 158.0), Pos2::new(full.max.x - 20.0, full.max.y - foot));
        let mut list = ui.new_child(egui::UiBuilder::new().max_rect(body));
        egui::ScrollArea::vertical().auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut list, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
            for r in &v.rows {
                self.row(ui, r);
            }
            if v.rows.is_empty() {
                ui.label(egui::RichText::new(if v.ending { "nothing after this one" } else { "thinking of what comes next" }).color(col(DIM, 0.9)));
            }
        });
        // your own idea
        let mut end = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(full.min.x + 28.0, full.max.y - foot + 14.0), Pos2::new(full.max.x - 28.0, full.max.y - 12.0))));
        end.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let width = ui.available_width() - 136.0;
            let sent = pool(ui, egui::Id::unique("endless-idea"), &mut self.idea, "a song idea to queue", width);
            let pressed = word(ui, "add to queue", GOLD, 0.85) && !self.idea.trim().is_empty();
            if let Some(w) = sent.or_else(|| pressed.then(|| std::mem::take(&mut self.idea))) {
                self.did.push(Do::Add(w));
            }
        });
        let y = full.max.y - 30.0;
        stext(&p, Pos2::new(full.min.x + 28.0, y), Align2::LEFT_CENTER, format!("{} of music ahead", clock(v.total)), FontId::proportional(13.0), col(LILAC, 0.8));
        let mut job = egui::text::LayoutJob::simple(v.note.clone(), FontId::proportional(12.0), col(DIM, 1.0), 560.0);
        job.wrap.max_rows = 2;
        let note = p.layout_job(job);
        p.galley(Pos2::new(full.max.x - 28.0 - note.size().x, y - note.size().y / 2.0), note, Color32::WHITE);
    }

    fn row(&mut self, ui: &mut egui::Ui, r: &Row) {
        let height = 100.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let over = ui.rect_contains_pointer(rect);
        let lit = self.lit.entry(r.id).or_insert(0.0);
        *lit += ((over as u8 as f32) - *lit) * 0.14;
        let lit = *lit;
        let p = ui.painter().clone();
        // the haze round a line gathers only under the pointer
        backlight(&p, rect.shrink2(Vec2::new(30.0, 16.0)), 22.0, [126, 96, 210], 0.10 + 0.30 * lit);
        for k in 0..5 {
            p.rect_stroke(rect.shrink(6.0 - k as f32 * 1.5), CornerRadius::same(12), Stroke::new(2.0, col(LILAC, 0.05 * lit * (1.0 - k as f32 / 5.0))), egui::StrokeKind::Middle);
        }
        let (x, y) = (rect.min.x + 12.0, rect.min.y + 8.0);
        stext(&p, Pos2::new(x, y + 2.0), Align2::LEFT_TOP, r.starts.map(|s| format!("in {}", clock(s))).unwrap_or_else(|| "waiting".into()), FontId::proportional(13.0), col(GOLD, 0.9));
        let g = p.layout_no_wrap(r.title.clone(), FontId::proportional(16.5), Color32::WHITE);
        let tx = x + 74.0;
        stext(&p, Pos2::new(tx, y), Align2::LEFT_TOP, &r.title, FontId::proportional(16.5), col([238, 232, 255], 1.0));
        stext(&p, Pos2::new(tx + g.size().x + 14.0, y + 3.0), Align2::LEFT_TOP, &r.detail, FontId::proportional(13.0), col(LILAC, 0.85));
        // how long, and how hard it goes: five small lights
        let right = rect.max.x - 12.0;
        stext(&p, Pos2::new(right, y + 2.0), Align2::RIGHT_TOP, clock(r.secs), FontId::proportional(13.0), col(BLUE, 0.95));
        for i in 0..5 {
            let on = i as i8 - 2 <= r.energy;
            p.circle_filled(Pos2::new(right - 84.0 + i as f32 * 8.0, y + 10.0), if on { 2.6 } else { 1.8 }, col(GOLD, if on { 0.85 } else { 0.22 }));
        }
        let state = if r.ready { "ready" } else if r.writing { "being written" } else { "" };
        let width = rect.width() - 24.0;
        let mut mid = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(x, y + 26.0), Vec2::new(width, 28.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let draft = self.drafts.entry(r.id).or_default();
        if let Some(w) = pool(&mut mid, egui::Id::unique(("endless-line", r.id)), draft, "change it, or name another song", width * 0.56) {
            self.did.push(Do::Say(r.id, w));
        }
        // why it's here; under the pointer, what else can be done with it
        let side = Rect::from_min_max(Pos2::new(x + width * 0.56 + 12.0, y + 26.0), Pos2::new(right, y + 54.0));
        if lit > 0.35 {
            let mut more = ui.new_child(egui::UiBuilder::new().max_rect(side).layout(egui::Layout::left_to_right(egui::Align::Center)));
            more.set_opacity(((lit - 0.35) / 0.5).min(1.0));
            more.spacing_mut().item_spacing.x = 8.0;
            if word(&mut more, "play it next", GOLD, 0.8) {
                self.did.push(Do::First(r.id));
            }
            if word(&mut more, "remove", [240, 160, 170], 0.8) {
                self.did.push(Do::Remove(r.id));
            }
        } else {
            let text = if state.is_empty() { r.why.clone() } else { format!("{state}: {}", r.why) };
            let mut job = egui::text::LayoutJob::simple(text, FontId::proportional(12.5), if r.ready { col(BLUE, 0.9) } else { col(DIM, 0.95) }, side.width());
            job.wrap.max_rows = 1;
            let g = p.layout_job(job);
            p.galley(Pos2::new(side.min.x, side.center().y - g.size().y / 2.0), g, Color32::WHITE);
        }
        let mut chips = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(x - 4.0, y + 58.0), Vec2::new(width + 8.0, 28.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        chips.spacing_mut().item_spacing.x = 3.0;
        for (tw, name) in Tweak::ALL {
            if word(&mut chips, name, LILAC, 0.55 + 0.3 * lit) {
                self.did.push(Do::Tweak(r.id, tw));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A press, or typing, at places in the window: what it asks for.
    fn after(w: &mut Window, ctx: &egui::Context, clicks: &[(f32, f32)], typed: &str) -> Vec<Do> {
        let row = |id| Row { id, title: "House".into(), detail: "A minor".into(), why: "lifts it".into(), energy: 1, secs: 120.0, starts: Some(60.0), ready: false, writing: false };
        let v = View { title: "Techno".into(), rows: vec![row(7), row(8)], ..Default::default() };
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), events, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| w.draw(ui, 0.0, &v, &[]));
        };
        for (x, y) in clicks {
            let pos = Pos2::new(*x, *y);
            // (long enough over a line for its haze to gather)
            for _ in 0..30 {
                frame(vec![egui::Event::PointerMoved(pos)]);
            }
            for pressed in [true, false] {
                frame(vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
            }
        }
        if !typed.is_empty() {
            frame(vec![egui::Event::Text(typed.into())]);
            frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        }
        frame(vec![]);
        std::mem::take(&mut w.did)
    }

    #[test]
    fn buttons_and_boxes_answer() {
        let (mut w, ctx) = (Window::default(), egui::Context::default());
        // (find each word by sweeping its line: the exact places depend on the font)
        let mut sweep = |y: f32, from: f32| {
            let mut all: Vec<Do> = Vec::new();
            for x in (from as i32..870).step_by(9) {
                for d in after(&mut w, &ctx, &[(x as f32, y)], "") {
                    if !all.contains(&d) {
                        all.push(d);
                    }
                }
            }
            all
        };
        assert_eq!(sweep(158.0 + 105.0 + 80.0, 24.0), Tweak::ALL.map(|t| Do::Tweak(8, t.0)));
        assert_eq!(sweep(119.0, 186.0), [Do::Skip, Do::Hold, Do::Last(true), Do::Stop]);
        assert_eq!(sweep(158.0 + 48.0, 495.0), [Do::First(7), Do::Remove(7)]);
        assert_eq!(after(&mut w, &ctx, &[(200.0, 158.0 + 48.0)], "jungle"), [Do::Say(7, "jungle".into())]);
        assert_eq!(after(&mut w, &ctx, &[(200.0, 158.0 + 105.0 + 48.0)], "darker please"), [Do::Say(8, "darker please".into())]);
        assert_eq!(after(&mut w, &ctx, &[(200.0, SIZE.y - 65.0)], "a dub techno song"), [Do::Add("a dub techno song".into())]);
    }
}
