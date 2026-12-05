//! Start-up states for the tutorials' screenshots: `--screenshot out.png --open tut-...`
//! loads a tutorial scene at a step and opens what the picture shows. See tutorial_scenes.rs.

use super::{ImageMode, Palette, StudioApp, ViewKind};
use eframe::egui;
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
            "tut5-landscape" => {
                self.tut_scene(tut::landscape(), "Landscape");
                self.tut_select(&["Island"]);
                self.open_lab_landscape();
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

            // 9. the timeline in its own window
            "tut9-strip" => {
                self.tut_scene(tut::looks(), "Looks");
                self.tut_select(&["Neon ring"]);
                self.anim.shown = true;
                self.set_time(1.0);
            }
            "tut9-window" | "tut9-zoom" | "tut9-picked" | "tut9-curves" => {
                use super::timeline_rows::{Owner, Part, Row};
                use super::timeline_view::{Labels, Mode};
                self.tut_scene(tut::looks(), "Looks");
                self.tut_select(&["Neon ring"]);
                self.anim.shown = true;
                self.anim.detached = true;
                // where the window shows in the tutorial pictures (inside the main one)
                self.anim.win.place(egui::Pos2::new(20.0, 400.0), egui::Vec2::new(1240.0, 340.0));
                self.set_time(1.0);
                let ring = self.scene.objects.iter().position(|o| o.name == "Neon ring").map_or(Owner::Camera, Owner::Object);
                let owners = self.scene.animated_owners();
                let v = &mut self.anim.win.view;
                match name {
                    "tut9-window" => v.for_tutorial(Mode::Dope, &owners, None, Labels::Seconds),
                    "tut9-zoom" => {
                        v.for_tutorial(Mode::Dope, &[ring], Some((0.6, 2.6)), Labels::Frames);
                        self.anim.range = Some((1.0, 3.0));
                    }
                    "tut9-picked" => {
                        v.for_tutorial(Mode::Dope, &owners, None, Labels::Seconds);
                        let keys: Vec<(Row, f64)> = self.scene.leaves(Row::new(ring, Part::All)).into_iter().flat_map(|l| self.scene.row_keys(l).into_iter().filter(|k| k.0 > 0.5).map(move |k| (l, k.0))).collect();
                        let n = keys.len();
                        self.anim.win.view.tutorial_pick(keys, Some(Row::new(ring, Part::All)), &format!("{n} keys copied"));
                    }
                    _ => {
                        // the chrome sphere's height as a curve (its other numbers unticked):
                        // the bob up and down shows as a wave; a key on it picked
                        let sphere = self.scene.objects.iter().position(|o| o.name == "Chrome sphere").map_or(ring, Owner::Object);
                        self.tut_select(&["Chrome sphere"]);
                        let place = Row::new(sphere, Part::Place);
                        self.anim.win.view.for_tutorial(Mode::Curves, &[sphere], None, Labels::Seconds);
                        let pick = self.scene.row_keys(place).get(3).map(|k| (place, k.0, 1));
                        self.anim.win.view.tutorial_curves(pick.into_iter().collect(), (0..9).filter(|ch| *ch != 1).map(|ch| (place, ch)).collect());
                    }
                }
            }

            // 10. advanced landscape generation
            "tut10-terrain" => {
                self.tut_scene(tut::alpine(Some("Alpine landscape")), "Alpine");
                self.tut_select(&["Massif"]);
                self.open_lab_terrain();
                self.terrain_style = crate::engine::terrain::TerrainStyle::Alpine;
                self.terrain_show = Some(crate::engine::terrain_maps::Map::Flow);
            }
            "tut10-landscape" => {
                self.tut_scene(tut::alpine(Some("Alpine landscape")), "Alpine");
                self.tut_select(&["Massif"]);
                self.open_lab_landscape();
                self.landscape_layer = 1;
            }

            // 11. rocks, grass and painted scatter
            "tut11-rock" | "tut11-grass" => {
                let mut s = tut::meadow();
                for o in &mut s.objects {
                    o.hidden = false;
                }
                self.tut_scene(s, "Meadow");
                if name == "tut11-rock" {
                    self.tut_select(&["Boulder"]);
                    self.open_lab_rock();
                } else {
                    self.tut_select(&["Wildflowers"]);
                    self.open_lab_grass();
                }
            }
            "tut11-paint" => {
                self.tut_scene(tut::meadow(), "Meadow");
                // the wildflowers' layer: the second of the three scattered at the end
                let k = self.scene.objects.len() - 2;
                self.selected = Some(k);
                self.selection = vec![k];
                self.scatter_sources = vec![k];
                self.lab_scatter = true;
                self.scatter_brush = 1;
            }

            // 12. advanced skies
            "tut12-sun" => {
                self.tut_scene(tut::sun_over_range(crate::engine::sky::SunStyle::Gradient), "Sunset");
                self.lab_sky = true;
            }
            "tut12-cloudsea" => {
                self.tut_scene(tut::sea_of_clouds(), "Above the clouds");
                self.lab_sky = true;
            }

            // 13. advanced rendering options
            "tut13-options" => {
                self.tut_scene(tut::path_spheres(), "Spheres");
                (self.gi_path, self.denoise, self.progressive) = (true, true, true);
                self.lab_render_settings = true;
            }
            _ => return false,
        }
        true
    }
}
