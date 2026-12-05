//! Vista Forge: a ray-traced landscape studio.
//!
//! `--screenshot <file.png>` starts normally without taking focus, draws about
//! 120 frames, saves the window's picture and exits.
//! `--render <file.png> [WxH]` renders the default scene headless and saves it.

// release builds on Windows open no console window behind the studio
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod bench_scenes;
mod engine;
mod library;
mod object_file;
mod icon_scene;
mod readme_shots;
mod tutorial_scenes;
mod ui;
mod wallpaper;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<String> = None;
    let mut open: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" if i + 1 < args.len() => {
                screenshot = Some(args[i + 1].clone());
                i += 1;
            }
            "--open" if i + 1 < args.len() => {
                open = Some(args[i + 1].clone());
                i += 1;
            }
            "--bench" => {
                bench(&args[i + 1..]);
                return Ok(());
            }
            "--import-library" if i + 1 < args.len() => {
                let p = library::spawn_import(std::path::PathBuf::from(&args[i + 1]));
                let mut last = String::new();
                loop {
                    let s = p.lock().unwrap().clone();
                    if s.stage != last {
                        println!("{} ({}/{})", s.stage, s.done, s.total);
                        last = s.stage.clone();
                    }
                    if s.finished {
                        match (s.index, s.error) {
                            (Some(ix), _) => {
                                let count = |k| ix.assets.iter().filter(|a| a.kind == k).count();
                                println!(
                                    "library at {}: {} objects, {} materials, {} skies, {} textures, {} scenes, {} originals",
                                    library::library_dir().display(),
                                    count(library::AssetKind::Object),
                                    count(library::AssetKind::Material),
                                    count(library::AssetKind::Sky),
                                    count(library::AssetKind::Texture),
                                    count(library::AssetKind::Scene),
                                    ix.originals.len()
                                );
                                for n in ix.notes {
                                    println!("note: {n}");
                                }
                            }
                            (_, Some(e)) => println!("error: {e}"),
                            _ => {}
                        }
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                return Ok(());
            }
            "--save-scene" if i + 1 < args.len() => {
                let p = std::path::Path::new(&args[i + 1]);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let doc = engine::scene_file::Document::default();
                match engine::scene_file::save(p, &engine::presets::default_scene(), &doc) {
                    Ok(()) => println!("saved {}", p.display()),
                    Err(e) => println!("error: {e}"),
                }
                match engine::scene_file::load(p) {
                    Ok((s, _)) => println!("reloaded {} objects", s.objects.len()),
                    Err(e) => println!("reload error: {e}"),
                }
                return Ok(());
            }
            "--icon" if i + 1 < args.len() => {
                // --icon DIR [size] [samples]: render the program's icon and write its files
                let size: u32 = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(1024);
                let samples: u32 = args.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(4);
                if let Err(e) = icon_scene::write_icons(std::path::Path::new(&args[i + 1]), size, samples) {
                    println!("error: {e}");
                }
                return Ok(());
            }
            "--import-moving" if i + 1 < args.len() => {
                let mut files = Vec::new();
                fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
                    let Ok(rd) = std::fs::read_dir(dir) else { return };
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            walk(&p, out);
                        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("br3")) {
                            out.push(p);
                        }
                    }
                }
                walk(std::path::Path::new(&args[i + 1]), &mut files);
                let mut tally: std::collections::BTreeMap<String, (usize, usize, String)> = Default::default();
                for f in files {
                    for (name, n) in engine::bryce_file::moving_track_types(&f).unwrap_or_default() {
                        let e = tally.entry(name).or_insert((0, 0, f.file_name().unwrap().to_string_lossy().into_owned()));
                        e.0 += 1;
                        e.1 += n;
                    }
                }
                for (name, (files, tracks, first)) in tally {
                    println!("{files:>4} files {tracks:>5} tracks  {name}   [{first}]");
                }
                return Ok(());
            }
            "--import-anim" if i + 3 < args.len() => {
                // --import-anim FILE OUTDIR N : N pictures spread evenly over the imported animation
                let p = std::path::Path::new(&args[i + 1]);
                let n: u32 = args[i + 3].parse().unwrap_or(4).max(2);
                let _ = std::fs::create_dir_all(&args[i + 2]);
                match engine::bryce_file::import_scene(p) {
                    Ok((scene, _)) => {
                        let moving = scene.objects.iter().filter(|o| !o.keys.is_empty()).count();
                        println!("{} objects, {moving} with keys, camera keys {}, length {:.2} s", scene.objects.len(), scene.animation.camera.len(), scene.animation.length);
                        let (dw, dh) = engine::bryce_file::document_size(p).unwrap_or((320, 240));
                        let w = 320;
                        let h = (w * dh / dw.max(1)).max(16);
                        for k in 0..n {
                            let t = scene.animation.length * k as f64 / (n - 1) as f64;
                            let s = engine::animation::scene_at(&scene, t);
                            let fb = engine::render::Framebuffer::new(w, h);
                            engine::render::render(&s, engine::render::RenderSettings { width: w, height: h, ..Default::default() }, &fb);
                            let out = format!("{}/{k:02}.png", args[i + 2]);
                            let _ = image::save_buffer(&out, &fb.to_rgba8(), w, h, image::ColorType::Rgba8);
                        }
                    }
                    Err(e) => println!("import failed: {e}"),
                }
                return Ok(());
            }
            "--import-track-check" if i + 1 < args.len() => {
                let mut files = Vec::new();
                fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
                    if dir.is_file() {
                        out.push(dir.to_path_buf());
                        return;
                    }
                    let Ok(rd) = std::fs::read_dir(dir) else { return };
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            walk(&p, out);
                        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("br3")) {
                            out.push(p);
                        }
                    }
                }
                walk(std::path::Path::new(&args[i + 1]), &mut files);
                let (mut n, mut worst, mut sheared) = (0, [0.0f64; 4], 0);
                for f in files {
                    if let Ok((k, w, s)) = engine::bryce_file::check_tracks(&f) {
                        n += k;
                        sheared += s;
                        for m in 0..4 {
                            worst[m] += w[m];
                            if false {
                                worst[m] = w[m];
                                if m == 3 && w[m] > 1e-3 {
                                    println!("{}: {:?}", f.display(), w);
                                }
                            }
                        }
                    }
                }
                println!("{n} objects, {sheared} with shear; worst error per shear rule {worst:.6?}");
                return Ok(());
            }
            "--import-tracks" if i + 2 < args.len() => {
                match engine::bryce_file::describe_tracks(std::path::Path::new(&args[i + 1]), &args[i + 2]) {
                    Ok(s) => println!("{s}"),
                    Err(e) => println!("error: {e}"),
                }
                return Ok(());
            }
            "--import-materials" if i + 1 < args.len() => {
                match engine::bryce_file::describe_materials(std::path::Path::new(&args[i + 1])) {
                    Ok(s) => println!("{s}"),
                    Err(e) => println!("error: {e}"),
                }
                return Ok(());
            }
            "--sky-test" if i + 2 < args.len() => {
                sky_test(&args[i + 1], &args[i + 2]);
                return Ok(());
            }
            "--import-pictures" if i + 3 < args.len() => {
                let _ = std::fs::create_dir_all(&args[i + 3]);
                match engine::bryce_file::pictures(std::path::Path::new(&args[i + 1]), &args[i + 2]) {
                    Ok(v) => {
                        for (k, (name, p)) in v.iter().enumerate() {
                            let out = format!("{}/{k:03}.png", args[i + 3]);
                            let _ = image::DynamicImage::ImageRgba8(p.clone()).to_rgb8().save(&out);
                            println!("{out} {}x{} {name}", p.width(), p.height());
                        }
                    }
                    Err(e) => println!("error: {e}"),
                }
                return Ok(());
            }
            "--import-entries" if i + 1 < args.len() => {
                match engine::bryce_file::entries(std::path::Path::new(&args[i + 1])) {
                    Ok(v) => {
                        for (k, size, owner, head) in v {
                            let hex: String = head.iter().map(|b| format!("{b:02x}")).collect();
                            let txt: String = head.iter().map(|&b| if (32..127).contains(&b) { b as char } else { '.' }).collect();
                            println!("{k:>5} {size:>9} {owner:<40} {hex} {txt}");
                        }
                    }
                    Err(e) => println!("error: {e}"),
                }
                return Ok(());
            }
            "--import-table" if i + 3 < args.len() => {
                import_table(std::path::Path::new(&args[i + 1]), &args[i + 2], &args[i + 3..]);
                return Ok(());
            }
            "--import-dump" if i + 3 < args.len() => {
                import_dump(&args[i + 1], &args[i + 2], &args[i + 3]);
                return Ok(());
            }
            "--import-mat-check" if i + 1 < args.len() => {
                // --import-mat-check FILE... : do the material records hold one of their keys?
                let mut total: Vec<(String, usize, usize)> = Vec::new();
                for f in &args[i + 1..] {
                    for (tn, yes, no) in engine::bryce_file::material_channel_check(std::path::Path::new(f)).unwrap_or_default() {
                        match total.iter_mut().find(|e| e.0 == tn) {
                            Some(e) => {
                                e.1 += yes;
                                e.2 += no;
                            }
                            None => total.push((tn, yes, no)),
                        }
                    }
                }
                for (tn, yes, no) in total {
                    println!("{tn:16} {yes:5} match {no:5} don't");
                }
                return Ok(());
            }
            "--import-mat-moving" if i + 1 < args.len() => {
                // --import-mat-moving FILE... : the material settings that change over time
                for f in &args[i + 1..] {
                    if let Ok(v) = engine::bryce_file::material_tracks_moving(std::path::Path::new(f)) {
                        for (tn, n, lo, hi) in v {
                            println!("{f}\t{tn}\t{n} materials\t{lo:.3}..{hi:.3}");
                        }
                    }
                }
                return Ok(());
            }
            "--import-rec-tracks" if i + 3 < args.len() => {
                // --import-rec-tracks FILE RECORD-TYPE TRACK-PREFIX : a record type's tracks
                match engine::bryce_file::describe_record_tracks(std::path::Path::new(&args[i + 1]), &args[i + 2], &args[i + 3]) {
                    Ok(s) => println!("{s}"),
                    Err(e) => println!("{e}"),
                }
                return Ok(());
            }
            "--import-sky-tracks" if i + 1 < args.len() => {
                // --import-sky-tracks FILE... : the sky record's tracks and where their values sit
                for f in &args[i + 1..] {
                    match engine::bryce_file::describe_sky_tracks(std::path::Path::new(f)) {
                        Ok(s) => println!("== {f}\n{s}"),
                        Err(e) => println!("== {f}: {e}"),
                    }
                }
                return Ok(());
            }
            "--import-fields" if i + 2 < args.len() => {
                let n = |k: usize, d: usize| args.get(i + k).and_then(|s| usize::from_str_radix(s.trim_start_matches("0x"), 16).ok()).unwrap_or(d);
                import_fields(std::path::Path::new(&args[i + 1]), &args[i + 2], n(3, 0x100), n(4, 0x400));
                return Ok(());
            }
            "--import-survey" if i + 1 < args.len() => {
                import_survey(std::path::Path::new(&args[i + 1]));
                return Ok(());
            }
            "--import-test" if i + 1 < args.len() => {
                let p = std::path::Path::new(&args[i + 1]);
                println!("{}", engine::bryce_file::describe(p));
                match engine::bryce_file::import_scene(p) {
                    Ok((scene, notes)) => {
                        println!("imported {} objects", scene.objects.len());
                        if let Ok(name) = std::env::var("VF_SHOW_MATERIAL") {
                            for o in scene.objects.iter().filter(|o| o.name == name) {
                                println!("{:#?}", o.material);
                            }
                        }
                        for o in scene.objects.iter().filter(|o| !o.tracks.is_empty()) {
                            let t: Vec<String> = o.tracks.iter().map(|t| format!("{} ({} keys)", t.prop.label(), t.keys.len())).collect();
                            println!("tracks: {}: {}", o.name, t.join(", "));
                        }
                        for n in notes {
                            println!("note: {n}");
                        }
                        if let Some(out) = args.get(i + 2) {
                            let (dw, dh) = engine::bryce_file::document_size(p).unwrap_or((480, 300));
                            let w = 480;
                            let h = (w * dh / dw.max(1)).max(16);
                            let fb = engine::render::Framebuffer::new(w, h);
                            engine::render::render(&scene, engine::render::RenderSettings { width: w, height: h, ..Default::default() }, &fb);
                            let _ = image::save_buffer(out, &fb.to_rgba8(), w, h, image::ColorType::Rgba8);
                            println!("rendered {out}");
                        }
                    }
                    Err(e) => println!("import failed: {e}"),
                }
                return Ok(());
            }
            "--obj-test" if i + 2 < args.len() => {
                obj_test(&args[i + 1], &args[i + 2], args.get(i + 3).map(|s| s.as_str()), args.get(i + 4).map(|s| s.as_str()));
                return Ok(());
            }
            "--view-test" if i + 3 < args.len() => {
                // --view-test x,y,z tx,ty,tz out.png : render the opening scene from another camera
                let p = |t: &str| -> engine::math::Vec3 {
                    let v: Vec<f64> = t.split(",").filter_map(|x| x.parse().ok()).collect();
                    engine::math::v3(v[0], v[1], v[2])
                };
                let mut scene = engine::presets::default_scene();
                scene.camera.position = p(&args[i + 1]);
                scene.camera.look_at(p(&args[i + 2]));
                save_render(&scene, &args[i + 3], 800, 600);
                return Ok(());
            }
            "--maps-test" if i + 1 < args.len() => {
                maps_test(&args[i + 1]);
                return Ok(());
            }
            "--material-test" if i + 2 < args.len() => {
                material_test(&args[i + 1], &args[i + 2]);
                return Ok(());
            }
            "--render" if i + 1 < args.len() => {
                let size = args.get(i + 2).cloned().unwrap_or_else(|| "640x400".into());
                headless_render(&args[i + 1], &size);
                return Ok(());
            }
            _ => {}
        }
        i += 1;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Vista Forge")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([900.0, 600.0]);
    // the program's icon, rendered by its own engine (see icon_scene.rs)
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/vista-forge-256.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    if screenshot.is_none() {
        // the studio fills the screen, like the program it remembers
        viewport = viewport.with_maximized(true);
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        run_and_return: false,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        "Vista Forge",
        options,
        Box::new(move |cc| Ok(Box::new(ui::StudioApp::new(cc, screenshot, open)))),
    )
}

/// `--bench [scene.vfscene ...] [--bench-out DIR] [--bench-ref DIR] [--bench-only TEXT]
/// [--bench-quick]`: render the bench's cases (see bench_scenes.rs) and any scene files,
/// printing the time and ray count of each. `--bench-out` saves the pictures (a PNG to look
/// at, and the exact pixels with their object ids); `--bench-ref` compares with pictures saved
/// earlier, pixel by pixel, and the program ends with an error when any differ.
/// `--progressive` renders every case in passes (`--adaptive`: with adaptive sampling too).
/// `--gi path` renders every case path traced (`--samples N` samples per pixel, 64 if not given;
/// `--bounces N` the most surfaces a path meets, 8 if not given).
/// `--denoise` denoises every picture (strength 0.5).
/// `--bench-only` keeps the cases whose name contains the text; `--bench-quick` leaves the
/// slow ones out; `--bench-repeat N` renders each case N times (the fastest counts).
/// Development aid for speed work: a change must not alter a single pixel.
fn bench(args: &[String]) {
    use engine::render::{Framebuffer, RenderSettings, Sampling};
    use std::sync::atomic::Ordering;
    let mut files = Vec::new();
    let (mut out, mut reference, mut only, mut quick, mut repeat) = (None, None, None, false, None);
    let (mut progressive, mut adaptive) = (false, false);
    let mut path: Option<engine::render::PathSettings> = None;
    let mut denoise = 0.0;
    let mut k = 0;
    while k < args.len() {
        match args[k].as_str() {
            "--bench-out" if k + 1 < args.len() => {
                out = Some(std::path::PathBuf::from(&args[k + 1]));
                k += 1;
            }
            "--bench-ref" if k + 1 < args.len() => {
                reference = Some(std::path::PathBuf::from(&args[k + 1]));
                k += 1;
            }
            "--bench-only" if k + 1 < args.len() => {
                only = Some(args[k + 1].clone());
                k += 1;
            }
            "--bench-quick" => quick = true,
            "--progressive" => progressive = true,
            "--adaptive" => adaptive = true,
            "--denoise" => denoise = 0.5,
            "--gi" if k + 1 < args.len() => {
                if args[k + 1] == "path" {
                    path = Some(path.unwrap_or_default());
                }
                k += 1;
            }
            "--bounces" if k + 1 < args.len() => {
                let n = args[k + 1].parse::<u32>().unwrap_or(8);
                path = Some(engine::render::PathSettings { bounces: n, ..path.unwrap_or_default() });
                k += 1;
            }
            "--samples" if k + 1 < args.len() => {
                let n = args[k + 1].parse::<u32>().unwrap_or(64);
                path = Some(engine::render::PathSettings { samples: n, ..path.unwrap_or_default() });
                k += 1;
            }
            "--bench-repeat" if k + 1 < args.len() => {
                repeat = args[k + 1].parse::<u32>().ok();
                k += 1;
            }
            f => files.push(f.to_string()),
        }
        k += 1;
    }
    let mut cases: Vec<(String, bench_scenes::Case)> = bench_scenes::cases().into_iter().map(|c| (c.name.to_string(), c)).collect();
    for f in &files {
        let path = std::path::Path::new(f);
        match engine::scene_file::load(path) {
            Ok((scene, _)) => {
                let name = path.file_stem().map(|s| s.to_string_lossy().replace(' ', "-")).unwrap_or_default();
                let settings = RenderSettings { sampling: Sampling::One, antialias: true, soft_shadows: 0, caustics: 0, gi: 0, ..Default::default() };
                cases.push((name, bench_scenes::Case { name: "", scene, size: (640, 400), settings, blur: None, slow: false }));
            }
            Err(e) => println!("{f}: {e}"),
        }
    }
    cases.retain(|(name, c)| only.as_ref().is_none_or(|o| name.contains(o.as_str())) && !(quick && c.slow));
    if let Some(o) = &out {
        let _ = std::fs::create_dir_all(o);
    }
    let (mut total, mut changed, mut missing) = (0.0, 0usize, 0usize);
    for (name, case) in &cases {
        let (w, h) = case.size;
        let settings = RenderSettings { width: w, height: h, progressive: progressive || adaptive || case.settings.progressive, adaptive: adaptive || case.settings.adaptive, path: path.or(case.settings.path), denoise: if denoise > 0.0 { denoise } else { case.settings.denoise }, ..case.settings };
        // the quick cases three times, keeping the fastest: the first run also pays one-off
        // costs (loading pictures), and other programs can slow any single run down
        let mut secs = f64::INFINITY;
        let mut fb = Framebuffer::new(w, h);
        for _ in 0..repeat.unwrap_or(if case.slow { 1 } else { 3 }) {
            let run = Framebuffer::new(w, h);
            let t = std::time::Instant::now();
            match case.blur {
                Some((shutter, moments)) => {
                    let s = &case.scene;
                    engine::animation::render_blurred(&|t| engine::animation::scene_at(s, t), 1.0, shutter, moments, settings, &run);
                }
                None => engine::render::render(&case.scene, settings, &run),
            }
            secs = secs.min(t.elapsed().as_secs_f64());
            fb = run;
        }
        total += secs;
        let rays = fb.rays.load(Ordering::Relaxed);
        // the exact pixels, object ids included: what a speed change must leave alone
        let exact: Vec<u8> = fb.pixels.iter().flat_map(|p| p.load(Ordering::Relaxed).to_le_bytes()).collect();
        // what a render does before its first ray (and an animation before every frame's): a
        // fresh copy of the scene, as each frame gets, made ready to trace
        let copy = case.scene.clone();
        let t = std::time::Instant::now();
        drop(engine::geometry::World::new(&copy));
        let setup = t.elapsed().as_secs_f64() * 1000.0;
        let mut line = format!("{name:<16} {w:>4}x{h:<4} {secs:>8.3} s {rays:>10} rays  {:>7.2} Mrays/s  setup {setup:>7.2} ms", rays as f64 / secs / 1e6);
        if let Some(r) = &reference {
            match std::fs::read(r.join(format!("{name}.px"))) {
                Ok(old) if old.len() == exact.len() => {
                    let (mut differ, mut ids, mut worst) = (0usize, 0usize, 0u8);
                    for (a, b) in exact.chunks(4).zip(old.chunks(4)) {
                        // little-endian 0xIIRRGGBB: the id is the last byte
                        let d = a[..3].iter().zip(&b[..3]).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
                        if d > 0 {
                            differ += 1;
                            worst = worst.max(d);
                        }
                        if a[3] != b[3] {
                            ids += 1;
                        }
                    }
                    if differ + ids == 0 {
                        line += "  | same";
                    } else {
                        changed += 1;
                        line += &format!("  | CHANGED: {differ} pixels differ, by at most {worst}/255; {ids} object ids differ");
                    }
                }
                Ok(_) => {
                    changed += 1;
                    line += "  | CHANGED: the reference has another size";
                }
                Err(_) => {
                    missing += 1;
                    line += "  | no reference";
                }
            }
        }
        if let Some(o) = &out {
            let _ = image::save_buffer(o.join(format!("{name}.png")), &fb.to_rgba8(), w, h, image::ColorType::Rgba8);
            let _ = std::fs::write(o.join(format!("{name}.px")), &exact);
        }
        println!("{line}");
    }
    println!("total                      {total:>8.3} s");
    if reference.is_some() {
        println!("{} of {} pictures changed, {missing} without a reference", changed, cases.len());
        if changed > 0 {
            std::process::exit(1);
        }
    }
}

/// Render one preset material on a sphere, cube and cylinder over a floor (development aid).
fn material_test(name: &str, path: &str) {
    use engine::math::v3;
    use engine::scene::{Object, Shape};
    let mut scene = engine::presets::default_scene();
    let m = engine::presets::material(name);
    if name == "boolean" {
        use engine::scene::Boolean;
        let mut cube = Object::new("Cube", Shape::Cube).at(v3(0.0, 3.0, 0.0)).scaled(engine::math::Vec3::splat(6.0)).with_material(engine::presets::material("Gold"));
        cube.boolean = Boolean::Positive;
        cube.group = 1;
        let mut hole = Object::new("Hole", Shape::Sphere).at(v3(-1.5, 4.5, -1.5)).scaled(engine::math::Vec3::splat(6.5));
        hole.boolean = Boolean::Negative;
        hole.group = 1;
        let mut a = Object::new("Lens A", Shape::Sphere).at(v3(7.0, 3.0, 0.0)).scaled(engine::math::Vec3::splat(6.0)).with_material(engine::presets::material("Shiny plastic"));
        a.boolean = Boolean::Intersect;
        a.group = 2;
        let mut b = Object::new("Lens B", Shape::Cylinder).at(v3(8.5, 3.0, 0.0)).scaled(v3(5.0, 8.0, 5.0)).with_material(engine::presets::material("Shiny plastic"));
        b.boolean = Boolean::Intersect;
        b.group = 2;
        scene.objects = vec![
            Object::new("Floor", Shape::Plane).with_material(engine::presets::material("Plain white")),
            cube,
            hole,
            a,
            b,
            Object::new("Torus", Shape::Torus { minor: 0.3 }).at(v3(-8.0, 1.0, 0.0)).scaled(engine::math::Vec3::splat(5.0)).with_material(engine::presets::material("Polished wood")),
        ];
    } else {
    scene.objects = vec![
        Object::new("Floor", Shape::Plane).with_material(engine::presets::material("Plain white")),
        Object::new("Sphere", Shape::Sphere).at(v3(-6.0, 3.0, 0.0)).scaled(engine::math::Vec3::splat(6.0)).with_material(m.clone()),
        Object::new("Cube", Shape::Cube).at(v3(0.5, 2.5, 2.0)).rotated(v3(0.0, 30.0, 0.0)).scaled(engine::math::Vec3::splat(5.0)).with_material(m.clone()),
        Object::new("Cylinder", Shape::Cylinder).at(v3(7.0, 3.0, 0.0)).scaled(v3(4.0, 6.0, 4.0)).with_material(m),
    ];
    }
    scene.camera.position = v3(0.0, 7.0, -22.0);
    scene.camera.look_at(v3(0.0, 2.5, 0.0));
    let (w, h) = (480, 300);
    let settings = engine::render::RenderSettings { width: w, height: h, ..Default::default() };
    let fb = engine::render::Framebuffer::new(w, h);
    engine::render::render(&scene, settings, &fb);
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = image::save_buffer(path, &fb.to_rgba8(), w, h, image::ColorType::Rgba8);
}

fn save_render(scene: &engine::scene::Scene, path: &str, w: u32, h: u32) {
    let settings = engine::render::RenderSettings { width: w, height: h, ..Default::default() };
    let fb = engine::render::Framebuffer::new(w, h);
    engine::render::render(scene, settings, &fb);
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match image::save_buffer(path, &fb.to_rgba8(), w, h, image::ColorType::Rgba8) {
        Ok(()) => println!("saved {path}"),
        Err(e) => eprintln!("could not save {path}: {e}"),
    }
}

/// Import an OBJ model into the opening scene and render it (development aid).
fn obj_test(obj: &str, out: &str, eye: Option<&str>, target: Option<&str>) {
    let p = |t: &str| -> Option<engine::math::Vec3> {
        let v: Vec<f64> = t.split(",").filter_map(|x| x.parse().ok()).collect();
        (v.len() == 3).then(|| engine::math::v3(v[0], v[1], v[2]))
    };
    use engine::math::v3;
    match engine::obj::import_any(std::path::Path::new(obj), 12.0, false) {
        Ok(imp) => {
            if let Some(a) = &imp.about {
                println!("about: {a}");
            }
            for n in &imp.notes {
                println!("note: {n}");
            }
            let mut scene = engine::presets::default_scene();
            scene.objects.retain(|o| !matches!(o.name.as_str(), "Chrome sphere" | "Neon ring" | "Chrome pyramid"));
            let mut o = imp.object;
            o.transform.position.z = 0.0;
            o.transform.rotation.y = -20.0;
            println!("model: {:?}, {} parts", o.shape, o.parts.len());
            scene.objects.push(o);
            scene.camera.position = eye.and_then(p).unwrap_or(v3(4.0, 7.0, -20.0));
            scene.camera.look_at(target.and_then(p).unwrap_or(v3(0.0, 5.5, 0.0)));
            save_render(&scene, out, 640, 400);
        }
        Err(e) => println!("import failed: {e}"),
    }
}

/// Spheres and blocks showing the kinds of picture map (development aid).
fn maps_test(out: &str) {
    use engine::image_map::{MapSlot, Maps, Projection};
    use engine::math::{v3, Vec3};
    use engine::scene::{Material, Object, Shape};
    let mut scene = engine::presets::lake_scene();
    let slot = |p: &str, s: f64| Some(MapSlot { strength: s, ..MapSlot::new(p) });
    let floor = Material {
        maps: Maps { projection: Projection::WorldTop, tile: (2.0, 2.0), color: slot("builtin:checker", 1.0), ..Maps::default() },
        reflection: 0.15,
        ..Material::default()
    };
    let bricks = Material {
        diffuse_color: v3(0.75, 0.35, 0.25),
        ambient_color: v3(0.75, 0.35, 0.25),
        maps: Maps { tile: (2.0, 2.0), bump: slot("builtin:bricks", 2.0), ..Maps::default() },
        ..Material::default()
    };
    let neon = Material {
        diffuse_color: v3(0.05, 0.05, 0.08),
        ambient_color: v3(0.05, 0.05, 0.08),
        maps: Maps { tile: (4.0, 2.0), glow: slot("builtin:neon-grid-cyan", 1.5), ..Maps::default() },
        ..Material::default()
    };
    let env = Material {
        diffuse: 0.05,
        specular: 1.0,
        specular_exponent: 150.0,
        reflection: 0.9,
        maps: Maps { environment: slot("builtin:sunset-gradient", 1.0), ..Maps::default() },
        ..Material::default()
    };
    let cutout = Material {
        diffuse_color: v3(0.9, 0.8, 0.2),
        ambient_color: v3(0.9, 0.8, 0.2),
        maps: Maps { tile: (3.0, 3.0), transparency: slot("builtin:scanlines", 1.0), ..Maps::default() },
        ..Material::default()
    };
    scene.objects = vec![
        Object::new("Floor", Shape::Plane).with_material(floor),
        Object::new("Bricks", Shape::Cube).at(v3(-9.0, 3.0, 0.0)).rotated(v3(0.0, 30.0, 0.0)).scaled(Vec3::splat(6.0)).with_material(bricks),
        Object::new("Neon", Shape::Sphere).at(v3(-1.5, 3.0, 2.0)).scaled(Vec3::splat(6.0)).with_material(neon),
        Object::new("Env", Shape::Sphere).at(v3(5.5, 3.0, 0.0)).scaled(Vec3::splat(6.0)).with_material(env),
        Object::new("Cutout", Shape::Cylinder).at(v3(12.0, 3.0, 3.0)).scaled(v3(5.0, 6.0, 5.0)).with_material(cutout),
    ];
    scene.camera.position = v3(1.0, 8.0, -24.0);
    scene.camera.look_at(v3(1.5, 2.5, 0.0));
    save_render(&scene, out, 640, 400);
}

fn headless_render(path: &str, size: &str) {
    let (w, h) = size
        .split_once('x')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .unwrap_or((640u32, 400u32));
    let scene = engine::presets::default_scene();
    let settings = engine::render::RenderSettings {
        width: w,
        height: h,
        ..Default::default()
    };
    let fb = engine::render::Framebuffer::new(w, h);
    engine::render::render(&scene, settings, &fb);
    let rgba = fb.to_rgba8();
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match image::save_buffer(path, &rgba, w, h, image::ColorType::Rgba8) {
        Ok(()) => println!(
            "saved {path} ({w}x{h}, {} rays, {} ms)",
            fb.rays.load(std::sync::atomic::Ordering::Relaxed),
            fb.millis.load(std::sync::atomic::Ordering::Relaxed)
        ),
        Err(e) => eprintln!("could not save {path}: {e}"),
    }
}

/// Import every original scene file under a folder and say what came of it: failures, how
/// often each import note came up, and which record types the files hold.
fn import_survey(dir: &std::path::Path) {
    use std::collections::BTreeMap;
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("br3") || x.eq_ignore_ascii_case("brc")) {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    files.sort();
    let mut notes: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut types: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut failed = 0;
    for f in &files {
        let short = f.strip_prefix(dir).unwrap_or(f).display().to_string();
        if let Ok(t) = engine::bryce_file::record_types(f) {
            for (name, n) in t {
                let e = types.entry(name).or_default();
                e.0 += 1;
                e.1 += n;
            }
        }
        let f2 = f.clone();
        match std::panic::catch_unwind(move || engine::bryce_file::import_scene(&f2)) {
            Ok(Ok((scene, ns))) => {
                let moving = scene.objects.iter().filter(|o| !o.keys.is_empty()).count();
                println!("ok   {short}: {} objects, {} notes, {moving} moving, {} camera keys, {} sun keys, {} sky tracks", scene.objects.len(), ns.len(), scene.animation.camera.len(), scene.animation.sun.len(), scene.animation.sky.len());
                for n in ns {
                    let e = notes.entry(n).or_insert((0, short.clone()));
                    e.0 += 1;
                }
            }
            Ok(Err(e)) => {
                failed += 1;
                println!("FAIL {short}: {e}");
            }
            Err(_) => {
                failed += 1;
                println!("PANIC {short}");
            }
        }
    }
    println!("\n{} files, {failed} failed\n\nnotes (files, first file):", files.len());
    let mut v: Vec<_> = notes.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (n, (k, first)) in v {
        println!("{k:>5}  {n}   [{first}]");
    }
    println!("\nrecord types (files, records):");
    for (n, (k, r)) in types {
        println!("{k:>5} {r:>7}  {n}");
    }
}

/// Write every record of one type of a file to a folder, as raw bytes.
fn import_dump(file: &str, type_name: &str, out: &str) {
    let _ = std::fs::create_dir_all(out);
    match engine::bryce_file::raw_records(std::path::Path::new(file), type_name) {
        Ok(recs) => {
            for (k, (uid, name, b, big)) in recs.iter().enumerate() {
                let p = format!("{out}/{type_name}-{k:03}-{uid:08x}.bin");
                let _ = std::fs::write(&p, b);
                println!("{p} {} bytes {} '{name}'", b.len(), if *big { "big" } else { "little" });
            }
        }
        Err(e) => println!("error: {e}"),
    }
}

/// Over every scene file under a folder: which places of a record type differ between
/// records, and what they hold read as whole numbers, floats and doubles.
fn import_fields(dir: &std::path::Path, type_name: &str, from: usize, to: usize) {
    let mut files = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("br3")) {
                out.push(p);
            }
        }
    }
    walk(dir, &mut files);
    files.sort();
    let mut recs: Vec<Vec<u8>> = Vec::new();
    let mut bigs = Vec::new();
    for f in &files {
        if let Ok(r) = engine::bryce_file::raw_records(f, type_name) {
            for (_, _, b, big) in r {
                recs.push(b);
                bigs.push(big);
            }
        }
    }
    let mut lens = std::collections::BTreeMap::new();
    for r in &recs {
        *lens.entry(r.len()).or_insert(0usize) += 1;
    }
    println!("{} records; lengths {:?}", recs.len(), lens);
    let plaus = |x: f64| x == 0.0 || (x.is_finite() && x.abs() > 1e-5 && x.abs() < 1e6);
    let mut o = from;
    while o < to {
        let mut u = Vec::new();
        let mut d = Vec::new();
        for (r, &big) in recs.iter().zip(&bigs) {
            if r.len() < o + 8 {
                continue;
            }
            let a4 = [r[o], r[o + 1], r[o + 2], r[o + 3]];
            let a8 = [r[o], r[o + 1], r[o + 2], r[o + 3], r[o + 4], r[o + 5], r[o + 6], r[o + 7]];
            u.push(if big { u32::from_be_bytes(a4) } else { u32::from_le_bytes(a4) });
            d.push(if big { f64::from_be_bytes(a8) } else { f64::from_le_bytes(a8) });
        }
        let mut uu = u.clone();
        uu.sort();
        uu.dedup();
        if uu.len() > 1 {
            let f: Vec<f64> = u.iter().map(|&x| f32::from_bits(x) as f64).collect();
            let rng = |v: &[f64]| (v.iter().cloned().fold(f64::INFINITY, f64::min), v.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
            let mut line = format!("{o:#06x} n{:<4} ", uu.len());
            if d.iter().all(|&x| plaus(x)) && d.iter().any(|&x| x != 0.0) {
                let (a, b) = rng(&d);
                let mut dd = d.clone();
                dd.sort_by(|a, b| a.partial_cmp(b).unwrap());
                dd.dedup();
                line += &format!("f64 {a:.4}..{b:.4} ({} distinct, median {:.4}) ", dd.len(), dd[dd.len() / 2]);
            }
            if f.iter().all(|&x| plaus(x)) && f.iter().any(|&x| x != 0.0) {
                let (a, b) = rng(&f);
                line += &format!("f32 {a:.4}..{b:.4} ");
            }
            if uu.len() <= 8 {
                line += &format!("u32 {:x?}", uu);
            }
            println!("{line}");
        }
        o += 4;
    }
}

/// One line per record of a type, over every scene file under a folder, with the values at
/// the given places ("10c:x" a whole number in hex, "110:d" a double, "118:f" a float).
fn import_table(dir: &std::path::Path, type_name: &str, cols: &[String]) {
    let mut files = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        if dir.is_file() {
            out.push(dir.to_path_buf());
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("br3")) {
                out.push(p);
            }
        }
    }
    walk(dir, &mut files);
    files.sort();
    for f in &files {
        let Ok(recs) = engine::bryce_file::raw_records(f, type_name) else { continue };
        for (_, name, r, big) in recs {
            let mut line = String::new();
            for c in cols {
                let Some((o, k)) = c.split_once(':') else { continue };
                let o = usize::from_str_radix(o, 16).unwrap_or(0);
                if r.len() < o + 8 {
                    line += " -";
                    continue;
                }
                let a4 = [r[o], r[o + 1], r[o + 2], r[o + 3]];
                let a8 = [r[o], r[o + 1], r[o + 2], r[o + 3], r[o + 4], r[o + 5], r[o + 6], r[o + 7]];
                let u = if big { u32::from_be_bytes(a4) } else { u32::from_le_bytes(a4) };
                line += &match k {
                    "x" => format!(" {u:08x}"),
                    "f" => format!(" {:.3}", f32::from_bits(u)),
                    _ => format!(" {:.4}", if big { f64::from_be_bytes(a8) } else { f64::from_le_bytes(a8) }),
                };
            }
            println!("{:<22}{line}  {name}", f.file_name().and_then(|s| s.to_str()).unwrap_or(""));
        }
    }
}

/// Render every sky of a sky preset library the way its own previews are framed: a grey
/// ball before the horizon, no ground. One picture per sky, numbered in file order.
fn sky_test(file: &str, out: &str) {
    use engine::math::v3;
    let _ = std::fs::create_dir_all(out);
    match engine::bryce_file::read_sky_library(std::path::Path::new(file)) {
        Ok((skies, notes)) => {
            for (k, (name, sky)) in skies.into_iter().enumerate() {
                let mut scene = engine::presets::default_scene();
                scene.objects.clear();
                scene.sky = sky;
                let mut ball = engine::scene::Object::new("Ball", engine::scene::Shape::Sphere).at(v3(0.0, -6.0, 60.0)).scaled(v3(6.0, 6.0, 6.0));
                ball.material = engine::presets::material("Plain white");
                scene.objects.push(ball);
                scene.camera = Default::default();
                scene.camera.position = v3(0.0, 10.0, 0.0);
                scene.camera.rotation = v3(0.0, 0.0, 0.0);
                let (w, h) = (260, 172);
                let fb = engine::render::Framebuffer::new(w, h);
                engine::render::render(&scene, engine::render::RenderSettings { width: w, height: h, ..Default::default() }, &fb);
                let p = format!("{out}/{k:03}.png");
                let _ = image::save_buffer(&p, &fb.to_rgba8(), w, h, image::ColorType::Rgba8);
                println!("{p} {name}: {:?} cumulus {} stratus {} cover {:.2} amp {:.2} freq {:.4} sun el {:.0} az {:.0}", scene.sky.mode, scene.sky.cumulus.enabled, scene.sky.stratus.enabled, scene.sky.cover, scene.sky.amplitude, scene.sky.frequency, scene.sky.sun_elevation, scene.sky.sun_azimuth);
            }
            for n in notes {
                println!("note: {n}");
            }
        }
        Err(e) => println!("error: {e}"),
    }
}
