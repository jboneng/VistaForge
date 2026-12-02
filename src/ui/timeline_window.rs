//! The timeline in a window of its own, to put on a second monitor: Detach on the timeline
//! strip (or Animation > Detached timeline) moves it there, Reattach or closing the window
//! puts it back under the document. Where the window was and whether the timeline was
//! detached are remembered between runs.

use super::StudioApp;
use eframe::egui::{self, Pos2, Rect, Vec2};
use std::sync::Arc;

/// The detached window's own state.
#[derive(Default)]
pub struct WindowState {
    /// Where the window opens: read from the saved settings, or None for the system's choice.
    /// Given to the window when it opens and then left alone, so moving it is not undone.
    open_at: Option<Rect>,
    /// The window as it was last seen, and as it was last saved.
    seen: Option<Rect>,
    saved: Option<Rect>,
    /// When the window last moved or changed size (it is saved once it has been still).
    moved_at: Option<std::time::Instant>,
    icon: Option<Arc<egui::IconData>>,
    /// Frames since the window opened: it is brought to the front once it is up (opened at
    /// start-up it would otherwise sit behind the main window as that one maximizes).
    frames: u32,
    /// What the window shows and what is picked in it.
    pub(super) view: super::timeline_view::View,
    /// A mouse button is held in the window (a change there is not finished yet).
    pub(super) pointer_down: bool,
}

/// What is remembered between runs.
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Saved {
    detached: bool,
    /// Outer position and inner size of the window.
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn settings_file() -> std::path::PathBuf {
    crate::library::data_dir().join("timeline-window.json")
}

/// A window rectangle worth reopening at: a sensible size, not far off any screen. (A
/// position on a monitor that has since been unplugged is caught by the size of the desktop
/// only roughly; Reattach in the Animation menu always brings the timeline back.)
fn sensible(r: Rect) -> bool {
    let (p, s) = (r.min, r.size());
    s.x >= 300.0 && s.y >= 120.0 && s.x <= 10000.0 && s.y <= 6000.0 && p.x > -8000.0 && p.y > -200.0 && p.x < 16000.0 && p.y < 8000.0
}

impl WindowState {
    /// The remembered settings: whether the timeline was detached, and where its window was.
    pub fn load() -> (bool, WindowState) {
        let saved: Saved = std::fs::read_to_string(settings_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let r = Rect::from_min_size(Pos2::new(saved.x, saved.y), Vec2::new(saved.w, saved.h));
        let open_at = sensible(r).then_some(r);
        (saved.detached, WindowState { open_at, saved: open_at, ..Default::default() })
    }

    fn save(&mut self, detached: bool) {
        let r = self.seen.or(self.open_at);
        let s = Saved { detached, x: r.map_or(0.0, |r| r.min.x), y: r.map_or(0.0, |r| r.min.y), w: r.map_or(0.0, |r| r.width()), h: r.map_or(0.0, |r| r.height()) };
        let f = settings_file();
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&s) {
            let _ = std::fs::write(f, text);
        }
        self.saved = r;
    }

    fn icon(&mut self) -> Option<Arc<egui::IconData>> {
        if self.icon.is_none() {
            self.icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon/vista-forge-256.png")).ok().map(Arc::new);
        }
        self.icon.clone()
    }
}

pub(super) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("vista-forge-timeline")
}

impl StudioApp {
    /// Move the timeline into its own window, or back under the document.
    pub(super) fn set_timeline_detached(&mut self, detached: bool) {
        if self.anim.detached == detached {
            return;
        }
        self.anim.detached = detached;
        if detached {
            // reopen where it was last
            self.anim.win.open_at = self.anim.win.seen.or(self.anim.win.open_at);
            self.anim.win.frames = 0;
        }
        self.anim.win.save(detached);
    }

    /// Once per frame, while the timeline is shown detached: its window.
    pub(super) fn timeline_window(&mut self, ctx: &egui::Context) {
        let mut builder = egui::ViewportBuilder::default().with_title("Vista Forge \u{2014} Timeline").with_min_inner_size([480.0, 140.0]);
        match self.anim.win.open_at {
            Some(r) => builder = builder.with_position(r.min).with_inner_size(r.size()),
            None => builder = builder.with_inner_size([1100.0, 260.0]),
        }
        if let Some(icon) = self.anim.win.icon() {
            builder = builder.with_icon(icon);
        }
        let grain = self.grain_tex.as_ref().map(|t| t.id());
        // screenshot mode: shown inside the main window, where its picture is taken (a second
        // window drawn this way cannot be photographed by itself)
        if self.screenshot.is_some() {
            let r = self.anim.win.open_at.unwrap_or(Rect::from_min_size(Pos2::new(40.0, 380.0), Vec2::new(1200.0, 380.0)));
            egui::Window::new("Vista Forge \u{2014} Timeline").fixed_pos(r.min).fixed_size(r.size()).collapsible(false).resizable(false).frame(egui::Frame::window(&ctx.global_style()).inner_margin(0)).show(ctx, |ui| {
                ui.set_min_size(r.size());
                self.timeline_window_ui(ui, grain);
            });
            return;
        }
        let main_focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        let mut reattach = false;
        ctx.show_viewport_immediate(viewport_id(), builder, |ui, _class| {
            let wctx = ui.ctx().clone();
            self.anim.win.pointer_down = wctx.input(|i| i.pointer.any_down());
            self.anim.win.frames += 1;
            // brought in front of the main window once it is up, but only while Vista Forge is
            // the program in use: it never takes the keyboard from another program
            if self.anim.win.frames == 10 && main_focused {
                wctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            // development aid: VF_TLW=curves or dope opens the window there, every row opened
            if self.anim.win.frames == 1 && std::env::var("VF_TLW").is_ok_and(|v| v == "curves" || v == "dope") {
                self.anim.win.view.show_all_curves(&self.scene.animated_owners());
                if std::env::var("VF_TLW").is_ok_and(|v| v == "dope") {
                    self.anim.win.view.mode = super::timeline_view::Mode::Dope;
                }
            }
            if wctx.input(|i| i.viewport().close_requested()) {
                reattach = true;
            }
            // where the window is, to reopen it there
            let (outer, inner) = wctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
            if let (Some(o), Some(i)) = (outer, inner) {
                let r = Rect::from_min_size(o.min, i.size());
                if self.anim.win.seen != Some(r) {
                    self.anim.win.seen = Some(r);
                    self.anim.win.moved_at = Some(std::time::Instant::now());
                }
            }
            self.timeline_window_ui(ui, grain);
            // the playback keys, and undo and redo, work in this window too
            self.history_keys(&wctx);
            self.anim_keys(&wctx);
        });
        if reattach {
            self.set_timeline_detached(false);
            return;
        }
        // saved once it has been left where it is for a moment
        let still = self.anim.win.moved_at.is_some_and(|t| t.elapsed().as_secs_f32() > 0.8);
        if still && self.anim.win.seen != self.anim.win.saved {
            self.anim.win.moved_at = None;
            let d = self.anim.detached;
            self.anim.win.save(d);
        }
    }
}

impl WindowState {
    /// Open the window here, `size` across (a tutorial picture).
    pub(super) fn place(&mut self, at: Pos2, size: Vec2) {
        self.open_at = Some(Rect::from_min_size(at, size));
    }
}
