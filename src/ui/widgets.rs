//! Painted controls in the style of Bryce's palettes: silver panels, glossy blue
//! camera balls with grey arrow pads, a silver trackball with blue arrows, silver render balls.

use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureId, Vec2};

pub const TEXT: Color32 = Color32::from_rgb(38, 38, 42);
pub const TEXT_DIM: Color32 = Color32::from_rgb(88, 88, 94);
pub const TITLE: Color32 = Color32::from_rgb(250, 250, 252);
pub const RIM: Color32 = Color32::from_rgb(255, 255, 255);
pub const SELECT_RED: Color32 = Color32::from_rgb(214, 30, 26);
pub const WELL: Color32 = Color32::from_rgb(70, 70, 76);

fn lerp_c(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Vertical gradient fill.
pub fn gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(Shape::mesh(m));
}

/// The brushed silver panel look, with optional grain on top.
pub fn silver(p: &egui::Painter, rect: Rect, grain: Option<TextureId>) {
    gradient(p, rect, Color32::from_rgb(218, 218, 222), Color32::from_rgb(170, 170, 176));
    if let Some(g) = grain {
        let uv = Rect::from_min_max(Pos2::new(rect.left() / 128.0, rect.top() / 128.0), Pos2::new(rect.right() / 128.0, rect.bottom() / 128.0));
        let mut mesh = Mesh::with_texture(g);
        mesh.add_rect_with_uv(rect, uv, Color32::from_white_alpha(40));
        p.add(Shape::mesh(mesh));
    }
}

/// Inset frame around pictures.
pub fn well(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, 2.0, WELL);
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, Color32::from_gray(240)));
    p.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, Color32::from_gray(240)));
    p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, Color32::from_gray(90)));
    p.line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0, Color32::from_gray(90)));
}

/// Shaded ball: `light` and `dark` are the highlight and rim colours.
pub fn ball(p: &egui::Painter, c: Pos2, r: f32, light: Color32, dark: Color32) {
    p.circle_filled(c + Vec2::new(r * 0.12, r * 0.18), r, Color32::from_black_alpha(45));
    for i in 0..18 {
        let f = i as f32 / 18.0;
        p.circle_filled(c - Vec2::new(r * 0.28, r * 0.32) * f, r * (1.0 - 0.86 * f), lerp_c(dark, light, f.powf(0.8)));
    }
    p.circle_filled(c - Vec2::new(r * 0.38, r * 0.42), r * 0.16, Color32::from_white_alpha(170));
}

pub fn silver_ball(p: &egui::Painter, c: Pos2, r: f32) {
    ball(p, c, r, Color32::from_rgb(252, 252, 255), Color32::from_rgb(110, 112, 120));
}

pub fn blue_ball(p: &egui::Painter, c: Pos2, r: f32) {
    ball(p, c, r, Color32::from_rgb(140, 170, 255), Color32::from_rgb(10, 20, 110));
}

/// Palette title text in white with a soft shadow, followed by a small triangle.
pub fn title(ui: &mut egui::Ui, text: &str, active: bool, size: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(size), TITLE);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(22.0, 4.0), Sense::click());
    let col = if active {
        TITLE
    } else if resp.hovered() {
        Color32::from_rgb(235, 235, 240)
    } else {
        Color32::from_rgb(200, 200, 206)
    };
    let p = ui.painter();
    let pos = rect.left_center() + Vec2::new(2.0, 0.0);
    p.text(pos + Vec2::new(1.0, 1.5), Align2::LEFT_CENTER, text, FontId::proportional(size), Color32::from_black_alpha(110));
    p.text(pos, Align2::LEFT_CENTER, text, FontId::proportional(size), col);
    let t = Pos2::new(rect.right() - 9.0, rect.center().y);
    p.add(Shape::convex_polygon(vec![t + Vec2::new(-2.5, -4.0), t + Vec2::new(3.0, 0.0), t + Vec2::new(-2.5, 4.0)], Color32::from_gray(150), Stroke::NONE));
    resp
}

/// Icon tile: a texture (or painter callback); drawn straight onto the palette (no box) with
/// a soft glow when hovered or selected.
pub fn icon_tile(ui: &mut egui::Ui, size: Vec2, tex: Option<TextureId>, selected: bool, paint: impl FnOnce(&egui::Painter, Rect)) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect.expand(2.0));
    if selected {
        p.rect_filled(rect, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 120));
        p.rect_stroke(rect, 4.0, Stroke::new(1.2, Color32::from_gray(70)), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 90));
    }
    match tex {
        Some(t) => {
            p.image(t, rect.shrink(1.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        None => paint(&p, rect),
    }
    resp
}

/// Grey four-way arrow pad.
fn arrow_pad(p: &egui::Painter, c: Pos2, arm: f32, w: f32, fill: Color32) {
    for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        let perp = Vec2::new(-d.y, d.x);
        let base = c + d * (arm * 0.35);
        let neck = c + d * (arm * 0.62);
        let tip = c + d * arm;
        p.add(Shape::convex_polygon(vec![base + perp * w * 0.45, neck + perp * w * 0.45, neck - perp * w * 0.45, base - perp * w * 0.45], fill, Stroke::NONE));
        p.add(Shape::convex_polygon(vec![neck + perp * w * 1.25, tip, neck - perp * w * 1.25], fill, Stroke::new(1.0, Color32::from_gray(85))));
        p.line_segment([neck + perp * w * 1.1, tip], Stroke::new(1.0, Color32::from_gray(245)));
    }
}

/// Camera trackball: a silver ball carrying a blue four-way arrow. Returns the drag delta.
pub fn trackball(ui: &mut egui::Ui, diameter: f32, _spin: f32) -> (Response, Vec2) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::drag());
    let p = ui.painter_at(rect.expand(4.0));
    let c = rect.center();
    let r = diameter * 0.46;
    silver_ball(&p, c, r);
    let blue = if resp.dragged() { Color32::from_rgb(70, 110, 255) } else { Color32::from_rgb(30, 60, 200) };
    let arm = r * 0.82;
    let w = r * 0.2;
    for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        let perp = Vec2::new(-d.y, d.x);
        let neck = c + d * (arm * 0.55);
        p.add(Shape::convex_polygon(vec![c + perp * w * 0.5, neck + perp * w * 0.5, neck - perp * w * 0.5, c - perp * w * 0.5], blue, Stroke::NONE));
        p.add(Shape::convex_polygon(vec![neck + perp * w * 1.2, c + d * arm, neck - perp * w * 1.2], blue, Stroke::NONE));
    }
    p.circle_filled(c, w * 0.9, blue);
    let d = if resp.dragged() { resp.drag_delta() } else { Vec2::ZERO };
    (resp, d)
}


/// A camera pad: glossy blue ball on a grey four-way arrow (XZ, XY or YZ). Returns the drag delta.
pub fn cross(ui: &mut egui::Ui, size: f32, label: &str) -> (Response, Vec2) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::drag());
    let p = ui.painter_at(rect.expand(3.0));
    let c = rect.center();
    let fill = if resp.dragged() { Color32::from_gray(235) } else if resp.hovered() { Color32::from_gray(205) } else { Color32::from_gray(168) };
    arrow_pad(&p, c, size * 0.48, size * 0.16, fill);
    blue_ball(&p, c, size * 0.18);
    let _ = label;
    let d = if resp.dragged() { resp.drag_delta() } else { Vec2::ZERO };
    (resp, d)
}

/// Small silver ball used as a drag control (banking, field of view).
pub fn drag_glyph(ui: &mut egui::Ui, size: f32, glyph: &str) -> (Response, Vec2) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::drag());
    let p = ui.painter_at(rect.expand(3.0));
    let c = rect.center();
    silver_ball(&p, c, size * 0.42);
    let s = Stroke::new(1.3, Color32::from_rgb(30, 60, 200));
    let r = size * 0.42;
    match glyph {
        "bank" => {
            p.line_segment([c + Vec2::new(-r * 0.6, r * 0.25), c + Vec2::new(r * 0.6, -r * 0.25)], s);
        }
        _ => {
            p.line_segment([c + Vec2::new(-r * 0.5, 0.0), c + Vec2::new(r * 0.5, -r * 0.45)], s);
            p.line_segment([c + Vec2::new(-r * 0.5, 0.0), c + Vec2::new(r * 0.5, r * 0.45)], s);
        }
    }
    let d = if resp.dragged() { resp.drag_delta() } else { Vec2::ZERO };
    (resp, d)
}

/// Memory "pills": small rounded bars stacked vertically (or in a row).
pub fn pills(ui: &mut egui::Ui, filled: &[bool], vertical: bool, tips: &[String]) -> Option<(usize, bool)> {
    let mut hit = None;
    let mut one = |ui: &mut egui::Ui, i: usize, f: bool| {
        let size = if vertical { Vec2::new(14.0, 7.0) } else { Vec2::new(18.0, 8.0) };
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let resp = match tips.get(i) {
            Some(t) => resp.on_hover_text(t),
            None => resp,
        };
        let p = ui.painter_at(rect.expand(1.0));
        let top = if f { Color32::from_rgb(120, 150, 255) } else { Color32::from_gray(250) };
        let bot = if f { Color32::from_rgb(20, 40, 160) } else { Color32::from_gray(150) };
        p.rect_filled(rect, 3.5, bot);
        p.rect_filled(Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.center().y)), 3.5, top);
        p.rect_stroke(rect, 3.5, Stroke::new(1.0, if resp.hovered() { Color32::WHITE } else { Color32::from_gray(110) }), StrokeKind::Inside);
        if resp.clicked() {
            hit = Some((i, false));
        }
        if resp.secondary_clicked() {
            hit = Some((i, true));
        }
    };
    if vertical {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, f) in filled.iter().enumerate() {
                one(ui, i, *f);
            }
        });
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, f) in filled.iter().enumerate() {
                one(ui, i, *f);
            }
        });
    }
    hit
}

/// Row of round memory dots. Returns (index, secondary click) when one is clicked.
pub fn dots(ui: &mut egui::Ui, filled: &[bool], dot: f32, tips: &[String]) -> Option<(usize, bool)> {
    let mut hit = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (i, f) in filled.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(dot), Sense::click());
            let resp = match tips.get(i) {
                Some(t) => resp.on_hover_text(t),
                None => resp,
            };
            let p = ui.painter_at(rect.expand(2.0));
            if *f {
                blue_ball(&p, rect.center(), dot * 0.42);
            } else {
                silver_ball(&p, rect.center(), dot * 0.42);
            }
            if resp.hovered() {
                p.circle_stroke(rect.center(), dot * 0.46, Stroke::new(1.0, Color32::WHITE));
            }
            if resp.clicked() {
                hit = Some((i, false));
            }
            if resp.secondary_clicked() {
                hit = Some((i, true));
            }
        }
    });
    hit
}

/// The big silver render ball.
pub fn render_ball(ui: &mut egui::Ui, diameter: f32, busy: bool, phase: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let p = ui.painter_at(rect.expand(4.0));
    let c = rect.center();
    let r = diameter * 0.46;
    if busy {
        let k = 0.5 + 0.5 * (phase * 4.0).sin();
        ball(&p, c, r, Color32::from_rgb(255, 250, 230), lerp_c(Color32::from_rgb(110, 112, 120), Color32::from_rgb(160, 120, 40), k));
    } else if resp.is_pointer_button_down_on() {
        ball(&p, c, r, Color32::from_rgb(220, 220, 228), Color32::from_rgb(80, 82, 90));
    } else {
        silver_ball(&p, c, r);
    }
    if resp.hovered() {
        p.circle_stroke(c, r + 1.0, Stroke::new(1.0, Color32::WHITE));
    }
    resp
}

/// Small silver ball button.
pub fn small_ball(ui: &mut egui::Ui, diameter: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let p = ui.painter_at(rect.expand(3.0));
    if resp.is_pointer_button_down_on() {
        ball(&p, rect.center(), diameter * 0.44, Color32::from_rgb(220, 220, 228), Color32::from_rgb(80, 82, 90));
    } else {
        silver_ball(&p, rect.center(), diameter * 0.44);
    }
    if resp.hovered() {
        p.circle_stroke(rect.center(), diameter * 0.46, Stroke::new(1.0, Color32::WHITE));
    }
    resp
}

/// A small command chiclet drawn next to the selected object.
pub fn chiclet(ui: &mut egui::Ui, rect: Rect, label: &str) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(("chiclet", label)), Sense::click_and_drag());
    let p = ui.painter();
    gradient(p, rect, if resp.hovered() { Color32::WHITE } else { Color32::from_gray(238) }, Color32::from_gray(190));
    p.rect_stroke(rect, 1.0, Stroke::new(1.0, Color32::from_gray(60)), StrokeKind::Inside);
    // an arrow is drawn: the fallback font's arrow sits off centre
    if label == "↓" {
        paint_icon(p, Icon::ArrowDown, Rect::from_center_size(rect.center(), Vec2::splat(12.0)), Color32::from_gray(20));
    } else {
        p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.0), Color32::from_gray(20));
    }
    resp
}

/// Thumbnail with a value read-out while dragging. Returns (response, drag delta).
pub fn thumb(ui: &mut egui::Ui, size: Vec2, tex: Option<TextureId>, caption: &str, value: Option<String>) -> (Response, Vec2) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect.expand(1.0));
    well(&p, rect);
    if let Some(t) = tex {
        p.image(t, rect.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    }
    if resp.hovered() || resp.dragged() {
        p.rect_stroke(rect, 2.0, Stroke::new(1.0, RIM), StrokeKind::Inside);
    }
    if let Some(v) = value.filter(|_| resp.dragged() || resp.hovered()) {
        p.rect_filled(Rect::from_center_size(rect.center(), Vec2::new(44.0, 16.0)), 3.0, Color32::from_black_alpha(150));
        p.text(rect.center(), Align2::CENTER_CENTER, v, FontId::proportional(12.0), Color32::WHITE);
    }
    let _ = caption;
    let d = if resp.dragged() { resp.drag_delta() } else { Vec2::ZERO };
    (resp, d)
}

/// Little popup triangle used for option menus.
pub fn menu_triangle(p: &egui::Painter, c: Pos2, s: f32, col: Color32) {
    p.add(Shape::convex_polygon(vec![c + Vec2::new(-s, -s * 0.5), c + Vec2::new(s, -s * 0.5), c + Vec2::new(0.0, s * 0.6)], col, Stroke::NONE));
}

/// Painted arrow button (left or right).
pub fn arrow_button(ui: &mut egui::Ui, left: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(22.0, 18.0), Sense::click());
    let p = ui.painter_at(rect);
    gradient(&p, rect, if resp.hovered() { Color32::WHITE } else { Color32::from_gray(235) }, Color32::from_gray(170));
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_gray(110)), StrokeKind::Inside);
    let c = rect.center();
    let pts = if left {
        vec![c + Vec2::new(4.0, -5.0), c + Vec2::new(4.0, 5.0), c + Vec2::new(-4.0, 0.0)]
    } else {
        vec![c + Vec2::new(-4.0, -5.0), c + Vec2::new(4.0, 0.0), c + Vec2::new(-4.0, 5.0)]
    };
    p.add(Shape::convex_polygon(pts, Color32::from_gray(50), Stroke::NONE));
    resp
}

/// The white shelf the Create palette's objects sit on.
pub fn shelf(p: &egui::Painter, rect: Rect) {
    let depth = 10.0;
    let top = Rect::from_min_max(Pos2::new(rect.left() + depth, rect.top()), Pos2::new(rect.right() - depth * 0.3, rect.bottom() - 8.0));
    let mut m = Mesh::default();
    let (tl, tr) = (top.left_top(), top.right_top());
    let (bl, br) = (Pos2::new(rect.left(), top.bottom()), Pos2::new(rect.right(), top.bottom()));
    m.colored_vertex(tl, Color32::from_rgb(214, 216, 222));
    m.colored_vertex(tr, Color32::from_rgb(228, 230, 236));
    m.colored_vertex(bl, Color32::from_rgb(250, 250, 252));
    m.colored_vertex(br, Color32::from_rgb(252, 252, 255));
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(Shape::mesh(m));
    // front lip
    let lip = Rect::from_min_max(bl, Pos2::new(br.x, rect.bottom()));
    gradient(p, lip, Color32::from_gray(200), Color32::from_gray(120));
    p.line_segment([bl, br], Stroke::new(1.0, Color32::WHITE));
}

// ---------- icons ----------

/// Small icons for buttons, drawn as shapes. The symbols of the fallback font (✖, ⧉, ▾...)
/// sit higher than the text beside them and stick out of small buttons; these are centred
/// exactly where egui centres the text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Close,
    Check,
    Detach,
    Stop,
    Play,
    TurnLeft,
    TurnRight,
    /// A menu's ▾.
    Caret,
    /// A ▴: fold something away upward.
    CaretUp,
    /// A closed row's ▸.
    CaretRight,
    ArrowDown,
    /// The view switch: a wire sphere, a solid one, a solid one with its wires on top.
    ViewWire,
    ViewRender,
    ViewBoth,
    /// Plop render: crop marks round a small rendered square.
    Plop,
}

/// Draw `icon` in `r` (a square) in colour `c`.
pub fn paint_icon(p: &egui::Painter, icon: Icon, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let ctr = r.center();
    let at = |x: f32, y: f32| Pos2::new(ctr.x + (x - 0.5) * s, ctr.y + (y - 0.5) * s);
    let w = (s * 0.13).max(1.3);
    let line = Stroke::new(w, c);
    match icon {
        Icon::Close => {
            p.line_segment([at(0.24, 0.24), at(0.76, 0.76)], line);
            p.line_segment([at(0.76, 0.24), at(0.24, 0.76)], line);
        }
        Icon::Check => {
            p.add(egui::Shape::line(vec![at(0.18, 0.54), at(0.42, 0.78), at(0.84, 0.26)], line));
        }
        Icon::Detach => {
            // a window in front of another: the back one up to the right, partly hidden
            let thin = Stroke::new((s * 0.09).max(1.1), c);
            let (a0, a1, b0, b1) = (0.36, 0.92, 0.08, 0.64);
            p.line_segment([at(a0, b0), at(a1, b0)], thin);
            p.line_segment([at(a1, b0), at(a1, b1)], thin);
            p.line_segment([at(a0, b0), at(a0, 0.36)], thin);
            p.line_segment([at(b1, b1), at(a1, b1)], thin);
            p.rect_stroke(Rect::from_two_pos(at(0.08, 0.36), at(0.64, 0.92)), 1.0, thin, StrokeKind::Middle);
        }
        Icon::Stop => {
            p.rect_filled(Rect::from_two_pos(at(0.26, 0.26), at(0.74, 0.74)), 1.0, c);
        }
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(vec![at(0.28, 0.2), at(0.82, 0.5), at(0.28, 0.8)], c, Stroke::NONE));
        }
        Icon::TurnLeft | Icon::TurnRight => {
            // three quarters of a circle, with an arrowhead at its open end
            let flip = if icon == Icon::TurnLeft { -1.0 } else { 1.0 };
            let rad = s * 0.3;
            let pts: Vec<Pos2> = (0..=18)
                .map(|k| {
                    let a = (-90.0f32 + flip * (40.0 + k as f32 * 15.0)).to_radians();
                    Pos2::new(ctr.x + rad * a.cos(), ctr.y + rad * a.sin())
                })
                .collect();
            let end = *pts.last().expect("points");
            p.add(egui::Shape::line(pts, Stroke::new((s * 0.11).max(1.2), c)));
            // the arrowhead points on round the circle
            let a = (-90.0f32 + flip * 310.0).to_radians();
            let tangent = Vec2::new(-a.sin(), a.cos()) * flip;
            let normal = Vec2::new(a.cos(), a.sin());
            let h = s * 0.2;
            p.add(egui::Shape::convex_polygon(vec![end + tangent * h, end - normal * h * 0.75, end + normal * h * 0.75], c, Stroke::NONE));
        }
        Icon::Caret => {
            p.add(egui::Shape::convex_polygon(vec![at(0.22, 0.36), at(0.78, 0.36), at(0.5, 0.68)], c, Stroke::NONE));
        }
        Icon::CaretUp => {
            p.add(egui::Shape::convex_polygon(vec![at(0.22, 0.64), at(0.5, 0.32), at(0.78, 0.64)], c, Stroke::NONE));
        }
        Icon::CaretRight => {
            p.add(egui::Shape::convex_polygon(vec![at(0.36, 0.22), at(0.68, 0.5), at(0.36, 0.78)], c, Stroke::NONE));
        }
        Icon::ViewWire | Icon::ViewRender | Icon::ViewBoth => {
            let rad = s * 0.4;
            let thin = Stroke::new((s * 0.08).max(1.0), c);
            if icon != Icon::ViewWire {
                // the solid ball, a little lighter where the light falls
                p.circle_filled(ctr, rad, if icon == Icon::ViewBoth { c.gamma_multiply(0.45) } else { c });
                if icon == Icon::ViewRender {
                    p.circle_filled(ctr + Vec2::new(-rad * 0.35, -rad * 0.35), rad * 0.28, c.gamma_multiply(0.35));
                }
            }
            if icon != Icon::ViewRender {
                // its outline, equator and one meridian
                p.circle_stroke(ctr, rad, thin);
                let ellipse = |rx: f32, ry: f32| -> Vec<Pos2> { (0..=32).map(|k| { let a = k as f32 / 32.0 * std::f32::consts::TAU; Pos2::new(ctr.x + rx * a.cos(), ctr.y + ry * a.sin()) }).collect() };
                p.add(egui::Shape::line(ellipse(rad, rad * 0.35), thin));
                p.add(egui::Shape::line(ellipse(rad * 0.35, rad), thin));
            }
        }
        Icon::Plop => {
            // crop marks at the four corners, a small filled square inside
            let thin = Stroke::new((s * 0.09).max(1.1), c);
            let (a, b, l) = (0.12, 0.88, 0.22);
            for (x, y, dx, dy) in [(a, a, 1.0, 1.0), (b, a, -1.0, 1.0), (a, b, 1.0, -1.0), (b, b, -1.0, -1.0)] {
                p.line_segment([at(x, y), at(x + dx * l, y)], thin);
                p.line_segment([at(x, y), at(x, y + dy * l)], thin);
            }
            p.rect_filled(Rect::from_two_pos(at(0.34, 0.34), at(0.66, 0.66)), 1.0, c);
        }
        Icon::ArrowDown => {
            p.line_segment([at(0.5, 0.18), at(0.5, 0.7)], line);
            p.add(egui::Shape::convex_polygon(vec![at(0.24, 0.52), at(0.76, 0.52), at(0.5, 0.84)], c, Stroke::NONE));
        }
    }
}

/// An icon to put in a button, a menu button or a label beside text, sized to the text and
/// drawn in the widget's own text colour: `ui.small_button((icon(ui, Icon::Detach), "Detach"))`.
pub fn icon(ui: &egui::Ui, which: Icon) -> egui::Atom<'static> {
    let s = ui.text_style_height(&egui::TextStyle::Button).round();
    egui::Atom::paint(Vec2::splat(s), move |ui, a| paint_icon(ui.painter(), which, a.rect, a.fallback_text_color))
}

/// Like [`icon`], in a colour of its own and `size` points across.
pub fn icon_in(which: Icon, size: f32, colour: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(Vec2::splat(size), move |ui, a| paint_icon(ui.painter(), which, a.rect, colour))
}

/// A label with an icon before it, centred on the text (labels take no icons of their own).
pub fn icon_label(ui: &mut egui::Ui, which: Icon, text: impl Into<egui::WidgetText>, colour: Color32) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let s = ui.text_style_height(&egui::TextStyle::Body).round();
        let (r, _) = ui.allocate_exact_size(Vec2::splat(s), Sense::hover());
        paint_icon(ui.painter(), which, r.shrink(s * 0.12), colour);
        ui.label(text)
    })
    .inner
}
