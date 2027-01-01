//! A window in which one moves through a cell.

use std::{
    collections::HashSet,
    io::Write,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use f4_render::light::Lights;
use wgpu::{util::TextureBlitter, *};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowAttributes, WindowId},
};

use super::{
    canvas::{Canvas, Ready, Shot},
    card::Card,
    clouds::Clouds,
    draw::Things,
    library::Library,
    load::WindowSettings,
    scene::Scene,
    viewpoint::Viewpoint,
};

/// A walk through a cell.
pub struct Walk<'a> {
    card: &'a Card,
    canvas: Canvas<'a>,
    library: &'a mut Library<'a>,
    things: (&'a Things<'a>, &'a Ready<'a>),
    clouds: Clouds,
    scene: &'a Scene<'a>,
    lights: Lights,
    viewpoint: Viewpoint,
    clock: Clock,
    window: WindowSettings,
    screen: Option<Screen>,
    held: HashSet<KeyCode>,
    /// Whether the mouse turns the view.
    looks: bool,
    last: Instant,
    costs: Costs,
    problem: Option<anyhow::Error>,
}

/// What a walk starts with.
pub struct Start<'a> {
    pub scene: &'a Scene<'a>,
    pub clouds: Clouds,
    pub lights: Lights,
    pub viewpoint: Viewpoint,
    pub clock: Clock,
    pub window: WindowSettings,
}

/// The time in the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// Hours since midnight.
    pub hour: f32,
    /// How many times faster days go by than outside of the game.
    pub scale: f32,
    /// How long the game has run.
    pub seconds: f32,
}

impl Clock {
    /// Lets time go on, with days that are so many times shorter than usual.
    fn go_on(&mut self, passed: f32, faster: f32) {
        const HOUR: f32 = 3600.0;
        const DAY: f32 = 24.0;
        self.seconds += passed;
        self.hour = (self.hour + passed * self.scale * faster / HOUR) % DAY;
    }
}

/// How long it took to draw pictures.
#[derive(Default)]
struct Costs {
    count: u32,
    all: Duration,
    most: Duration,
}

/// The window that the player wants.
fn attributes(settings: &WindowSettings) -> WindowAttributes {
    /// What is less or more is a mistake in the file. No graphics card draws larger pictures.
    const SIZES: std::ops::RangeInclusive<i32> = 64..=16384;
    let usual = WindowSettings::default();
    let size = |wanted: i32, usual: i32| if SIZES.contains(&wanted) { wanted } else { usual };
    Window::default_attributes()
        .with_title("F4-rs")
        .with_inner_size(PhysicalSize::new(size(settings.width, usual.width), size(settings.height, usual.height)))
        .with_decorations(!settings.is_borderless)
        .with_maximized(settings.is_maximized)
        .with_fullscreen(settings.fills_screen.then_some(Fullscreen::Borderless(None)))
}

/// A window and what it shows.
struct Screen {
    window: Arc<Window>,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    blitter: TextureBlitter,
}

impl Screen {
    fn new(card: &Card, events: &ActiveEventLoop, settings: &WindowSettings) -> Result<Self> {
        let window = events.create_window(attributes(settings))?;
        let window = Arc::new(window);
        let surface = card.instance.create_surface(window.clone())?;
        let PhysicalSize { width, height } = window.inner_size();
        let config = surface.get_default_config(&card.adapter, width.max(1), height.max(1));
        let mut config = config.context("the graphics card cannot draw into windows")?;
        // The pictures already have colors as screens show them.
        let formats = surface.get_capabilities(&card.adapter).formats;
        config.format = formats
            .into_iter()
            .find(|format| matches!(format, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))
            .context("this window has no usual colors")?;
        config.view_formats.clear();
        config.present_mode = PresentMode::AutoVsync;
        surface.configure(&card.device, &config);
        Ok(Self { window, surface, blitter: TextureBlitter::new(&card.device, config.format), config })
    }

    /// Shows a picture, if the window can show one now.
    fn show(&self, card: &Card, mut commands: CommandEncoder, picture: &Texture) {
        use CurrentSurfaceTexture::{Lost, Outdated, Suboptimal, Success};
        let target = match self.surface.get_current_texture() {
            Success(target) | Suboptimal(target) => Some(target),
            Outdated | Lost => {
                self.surface.configure(&card.device, &self.config);
                None
            }
            _ => None,
        };
        if let Some(target) = &target {
            let [from, to] =
                [picture, &target.texture].map(|image| image.create_view(&TextureViewDescriptor::default()));
            self.blitter.copy(&card.device, &mut commands, &from, &to);
        }
        card.queue.submit([commands.finish()]);
        if let Some(target) = target {
            self.window.pre_present_notify();
            card.queue.present(target);
        }
    }
}

impl<'a> Walk<'a> {
    /// A walk that has not begun.
    pub fn new(
        card: &'a Card,
        canvas: Canvas<'a>,
        library: &'a mut Library<'a>,
        things: (&'a Things<'a>, &'a Ready<'a>),
        start: Start<'a>,
    ) -> Self {
        let Start { scene, clouds, lights, viewpoint, clock, window } = start;
        Self {
            card,
            canvas,
            library,
            things,
            clouds,
            scene,
            lights,
            viewpoint,
            clock,
            window,
            screen: None,
            held: HashSet::new(),
            looks: false,
            last: Instant::now(),
            costs: Costs::default(),
            problem: None,
        }
    }

    /// Says how it went after the window is closed.
    pub fn finish(self, out: &mut impl Write) -> Result<()> {
        let Costs { count, all, most } = self.costs;
        if let Some(average) = all.checked_div(count) {
            writeln!(out, "{count} pictures, {average:.1?} each on the processor and at most {most:.1?}")?;
        }
        writeln!(out, "left at {} at {:.1} hours", self.viewpoint, self.clock.hour)?;
        self.problem.map_or(Ok(()), Err)
    }

    /// Moves as the keys say that are held, for the seconds since the last picture, and gives these.
    fn go_on(&mut self) -> f32 {
        /// How far one gets in a second, and how many times faster with Shift.
        const SPEED: f32 = 400.0;
        const RUN: f32 = 8.0;
        /// How many times faster time goes by.
        const HASTE: f32 = 100.0;
        /// Nobody wants to jump after a pause.
        const LONGEST: f32 = 0.1;
        let now = Instant::now();
        let passed = (now - self.last).as_secs_f32().min(LONGEST);
        self.last = now;
        let held = |key| self.held.contains(&key);
        let way = |more, less| f32::from(u8::from(held(more))) - f32::from(u8::from(held(less)));
        let ways =
            [way(KeyCode::KeyW, KeyCode::KeyS), way(KeyCode::KeyD, KeyCode::KeyA), way(KeyCode::KeyE, KeyCode::KeyQ)];
        let speed = if held(KeyCode::ShiftLeft) { SPEED * RUN } else { SPEED };
        let faster = if held(KeyCode::KeyT) { HASTE } else { 1.0 };
        self.viewpoint.walk(ways, passed * speed);
        self.clock.go_on(passed, faster);
        passed
    }

    fn draw(&mut self) -> Result<()> {
        let passed = self.go_on();
        let Some(screen) = &self.screen else { return Ok(()) };
        let begin = Instant::now();
        let moment = self.scene.moment(self.clock.hour)?;
        (self.lights.sun, self.lights.ambient) = (moment.sun, moment.ambient);
        let view = self.viewpoint.camera([screen.config.width, screen.config.height]);
        let colors = self.library.color_table(moment.image_space.colors.as_deref());
        self.clouds.go_on(passed, view.position, moment.wind);
        let shot = Shot {
            view: &view,
            lights: &self.lights,
            moment: &moment,
            seconds: self.clock.seconds,
            passed,
            clouds: &self.clouds,
            colors: &colors,
        };
        let (commands, picture) = self.canvas.draw(self.library, self.things.0, self.things.1, &shot)?;
        let cost = begin.elapsed();
        self.costs.count += 1;
        self.costs.all += cost;
        self.costs.most = self.costs.most.max(cost);
        screen.show(self.card, commands, &picture);
        screen.window.request_redraw();
        Ok(())
    }

    /// Lets the mouse turn the view, or not any more.
    fn look(&mut self, looks: bool) {
        let Some(Screen { window, .. }) = &self.screen else { return };
        // Some systems can only keep the pointer in the window, others only where it is.
        let held = [CursorGrabMode::Locked, CursorGrabMode::Confined];
        self.looks = looks && held.into_iter().any(|mode| window.set_cursor_grab(mode).is_ok());
        if !self.looks {
            // It may not be held at all.
            _ = window.set_cursor_grab(CursorGrabMode::None);
        }
        window.set_cursor_visible(!self.looks);
    }

    /// Ends the walk if something did not work.
    fn check(&mut self, events: &ActiveEventLoop, result: Result<()>) {
        if let Err(problem) = result {
            self.problem = Some(problem);
            events.exit();
        }
    }
}

impl ApplicationHandler for Walk<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        let screen = Screen::new(self.card, events, &self.window).map(|screen| {
            self.canvas.resize([screen.config.width, screen.config.height]);
            self.last = Instant::now();
            // Not every system asks for the first picture.
            screen.window.request_redraw();
            self.screen = Some(screen);
        });
        self.check(events, screen);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => {
                let drawn = self.draw();
                self.check(events, drawn);
            }
            WindowEvent::Resized(PhysicalSize { width: width @ 1.., height: height @ 1.. }) => {
                let Some(screen) = &mut self.screen else { return };
                (screen.config.width, screen.config.height) = (width, height);
                screen.surface.configure(&self.card.device, &screen.config);
                self.canvas.resize([width, height]);
            }
            WindowEvent::Focused(false) => {
                self.held.clear();
                self.look(false);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => self.look(true),
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(key), state, repeat: false, .. },
                ..
            } => match (key, state) {
                (KeyCode::Escape, ElementState::Pressed) if self.looks => self.look(false),
                (KeyCode::Escape, ElementState::Pressed) => events.exit(),
                (_, ElementState::Pressed) => _ = self.held.insert(key),
                (_, ElementState::Released) => _ = self.held.remove(&key),
            },
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        /// How far the view turns for a step of the mouse.
        const TURN: f64 = 0.002;
        if let (true, DeviceEvent::MouseMotion { delta: (right, down) }) = (self.looks, event) {
            self.viewpoint.turn((right * TURN) as f32, (down * TURN) as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_as_the_player_wants_it() {
        let usual = attributes(&WindowSettings::default());
        assert_eq!(usual.inner_size, Some(PhysicalSize::new(1280, 720).into()));
        assert!(usual.decorations && usual.fullscreen.is_none());
        let settings =
            WindowSettings { width: 2560, height: -3, fills_screen: true, is_borderless: true, is_maximized: true };
        let window = attributes(&settings);
        assert_eq!(window.inner_size, Some(PhysicalSize::new(2560, 720).into()));
        assert!(window.maximized && !window.decorations && window.fullscreen.is_some());
    }

    #[test]
    fn days_go_by_faster_than_outside() {
        let mut clock = Clock { hour: 23.5, scale: 20.0, seconds: 0.0 };
        // An hour of the game is 3 minutes.
        clock.go_on(180.0, 1.0);
        assert!((clock.hour - 0.5).abs() < 1e-5, "{clock:?}");
        clock.go_on(1.8, 100.0);
        assert!((clock.hour - 1.5).abs() < 1e-5, "{clock:?}");
        // What moves is not in a hurry.
        assert_eq!(clock.seconds, 181.8);
    }
}
