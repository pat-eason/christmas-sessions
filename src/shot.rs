//! Renders to a PNG without opening a window.
//!
//! `christmas-sessions --shot out.png --view tree --hour 21 --weather clear`

use crate::{
    core::{Core, Options},
    settings::Settings,
    ui::{DecorTab, Panel},
    env::{EnvSettings, Environment, Weather},
    render::{self, Frame, Renderer, types::View},
    sessions::demo_sessions,
    world::{self, Decor, Library, Lighting, ProjectColors},
};
use anyhow::{Context, Result};
use glam::{Vec3, vec3};
use std::collections::HashMap;

pub fn run(args: &HashMap<String, String>) -> Result<()> {
    let get = |k: &str, d: &str| args.get(k).cloned().unwrap_or_else(|| d.to_owned());
    let num = |k: &str, d: f32| args.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let vec = |k: &str| -> Option<Vec3> {
        let v: Vec<f32> = args.get(k)?.split(',').filter_map(|x| x.parse().ok()).collect();
        (v.len() == 3).then(|| vec3(v[0], v[1], v[2]))
    };
    let out = args.get("shot").context("--shot needs a file name")?;
    let size = get("size", "1600x1000");
    let (w, h) = size.split_once('x').context("--size WxH")?;
    let (w, h): (u32, u32) = (w.parse()?, h.parse()?);

    let t0 = std::time::Instant::now();
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))?;
    let (dev, queue) = pollster::block_on(render::device(&adapter))?;
    if args.contains_key("ui") {
        return with_ui(args, dev, queue, [w, h]);
    }
    let lib = Library::build();
    eprintln!("geometry {:?}", t0.elapsed());
    let mut r = Renderer::new(dev.clone(), queue.clone(), &lib, w, h);
    eprintln!("renderer {:?}", t0.elapsed());

    let mut decor = Decor::default();
    if let Some(path) = args.get("decor") {
        decor = serde_json::from_slice(&std::fs::read(path)?)?;
    }
    if let Some(k) = args.get("only") {
        decor.placed = vec![world::Placed::new(k, vec3(0.0, if num("y", 0.0) > 0.0 { num("y", 0.0) } else { 0.0 }, 0.9), num("yaw", 20.0), num("tint", 0.0) as usize)];
    }
    let mut sessions = if args.contains_key("none") { vec![] } else { demo_sessions() };
    if let Some(n) = args.get("count").and_then(|n| n.parse().ok()) {
        sessions.truncate(n);
    }
    let mut colors = ProjectColors::default();
    colors.assign(&sessions);
    let picks = world::Seats::default().assign(&sessions);
    let lighting = Lighting::new(sessions.len(), decor.fill, &lib.bulb_order, &picks);
    r.set_scene(&world::instances(&lib, &decor, &lighting, &sessions, &colors));

    let env = EnvSettings {
        hour: num("hour", 19.5),
        sync_clock: false,
        weather: match get("weather", "light").as_str() {
            "clear" => Weather::Clear,
            "overcast" => Weather::Overcast,
            "heavy" => Weather::HeavySnow,
            _ => Weather::LightSnow,
        },
        aurora: !args.contains_key("no-aurora"),
        fire: !args.contains_key("no-fire"),
    };
    let (pos, target, fov, aperture) = match get("view", "room").as_str() {
        "tree" => (vec3(-0.6, 1.35, 1.2), vec3(0.75, 1.25, -1.6), 48.0, 0.0),
        "fire" => (vec3(-1.2, 0.95, 0.1), vec3(-1.5, 0.95, -2.5), 50.0, 0.0),
        "window" => (vec3(0.9, 1.5, 0.9), vec3(2.4, 1.5, -3.0), 50.0, 0.0),
        "right" => (vec3(0.2, 1.5, 0.4), vec3(3.6, 1.3, -0.3), 55.0, 0.0),
        "left" => (vec3(1.0, 1.5, 0.8), vec3(-3.6, 1.1, 0.2), 60.0, 0.0),
        "back" => (vec3(0.0, 1.6, -1.2), vec3(0.2, 1.2, 3.0), 62.0, 0.0),
        "macro" => (vec3(0.1, 1.25, -0.1), vec3(0.72, 1.2, -1.2), 30.0, 0.030),
        "bokeh" => (vec3(-1.2, 0.75, 1.5), vec3(-0.9, 0.5, 0.4), 34.0, 0.055),
        _ => (vec3(-0.35, 1.45, 2.65), vec3(-0.25, 1.12, -1.8), 62.0, 0.0),
    };
    let pos = vec("pos").unwrap_or(pos);
    let target = vec("look").unwrap_or(target);
    let focus = num("focus", pos.distance(target));
    let view = View { pos, forward: (target - pos).normalize(), fov: num("fov", fov).to_radians(), focus, aperture: num("aperture", aperture) };

    let view = match args.get("reel") {
        Some(k) => crate::camera::reel_still(k.parse().unwrap_or(0), num("at", 0.8)),
        None => view,
    };

    let tex = render::output_texture(&dev, w, h);
    let tv = tex.create_view(&Default::default());
    let (mut slots, mut lights) = (vec![], vec![]);
    let mut sky = Environment::new();
    let frames = num("frames", 120.0) as u32;
    let start = num("time", 10.0);
    if args.contains_key("profile") {
        r.profile();
    }
    let mut bench = std::time::Instant::now();
    for i in 0..frames {
        let t = start + i as f32 / 60.0;
        let (s, _) = sky.step(&env, t, 1.0 / 60.0);
        world::slots(&lib, &decor, &lighting, &sessions, &colors, t, None, &mut slots);
        world::lights(&decor, t, &mut lights);
        if i == frames / 2 {
            dev.poll(wgpu::PollType::wait_indefinitely())?;
            bench = std::time::Instant::now();
        }
        let mut enc = dev.create_command_encoder(&Default::default());
        r.render(&mut enc, &tv, &Frame { view, sky: s, time: t, dt: 1.0 / 60.0, slots: &slots, lights: &lights, unrest: 0.0, exposure: num("ev", 0.0), vignette: 0.5, veil: 0.0, grain: 0.008, eye: None, held: &[] });
        queue.submit([enc.finish()]);
    }
    dev.poll(wgpu::PollType::wait_indefinitely())?;
    eprintln!("{:.2} ms per frame at {w}x{h}", bench.elapsed().as_secs_f64() * 1e3 / (frames - frames / 2) as f64);
    for (name, ms) in r.timings() {
        eprintln!("  {name:<12} {ms:6.2} ms");
    }
    let path = std::path::Path::new(out);
    render::save_png(&dev, &queue, &tex, path)?;
    if args.contains_key("icon") { round_corners(path) } else { Ok(()) }
}

/// Cuts a square picture to the shape macOS expects of an app icon.
fn round_corners(path: &std::path::Path) -> Result<()> {
    let mut img = image::open(path)?.to_rgba8();
    let n = img.width() as f32;
    for (x, y, px) in img.enumerate_pixels_mut() {
        let f = |v: u32| ((v as f32 + 0.5) / n * 2.0 - 1.0).abs() / 0.805;
        let d = (f(x).powi(5) + f(y).powi(5)).powf(0.2);
        px.0[3] = ((1.0 - (d - 1.0) * n * 0.4) * 255.0).clamp(0.0, 255.0) as u8;
    }
    img.save(path)?;
    Ok(())
}

/// Runs the real app core, overlay included, and captures it.
///
/// `--ui --panel sessions --hover 3 --points 1440` and so on.
fn with_ui(args: &HashMap<String, String>, dev: wgpu::Device, queue: wgpu::Queue, size: [u32; 2]) -> Result<()> {
    let num = |k: &str| args.get(k).and_then(|v| v.parse::<f32>().ok());
    let mut settings = Settings { demo: true, mode: crate::core::Mode::Free, ..Default::default() };
    if let Some(k) = args.get("theme") {
        settings.look = *crate::settings::Look::ALL.iter().find(|l| l.label().eq_ignore_ascii_case(k)).context("unknown theme")?;
    }
    if args.contains_key("first") {
        settings.mode = crate::core::Mode::First;
    }
    if let Some(k) = args.get("bulbs") {
        settings.decor.bulbs = *crate::scene::tree::BulbKind::ALL.iter().find(|b| format!("{b:?}").eq_ignore_ascii_case(k)).context("unknown bulb kind")?;
    }
    if let Some(k) = args.get("lights") {
        settings.decor.lights = *crate::world::LightMode::ALL.iter().find(|b| format!("{b:?}").eq_ignore_ascii_case(k)).context("unknown light mode")?;
    }
    if let Some(h) = num("hour") {
        settings.env.hour = h;
    }
    if args.get("weather").is_some_and(|w| w == "clear") {
        settings.env.weather = Weather::Clear;
    }
    let mut core = Core::new(dev.clone(), queue.clone(), Options { settings, watcher: None, audio: false, persist: false, size });
    core.hush();
    core.ui.panel = match args.get("panel").map(String::as_str) {
        Some("sessions") => Some(Panel::Sessions),
        Some("decorate" | "tree") => Some(Panel::Decorate),
        Some("sky") => Some(Panel::Sky),
        Some("settings") => Some(Panel::Settings),
        Some("lights") => Some(Panel::Lights),
        _ => None,
    };
    if args.get("panel").is_some_and(|p| p == "tree") {
        core.ui.tab = DecorTab::Tree;
    }
    let v3 = |k: &str| -> Option<glam::Vec3> {
        let v: Vec<f32> = args.get(k)?.split(',').filter_map(|x| x.parse().ok()).collect();
        (v.len() == 3).then(|| glam::vec3(v[0], v[1], v[2]))
    };
    let pose = v3("feet").zip(v3("look"));
    if args.contains_key("dock") {
        core.dock = true;
    }
    if args.contains_key("cinema") {
        core.start_cinema();
    }
    if let Some(i) = num("show") {
        core.show_session(i as usize);
    }
    let tex = render::output_texture(&dev, size[0], size[1]);
    let view = tex.create_view(&Default::default());
    let ppp = size[0] as f32 / num("points").unwrap_or(1440.0);
    let points = egui::vec2(size[0] as f32, size[1] as f32) / ppp;
    let frames = num("frames").unwrap_or(150.0) as u32;
    for i in 0..frames {
        let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, points)), time: Some(i as f64 / 60.0), focused: true, ..Default::default() };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
        if let Some(s) = num("hover")
            && i > 4
            && let Some(p) = crate::core::pointer_for_session(&core, s as usize)
        {
            raw.events.push(egui::Event::PointerMoved(p));
        }
        if let (Some(x), Some(y)) = (num("click-x"), num("click-y")) {
            let pos = egui::pos2(x, y);
            let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            match i {
                40 => raw.events.push(egui::Event::PointerMoved(pos)),
                42 => raw.events.push(press(true)),
                44 => raw.events.push(press(false)),
                _ => {}
            }
        }
        if let Some((feet, look)) = pose {
            core.pose(feet, look, num("glasses").unwrap_or(0.0));
        }
        // --hold-for N keeps the key down for the last N frames, to catch a hold part way.
        let held = num("hold-for").map_or(20..30, |n| frames.saturating_sub(n as u32)..frames);
        if let Some(k) = args.get("hold")
            && held.contains(&i)
        {
            let key = if k == "e" { egui::Key::E } else { egui::Key::Q };
            raw.events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: i > held.start, modifiers: Default::default() });
        }
        let mut enc = dev.create_command_encoder(&Default::default());
        let d = core.frame(raw, 1.0 / 60.0, size, &mut enc, &view);
        queue.submit(d.commands.into_iter().chain([enc.finish()]));
    }
    dev.poll(wgpu::PollType::wait_indefinitely())?;
    render::save_png(&dev, &queue, &tex, std::path::Path::new(args.get("shot").context("--shot FILE")?))
}
