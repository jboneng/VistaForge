//! Inside the detached timeline window: a list of every animated object, the camera and the
//! sky, a ruler that zooms and scrolls, a work range, and the keys, as a dope sheet (keys on
//! rows, several picked at once, moved, copied and pasted) or as curves (each number a key
//! holds, drawn over time and dragged to a new value).

use super::timeline::{key_mark, transport};
use super::timeline_rows::{channel_names, ClipKey, Owner, Part, Row};
use super::widgets::*;
use super::StudioApp;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashSet;

/// Height of a row in the list and the dope sheet.
const ROW_H: f32 = 20.0;
/// Height of the ruler.
const RULER_H: f32 = 28.0;
/// Keys this close in time are the same key.
const SAME: f64 = 1e-4;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Dope,
    Curves,
}

/// How the ruler and read-outs count time.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Labels {
    #[default]
    Seconds,
    Frames,
    Timecode,
}

/// A drag in progress: keys being moved, the playhead, an end of the work range, or a box
/// being drawn round keys.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    /// Moving the picked keys: where the pointer went down.
    Keys { from: Pos2 },
    Scrub,
    RangeIn,
    RangeOut,
    Box { from: Pos2 },
}

/// The window's view: what it shows and what is picked. Not part of the scene.
#[derive(Default)]
pub struct View {
    pub mode: Mode,
    labels: Labels,
    /// The span of time shown; None = the whole animation.
    span: Option<(f64, f64)>,
    /// The owners opened into a row per track.
    open: HashSet<Owner>,
    search: String,
    only_selected: bool,
    /// Picked keys in the dope sheet: (row, time).
    picked: Vec<(Row, f64)>,
    /// Picked keys on the curves: (track, time, number).
    cpicked: Vec<(Row, f64, usize)>,
    drag: Option<Drag>,
    /// Copied keys.
    clip: Vec<(Row, ClipKey)>,
    /// The row last clicked in the list (where pasted keys of one object go).
    focus: Option<Row>,
    /// The span of values shown on the curves; None = fitted to them.
    vspan: Option<(f64, f64)>,
    /// Numbers of tracks hidden from the curves.
    hidden: HashSet<(Row, usize)>,
    /// Width of the list on the left.
    list_w: f32,
    /// A note for the status line (what was just done).
    note: String,
}

/// Seconds, frames or time code for a moment.
fn time_text(t: f64, fps: f64, labels: Labels) -> String {
    match labels {
        Labels::Seconds => {
            if (t - t.round()).abs() < 1e-6 {
                format!("{}s", t.round())
            } else {
                format!("{t:.2}s")
            }
        }
        Labels::Frames => format!("{}", (t * fps).round() as i64),
        Labels::Timecode => {
            let f = (t * fps).round() as i64;
            let per = fps.round().max(1.0) as i64;
            format!("{:02}:{:02}:{:02}", f / per / 60, f / per % 60, f % per)
        }
    }
}

/// A tick step for the ruler: frames when there is room, then whole seconds and minutes.
fn tick_step(px_per_s: f64, fps: f64, min_px: f64) -> f64 {
    let f = 1.0 / fps;
    let steps = [f, 2.0 * f, 5.0 * f, 10.0 * f, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0];
    steps.into_iter().find(|s| s * px_per_s >= min_px).unwrap_or(3600.0)
}

/// A round step for the value axis of the curves.
fn value_step(span: f64, px: f64) -> f64 {
    let raw = span * 28.0 / px.max(1.0);
    let p = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * p).find(|s| *s >= raw).unwrap_or(10.0 * p)
}


/// A value on the curves' axis, with as many decimals as the step between lines needs.
fn value_text(v: f64, step: f64) -> String {
    let dec = (-step.log10().floor()).clamp(0.0, 6.0) as usize;
    let s = format!("{v:.dec$}");
    // no "-0"
    if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') { format!("{:.dec$}", 0.0) } else { s }
}
/// The colour of a number on the curves: x, y and z in red, green and blue (place, turn and
/// size in three shades), colours in their own colour, the rest from a palette.
fn channel_colour(name: &str, k: usize) -> Color32 {
    let shade = |c: Color32, f: f32| Color32::from_rgb((c.r() as f32 * f) as u8, (c.g() as f32 * f) as u8, (c.b() as f32 * f) as u8);
    let base = if name.ends_with(" x") || name == "red" || name == "x" {
        Color32::from_rgb(215, 45, 45)
    } else if name.ends_with(" y") || name == "green" || name == "y" {
        Color32::from_rgb(40, 160, 50)
    } else if name.ends_with(" z") || name == "blue" {
        Color32::from_rgb(45, 85, 215)
    } else {
        [Color32::from_rgb(200, 120, 20), Color32::from_rgb(150, 50, 190), Color32::from_rgb(20, 150, 160), Color32::from_rgb(120, 120, 120), Color32::from_rgb(190, 60, 120)][k % 5]
    };
    if name.starts_with("Turn") {
        shade(base, 0.75)
    } else if name.starts_with("Size") {
        shade(base, 0.5)
    } else {
        base
    }
}

impl StudioApp {
    fn tl_len(&self) -> f64 {
        self.scene.animation.length.max(1e-3)
    }

    /// The span of time shown.
    fn tl_span(&self) -> (f64, f64) {
        let len = self.tl_len();
        self.anim.win.view.span.unwrap_or((0.0, len))
    }

    /// Zoom time by `k` (above 1 shows less) around time `at`, and keep the span sensible.
    fn tl_zoom(&mut self, k: f64, at: f64) {
        let (a, b) = self.tl_span();
        let len = self.tl_len();
        let min = 4.0 / self.fps();
        let w = ((b - a) / k).clamp(min, len * 4.0);
        let f = ((at - a) / (b - a)).clamp(0.0, 1.0);
        let a2 = at - w * f;
        self.tl_set_span(a2, a2 + w);
    }

    fn tl_set_span(&mut self, a: f64, b: f64) {
        let len = self.tl_len();
        let w = b - a;
        // the view may run a little past either end, no further
        let a = a.clamp(-0.25 * w, len + 0.25 * w - w);
        self.anim.win.view.span = Some((a, a + w));
    }

    /// The window's contents, every frame it is shown.
    pub(super) fn timeline_window_ui(&mut self, ui: &mut egui::Ui, grain: Option<egui::TextureId>) {
        if self.anim.win.view.list_w < 120.0 {
            self.anim.win.view.list_w = 230.0;
        }
        // keys of objects since deleted are let go
        let n = self.scene.objects.len();
        let live = |r: &Row| !matches!(r.owner, Owner::Object(i) if i >= n);
        self.anim.win.view.picked.retain(|(r, _)| live(r));
        self.anim.win.view.cpicked.retain(|(r, _, _)| live(r));
        egui::Panel::top("tlw-bar").exact_size(38.0).frame(egui::Frame::new()).show(ui, |ui| {
            silver(ui.painter(), ui.max_rect(), grain);
            ui.horizontal_centered(|ui| self.tlw_bar(ui));
        });
        egui::Panel::bottom("tlw-status").exact_size(26.0).frame(egui::Frame::new()).show(ui, |ui| {
            silver(ui.painter(), ui.max_rect(), grain);
            ui.horizontal_centered(|ui| self.tlw_status(ui));
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            silver(ui.painter(), ui.max_rect(), grain);
            self.tlw_body(ui);
        });
        self.tlw_keys(ui);
    }

    // ---------- the bar along the top ----------

    fn tlw_bar(&mut self, ui: &mut egui::Ui) {
        let fps = self.fps();
        let (lo, hi) = self.play_range();
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.x = 3.0;
        if transport(ui, 0, "Go to the start (Home)").clicked() {
            self.stop();
            self.set_time(lo);
        }
        if transport(ui, 1, "One frame back (Left arrow)").clicked() {
            self.stop();
            let t = self.snap_time(self.anim.time - 1.0 / fps);
            self.set_time(t);
        }
        let playing = self.anim.playing.is_some();
        if transport(ui, if playing { 3 } else { 2 }, "Play / pause (Space)").clicked() {
            self.toggle_play();
        }
        if transport(ui, 4, "One frame on (Right arrow)").clicked() {
            self.stop();
            let t = self.snap_time(self.anim.time + 1.0 / fps);
            self.set_time(t);
        }
        if transport(ui, 5, "Go to the end (End)").clicked() {
            self.stop();
            self.set_time(hi);
        }
        ui.add_space(6.0);
        let v = &self.anim.win.view;
        let frame = self.scene.animation.frame_at(self.anim.time + 1e-9);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(format!("Frame {frame}")).strong().color(TEXT));
            ui.label(RichText::new(format!("{} of {}", time_text(self.anim.time, fps, if v.labels == Labels::Frames { Labels::Timecode } else { v.labels }), time_text(self.tl_len(), fps, if v.labels == Labels::Frames { Labels::Timecode } else { v.labels }))).small().color(TEXT_DIM));
        });
        ui.add_space(8.0);
        self.anim_tools(ui);
        ui.separator();
        let mode = self.anim.win.view.mode;
        if ui.selectable_label(mode == Mode::Dope, "Dope sheet").on_hover_text("Keys on rows: pick, move, copy and paste them").clicked() {
            self.anim.win.view.mode = Mode::Dope;
        }
        if ui.selectable_label(mode == Mode::Curves, "Curves").on_hover_text("Each number a key holds as a curve over time: drag keys to change their values").clicked() {
            self.anim.win.view.mode = Mode::Curves;
        }
        ui.separator();
        if ui.button("Fit").on_hover_text("Show the whole animation (F); on the curves, every value too").clicked() {
            self.anim.win.view.span = None;
            self.anim.win.view.vspan = None;
        }
        let labels = self.anim.win.view.labels;
        egui::ComboBox::from_id_salt("tlw-labels")
            .selected_text(match labels {
                Labels::Seconds => "Seconds",
                Labels::Frames => "Frames",
                Labels::Timecode => "Time code",
            })
            .width(84.0)
            .show_ui(ui, |ui| {
                let l = &mut self.anim.win.view.labels;
                ui.selectable_value(l, Labels::Seconds, "Seconds");
                ui.selectable_value(l, Labels::Frames, "Frames");
                ui.selectable_value(l, Labels::Timecode, "Time code (min:sec:frame)");
            })
            .response
            .on_hover_text("How the ruler counts time");
        if let Some((a, b)) = self.anim.range {
            let labels = self.anim.win.view.labels;
            ui.label(RichText::new(format!("Range {} to {}", time_text(a, fps, labels), time_text(b, fps, labels))).color(Color32::from_rgb(40, 110, 170)))
                .on_hover_text("Playback runs and loops inside the work range. Set its ends with I and O at the playhead, or drag them on the ruler");
            if ui.small_button(icon(ui, Icon::Close)).on_hover_text("Clear the work range").clicked() {
                self.anim.range = None;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(6.0);
            if ui.button("Reattach").on_hover_text("Put the timeline back under the document").clicked() {
                self.set_timeline_detached(false);
            }
        });
    }

    // ---------- the status line ----------

    fn tlw_status(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let fps = self.fps();
        let labels = self.anim.win.view.labels;
        match self.anim.win.view.mode {
            Mode::Dope => {
                let picked = self.anim.win.view.picked.clone();
                match picked.as_slice() {
                    [] => {
                        ui.label(RichText::new("Click a key to pick it; Shift or Ctrl adds more; drag round keys to pick them all. Ctrl+wheel zooms, Shift+wheel scrolls.").small().color(TEXT_DIM));
                    }
                    [(row, t)] => {
                        let owner = self.scene.row_name(Row::new(row.owner, Part::All));
                        let what = if row.part == Part::All { owner } else { format!("{owner}: {}", self.scene.row_name(*row)) };
                        ui.label(RichText::new(format!("{what}, key at {} (frame {})", time_text(*t, fps, labels), (t * fps).round())).color(TEXT));
                    }
                    many => {
                        let (a, b) = many.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), k| (a.min(k.1), b.max(k.1)));
                        ui.label(RichText::new(format!("{} keys picked, from {} to {}", many.len(), time_text(a, fps, labels), time_text(b, fps, labels))).color(TEXT));
                    }
                }
            }
            Mode::Curves => {
                let picked = self.anim.win.view.cpicked.clone();
                match picked.as_slice() {
                    [] => {
                        ui.label(RichText::new("Open rows on the left to see their curves; tick the numbers to show. Drag keys to change their value and time; Shift keeps to one direction. Wheel zooms the values.").small().color(TEXT_DIM));
                    }
                    [(leaf, t, ch)] => {
                        let width = self.scene.track(*leaf).map_or(0, |tr| tr.width());
                        let name = channel_names(*leaf, width).get(*ch).cloned().unwrap_or_default();
                        let owner = self.scene.row_name(Row::new(leaf.owner, Part::All));
                        ui.label(RichText::new(format!("{owner}, {name} at {}:", time_text(*t, fps, labels))).color(TEXT));
                        if let Some(mut v) = self.scene.track(*leaf).and_then(|tr| tr.values(*t)).and_then(|v| v.get(*ch).copied()) {
                            if ui.add(egui::DragValue::new(&mut v).speed(0.01).max_decimals(4)).on_hover_text("Type or drag the exact value").changed() {
                                let (leaf, t, ch) = (*leaf, *t, *ch);
                                self.scene.edit_track(leaf, |tr| tr.set_value(t, ch, v));
                                self.after_key_edit();
                            }
                        }
                    }
                    many => {
                        ui.label(RichText::new(format!("{} keys picked", many.len())).color(TEXT));
                    }
                }
            }
        }
        let note = self.anim.win.view.note.clone();
        if !note.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(note).small().color(TEXT_DIM));
            });
        }
    }

    // ---------- the list, the ruler and the keys ----------

    /// The rows the list shows, with how far each is indented.
    fn tlw_rows(&self) -> Vec<(Row, usize)> {
        let v = &self.anim.win.view;
        let q = v.search.trim().to_lowercase();
        let sel = self.selected_all();
        let mut out = Vec::new();
        for owner in self.scene.animated_owners() {
            if v.only_selected && !matches!(owner, Owner::Object(i) if sel.contains(&i)) {
                continue;
            }
            let head = Row::new(owner, Part::All);
            let head_name = self.scene.row_name(head).to_lowercase();
            let leaves = if owner == Owner::Camera { Vec::new() } else { self.scene.leaves(head) };
            let head_hit = q.is_empty() || head_name.contains(&q);
            let hits: Vec<Row> = leaves.iter().copied().filter(|l| head_hit || self.scene.row_name(*l).to_lowercase().contains(&q)).collect();
            if !head_hit && hits.is_empty() {
                continue;
            }
            out.push((head, 0));
            if v.open.contains(&owner) || (!q.is_empty() && !head_hit) {
                out.extend(hits.into_iter().map(|l| (l, 1)));
            }
        }
        out
    }

    fn tlw_body(&mut self, ui: &mut egui::Ui) {
        let full = ui.max_rect().shrink2(Vec2::new(6.0, 4.0));
        let list_w = self.anim.win.view.list_w.clamp(140.0, (full.width() - 200.0).max(140.0));
        let list = Rect::from_min_max(full.min, Pos2::new(full.left() + list_w, full.bottom()));
        let area = Rect::from_min_max(Pos2::new(list.right() + 6.0, full.top()), full.max);
        // the splitter between the list and the keys
        let split = Rect::from_min_max(Pos2::new(list.right(), full.top()), Pos2::new(area.left(), full.bottom()));
        let sr = ui.interact(split, egui::Id::NULL.with("tlw-split"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if sr.dragged() {
            self.anim.win.view.list_w = (list_w + sr.drag_delta().x).clamp(140.0, (full.width() - 200.0).max(140.0));
        }
        // the search and filters above the list, the ruler above the keys
        let head = Rect::from_min_size(list.min, Vec2::new(list.width(), RULER_H));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.add(egui::TextEdit::singleline(&mut self.anim.win.view.search).hint_text("Find").desired_width(list.width() - 92.0));
        child.checkbox(&mut self.anim.win.view.only_selected, "Selected").on_hover_text("Only the selected objects");
        let ruler = Rect::from_min_size(area.min, Vec2::new(area.width(), RULER_H));
        let below = Rect::from_min_max(Pos2::new(full.left(), full.top() + RULER_H + 2.0), full.max);
        self.tlw_ruler(ui, ruler);
        let rows = self.tlw_rows();
        let mode = self.anim.win.view.mode;
        if mode == Mode::Curves {
            let graph = Rect::from_min_max(Pos2::new(area.left(), below.top()), area.max);
            let list_rect = Rect::from_min_max(below.min, Pos2::new(list.right(), below.bottom()));
            self.tlw_curve_list(ui, list_rect, &rows);
            self.tlw_curves(ui, graph, &rows);
        } else {
            self.tlw_dope(ui, below, list.width(), area.left(), &rows);
        }
        // zoom and scroll over the keys and the ruler
        let over = Rect::from_min_max(Pos2::new(area.left(), full.top()), full.max);
        self.tlw_zoom_pan(ui, over, area, mode);
    }

    /// x on screen for a time, and the time for an x, across `r`.
    fn tlw_map(&self, r: Rect) -> (impl Fn(f64) -> f32, impl Fn(f32) -> f64) {
        let (a, b) = self.tl_span();
        let (l, w) = (r.left() + 8.0, (r.width() - 16.0).max(1.0));
        (move |t: f64| l + ((t - a) / (b - a)) as f32 * w, move |x: f32| a + ((x - l) / w) as f64 * (b - a))
    }

    fn tlw_zoom_pan(&mut self, ui: &mut egui::Ui, over: Rect, area: Rect, mode: Mode) {
        let (_, t_of) = self.tlw_map(area);
        let (hover, zoom, scroll, shift, middle, delta) = ui.input(|i| (i.pointer.hover_pos(), i.zoom_delta(), i.smooth_scroll_delta, i.modifiers.shift, i.pointer.middle_down(), i.pointer.delta()));
        let Some(pos) = hover.filter(|p| over.contains(*p)) else { return };
        let on_ruler = pos.y < area.top() + RULER_H;
        // Ctrl+wheel (or a pinch) zooms time; over the ruler the wheel alone does
        if (zoom - 1.0).abs() > 1e-3 {
            self.tl_zoom(zoom as f64, t_of(pos.x));
        } else if on_ruler && scroll.y.abs() > 0.1 {
            self.tl_zoom((scroll.y as f64 * 0.004).exp(), t_of(pos.x));
        }
        // Shift+wheel and sideways scrolling move along time
        let sideways = if shift { scroll.y + scroll.x } else { scroll.x };
        if sideways.abs() > 0.1 && !on_ruler || (on_ruler && scroll.x.abs() > 0.1) {
            let (a, b) = self.tl_span();
            let dt = -(sideways as f64) / (area.width() as f64) * (b - a);
            self.tl_set_span(a + dt, b + dt);
        }
        // the middle button drags the view (on the curves, the values too)
        if middle && delta.length() > 0.0 {
            let (a, b) = self.tl_span();
            let dt = -(delta.x as f64) / (area.width() as f64) * (b - a);
            self.tl_set_span(a + dt, b + dt);
            if mode == Mode::Curves {
                if let Some((lo, hi)) = self.anim.win.view.vspan {
                    let dv = delta.y as f64 / (area.height() as f64 - RULER_H as f64).max(1.0) * (hi - lo);
                    self.anim.win.view.vspan = Some((lo + dv, hi + dv));
                }
            }
        }
    }

    fn tlw_ruler(&mut self, ui: &mut egui::Ui, r: Rect) {
        let fps = self.fps();
        let labels = self.anim.win.view.labels;
        let (x_of, t_of) = self.tlw_map(r);
        let (a, b) = self.tl_span();
        let len = self.tl_len();
        let bg = ui.interact(r, egui::Id::NULL.with("tlw-ruler"), Sense::click_and_drag());
        let p = ui.painter();
        well(p, r);
        p.rect_filled(r.shrink(1.0), 2.0, Color32::from_rgb(236, 236, 240));
        // outside the animation, greyed
        let (x0, x1) = (x_of(0.0).max(r.left()), x_of(len).min(r.right()));
        if x0 > r.left() {
            p.rect_filled(Rect::from_min_max(r.min, Pos2::new(x0, r.bottom())).shrink(1.0), 0.0, Color32::from_rgb(205, 205, 210));
        }
        if x1 < r.right() {
            p.rect_filled(Rect::from_min_max(Pos2::new(x1, r.top()), r.max).shrink(1.0), 0.0, Color32::from_rgb(205, 205, 210));
        }
        // the work range
        if let Some((ra, rb)) = self.anim.range {
            let band = Rect::from_min_max(Pos2::new(x_of(ra).max(r.left()), r.bottom() - 7.0), Pos2::new(x_of(rb).min(r.right()), r.bottom() - 1.0));
            p.rect_filled(band, 1.0, Color32::from_rgb(80, 150, 215));
        }
        // ticks: minor and labelled ones by how far apart they are
        let px_per_s = (r.width() - 16.0) as f64 / (b - a);
        let minor = tick_step(px_per_s, fps, 7.0);
        let major = tick_step(px_per_s, fps, 64.0);
        let mut t = (a / minor).floor() * minor;
        while t <= b + 1e-9 {
            if t >= -1e-9 && t <= len + 1e-9 {
                let x = x_of(t);
                let is_major = ((t / major).round() * major - t).abs() < 1e-6;
                let h = if is_major { 10.0 } else { 4.0 };
                p.line_segment([Pos2::new(x, r.top() + 16.0 - h + 4.0), Pos2::new(x, r.top() + 20.0)], Stroke::new(1.0, Color32::from_gray(if is_major { 70 } else { 150 })));
                if is_major {
                    p.text(Pos2::new(x + 3.0, r.top() + 2.0), Align2::LEFT_TOP, time_text(t, fps, labels), FontId::proportional(10.5), TEXT_DIM);
                }
            }
            t += minor;
        }
        // the playhead
        let x = x_of(self.anim.time);
        if x >= r.left() && x <= r.right() {
            p.add(egui::Shape::convex_polygon(vec![Pos2::new(x - 6.0, r.top() + 1.0), Pos2::new(x + 6.0, r.top() + 1.0), Pos2::new(x + 6.0, r.top() + 9.0), Pos2::new(x, r.top() + 15.0), Pos2::new(x - 6.0, r.top() + 9.0)], Color32::from_rgb(200, 30, 30), Stroke::NONE));
            p.line_segment([Pos2::new(x, r.top() + 14.0), Pos2::new(x, r.bottom() - 1.0)], Stroke::new(1.5, Color32::from_rgb(200, 30, 30)));
        }
        p.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_gray(60)), StrokeKind::Inside);
        // dragging: the range's ends when grabbed near them, else the playhead
        if bg.drag_started() {
            let near = |tt: f64| bg.interact_pointer_pos().is_some_and(|p| (p.x - x_of(tt)).abs() < 6.0 && p.y > r.bottom() - 10.0);
            self.anim.win.view.drag = Some(match self.anim.range {
                Some((ra, _)) if near(ra) => Drag::RangeIn,
                Some((_, rb)) if near(rb) => Drag::RangeOut,
                _ => Drag::Scrub,
            });
        }
        if let Some(pos) = bg.interact_pointer_pos() {
            let t = self.snap_time(t_of(pos.x).clamp(0.0, len));
            match self.anim.win.view.drag {
                Some(Drag::RangeIn) if bg.dragged() => {
                    if let Some(rg) = &mut self.anim.range {
                        rg.0 = t.min(rg.1 - 1.0 / fps);
                    }
                }
                Some(Drag::RangeOut) if bg.dragged() => {
                    if let Some(rg) = &mut self.anim.range {
                        rg.1 = t.max(rg.0 + 1.0 / fps);
                    }
                }
                _ if bg.dragged() || bg.clicked() => {
                    self.stop();
                    if (t - self.anim.time).abs() > 1e-9 {
                        self.set_time(t);
                    }
                }
                _ => {}
            }
        }
        if bg.drag_stopped() {
            self.anim.win.view.drag = None;
        }
        if bg.double_clicked() {
            self.anim.win.view.span = None;
        }
        bg.context_menu(|ui| {
            let now = self.anim.time;
            if ui.button("Work range starts here  (I)").clicked() {
                self.tl_range_in(now);
                ui.close();
            }
            if ui.button("Work range ends here  (O)").clicked() {
                self.tl_range_out(now);
                ui.close();
            }
            if ui.add_enabled(self.anim.range.is_some(), egui::Button::new("Clear the work range")).clicked() {
                self.anim.range = None;
                ui.close();
            }
            ui.separator();
            if ui.button("Show the whole animation  (F)").clicked() {
                self.anim.win.view.span = None;
                ui.close();
            }
        });
    }

    fn tl_range_in(&mut self, t: f64) {
        let len = self.tl_len();
        let end = self.anim.range.map_or(len, |r| r.1);
        self.anim.range = Some((t.min(end - 1.0 / self.fps()).max(0.0), end));
    }

    fn tl_range_out(&mut self, t: f64) {
        let start = self.anim.range.map_or(0.0, |r| r.0);
        self.anim.range = Some((start, t.max(start + 1.0 / self.fps())));
    }

    /// The name cell of a row in the list: indent, the opener, the name; a click picks the
    /// row (and its object in the scene).
    fn tlw_name(&mut self, ui: &mut egui::Ui, cell: Rect, row: Row, depth: usize, picked_owner: bool) {
        let p = ui.painter();
        let leafy = row.part != Part::All;
        let opener = !leafy && row.owner != Owner::Camera;
        let x = cell.left() + 6.0 + depth as f32 * 14.0;
        let open = self.anim.win.view.open.contains(&row.owner);
        if picked_owner {
            p.rect_filled(cell, 0.0, Color32::from_rgba_unmultiplied(220, 60, 50, 40));
        }
        if self.anim.win.view.focus == Some(row) {
            p.rect_stroke(cell.shrink(1.0), 2.0, Stroke::new(1.0, Color32::from_rgb(200, 60, 50)), StrokeKind::Inside);
        }
        if opener {
            paint_icon(p, if open { Icon::Caret } else { Icon::CaretRight }, Rect::from_center_size(Pos2::new(x + 4.0, cell.center().y), Vec2::splat(11.0)), TEXT);
        }
        let colour = match row.owner {
            Owner::Object(_) => Color32::from_rgb(170, 50, 45),
            Owner::Camera => Color32::from_rgb(50, 90, 200),
            Owner::Sky => Color32::from_rgb(190, 130, 20),
        };
        let name = self.scene.row_name(row);
        p.text(Pos2::new(x + 14.0, cell.center().y), Align2::LEFT_CENTER, name, FontId::proportional(if leafy { 11.5 } else { 12.5 }), if leafy { colour } else { TEXT });
        let r = ui.interact(cell, egui::Id::NULL.with(("tlw-name", row)), Sense::click());
        if r.clicked() {
            let shift = ui.input(|i| i.modifiers.shift || i.modifiers.command);
            if opener && r.interact_pointer_pos().is_some_and(|q| q.x < x + 12.0) || r.double_clicked() && opener {
                if !self.anim.win.view.open.remove(&row.owner) {
                    self.anim.win.view.open.insert(row.owner);
                }
            }
            self.anim.win.view.focus = Some(row);
            if let Owner::Object(i) = row.owner {
                if shift {
                    if !self.selection.contains(&i) {
                        self.selection.push(i);
                    }
                    if self.selected.is_none() {
                        self.selected = Some(i);
                    }
                } else {
                    self.selected = Some(i);
                    self.selection = vec![i];
                }
            }
        }
    }

    fn tlw_dope(&mut self, ui: &mut egui::Ui, below: Rect, list_w: f32, keys_left: f32, rows: &[(Row, usize)]) {
        let fps = self.fps();
        let len = self.tl_len();
        let ruler = Rect::from_min_max(Pos2::new(keys_left, below.top()), below.max);
        let (x_of, t_of) = self.tlw_map(ruler);
        let sel = self.selected_all();
        // where the keys were drawn this frame, for picking them by a box
        let mut drawn: Vec<(Row, f64, Pos2)> = Vec::new();
        let mut hit_key = false;
        let mut action: Option<&'static str> = None;
        let drag = self.anim.win.view.drag;
        let pointer = ui.input(|i| i.pointer.interact_pos());
        // how far the picked keys are being moved, in whole frames
        let shift_t = match (drag, pointer) {
            (Some(Drag::Keys { from }), Some(p)) => ((t_of(p.x) - t_of(from.x)) * fps).round() / fps,
            _ => 0.0,
        };
        let content_h = rows.len() as f32 * ROW_H + 4.0;
        let mut scroll_ui = ui.new_child(egui::UiBuilder::new().max_rect(below));
        egui::ScrollArea::vertical().id_salt("tlw-rows").auto_shrink([false, false]).show(&mut scroll_ui, |ui| {
            let (all, bg) = ui.allocate_exact_size(Vec2::new(below.width(), content_h.max(below.height())), Sense::click_and_drag());
            let keys_area = Rect::from_min_max(Pos2::new(keys_left, all.top()), all.max);
            {
                let p = ui.painter();
                well(p, Rect::from_min_max(Pos2::new(keys_left, below.top()), below.max));
                p.rect_filled(Rect::from_min_max(Pos2::new(keys_left + 1.0, all.top()), Pos2::new(all.right() - 1.0, all.bottom())), 2.0, Color32::from_rgb(236, 236, 240));
                // outside the animation
                let x1 = x_of(len);
                if x1 < keys_area.right() {
                    p.rect_filled(Rect::from_min_max(Pos2::new(x1.max(keys_area.left()), all.top()), Pos2::new(keys_area.right() - 1.0, all.bottom())), 0.0, Color32::from_rgb(215, 215, 220));
                }
                if let Some((ra, rb)) = self.anim.range {
                    for (from, to) in [(keys_area.left(), x_of(ra)), (x_of(rb), keys_area.right())] {
                        if to > from {
                            p.rect_filled(Rect::from_min_max(Pos2::new(from.max(keys_area.left()), all.top()), Pos2::new(to.min(keys_area.right()), all.bottom())), 0.0, Color32::from_rgba_unmultiplied(40, 90, 160, 22));
                        }
                    }
                }
            }
            for (k, &(row, depth)) in rows.iter().enumerate() {
                let y = all.top() + k as f32 * ROW_H;
                let band = Rect::from_min_max(Pos2::new(keys_left + 1.0, y), Pos2::new(all.right() - 1.0, y + ROW_H));
                if k % 2 == 0 {
                    ui.painter().rect_filled(band, 0.0, Color32::from_rgb(226, 226, 232));
                }
                let owner_picked = matches!(row.owner, Owner::Object(i) if sel.contains(&i));
                let cell = Rect::from_min_max(Pos2::new(all.left(), y), Pos2::new(all.left() + list_w, y + ROW_H));
                self.tlw_name(ui, cell, row, depth, owner_picked);
                let leafy = row.part != Part::All || row.owner == Owner::Camera;
                let colour = match row.owner {
                    Owner::Object(_) => if leafy { Color32::from_rgb(200, 80, 70) } else { SELECT_RED },
                    Owner::Camera => Color32::from_rgb(50, 90, 220),
                    Owner::Sky => if leafy { Color32::from_rgb(40, 150, 170) } else { Color32::from_rgb(235, 170, 30) },
                };
                for (t, linear) in self.scene.row_keys(row) {
                    let is_picked = self.anim.win.view.picked.iter().any(|(r, q)| *r == row && (q - t).abs() < SAME);
                    let shown = if is_picked { t + shift_t } else { t };
                    let c = Pos2::new(x_of(shown), y + ROW_H * 0.5);
                    if c.x < keys_area.left() - 6.0 || c.x > keys_area.right() + 6.0 {
                        continue;
                    }
                    drawn.push((row, t, c));
                    let id = egui::Id::NULL.with(("tlw-key", row, (t * 1e4).round() as i64));
                    let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(13.0)), id, Sense::click_and_drag());
                    if is_picked {
                        ui.painter().circle_filled(c, 8.0, Color32::from_rgba_unmultiplied(255, 220, 60, 170));
                    }
                    key_mark(ui.painter(), c, colour, linear, resp.hovered() || is_picked);
                    if resp.hovered() || resp.dragged() {
                        hit_key = true;
                    }
                    let multi = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    if resp.clicked() {
                        let v = &mut self.anim.win.view;
                        if multi {
                            if let Some(at) = v.picked.iter().position(|(r, q)| *r == row && (q - t).abs() < SAME) {
                                v.picked.remove(at);
                            } else {
                                v.picked.push((row, t));
                            }
                        } else {
                            v.picked = vec![(row, t)];
                        }
                    }
                    if resp.double_clicked() {
                        self.stop();
                        self.set_time(t);
                    }
                    if resp.drag_started() {
                        let v = &mut self.anim.win.view;
                        if !is_picked {
                            if multi {
                                v.picked.push((row, t));
                            } else {
                                v.picked = vec![(row, t)];
                            }
                        }
                        v.drag = resp.interact_pointer_pos().map(|from| Drag::Keys { from });
                    }
                    if resp.drag_stopped() {
                        action = Some("move");
                    }
                    resp.on_hover_text(format!("{} at {} (frame {}). Double-click goes there; drag moves the picked keys; right-click for more", self.scene.row_name(row), time_text(t, fps, self.anim.win.view.labels), (t * fps).round())).context_menu(|ui| {
                        if !self.anim.win.view.picked.iter().any(|(r, q)| *r == row && (q - t).abs() < SAME) {
                            self.anim.win.view.picked = vec![(row, t)];
                        }
                        let n = self.anim.win.view.picked.len();
                        ui.label(RichText::new(if n == 1 { "1 key".to_string() } else { format!("{n} keys") }).color(TEXT_DIM));
                        if ui.button("Smooth curve to the next key").clicked() {
                            action = Some("smooth");
                            ui.close();
                        }
                        if ui.button("Straight line, even speed, to the next key").clicked() {
                            action = Some("linear");
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Copy  (Ctrl+C)").clicked() {
                            action = Some("copy");
                            ui.close();
                        }
                        if ui.add_enabled(!self.anim.win.view.clip.is_empty(), egui::Button::new("Paste at the playhead  (Ctrl+V)")).clicked() {
                            action = Some("paste");
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Delete  (Del)").clicked() {
                            action = Some("delete");
                            ui.close();
                        }
                    });
                }
            }
            // the playhead and the moving keys' new time
            let x = x_of(self.anim.time);
            if x >= keys_area.left() && x <= keys_area.right() {
                ui.painter().line_segment([Pos2::new(x, all.top()), Pos2::new(x, all.bottom())], Stroke::new(1.5, Color32::from_rgb(200, 30, 30)));
            }
            // a box drawn on the empty background picks the keys inside it
            if !hit_key && bg.drag_started() && bg.interact_pointer_pos().is_some_and(|p| p.x > keys_left) {
                self.anim.win.view.drag = bg.interact_pointer_pos().map(|from| Drag::Box { from });
            }
            if let (Some(Drag::Box { from }), Some(to)) = (self.anim.win.view.drag, pointer) {
                let r = Rect::from_two_pos(from, to);
                ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(60, 120, 220, 40));
                ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_rgb(60, 120, 220)), StrokeKind::Inside);
                if bg.drag_stopped() {
                    let inside: Vec<(Row, f64)> = drawn.iter().filter(|(_, _, c)| r.contains(*c)).map(|(r, t, _)| (*r, *t)).collect();
                    let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    let v = &mut self.anim.win.view;
                    if !add {
                        v.picked.clear();
                    }
                    for k in inside {
                        if !v.picked.iter().any(|(r, q)| *r == k.0 && (q - k.1).abs() < SAME) {
                            v.picked.push(k);
                        }
                    }
                    v.drag = None;
                }
            }
            if bg.clicked() && !hit_key && bg.interact_pointer_pos().is_some_and(|p| p.x > keys_left) && !ui.input(|i| i.modifiers.shift || i.modifiers.command) {
                self.anim.win.view.picked.clear();
            }
        });
        // the picked keys move once the drag ends: one step to undo
        match action {
            Some("move") => {
                let picked = self.anim.win.view.picked.clone();
                if shift_t.abs() > 1e-9 {
                    self.move_keys(&picked, shift_t);
                    self.anim.win.view.picked = picked.into_iter().map(|(r, t)| (r, (t + shift_t).max(0.0))).collect();
                }
                self.anim.win.view.drag = None;
            }
            Some("smooth") | Some("linear") => {
                let picked = self.anim.win.view.picked.clone();
                self.set_keys_linear(&picked, action == Some("linear"));
            }
            Some("copy") => self.tl_copy(),
            Some("paste") => self.tl_paste(),
            Some("delete") => self.tl_delete(),
            _ => {}
        }
        let _ = len;
    }

    // ---------- the curves ----------

    /// The tracks the curves show: every track row listed (an object opened shows its own).
    fn tlw_curve_tracks(&self, rows: &[(Row, usize)]) -> Vec<Row> {
        let mut v: Vec<Row> = Vec::new();
        for &(row, _) in rows {
            if row.part != Part::All || row.owner == Owner::Camera {
                let leaf = if row.owner == Owner::Camera { Row::new(Owner::Camera, Part::Place) } else { row };
                if !v.contains(&leaf) {
                    v.push(leaf);
                }
            }
        }
        v
    }

    /// The list beside the curves: the rows, and under each track a tick per number it holds.
    fn tlw_curve_list(&mut self, ui: &mut egui::Ui, r: Rect, rows: &[(Row, usize)]) {
        let sel = self.selected_all();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        egui::ScrollArea::vertical().id_salt("tlw-curve-list").auto_shrink([false, false]).show(&mut child, |ui| {
            for &(row, depth) in rows {
                let (cell, _) = ui.allocate_exact_size(Vec2::new(r.width(), ROW_H), Sense::hover());
                let picked = matches!(row.owner, Owner::Object(i) if sel.contains(&i));
                self.tlw_name(ui, cell, row, depth, picked);
                if row.part != Part::All || row.owner == Owner::Camera {
                    let leaf = if row.owner == Owner::Camera { Row::new(Owner::Camera, Part::Place) } else { row };
                    let width = self.scene.track(leaf).map_or(0, |tr| tr.width());
                    for (ch, name) in channel_names(leaf, width).into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0 + (depth as f32 + 1.0) * 14.0);
                            let mut shown = !self.anim.win.view.hidden.contains(&(leaf, ch));
                            let (sw, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                            ui.painter().rect_filled(sw, 2.0, channel_colour(&name, ch));
                            if ui.checkbox(&mut shown, RichText::new(&name).small()).changed() {
                                if shown {
                                    self.anim.win.view.hidden.remove(&(leaf, ch));
                                } else {
                                    self.anim.win.view.hidden.insert((leaf, ch));
                                }
                            }
                        });
                    }
                }
            }
            if rows.is_empty() {
                ui.label(RichText::new("Nothing is animated yet: set keys with Key, or Auto-key and move things.").small().color(TEXT_DIM));
            }
        });
    }

    fn tlw_curves(&mut self, ui: &mut egui::Ui, g: Rect, rows: &[(Row, usize)]) {
        let fps = self.fps();
        let (x_of, t_of) = self.tlw_map(g);
        let (a, b) = self.tl_span();
        let tracks = self.tlw_curve_tracks(rows);
        // every number shown, with its samples between the keys and its keys
        struct Curve {
            leaf: Row,
            ch: usize,
            colour: Color32,
            samples: Vec<(f32, f64)>,
            keys: Vec<(f64, f64)>,
        }
        let mut curves: Vec<Curve> = Vec::new();
        let step_px = 3.0;
        for leaf in &tracks {
            let Some(tr) = self.scene.track(*leaf) else { continue };
            let width = tr.width();
            let names = channel_names(*leaf, width);
            let times = tr.times();
            let mut xs = Vec::new();
            let mut x = g.left();
            while x <= g.right() {
                xs.push(x);
                x += step_px;
            }
            let sampled: Vec<Option<Vec<f64>>> = xs.iter().map(|x| tr.sample(t_of(*x))).collect();
            for ch in 0..width {
                if self.anim.win.view.hidden.contains(&(*leaf, ch)) {
                    continue;
                }
                let samples = xs.iter().zip(&sampled).filter_map(|(x, s)| s.as_ref().and_then(|s| s.get(ch)).map(|v| (*x, *v))).collect();
                let keys = times.iter().filter_map(|(t, _)| tr.values(*t).and_then(|v| v.get(ch).copied()).map(|v| (*t, v))).collect();
                curves.push(Curve { leaf: *leaf, ch, colour: channel_colour(names.get(ch).map_or("", |s| s.as_str()), ch), samples, keys });
            }
        }
        // the value span: fitted to what is shown unless zoomed or panned by hand
        let fitted = {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for c in &curves {
                for v in c.samples.iter().map(|s| s.1).chain(c.keys.iter().map(|k| k.1)) {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            if !lo.is_finite() {
                (0.0, 1.0)
            } else {
                let pad = ((hi - lo) * 0.08).max(0.05);
                (lo - pad, hi + pad)
            }
        };
        let dragging = matches!(self.anim.win.view.drag, Some(Drag::Keys { .. }));
        let (lo, hi) = match self.anim.win.view.vspan {
            Some(s) => s,
            None => {
                // frozen while keys are dragged, so the view does not slide under the pointer
                if dragging {
                    self.anim.win.view.vspan = Some(fitted);
                }
                fitted
            }
        };
        let y_of = |v: f64| g.bottom() - 6.0 - ((v - lo) / (hi - lo)) as f32 * (g.height() - 12.0);
        let v_of = |y: f32| lo + ((g.bottom() - 6.0 - y) / (g.height() - 12.0)) as f64 * (hi - lo);
        let bg = ui.interact(g, egui::Id::NULL.with("tlw-graph"), Sense::click_and_drag());
        let p = ui.painter().with_clip_rect(g);
        well(ui.painter(), g);
        p.rect_filled(g.shrink(1.0), 2.0, Color32::from_rgb(244, 244, 247));
        // grid: values across, time down
        let vs = value_step(hi - lo, g.height() as f64);
        let mut v = (lo / vs).floor() * vs;
        while v <= hi {
            let y = y_of(v);
            p.line_segment([Pos2::new(g.left(), y), Pos2::new(g.right(), y)], Stroke::new(1.0, if v.abs() < vs * 1e-6 { Color32::from_gray(150) } else { Color32::from_gray(222) }));
            p.text(Pos2::new(g.right() - 4.0, y - 1.0), Align2::RIGHT_BOTTOM, value_text((v / vs).round() * vs, vs), FontId::proportional(9.5), TEXT_DIM);
            v += vs;
        }
        let major = tick_step((g.width() - 16.0) as f64 / (b - a), fps, 64.0);
        let mut t = (a / major).floor() * major;
        while t <= b {
            if t >= 0.0 {
                let x = x_of(t);
                p.line_segment([Pos2::new(x, g.top()), Pos2::new(x, g.bottom())], Stroke::new(1.0, Color32::from_gray(228)));
            }
            t += major;
        }
        if let Some((ra, rb)) = self.anim.range {
            for (from, to) in [(g.left(), x_of(ra)), (x_of(rb), g.right())] {
                if to > from {
                    p.rect_filled(Rect::from_min_max(Pos2::new(from.max(g.left()), g.top()), Pos2::new(to.min(g.right()), g.bottom())), 0.0, Color32::from_rgba_unmultiplied(40, 90, 160, 18));
                }
            }
        }
        // where picked keys are being moved
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let lock_shift = ui.input(|i| i.modifiers.shift);
        let (dt, dv) = match (self.anim.win.view.drag, pointer) {
            (Some(Drag::Keys { from }), Some(pt)) => {
                let mut dt = ((t_of(pt.x) - t_of(from.x)) * fps).round() / fps;
                let mut dv = v_of(pt.y) - v_of(from.y);
                if lock_shift {
                    if (pt.x - from.x).abs() > (pt.y - from.y).abs() {
                        dv = 0.0;
                    } else {
                        dt = 0.0;
                    }
                }
                (dt, dv)
            }
            _ => (0.0, 0.0),
        };
        // the curves
        for c in &curves {
            let pts: Vec<Pos2> = c.samples.iter().map(|(x, v)| Pos2::new(*x, y_of(*v))).collect();
            if pts.len() > 1 {
                p.add(egui::Shape::line(pts, Stroke::new(1.6, c.colour)));
            }
        }
        // the keys on them
        let mut hit_key = false;
        let mut drawn: Vec<(Row, f64, usize, Pos2)> = Vec::new();
        let mut released = false;
        for c in &curves {
            for &(kt, kv) in &c.keys {
                let picked = self.anim.win.view.cpicked.iter().any(|(r, t, ch)| *r == c.leaf && (t - kt).abs() < SAME && *ch == c.ch);
                let at = if picked { Pos2::new(x_of(kt + dt), y_of(kv + dv)) } else { Pos2::new(x_of(kt), y_of(kv)) };
                if !g.expand(4.0).contains(at) {
                    continue;
                }
                drawn.push((c.leaf, kt, c.ch, at));
                let id = egui::Id::NULL.with(("tlw-ckey", c.leaf, c.ch, (kt * 1e4).round() as i64));
                let resp = ui.interact(Rect::from_center_size(at, Vec2::splat(12.0)), id, Sense::click_and_drag());
                let hot = resp.hovered() || picked;
                if picked {
                    ui.painter().circle_filled(at, 7.5, Color32::from_rgba_unmultiplied(255, 220, 60, 180));
                }
                ui.painter().rect_filled(Rect::from_center_size(at, Vec2::splat(if hot { 8.0 } else { 6.0 })), 1.0, c.colour);
                ui.painter().rect_stroke(Rect::from_center_size(at, Vec2::splat(if hot { 8.0 } else { 6.0 })), 1.0, Stroke::new(1.0, Color32::from_gray(30)), StrokeKind::Outside);
                if resp.hovered() || resp.dragged() {
                    hit_key = true;
                }
                let multi = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                let me = (c.leaf, kt, c.ch);
                if resp.clicked() {
                    let v = &mut self.anim.win.view;
                    if multi {
                        if let Some(at) = v.cpicked.iter().position(|k| *k == me) {
                            v.cpicked.remove(at);
                        } else {
                            v.cpicked.push(me);
                        }
                    } else {
                        v.cpicked = vec![me];
                    }
                }
                if resp.drag_started() {
                    let v = &mut self.anim.win.view;
                    if !picked {
                        if multi {
                            v.cpicked.push(me);
                        } else {
                            v.cpicked = vec![me];
                        }
                    }
                    v.drag = resp.interact_pointer_pos().map(|from| Drag::Keys { from });
                }
                if resp.drag_stopped() {
                    released = true;
                }
                let width = self.scene.track(c.leaf).map_or(0, |tr| tr.width());
                let name = channel_names(c.leaf, width).get(c.ch).cloned().unwrap_or_default();
                resp.on_hover_text(format!("{}: {name} = {kv:.3} at {}", self.scene.row_name(Row::new(c.leaf.owner, Part::All)), time_text(kt, fps, self.anim.win.view.labels)));
            }
        }
        // the playhead
        let x = x_of(self.anim.time);
        p.line_segment([Pos2::new(x, g.top()), Pos2::new(x, g.bottom())], Stroke::new(1.5, Color32::from_rgb(200, 30, 30)));
        ui.painter().rect_stroke(g, 2.0, Stroke::new(1.0, Color32::from_gray(60)), StrokeKind::Inside);
        if curves.is_empty() {
            ui.painter().text(g.center(), Align2::CENTER_CENTER, "Open an object, the sky or the camera in the list to see its curves", FontId::proportional(13.0), TEXT_DIM);
        }
        // a box on the empty background picks the keys inside it
        if !hit_key && bg.drag_started() {
            self.anim.win.view.drag = bg.interact_pointer_pos().map(|from| Drag::Box { from });
        }
        if let (Some(Drag::Box { from }), Some(to)) = (self.anim.win.view.drag, pointer) {
            let r = Rect::from_two_pos(from, to);
            ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(60, 120, 220, 40));
            if bg.drag_stopped() {
                let add = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                let v = &mut self.anim.win.view;
                if !add {
                    v.cpicked.clear();
                }
                for (leaf, t, ch, c) in &drawn {
                    if r.contains(*c) && !v.cpicked.contains(&(*leaf, *t, *ch)) {
                        v.cpicked.push((*leaf, *t, *ch));
                    }
                }
                v.drag = None;
            }
        }
        if bg.clicked() && !hit_key && !ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
            self.anim.win.view.cpicked.clear();
        }
        // the wheel zooms the values here, around the pointer
        let (hover, scroll, zoom) = ui.input(|i| (i.pointer.hover_pos(), i.smooth_scroll_delta, i.zoom_delta()));
        if let Some(pt) = hover.filter(|p| g.contains(*p)) {
            if scroll.y.abs() > 0.1 && (zoom - 1.0).abs() < 1e-3 && !ui.input(|i| i.modifiers.shift) {
                let k = (-(scroll.y as f64) * 0.004).exp();
                let at = v_of(pt.y);
                self.anim.win.view.vspan = Some((at + (lo - at) * k, at + (hi - at) * k));
            }
        }
        // values and times change once the drag ends: one step to undo
        if released {
            let picked = self.anim.win.view.cpicked.clone();
            if dv.abs() > 1e-12 {
                for &(leaf, t, ch) in &picked {
                    let now = self.scene.track(leaf).and_then(|tr| tr.values(t)).and_then(|v| v.get(ch).copied());
                    if let Some(v0) = now {
                        self.scene.edit_track(leaf, |tr| tr.set_value(t, ch, v0 + dv));
                    }
                }
            }
            if dt.abs() > 1e-9 {
                let mut keys: Vec<(Row, f64)> = Vec::new();
                for &(leaf, t, _) in &picked {
                    if !keys.iter().any(|(r, q)| *r == leaf && (q - t).abs() < SAME) {
                        keys.push((leaf, t));
                    }
                }
                self.move_keys(&keys, dt);
                self.anim.win.view.cpicked = picked.into_iter().map(|(r, t, ch)| (r, (t + dt).max(0.0), ch)).collect();
            } else if dv.abs() > 1e-12 {
                self.after_key_edit();
            }
            self.anim.win.view.drag = None;
            self.anim.win.view.vspan = self.anim.win.view.vspan.or(Some((lo, hi)));
        }
    }

    // ---------- copy, paste, delete and the window's keys ----------

    fn tl_copy(&mut self) {
        let picked = self.tl_picked_keys();
        let clip = self.scene.copy_keys(&picked);
        let n = clip.len();
        self.anim.win.view.clip = clip;
        self.anim.win.view.note = if n == 1 { "1 key copied".into() } else { format!("{n} keys copied") };
    }

    fn tl_paste(&mut self) {
        let clip = self.anim.win.view.clip.clone();
        let onto = self.anim.win.view.focus.map(|r| r.owner);
        let n = self.paste_keys(&clip, self.anim.time, onto);
        self.anim.win.view.note = match n {
            0 if clip.is_empty() => "Nothing copied yet".into(),
            0 => "Those keys don't fit here".into(),
            1 => "1 key pasted".into(),
            n => format!("{n} keys pasted"),
        };
    }

    fn tl_delete(&mut self) {
        let picked = self.tl_picked_keys();
        if !picked.is_empty() {
            self.delete_keys(&picked);
            self.anim.win.view.picked.clear();
            self.anim.win.view.cpicked.clear();
        }
    }

    /// The picked keys of whichever view is showing, as (row, time).
    fn tl_picked_keys(&self) -> Vec<(Row, f64)> {
        let v = &self.anim.win.view;
        match v.mode {
            Mode::Dope => v.picked.clone(),
            Mode::Curves => {
                let mut out: Vec<(Row, f64)> = Vec::new();
                for &(r, t, _) in &v.cpicked {
                    if !out.iter().any(|(q, s)| *q == r && (s - t).abs() < SAME) {
                        out.push((r, t));
                    }
                }
                out
            }
        }
    }

    /// The window's own keys: Delete, Ctrl+C, Ctrl+V, Ctrl+A, I and O, F, Escape.
    fn tlw_keys(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        use egui::Key as K;
        let (del, copy, paste, all, i_key, o_key, f_key, esc) = ui.input(|i| {
            let plain = !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt;
            let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy)) || (i.modifiers.command && i.key_pressed(K::C));
            let paste = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) || (i.modifiers.command && i.key_pressed(K::V));
            (
                i.key_pressed(K::Delete) || i.key_pressed(K::Backspace),
                copy,
                paste,
                i.modifiers.command && i.key_pressed(K::A),
                plain && i.key_pressed(K::I),
                plain && i.key_pressed(K::O),
                plain && i.key_pressed(K::F),
                i.key_pressed(K::Escape),
            )
        });
        if del {
            self.tl_delete();
        }
        if copy {
            self.tl_copy();
            // something on the system clipboard, so Ctrl+V reaches us again
            ui.ctx().copy_text("Vista Forge keys".into());
        }
        if paste {
            self.tl_paste();
        }
        if all {
            let rows = self.tlw_rows();
            let v: Vec<(Row, f64)> = rows.iter().flat_map(|(r, _)| self.scene.row_keys(*r).into_iter().map(move |(t, _)| (*r, t))).collect();
            match self.anim.win.view.mode {
                Mode::Dope => self.anim.win.view.picked = v,
                Mode::Curves => {
                    let mut c = Vec::new();
                    for leaf in self.tlw_curve_tracks(&rows) {
                        let width = self.scene.track(leaf).map_or(0, |tr| tr.width());
                        for (t, _) in self.scene.row_keys(leaf) {
                            for ch in 0..width {
                                if !self.anim.win.view.hidden.contains(&(leaf, ch)) {
                                    c.push((leaf, t, ch));
                                }
                            }
                        }
                    }
                    self.anim.win.view.cpicked = c;
                }
            }
        }
        if i_key {
            let t = self.anim.time;
            self.tl_range_in(t);
        }
        if o_key {
            let t = self.anim.time;
            self.tl_range_out(t);
        }
        if f_key {
            self.anim.win.view.span = None;
            self.anim.win.view.vspan = None;
        }
        if esc {
            self.anim.win.view.picked.clear();
            self.anim.win.view.cpicked.clear();
            self.anim.win.view.drag = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_reads_as_seconds_frames_or_time_code() {
        assert_eq!(time_text(2.0, 24.0, Labels::Seconds), "2s");
        assert_eq!(time_text(1.5, 24.0, Labels::Seconds), "1.50s");
        assert_eq!(time_text(1.5, 24.0, Labels::Frames), "36");
        assert_eq!(time_text(61.5, 24.0, Labels::Timecode), "01:01:12");
    }

    #[test]
    fn ruler_steps_grow_with_the_zoom() {
        // close in: single frames; far out: whole seconds or more
        assert_eq!(tick_step(2400.0, 24.0, 64.0), 1.0 / 24.0);
        assert_eq!(tick_step(1000.0, 24.0, 64.0), 2.0 / 24.0);
        assert_eq!(tick_step(64.0, 24.0, 64.0), 1.0);
        assert!(tick_step(2.0, 24.0, 64.0) >= 30.0);
        assert_eq!(value_text(5.6000000000000005, 0.2), "5.6");
        assert_eq!(value_text(-0.0000001, 0.5), "0.0");
        assert_eq!(value_text(150.0, 50.0), "150");
        let s = value_step(10.0, 280.0);
        assert!((s - 1.0).abs() < 1e-12, "{s}");
    }
}

impl View {
    /// Open every row on the curves (development aid).
    pub(super) fn show_all_curves(&mut self, owners: &[Owner]) {
        self.mode = Mode::Curves;
        self.open.extend(owners.iter().copied());
    }
}

/// Setting the window up for a tutorial picture.
impl View {
    pub(super) fn for_tutorial(&mut self, mode: Mode, open: &[Owner], span: Option<(f64, f64)>, labels: Labels) {
        self.mode = mode;
        self.open = open.iter().copied().collect();
        self.span = span;
        self.labels = labels;
    }
    pub(super) fn tutorial_pick(&mut self, keys: Vec<(Row, f64)>, focus: Option<Row>, note: &str) {
        self.picked = keys;
        self.focus = focus;
        self.note = note.into();
    }
    pub(super) fn tutorial_curves(&mut self, picked: Vec<(Row, f64, usize)>, hidden: Vec<(Row, usize)>) {
        self.cpicked = picked;
        self.hidden = hidden.into_iter().collect();
    }
}
