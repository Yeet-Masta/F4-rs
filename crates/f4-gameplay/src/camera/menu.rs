//! The small movement of the camera while the menu with the four directions is open.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use f4_core::settings::settings;
use glam::{Mat3, Quat, Vec2};

use super::{Frame, field_of_view::FieldOfView, turned};

settings! {
    /// The small movement of the camera while the menu with the four directions is open.
    pub struct MenuSettings {
        /// How far it turns to a side, in radians.
        angle: f32 = Ini("fTweenCamRotAngle:Camera", 0.05),
        /// How fast it turns.
        speed: f32 = Ini("fTweenCamRotSpeed:Camera", 4.0),
        /// How fast it turns back when the menu closes.
        closing_speed: f32 = Ini("fTweenCamRotClosingSpeed:Camera", 10.0),
        /// By how many degrees more one sees.
        width: f32 = Ini("fTweenCamZoomFOVMod:Camera", 10.0),
        /// How fast that changes, in degrees for each second.
        width_speed: f32 = Ini("fTweenCamZoomSpeed:Camera", 25.0),
    }
}

/// What is chosen in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Nothing.
    None,
    /// The entry above.
    Up,
    /// The entry on the left.
    Left,
    /// The entry on the right.
    Right,
    /// The entry below.
    Down,
    /// The entry above, after it was chosen: the camera looks up to the sky.
    Sky,
}

/// The view while the menu is open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Menu {
    /// How the camera was turned before.
    pub start: Quat,
    start_width: f32,
    /// How far it is turned now: down, and to the right.
    angles: Vec2,
    angles_goal: Vec2,
    width: f32,
    width_goal: f32,
    pub is_closing: bool,
}

impl Menu {
    pub fn begin(&mut self, settings: &MenuSettings, width: f32) {
        *self = Self { start: self.start, start_width: width, width_goal: settings.width, ..Self::default() };
    }

    pub fn end(&self, fov: &mut FieldOfView) {
        fov.world = self.start_width;
    }

    /// Turns the camera a bit towards an entry.
    pub fn choose(&mut self, settings: &MenuSettings, direction: Direction) {
        let angle = settings.angle;
        self.angles_goal = match direction {
            Direction::None => Vec2::ZERO,
            Direction::Up => Vec2::new(-angle, 0.0),
            Direction::Down => Vec2::new(angle, 0.0),
            Direction::Left => Vec2::new(0.0, -angle),
            Direction::Right => Vec2::new(0.0, angle),
            Direction::Sky => {
                let up = Mat3::from_quat(self.start).y_axis.z;
                let up = if up > -1.0 { if up < 1.0 { up.asin() } else { FRAC_PI_2 } } else { -FRAC_PI_2 };
                let missing = FRAC_PI_4 - up;
                Vec2::new(if up < missing { -missing } else { self.angles.x }, 0.0)
            }
        };
    }

    /// Comes back to where the camera was. The view ends when it is there.
    pub fn close(&mut self) {
        if !self.is_closing {
            self.is_closing = true;
            self.width_goal = 0.0;
            self.angles_goal = Vec2::ZERO;
        }
    }

    /// Lets time pass. Gives how the camera is turned, and whether the view is over.
    pub fn update(&mut self, settings: &MenuSettings, frame: &Frame<'_>, fov: &mut FieldOfView) -> (Quat, bool) {
        let seconds = frame.real_seconds;
        if self.angles != self.angles_goal {
            let speed = if self.is_closing { settings.closing_speed } else { settings.speed };
            let way = self.angles_goal - self.angles;
            let step = way * seconds * speed;
            if step.length_squared() > way.length_squared() {
                self.angles = self.angles_goal;
            } else {
                self.angles += step;
            }
        }
        let step = settings.width_speed * seconds;
        let way = self.width_goal - self.width;
        if step.abs() > way.abs() {
            self.width = self.width_goal;
        } else if way != 0.0 {
            self.width += if way < 0.0 { -step } else { step };
        }
        fov.world = self.start_width + self.width;
        let is_over = self.is_closing && self.width == self.width_goal;
        if is_over {
            self.is_closing = false;
        }
        (self.turn(), is_over)
    }

    /// How the camera is turned.
    pub fn turn(&self) -> Quat {
        self.start * turned(self.angles.x, 0.0, self.angles.y)
    }
}
