//! The rotation rings: three rings round the selection, red for x, green for y and blue for z.
//! Dragging a ring turns the whole selection (objects and groups together, as one) around
//! that world axis through the middle of its box; Shift turns in 15° steps.

use super::align::{turn_about, turn_members};
use super::StudioApp;
use crate::engine::camera::Camera;
use crate::engine::geometry::World;
use crate::engine::math::Vec3;
use crate::engine::scene::Transform;
use egui::{Color32, Pos2, Rect, Stroke};

/// A ring being dragged: what it turns, and how far the pointer has gone round.
pub(super) struct RingDrag {
    axis: usize,
    centre: Vec3,
    radius: f64,
    start: Vec<(usize, Transform)>,
    press: Pos2,
    last_angle: f32,
    /// How far the pointer has gone round the centre on screen, in radians.
    turned: f32,
    /// +1 or -1: which way a turn round the axis looks on screen.
    sign: f64,
    /// The ring is seen edge on: left / right drags turn it instead.
    edge_on: bool,
}

const COLOURS: [Color32; 3] = [Color32::from_rgb(225, 60, 60), Color32::from_rgb(60, 175, 70), Color32::from_rgb(60, 100, 230)];
const SEGMENTS: usize = 72;

fn axis_vec(k: usize) -> Vec3 {
    [Vec3::X, Vec3::Y, Vec3::Z][k]
}

/// The two directions a ring around axis `k` lies in.
fn ring_plane(k: usize) -> (Vec3, Vec3) {
    match k {
        0 => (Vec3::Y, Vec3::Z),
        1 => (Vec3::Z, Vec3::X),
        _ => (Vec3::X, Vec3::Y),
    }
}

/// The angle of `q` around `c` on screen.
fn angle(c: Pos2, q: Pos2) -> f32 {
    (q.y - c.y).atan2(q.x - c.x)
}

/// `a` brought into -pi..pi.
fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(t) - std::f32::consts::PI
}

fn segment_distance(q: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((q - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    q.distance(a + ab * t)
}

impl StudioApp {
    /// Show or hide the rotation rings (R, or a click on the R button).
    pub(super) fn toggle_rotate_rings(&mut self) {
        self.rings_on = !self.rings_on;
        self.ring_drag = None;
        if self.rings_on {
            self.notify("Drag a ring to turn the selection: red around x, green around y, blue around z. Shift turns in 15° steps. R hides the rings".into(), None);
        }
    }

    /// Draw the rotation rings and handle dragging them. Returns true when the pointer is
    /// on the rings, so nothing else in the document acts on it this frame.
    pub(super) fn rotate_rings(&mut self, ui: &egui::Ui, resp: &egui::Response, cam: &Camera, aspect: f64, rect: Rect) -> bool {
        let members = self.selected_all();
        if !self.rings_on || members.is_empty() {
            self.ring_drag = None;
            return false;
        }
        let to_screen = |(u, v): (f64, f64)| Pos2::new(rect.left() + ((u + 0.5) as f32) * rect.width(), rect.top() + ((0.5 - v) as f32) * rect.height());
        // the middle and size of the selection's box (kept still while a ring is dragged)
        let (centre, radius) = match &self.ring_drag {
            Some(d) => (d.centre, d.radius),
            None => {
                let world = World::new(&self.scene);
                match Self::units_box(&world, &members) {
                    Some(b) => ((b.min + b.max) * 0.5, ((b.max - b.min).length() * 0.5 * 1.1).max(0.5)),
                    None => (self.scene.objects[members[0]].transform.position, 2.0),
                }
            }
        };
        let Some(cs) = cam.project(centre, aspect).map(to_screen) else { return false };
        let rings: Vec<Vec<Option<Pos2>>> = (0..3)
            .map(|k| {
                let (u, v) = ring_plane(k);
                (0..=SEGMENTS)
                    .map(|s| {
                        let t = s as f64 / SEGMENTS as f64 * std::f64::consts::TAU;
                        cam.project(centre + (u * t.cos() + v * t.sin()) * radius, aspect).map(to_screen)
                    })
                    .collect()
            })
            .collect();
        let ring_at = |q: Pos2| -> Option<usize> {
            let mut best: Option<(f32, usize)> = None;
            for (k, pts) in rings.iter().enumerate() {
                for w in pts.windows(2) {
                    if let [Some(a), Some(b)] = w {
                        let d = segment_distance(q, *a, *b);
                        if d < 7.0 && best.is_none_or(|(bd, _)| d < bd) {
                            best = Some((d, k));
                        }
                    }
                }
            }
            best.map(|(_, k)| k)
        };
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let hot = self.ring_drag.as_ref().map(|d| d.axis).or_else(|| pointer.filter(|q| rect.contains(*q)).and_then(ring_at));

        // draw: the ring in use thick and bright, the others thinner
        let p = ui.painter_at(rect);
        for (k, pts) in rings.iter().enumerate() {
            let on = hot == Some(k);
            let col = if on { COLOURS[k] } else { COLOURS[k].gamma_multiply(0.75) };
            let stroke = Stroke::new(if on { 3.0 } else { 1.8 }, col);
            for w in pts.windows(2) {
                if let [Some(a), Some(b)] = w {
                    p.line_segment([*a, *b], stroke);
                }
            }
        }
        p.circle_filled(cs, 3.0, Color32::WHITE);

        // start a drag on a ring
        if resp.drag_started() {
            let press = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            if let Some((q, k)) = press.and_then(|q| ring_at(q).map(|k| (q, k))) {
                // which way a small turn round the axis goes on screen
                let (u, _) = ring_plane(k);
                let a0 = cam.project(centre + u * radius, aspect).map(to_screen);
                let a1 = cam.project(centre + turn_about(axis_vec(k), 5f64.to_radians()).mul_vec(u * radius), aspect).map(to_screen);
                let dd = match (a0, a1) {
                    (Some(a0), Some(a1)) => wrap(angle(cs, a1) - angle(cs, a0)),
                    _ => 0.0,
                };
                self.ring_drag = Some(RingDrag {
                    axis: k,
                    centre,
                    radius,
                    start: members.iter().map(|&i| (i, self.scene.objects[i].transform.clone())).collect(),
                    press: q,
                    last_angle: angle(cs, q),
                    turned: 0.0,
                    sign: if dd < 0.0 { -1.0 } else { 1.0 },
                    edge_on: dd.abs() < 1f32.to_radians(),
                });
            }
        }
        let Some(mut d) = self.ring_drag.take() else {
            if hot.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                let k = hot.unwrap_or(0);
                self.hint_next = Some(format!("Drag the {} ring to turn around {} (Shift: 15° steps)", ["red", "green", "blue"][k], ["x", "y", "z"][k]));
                // a click on a ring must not pick what lies behind it
                return resp.clicked() || ui.input(|i| i.pointer.primary_down());
            }
            return false;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if resp.dragged() {
            if let Some(q) = resp.interact_pointer_pos() {
                let a = angle(cs, q);
                d.turned += wrap(a - d.last_angle);
                d.last_angle = a;
                let mut degrees = if d.edge_on { (q.x - d.press.x) as f64 * 0.5 } else { (d.turned as f64).to_degrees() * d.sign };
                if ui.input(|i| i.modifiers.shift) {
                    degrees = (degrees / 15.0).round() * 15.0;
                }
                for (i, t) in &d.start {
                    if let Some(o) = self.scene.objects.get_mut(*i) {
                        o.transform = t.clone();
                    }
                }
                let moving: Vec<usize> = d.start.iter().map(|(i, _)| *i).filter(|i| *i < self.scene.objects.len()).collect();
                turn_members(&mut self.scene, &moving, turn_about(axis_vec(d.axis), degrees.to_radians()), d.centre);
                self.status = format!("Turn around {}: {degrees:.0}°", ["x", "y", "z"][d.axis]);
                self.changed();
            }
        }
        if !(resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down())) {
            self.ring_drag = Some(d);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_keeps_angles_in_half_turns() {
        assert!((wrap(3.5) - (3.5 - std::f32::consts::TAU)).abs() < 1e-5);
        assert!((wrap(-3.5) - (-3.5 + std::f32::consts::TAU)).abs() < 1e-5);
        assert!((wrap(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn rings_lie_square_to_their_axis() {
        for k in 0..3 {
            let (u, v) = ring_plane(k);
            assert!(u.dot(axis_vec(k)).abs() < 1e-12 && v.dot(axis_vec(k)).abs() < 1e-12);
            assert!((u.cross(v) - axis_vec(k)).length() < 1e-12, "u x v points along the axis");
        }
    }
}
