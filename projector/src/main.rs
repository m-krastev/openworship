//! OpenWorship's native projector window: shows what the browser display (`/display`) shows,
//! without a browser. A fullscreen window on the chosen monitor; each new slide is drawn once
//! on the CPU (cosmic-text, tiny-skia), faded in, and then nothing runs until the next change.
//!
//!   openworship-projector --port 4317 [--x 1280 --y 0 --width 1024 --height 768] [--windowed]
//!
//! See projector/README.md for what it draws and what it doesn't yet.

// No console window behind the projector on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod net;
mod render;
mod scene;
mod text;

use render::Frame;
use scene::Scene;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window, WindowId, WindowLevel};

/// OpenWorship knows the window by this class on Windows (`is_native_window` in its src/screens.rs).
#[cfg_attr(not(windows), allow(dead_code))]
const WINDOW_CLASS: &str = "OpenWorshipProjector";

#[derive(Debug, Clone, Default)]
struct Args {
    port: u16,
    /// The monitor (or, windowed, the window) the console picked, in its screen coordinates.
    rect: Option<(i32, i32, u32, u32)>,
    /// 1-based monitor number, when no rectangle is given.
    monitor: Option<usize>,
    windowed: bool,
    /// Print how long each frame took to draw.
    verbose: bool,
    font_dirs: Vec<std::path::PathBuf>,
    /// Draw one frame of the current state into a PNG and quit (for checks and screenshots).
    render_png: Option<std::path::PathBuf>,
    png_size: (u32, u32),
}

const USAGE: &str = "openworship-projector: OpenWorship's projector window without a browser

  --port N              OpenWorship's port (default 4317)
  --x X --y Y --width W --height H
                        the screen to fill (the console's screen coordinates)
  --monitor N           fill monitor N (1 = first) instead
  --windowed            a borderless window at that rectangle, not fullscreen
  --verbose             print how long each frame takes to draw
  --fonts DIR           also use the fonts in DIR (a 'fonts' folder next to the
                        program is always used)
  --render-png FILE     draw the current state into FILE and quit
  --size WxH            size for --render-png (default 1920x1080)";

fn parse_args() -> Result<Args, String> {
    let mut a = Args { port: 4317, png_size: (1920, 1080), ..Default::default() };
    let (mut x, mut y, mut w, mut h) = (None, None, None, None);
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let (key, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = |name: &str| inline.clone().or_else(|| it.next()).ok_or(format!("{name} needs a value"));
        match key.as_str() {
            "--port" => a.port = value("--port")?.parse().map_err(|_| "bad --port")?,
            "--x" => x = Some(value("--x")?.parse::<i32>().map_err(|_| "bad --x")?),
            "--y" => y = Some(value("--y")?.parse::<i32>().map_err(|_| "bad --y")?),
            "--width" => w = Some(value("--width")?.parse::<u32>().map_err(|_| "bad --width")?),
            "--height" => h = Some(value("--height")?.parse::<u32>().map_err(|_| "bad --height")?),
            "--monitor" => a.monitor = Some(value("--monitor")?.parse().map_err(|_| "bad --monitor")?),
            "--windowed" => a.windowed = true,
            "--verbose" => a.verbose = true,
            "--fonts" => a.font_dirs.push(value("--fonts")?.into()),
            "--render-png" => a.render_png = Some(value("--render-png")?.into()),
            "--size" => {
                let v = value("--size")?;
                let (sw, sh) = v.split_once('x').ok_or("--size is WxH")?;
                a.png_size = (sw.parse().map_err(|_| "bad --size")?, sh.parse().map_err(|_| "bad --size")?);
            }
            "--help" | "-h" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown option {other}\n\n{USAGE}")),
        }
    }
    if let (Some(x), Some(y), Some(w), Some(h)) = (x, y, w, h) {
        a.rect = Some((x, y, w.max(1), h.max(1)));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("fonts"))) {
        if dir.is_dir() {
            a.font_dirs.push(dir);
        }
    }
    Ok(a)
}

fn now_secs() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

enum UserEvent {
    Frame(Frame, u32),
}

enum RenderMsg {
    Scene(Box<Scene>),
    Size(u32, u32),
}

/// The drawing thread: the newest scene at the window's size, again each second while a
/// countdown runs. Nothing else wakes it.
fn render_thread(
    port: u16,
    font_dirs: Vec<std::path::PathBuf>,
    verbose: bool,
    rx: mpsc::Receiver<RenderMsg>,
    proxy: EventLoopProxy<UserEvent>,
) {
    let mut renderer = render::Renderer::new(port, &font_dirs);
    let mut scene: Option<Scene> = None;
    let mut shown: Option<Scene> = None;
    let mut size: Option<(u32, u32)> = None;
    let mut drawn_size = None;
    let mut countdown_shown: Option<String> = None;
    loop {
        let ticking =
            scene.as_ref().is_some_and(|s| s.props.countdown_target.is_some() && s.mask != scene::Mask::Black);
        let first = if ticking {
            let now = now_secs();
            let wait = Duration::from_secs_f64((1.0 - now.fract()).max(0.01) + 0.005);
            match rx.recv_timeout(wait) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            }
        };
        // Only the newest scene and size matter: older ones are skipped, not drawn.
        for m in first.into_iter().chain(rx.try_iter()) {
            match m {
                RenderMsg::Scene(s) => scene = Some(*s),
                RenderMsg::Size(w, h) => size = Some((w, h)),
            }
        }
        let (Some(sc), Some((w, h))) = (scene.as_ref(), size) else { continue };
        let now = now_secs();
        let countdown = render::countdown_text(sc.props.countdown_target.as_deref(), now);
        if shown.as_ref() == Some(sc) && drawn_size == Some((w, h)) && countdown == countdown_shown {
            continue;
        }
        let fade = match (&shown, drawn_size == Some((w, h))) {
            (Some(old), true) => sc.fade_ms_from(old),
            _ => 0,
        };
        let started = Instant::now();
        let frame = renderer.render(sc, w, h, now);
        if verbose {
            eprintln!("openworship-projector: {w}x{h} frame in {} ms, fade {fade} ms", started.elapsed().as_millis());
        }
        shown = Some(sc.clone());
        drawn_size = Some((w, h));
        countdown_shown = countdown;
        if proxy.send_event(UserEvent::Frame(frame, fade)).is_err() {
            return;
        }
    }
}

struct Fade {
    from: Vec<u32>,
    start: Instant,
    ms: u32,
}

struct App {
    args: Args,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    to_render: mpsc::Sender<RenderMsg>,
    frame: Option<Frame>,
    fade: Option<Fade>,
    next_redraw: Option<Instant>,
}

/// The monitor the console asked for: the one holding the middle of its rectangle (read as
/// physical pixels, then as logical ones), else monitor N, else the first one that isn't the
/// main screen (a projector next to a laptop), else the main screen.
fn pick_monitor(el: &ActiveEventLoop, args: &Args) -> Option<MonitorHandle> {
    let monitors: Vec<MonitorHandle> = el.available_monitors().collect();
    if let Some((x, y, w, h)) = args.rect {
        let (cx, cy) = (x as f64 + w as f64 / 2.0, y as f64 + h as f64 / 2.0);
        let contains = |m: &MonitorHandle, scale: f64| {
            let p = m.position();
            let s = m.size();
            let (mx, my) = (p.x as f64 / scale, p.y as f64 / scale);
            let (mw, mh) = (s.width as f64 / scale, s.height as f64 / scale);
            cx >= mx && cx < mx + mw && cy >= my && cy < my + mh
        };
        if let Some(m) = monitors.iter().find(|m| contains(m, 1.0)) {
            return Some(m.clone());
        }
        if let Some(m) = monitors.iter().find(|m| contains(m, m.scale_factor())) {
            return Some(m.clone());
        }
    }
    if let Some(n) = args.monitor {
        if let Some(m) = monitors.get(n.saturating_sub(1)) {
            return Some(m.clone());
        }
    }
    let primary = el.primary_monitor();
    monitors.iter().find(|m| primary.as_ref() != Some(*m)).cloned().or(primary).or_else(|| monitors.first().cloned())
}

/// `a` faded into `b`: `t` of 256 parts `b`. Two channels at a time.
fn blend(a: &[u32], b: &[u32], out: &mut [u32], t: u32) {
    let it = 256 - t;
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        let rb = (((x & 0xFF00FF) * it + (y & 0xFF00FF) * t) >> 8) & 0xFF00FF;
        let g = (((x & 0x00FF00) * it + (y & 0x00FF00) * t) >> 8) & 0x00FF00;
        *o = rb | g;
    }
}

impl App {
    fn window_size(&self) -> (u32, u32) {
        self.window
            .as_ref()
            .map(|w| {
                let s = w.inner_size();
                (s.width.max(1), s.height.max(1))
            })
            .unwrap_or((1, 1))
    }

    fn fade_t(&self) -> Option<u32> {
        let f = self.fade.as_ref()?;
        let ms = f.start.elapsed().as_secs_f32() * 1000.0;
        if ms >= f.ms as f32 {
            return None;
        }
        // ease-out, like the browser's fadeIn
        let p = ms / f.ms as f32;
        let e = 1.0 - (1.0 - p) * (1.0 - p);
        Some((e * 256.0) as u32)
    }

    fn redraw(&mut self) {
        let (w, h) = self.window_size();
        let t = self.fade_t();
        if t.is_none() {
            self.fade = None;
        }
        let (Some(surface), Some(frame)) = (self.surface.as_mut(), self.frame.as_ref()) else { return };
        if surface.resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap()).is_err() {
            return;
        }
        let Ok(mut buf) = surface.buffer_mut() else { return };
        if frame.w == w && frame.h == h {
            match (t, &self.fade) {
                (Some(t), Some(f)) if f.from.len() == buf.len() => blend(&f.from, &frame.pixels, &mut buf, t),
                _ => buf.copy_from_slice(&frame.pixels),
            }
        } else {
            // The window is changing size: the last frame in the middle until the new one comes.
            buf.fill(0);
            let (cw, ch) = (frame.w.min(w) as usize, frame.h.min(h) as usize);
            let (dx, dy) = (((w as usize) - cw) / 2, ((h as usize) - ch) / 2);
            let (sx, sy) = (((frame.w as usize) - cw) / 2, ((frame.h as usize) - ch) / 2);
            for row in 0..ch {
                let s = (sy + row) * frame.w as usize + sx;
                let d = (dy + row) * w as usize + dx;
                buf[d..d + cw].copy_from_slice(&frame.pixels[s..s + cw]);
            }
        }
        let _ = buf.present();
        self.next_redraw = self.fade.as_ref().map(|_| Instant::now() + Duration::from_millis(16));
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes().with_title("OpenWorship Projector").with_decorations(false);
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs = attrs.with_class_name(WINDOW_CLASS);
        }
        if self.args.windowed {
            let (x, y, w, h) = self.args.rect.unwrap_or((0, 0, 1280, 720));
            attrs = attrs.with_position(PhysicalPosition::new(x, y)).with_inner_size(PhysicalSize::new(w, h));
        } else {
            let monitor = pick_monitor(el, &self.args);
            if let Some(m) = &monitor {
                attrs = attrs.with_position(m.position()).with_inner_size(m.size());
            }
            // winit's fullscreen on Windows presses Alt and takes the keyboard, both meant for the
            // console. A plain window over the whole monitor looks the same. (On the main screen
            // it is to come to the front.)
            let quiet = cfg!(windows) && self.args.rect.is_some() && monitor.is_some() && monitor != el.primary_monitor();
            attrs = if quiet {
                attrs.with_active(false).with_window_level(WindowLevel::AlwaysOnTop)
            } else {
                attrs.with_fullscreen(Some(Fullscreen::Borderless(monitor)))
            };
        }
        // (Errors end with 1, not as if somebody had closed the window: then OpenWorship opens the
        // browser instead.)
        let window = match el.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => {
                eprintln!("openworship-projector: no window: {e}");
                std::process::exit(1);
            }
        };
        window.set_cursor_visible(false);
        let context = match softbuffer::Context::new(window.clone()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("openworship-projector: no drawing surface: {e}");
                std::process::exit(1);
            }
        };
        match softbuffer::Surface::new(&context, window.clone()) {
            Ok(s) => self.surface = Some(s),
            Err(e) => {
                eprintln!("openworship-projector: no drawing surface: {e}");
                std::process::exit(1);
            }
        }
        self.window = Some(window);
        let (w, h) = self.window_size();
        self.frame = Some(render::black_frame(w, h));
        let _ = self.to_render.send(RenderMsg::Size(w, h));
        self.window.as_ref().unwrap().request_redraw();
    }

    fn user_event(&mut self, _el: &ActiveEventLoop, event: UserEvent) {
        let UserEvent::Frame(frame, fade_ms) = event;
        // Fade from what is on screen now (even halfway through another fade).
        let from = match (self.frame.take(), fade_ms) {
            (Some(old), ms) if ms > 0 && old.w == frame.w && old.h == frame.h => {
                let pixels = match (self.fade_t(), self.fade.take()) {
                    (Some(t), Some(f)) if f.from.len() == old.pixels.len() => {
                        let mut mid = vec![0; old.pixels.len()];
                        blend(&f.from, &old.pixels, &mut mid, t);
                        mid
                    }
                    _ => old.pixels,
                };
                Some(Fade { from: pixels, start: Instant::now(), ms })
            }
            _ => None,
        };
        self.fade = from;
        self.frame = Some(frame);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                let _ = self.to_render.send(RenderMsg::Size(size.width.max(1), size.height.max(1)));
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }

    fn new_events(&mut self, _el: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            self.next_redraw = None;
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        el.set_control_flow(match self.next_redraw {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }
}

/// `--render-png`: one snapshot from the server, drawn into a file.
fn render_png(args: &Args, path: &std::path::Path) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let port = args.port;
    std::thread::spawn(move || {
        net::run(port, move |e| {
            if let net::NetEvent::Scene(s) = e {
                let _ = tx.send(s);
            }
        })
    });
    let scene =
        rx.recv_timeout(Duration::from_secs(10)).map_err(|_| format!("no answer from OpenWorship on port {port}"))?;
    let mut r = render::Renderer::new(port, &args.font_dirs);
    let (w, h) = args.png_size;
    let started = Instant::now();
    let frame = r.render(&scene, w, h, now_secs());
    eprintln!("drew {w}x{h} in {} ms", started.elapsed().as_millis());
    let mut rgb = Vec::with_capacity(frame.pixels.len() * 3);
    for p in &frame.pixels {
        rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    image::save_buffer(path, &rgb, w, h, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };
    if let Some(path) = args.render_png.clone() {
        if let Err(e) = render_png(&args, &path) {
            eprintln!("openworship-projector: {e}");
            std::process::exit(1);
        }
        return;
    }

    let event_loop = match EventLoop::<UserEvent>::with_user_event().build() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("openworship-projector: {e}");
            std::process::exit(1);
        }
    };
    let proxy = event_loop.create_proxy();
    let (to_render, render_rx) = mpsc::channel::<RenderMsg>();
    {
        let (port, dirs, verbose) = (args.port, args.font_dirs.clone(), args.verbose);
        std::thread::Builder::new()
            .name("render".into())
            .spawn(move || render_thread(port, dirs, verbose, render_rx, proxy))
            .expect("render thread");
    }
    {
        let tx = to_render.clone();
        let port = args.port;
        std::thread::Builder::new()
            .name("net".into())
            .spawn(move || {
                net::run(port, move |e| {
                    if let net::NetEvent::Scene(s) = e {
                        let _ = tx.send(RenderMsg::Scene(s));
                    }
                })
            })
            .expect("network thread");
    }
    let mut app = App { args, window: None, surface: None, to_render, frame: None, fade: None, next_redraw: None };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("openworship-projector: {e}");
        std::process::exit(1);
    }
}
