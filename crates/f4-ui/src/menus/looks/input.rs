//! What mouse, sticks and keys do in the menu for looks.

use super::{
    Change, Host, LooksMenu, Mode, Stick, body,
    gaze::around_body,
    movie_mode,
    repeat::{self, Press, Repeats},
};
use crate::{
    menu::{Action, Reach},
    movie::{Input, Value},
    names::{GameMenu, Named as _},
};

/// What the player does with their hands.
#[derive(Debug)]
pub(super) struct Hands {
    pub repeats: Repeats,
    /// Whether the left button of the mouse is down.
    is_changing: bool,
    /// Whether the right one is.
    is_turning: bool,
    /// Where the mouse was.
    mouse: [f32; 2],
    /// Where the cursor is that chooses a region, in pixels.
    cursor: [f32; 2],
    /// How large it is.
    pub radius: f32,
}

impl Default for Hands {
    fn default() -> Self {
        Self {
            repeats: Repeats::default(),
            is_changing: false,
            is_turning: false,
            mouse: [0.0; 2],
            cursor: [550.0, 360.0],
            radius: 0.0,
        }
    }
}

impl LooksMenu {
    fn movie_mode<E: Host>(&self, reach: &mut Reach<'_, E>) -> u32 {
        self.read(reach, "menuMode").unsigned()
    }

    fn is_choosing_region<E: Host>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        self.tell(reach, "ShouldMoveCursor", &[]).is_true()
    }

    /// Changes the region that the player has chosen by a movement to the right and down.
    fn sculpt<E: Host>(&mut self, by: [f32; 2], reach: &mut Reach<'_, E>) {
        self.tell(reach, "SculptModeLStickMouse", &by.map(Value::from));
    }

    /// Begins to change the region under the cursor.
    fn begin_to_sculpt<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if self.movie_mode(reach) == movie_mode::FACE {
            self.tell(reach, "SculptMode", &[]);
        }
    }

    fn turn_head<E: Host>(&mut self, yaw: f32, pitch: f32, reach: &mut Reach<'_, E>) {
        self.gaze.turn(yaw, pitch, &reach.engine.turning());
        self.look(reach);
    }

    fn turn_camera<E: Host>(by: f32, reach: &mut Reach<'_, E>) {
        let place = around_body(reach.engine.camera(), by);
        reach.engine.change(Change::TurnCamera(place));
    }

    /// Shows the cursor in the movie, which wants it as parts of the screen.
    pub(super) fn show_cursor<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let size = reach.engine.screen();
        let place = [0, 1].map(|side| Value::from(self.hands.cursor[side] / size[side] as f32));
        self.tell(reach, "SetCursorPosition", &place);
    }

    fn move_cursor<E: Host>(&mut self, place: [f32; 2], reach: &mut Reach<'_, E>) {
        let (size, radius) = (reach.engine.screen(), self.hands.radius);
        self.hands.cursor = [0, 1].map(|side| {
            let most = size[side] as f32 - radius - 1.0;
            if place[side] > most { most } else { place[side].max(radius) }
        });
        self.show_cursor(reach);
        self.pick(reach);
    }

    /// Lets the game find out what is under the cursor.
    pub(super) fn pick<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let with_face = self.mode != Mode::Hair;
        reach.engine.change(Change::PickAt { place: self.hands.cursor, with_face });
    }

    pub(super) fn take_mouse<E: Host>(&mut self, input: Input, reach: &mut Reach<'_, E>) {
        /// What Windows counts for a notch of the wheel. The movie wants it like that.
        const NOTCH: f32 = 120.0;

        match input {
            Input::MouseMoved(place) if !reach.engine.uses_gamepad() => self.move_mouse(place, reach),
            Input::MouseButton { button: 0, is_down } => {
                self.hands.is_changing = is_down;
                self.begin_to_sculpt(reach);
            }
            Input::MouseButton { button: 1, is_down } => self.hands.is_turning = is_down,
            Input::Wheel(by) if self.movie_mode(reach) == movie_mode::SCULPTING => {
                self.tell(reach, "SculptModeMouseWheel", &[(by * NOTCH).into()]);
            }
            Input::MouseMoved(_)
            | Input::MouseButton { .. }
            | Input::Wheel(_)
            | Input::Key { .. }
            | Input::Letter(_) => {}
        }
    }

    fn move_mouse<E: Host>(&mut self, place: [f32; 2], reach: &mut Reach<'_, E>) {
        let before = std::mem::replace(&mut self.hands.mouse, place);
        let [x, y] = [0, 1].map(|side| place[side] - before[side]);
        let turning = reach.engine.turning();
        if self.hands.is_turning {
            if self.movie_mode(reach) == movie_mode::BODY {
                Self::turn_camera(-x * turning.mouse_body, reach);
            } else {
                self.turn_head(x * turning.mouse_yaw, -y * turning.mouse_pitch, reach);
            }
        } else if self.is_choosing_region(reach) {
            self.move_cursor(place, reach);
        } else if self.hands.is_changing && self.read(reach, "sculpting").is_true() {
            self.sculpt([x, y].map(|by| by * turning.mouse_face), reach);
        }
    }

    /// Takes what is down since an earlier frame: sticks, keys, and the left button of the mouse.
    pub(super) fn take_controls<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        if self.hands.is_changing {
            self.begin_to_sculpt(reach);
        }
        for action in reach.engine.take_held() {
            self.take_key(&action, reach);
        }
        for stick in reach.engine.take_sticks() {
            if !reach.is_open(GameMenu::MessageBox.name()) {
                self.take_stick(stick, seconds, reach);
            }
        }
    }

    fn take_stick<E: Host>(&mut self, stick: Stick, seconds: f32, reach: &mut Reach<'_, E>) {
        /// How far a stick turns the camera around the body in a second.
        const AROUND_BODY: f32 = 60.0 * std::f32::consts::PI / 180.0;
        /// How far a stick moves the point for the body in a second, in the width of the triangle.
        const IN_TRIANGLE: f32 = 0.5;

        let is_choosing_region = self.is_choosing_region(reach);
        let is_at_body = self.movie_mode(reach) == movie_mode::BODY;
        let turning = reach.engine.turning();
        match stick {
            Stick::Right([x, _]) if is_at_body => Self::turn_camera(AROUND_BODY * x * seconds, reach),
            Stick::Right([x, y]) => {
                let [yaw, pitch] = [x * x * x * turning.stick_yaw * seconds, y * y * y * turning.stick_pitch * seconds];
                self.turn_head(yaw, pitch, reach);
            }
            Stick::Left([x, y]) if is_at_body => {
                let Some(weight) = self.editor().map(|editor| editor.looks.weight) else { return };
                let mut point = body::point_of(weight);
                point.x += seconds * x * IN_TRIANGLE;
                point.y -= seconds * y * IN_TRIANGLE;
                reach.engine.change(Change::Stand { person: self.person, posture: body::posture(point) });
                self.build(point.to_array(), reach);
            }
            Stick::Left([x, y]) if is_choosing_region => {
                let [left, top] = self.hands.cursor;
                let speed = turning.cursor;
                self.move_cursor([seconds * x * speed + left, top - seconds * y * speed], reach);
            }
            Stick::Left([x, y]) => {
                if self.read(reach, "sculpting").is_true() {
                    let squared = |by: f32| if by >= 0.0 { by * by } else { -(by * by) };
                    self.sculpt([squared(x), -squared(y)], reach);
                }
            }
        }
    }

    /// Takes a key that the movie did not want, and lets it count again and again if it stays down.
    pub(super) fn take_key<E: Host>(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if !self.hands.repeats.takes(&action.name) {
            return false;
        }
        let press = self.hands.repeats.press(action, self.time, &reach.engine.repeating());
        if repeat::is_timed(&action.name) {
            self.set(reach, "BumperDurationHeld", action.held.into());
            if action.is_new() {
                self.set(reach, "BumperJustPressed", true.into());
            }
        }
        if let Press::Counts(key) = press {
            self.tell(reach, "ProcessUserEvent", &[(&*key).into(), false.into()]);
        }
        press != Press::Changed
    }
}
