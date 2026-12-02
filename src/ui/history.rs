//! Undo / redo. A finished change (mouse released, nothing being dragged) becomes one step,
//! so dragging an object or a slider undoes in one go.

use super::StudioApp;
use crate::engine::scene::Scene;
use eframe::egui;

/// How many steps are kept.
const DEPTH: usize = 100;

#[derive(Default)]
pub struct History {
    undo: Vec<Scene>,
    redo: Vec<Scene>,
    /// The scene as it was after the last finished step.
    base: Option<Scene>,
    /// Something changed since `base`.
    pub pending: bool,
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.pending
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// Forget everything and start from `scene` (a scene was opened or created).
    pub fn reset(&mut self, scene: &Scene) {
        self.undo.clear();
        self.redo.clear();
        self.base = Some(scene.clone());
        self.pending = false;
    }
    fn commit(&mut self, scene: &Scene) {
        if let Some(b) = self.base.take() {
            self.undo.push(b);
            if self.undo.len() > DEPTH {
                self.undo.remove(0);
            }
        }
        self.base = Some(scene.clone());
        self.redo.clear();
        self.pending = false;
    }
}

impl StudioApp {
    /// Once per frame: record a finished change, and handle Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z.
    pub(super) fn history_tick(&mut self, ctx: &egui::Context) {
        if self.history.base.is_none() {
            self.history.reset(&self.scene);
        }
        // a change is finished once no button is held, in the main window or the detached timeline
        let busy = ctx.input(|i| i.pointer.any_down()) || (self.anim.detached && self.anim.shown && self.anim.win.pointer_down);
        if self.history.pending && !busy {
            self.auto_key();
            self.history.commit(&self.scene);
        }
        self.history_keys(ctx);
    }

    /// Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y in the window `ctx` belongs to (the main one, or the
    /// detached timeline).
    pub(super) fn history_keys(&mut self, ctx: &egui::Context) {
        // text fields keep their own undo
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        use egui::{Key, KeyboardShortcut, Modifiers};
        let redo = ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)) || i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Y))
        });
        let undo = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Z)));
        if undo {
            self.undo();
        } else if redo {
            self.redo();
        }
    }

    /// Record the current change as a step right away (used by scripted changes).
    pub(super) fn history_commit_now(&mut self) {
        if self.history.pending {
            self.history.commit(&self.scene);
        }
    }

    pub(super) fn undo(&mut self) {
        if self.history.pending {
            self.history.commit(&self.scene);
        }
        let Some(prev) = self.history.undo.pop() else {
            self.notify("Nothing to undo.".into(), None);
            return;
        };
        let now = std::mem::replace(&mut self.scene, prev);
        self.history.redo.push(now);
        self.history.base = Some(self.scene.clone());
        self.after_history();
        self.status = format!("Undo ({} more)", self.history.undo.len());
    }

    pub(super) fn redo(&mut self) {
        let Some(next) = self.history.redo.pop() else {
            self.notify("Nothing to redo.".into(), None);
            return;
        };
        let now = std::mem::replace(&mut self.scene, next);
        self.history.undo.push(now);
        self.history.base = Some(self.scene.clone());
        self.after_history();
        self.status = format!("Redo ({} more)", self.history.redo.len());
    }

    /// Refresh everything that shows the scene after it was swapped by undo / redo.
    fn after_history(&mut self) {
        let n = self.scene.objects.len();
        self.selection.retain(|&i| i < n);
        if self.selected.is_some_and(|i| i >= n) {
            self.selected = None;
        }
        self.sky_changed();
        self.hf_rev += 1;
        self.terrain_preview_dirty = true;
        self.history.pending = false;
        self.anim_snapshot();
    }
}
