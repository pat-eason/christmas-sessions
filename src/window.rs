//! The desktop window: surface, input plumbing and frame pacing.

use crate::{
    core::{Core, Options},
    render,
    sessions::Watcher,
    settings::Settings,
};
use anyhow::{Context as _, Result};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

const FRAME: Duration = Duration::from_micros(16_600);
/// Enough to keep the lights alive while you work in another window.
const IDLE_FRAME: Duration = Duration::from_micros(33_300);

struct Live {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    input: egui_winit::State,
    core: Core,
    last: Instant,
    focused: bool,
    /// Frame times collected for `--measure`.
    timing: Option<Vec<f32>>,
    /// Whether the pointer is currently locked to the window.
    grabbed: bool,
}

struct App {
    demo: bool,
    measure: bool,
    live: Option<Live>,
    failed: Option<anyhow::Error>,
}

/// `measure` runs flat out for a while, prints the frame rate and quits.
pub fn run(demo: bool, measure: bool) -> Result<()> {
    let events = EventLoop::new()?;
    let mut app = App { demo, measure, live: None, failed: None };
    events.run_app(&mut app)?;
    if let Some(l) = &mut app.live
        && l.core.has_unsaved()
    {
        l.core.save_now();
    }
    app.failed.map_or(Ok(()), Err)
}

impl Live {
    fn new(events: &ActiveEventLoop, demo: bool, measure: bool) -> Result<Self> {
        let window = Arc::new(events.create_window(
            Window::default_attributes()
                .with_title("Christmas Sessions")
                .with_inner_size(LogicalSize::new(1360.0, 850.0))
                .with_min_inner_size(LogicalSize::new(760.0, 520.0)),
        )?);
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let (dev, queue) = pollster::block_on(render::device(&adapter))?;
        let size = window.inner_size();
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).context("this display cannot be drawn to")?;
        config.format = render::OUTPUT;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&dev, &config);

        let mut settings = Settings::load();
        if demo {
            settings.demo = true;
        }
        let core = Core::new(dev, queue, Options {
            settings,
            watcher: (!demo).then(|| Watcher::spawn(|| {})),
            audio: true,
            persist: !demo,
            size: [config.width, config.height],
        });
        let input = egui_winit::State::new(core.egui().clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, None);
        Ok(Self { window, surface, config, input, core, last: Instant::now(), focused: true, timing: measure.then(Vec::new), grabbed: false })
    }

    fn full_speed(&self) -> bool {
        self.focused || self.timing.is_some()
    }

    fn pace(&self) -> Duration {
        if self.full_speed() { FRAME } else { IDLE_FRAME }
    }

    /// True once enough frames have been timed and reported.
    fn report(&mut self) -> bool {
        let Some(t) = self.timing.as_mut().filter(|t| t.len() >= 900) else { return false };
        // The first third covers launch and the resolution settling.
        let mut t = t.split_off(300);
        t.sort_by(f32::total_cmp);
        let mean = t.iter().sum::<f32>() / t.len() as f32;
        let size = [self.config.width, self.config.height];
        println!("{:.1} fps, 99th percentile {:.1} ms, drawing {:?} for a {:?} window", 1.0 / mean, t[t.len() * 99 / 100] * 1e3, self.core.render_size(size), size);
        true
    }

    fn resize(&mut self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            (self.config.width, self.config.height) = (w, h);
            self.surface.configure(&self.core.renderer.dev, &self.config);
        }
    }

    fn draw(&mut self) {
        use wgpu::CurrentSurfaceTexture as S;
        let texture = match self.surface.get_current_texture() {
            S::Success(t) | S::Suboptimal(t) => t,
            S::Outdated | S::Lost => {
                self.surface.configure(&self.core.renderer.dev, &self.config);
                return;
            }
            S::Timeout | S::Occluded | S::Validation => return,
        };
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32();
        self.last = now;
        self.core.full_speed = self.full_speed();
        if let Some(t) = &mut self.timing {
            t.push(dt);
        }
        let view = texture.texture.create_view(&Default::default());
        let mut raw = self.input.take_egui_input(&self.window);
        let scale = self.window.scale_factor() as f32;
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        let mut enc = self.core.renderer.dev.create_command_encoder(&Default::default());
        let drawn = self.core.frame(raw, dt, [self.config.width, self.config.height], &mut enc, &view);
        let queue = &self.core.renderer.queue;
        queue.submit(drawn.commands.into_iter().chain([enc.finish()]));
        self.window.pre_present_notify();
        queue.present(texture);
        self.input.handle_platform_output(&self.window, drawn.platform);
        self.sync_grab();
    }

    /// Locks and hides the pointer while it steers the head.
    fn sync_grab(&mut self) {
        let want = self.core.wants_capture() && self.focused;
        if want == self.grabbed {
            return;
        }
        let ok = if want {
            // Locked is best; macOS sometimes only offers confined.
            self.window.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined)).is_ok()
        } else {
            self.window.set_cursor_grab(CursorGrabMode::None).is_ok()
        };
        if !ok && want {
            self.core.release_capture();
            return;
        }
        self.window.set_cursor_visible(!want);
        self.grabbed = want;
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.live.is_none() {
            match Live::new(events, self.demo, self.measure) {
                Ok(l) => {
                    l.window.request_redraw();
                    self.live = Some(l);
                }
                Err(e) => {
                    self.failed = Some(e);
                    events.exit();
                }
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(l) = &mut self.live else { return };
        if matches!(event, WindowEvent::RedrawRequested) {
            l.draw();
            if l.report() {
                events.exit();
            }
            events.set_control_flow(ControlFlow::WaitUntil(l.last + l.pace()));
            return;
        }
        let _ = l.input.on_window_event(&l.window, &event);
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(s) => l.resize(s.width, s.height),
            WindowEvent::Focused(f) => {
                l.focused = f;
                if !f {
                    l.core.release_capture();
                    l.sync_grab();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() && event.logical_key == Key::Named(NamedKey::F11) => {
                let full = l.window.fullscreen().is_none().then_some(Fullscreen::Borderless(None));
                l.window.set_fullscreen(full);
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        // Raw motion keeps working while the pointer is locked in place.
        if let (Some(l), DeviceEvent::MouseMotion { delta }) = (&mut self.live, event)
            && l.grabbed
        {
            l.core.look(glam::vec2(delta.0 as f32, delta.1 as f32));
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(l) = &self.live else { return };
        if l.core.quit {
            events.exit();
            return;
        }
        let due = l.last + l.pace();
        if Instant::now() >= due {
            l.window.request_redraw();
            // If the window is hidden no redraw comes back; check again soon.
            events.set_control_flow(ControlFlow::WaitUntil(Instant::now() + IDLE_FRAME));
        } else {
            events.set_control_flow(ControlFlow::WaitUntil(due));
        }
    }
}
