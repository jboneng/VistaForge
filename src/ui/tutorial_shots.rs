//! Start-up states for the tutorials' screenshots: `--screenshot out.png --open tut-...`
//! loads a tutorial scene at a step and opens what the picture shows. See tutorial_scenes.rs.

use super::{ImageMode, Palette, StudioApp, ViewKind};
use crate::engine::scene::Scene;
use crate::tutorial_scenes as tut;

impl StudioApp {
    fn tut_scene(&mut self, s: Scene, name: &str) {
        self.replace_scene(s, None, name.into());
        self.scene_modified = false;
    }

    fn tut_select(&mut self, names: &[&str]) {
        let found: Vec<usize> = names.iter().filter_map(|n| self.scene.objects.iter().position(|o| o.name == *n)).collect();
        self.selected = found.last().copied();
        self.selection = found;
    }

    fn tut_render(&mut self) {
        self.image_mode = ImageMode::Render;
        self.start_render(false);
    }

    /// Set up the screenshot `name`; false when it is not a tutorial state.
    pub(super) fn tutorial_state(&mut self, name: &str) -> bool {
        // the pictures show Vista Forge as a new user sees it: no Bryce library of anyone's
        // own, no personal folders
        self.lib_index = None;
        self.anim.folder = Some(std::path::PathBuf::from(r"C:\Users\you\Pictures\Vista Forge Animations"));
        match name {
            // 1. the interface
            "tut1-studio" => {}
            "tut1-selected" => self.tut_select(&["Chrome sphere"]),
            "tut1-edit" => {
                self.palette = Palette::Edit;
                self.tut_select(&["Chrome sphere"]);
            }
            "tut1-skyfog" => self.palette = Palette::SkyFog,
            "tut1-top" => {
                self.view = ViewKind::Top;
                self.tut_select(&["Chrome sphere"]);
            }
            "tut1-rendered" => self.tut_render(),

            // 2. your first render
            "tut2-new" => self.tut_scene(tut::first_render(1), "First render"),
            "tut2-shapes" => {
                self.tut_scene(tut::first_render(2), "First render");
                self.tut_select(&["Ball"]);
            }
            "tut2-boolean" => {
                self.tut_scene(tut::first_render(3), "First render");
                self.tut_select(&["Plinth"]);
                self.image_mode = ImageMode::Both;
                self.start_render(false);
            }
            "tut2-material" => {
                self.tut_scene(tut::first_render(4), "First render");
                self.tut_select(&["Ball"]);
                self.open_lab_material();
            }
            "tut2-import" => {
                self.tut_scene(tut::first_render(5), "First render");
                self.tut_select(&["Retro TV"]);
            }
            "tut2-align" => {
                self.tut_scene(tut::first_render(5), "First render");
                self.tut_select(&["Plinth", "Retro TV"]);
                self.tools.window = Some(super::align::Window::Align);
            }
            "tut2-rings" => {
                self.tut_scene(tut::first_render(5), "First render");
                self.tut_select(&["Retro TV"]);
                self.rings_on = true;
            }
            "tut2-light" => {
                self.tut_scene(tut::first_render(6), "First render");
                self.tut_select(&["Spotlight"]);
                self.open_lab_attributes();
            }
            "tut2-camera" => {
                self.tut_scene(tut::first_render(6), "First render");
                self.open_camera_settings();
            }
            "tut2-render" => {
                self.tut_scene(tut::first_render(6), "First render");
                self.tut_render();
            }

            // 3. basic animation
            "tut3-timeline" => {
                self.tut_scene(tut::animation(), "Animation");
                self.tut_select(&["Ball"]);
                self.anim.shown = true;
                self.set_time(1.25);
            }
            "tut3-pathlab" => {
                self.tut_scene(tut::animation(), "Animation");
                self.tut_select(&["Ball"]);
                self.anim.lab.path = 0;
                self.open_path_lab();
            }
            "tut3-director" => {
                self.tut_scene(tut::animation(), "Animation");
                self.tut_select(&["Ball"]);
                self.view = ViewKind::Director;
                self.director.position = crate::engine::math::v3(-34.0, 30.0, -40.0);
                self.director.look_at(crate::engine::math::v3(-6.0, 4.0, -6.0));
                self.anim.lab.picked = true;
            }
            "tut3-render-window" => {
                self.tut_scene(tut::animation(), "Animation");
                self.anim.window = true;
            }

            // 4. animating looks, loops, evolving patterns, moving pictures
            "tut4-diamonds" => {
                self.tut_scene(tut::looks(), "Looks");
                self.tut_select(&["Neon ring"]);
                self.set_time(1.0);
                self.open_lab_material();
            }
            "tut4-rows" => {
                self.tut_scene(tut::looks(), "Looks");
                self.tut_select(&["Neon ring", "Neon grid"]);
                self.anim.expanded = true;
                self.set_time(1.0);
            }
            "tut4-loop" => {
                self.tut_scene(tut::looks(), "Looks");
                self.tut_select(&["Chrome sphere"]);
                self.open_make_loop();
            }
            "tut4-evolve" => {
                // a churning marble texture (a smoke volume's Evolve is the same panel)
                let mut s = tut::material_samples();
                if let Some(o) = s.objects.iter_mut().find(|o| o.name == "Marble") {
                    if let Some(t) = &mut o.material.texture {
                        t.evolve.churn = 0.5;
                    }
                }
                self.tut_scene(s, "Materials");
                self.tut_select(&["Marble"]);
                self.open_lab_material();
            }
            "tut4-sky" => {
                self.tut_scene(tut::looks(), "Looks");
                self.anim.expanded = true;
                self.set_time(2.0);
                self.lab_sky = true;
            }
            "tut4-clip" => {
                self.tut_scene(tut::looks(), "Looks");
                self.tut_select(&["Screen"]);
                self.open_lab_material();
            }
            "tut4-render" => {
                self.tut_scene(tut::looks(), "Looks");
                self.set_time(1.0);
                self.tut_render();
            }

            // 5. landscapes
            "tut5-terrain" => {
                self.tut_scene(tut::landscape(), "Landscape");
                self.tut_select(&["Island"]);
                self.open_lab_terrain();
            }
            "tut5-water" => {
                self.tut_scene(tut::landscape(), "Landscape");
                self.tut_select(&["Lake"]);
                self.open_lab_water();
            }
            "tut5-scatter" => {
                self.tut_scene(tut::landscape(), "Landscape");
                self.tut_select(&["Pine"]);
                self.open_lab_scatter();
            }
            "tut5-sky" => {
                self.tut_scene(tut::landscape(), "Landscape");
                self.lab_sky = true;
            }
            "tut5-wire" => self.tut_scene(tut::landscape(), "Landscape"),

            // 6. materials in depth
            "tut6-composer" => {
                self.tut_scene(tut::material_samples(), "Materials");
                self.tut_select(&["Marble"]);
                self.open_lab_material();
            }
            "tut6-glass" => {
                self.tut_scene(tut::material_samples(), "Materials");
                self.tut_select(&["Crystal"]);
                self.open_lab_material();
            }
            "tut6-volume" => {
                self.tut_scene(tut::material_samples(), "Materials");
                self.tut_select(&["Fire"]);
                self.open_lab_material();
            }

            // 7. rendering quality
            "tut7-docsetup" => self.lab_docsetup = true,

            // 8. Bryce scenes and presets: the library as it is before anything is imported
            "tut8-library" => {
                self.lib_index = None;
                self.lab_library = true;
            }
            _ => return false,
        }
        true
    }
}
