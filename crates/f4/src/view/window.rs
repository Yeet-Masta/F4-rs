//! A window in which one plays.

use std::{io::Write, sync::Arc, time::Instant};

use anyhow::{Context, Result};
use f4_game::{Game, Picture, Screen};
use f4_platform::input::hardware::Devices;
use wgpu::{util::TextureBlitter, *};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::ActiveEventLoop,
    window::{CursorGrabMode, Fullscreen, Window, WindowAttributes, WindowId},
};

use super::{
    card::Card,
    costs::{Costs, Measured},
    load::WindowSettings,
    viewer::Viewer,
};

/// The game in a window.
pub struct Walk<'scope, 'env, 'a: 'scope> {
    card: &'a Card,
    game: Game,
    viewer: Viewer<'scope, 'env, 'a>,
    window: WindowSettings,
    pane: Option<Pane>,
    devices: Devices,
    /// Whether the mouse turns the view.
    looks: bool,
    last: Instant,
    costs: Costs,
    problem: Option<anyhow::Error>,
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
struct Pane {
    window: Arc<Window>,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    blitter: TextureBlitter,
}

impl Pane {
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

/// A window that gets the next picture of the game.
struct Front<'f, 'scope, 'env, 'a: 'scope> {
    viewer: &'f mut Viewer<'scope, 'env, 'a>,
    card: &'a Card,
    pane: &'f Pane,
    costs: &'f mut Costs,
    frame: Measured,
}

impl Screen for Front<'_, '_, '_, '_> {
    type Error = anyhow::Error;

    fn show(&mut self, picture: &Picture<'_>) -> Result<()> {
        let (commands, image) = self.viewer.draw(picture)?;
        // What comes now waits for the screen.
        let cost = self.frame.so_far();
        self.costs.add(cost, cost, picture.has_arrived);
        self.pane.show(self.card, commands, &image);
        Ok(())
    }
}

impl<'scope, 'env, 'a: 'scope> Walk<'scope, 'env, 'a> {
    /// A walk that has not begun.
    pub fn new(
        card: &'a Card,
        game: Game,
        viewer: Viewer<'scope, 'env, 'a>,
        (window, devices): (WindowSettings, Devices),
    ) -> Self {
        Self {
            card,
            game,
            viewer,
            window,
            pane: None,
            devices,
            looks: false,
            last: Instant::now(),
            costs: Costs::default(),
            problem: None,
        }
    }

    /// Says how it went after the window is closed.
    pub fn finish(self, out: &mut impl Write) -> Result<()> {
        writeln!(out, "{}", self.costs)?;
        self.viewer.report(out)?;
        writeln!(out, "left at {} at {:.1} hours", self.game.viewpoint, self.game.calendar.hour)?;
        self.problem.map_or(Ok(()), Err)
    }

    /// Lets the game go on by the time since the last picture, and shows it.
    fn go_on(&mut self, events: &ActiveEventLoop) -> Result<()> {
        /// Nobody wants to jump after a pause.
        const LONGEST: f32 = 0.1;
        let Some(pane) = &self.pane else { return Ok(()) };
        let now = Instant::now();
        let passed = (now - self.last).as_secs_f32().min(LONGEST);
        self.last = now;
        let (viewer, costs) = (&mut self.viewer, &mut self.costs);
        let mut front = Front { viewer, card: self.card, pane, costs, frame: Measured::begin() };
        self.game.frame(passed, &mut self.devices, &mut front)?;
        pane.window.request_redraw();
        if self.game.wants_to_leave {
            // The first time only lets go of the mouse.
            if self.looks { self.look(false) } else { events.exit() }
        }
        Ok(())
    }

    /// Lets the mouse turn the view, or not any more.
    fn look(&mut self, looks: bool) {
        let Some(Pane { window, .. }) = &self.pane else { return };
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

impl ApplicationHandler for Walk<'_, '_, '_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        let pane = Pane::new(self.card, events, &self.window).map(|pane| {
            self.viewer.resize([pane.config.width, pane.config.height]);
            self.last = Instant::now();
            // Not every system asks for the first picture.
            pane.window.request_redraw();
            self.pane = Some(pane);
        });
        self.check(events, pane);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        self.devices.window_event(&event);
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => {
                let drawn = self.go_on(events);
                self.check(events, drawn);
            }
            WindowEvent::Resized(PhysicalSize { width: width @ 1.., height: height @ 1.. }) => {
                let Some(pane) = &mut self.pane else { return };
                (pane.config.width, pane.config.height) = (width, height);
                pane.surface.configure(&self.card.device, &pane.config);
                self.viewer.resize([width, height]);
            }
            WindowEvent::Focused(false) => self.look(false),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => self.look(true),
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if self.looks {
            self.devices.device_event(&event);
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
}
