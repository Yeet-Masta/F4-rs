//! The mouse in menus.
//!
//! A [`Cursor`] has a place whether one sees it or not. What one sees is a menu of its own, [`CursorMenu`], above all
//! others. It opens and closes with the menus that want it, see [`Features::SHOWS_CURSOR`].

use std::{mem, sync::LazyLock};

use f4_core::name::Name;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use crate::{
    menu::{Behavior, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Input, Value},
    stack::{Surroundings, names},
};

/// Settings for the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// `fGamepadCursorSpeed:Interface`: how far a stick moves the mouse in a second, in pixels.
    pub gamepad_speed: f32,
    /// `fGamepadCursorDeadzone:Interface`: how far a stick has to be from its middle to count.
    pub gamepad_deadzone: f32,
    /// `iGamepadCursorMouseOverride:Interface`: how many pixels the mouse may shake while a gamepad is connected.
    pub mouse_tolerance: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { gamepad_speed: 1400.0, gamepad_deadzone: 0.07, mouse_tolerance: 1 }
    }
}

/// Parts of the screen, at each side, that the mouse cannot enter. 1 is the whole width or height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margins {
    /// At the left and at the top.
    pub before: [f32; 2],
    /// At the right and at the bottom.
    pub behind: [f32; 2],
}

/// Where the mouse is, and where it can go. All places are in pixels, to the right and down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cursor {
    /// How fast a stick moves it, and how it gets on with a gamepad.
    pub settings: Settings,
    /// A speed that a menu has in the place of [`Settings::gamepad_speed`]. It has to take it away again.
    pub own_speed: Option<f32>,
    /// Whether the mouse of somebody with a gamepad moves it too, if it goes farther than it may shake.
    pub follows_mouse_beside_gamepad: bool,
    /// Whether the system has to put its own pointer where this one is. Whoever does that sets it back.
    pub moves_pointer: bool,
    position: [i32; 2],
    first: [i32; 2],
    last: [i32; 2],
    margins: Margins,
    /// How many menus show it.
    shown_by: u32,
    /// What movies have to learn.
    movements: Vec<Input>,
}

impl Cursor {
    /// Where it is.
    pub fn position(&self) -> [i32; 2] {
        self.position
    }

    /// Where it cannot go.
    pub fn margins(&self) -> Margins {
        self.margins
    }

    /// Sets how large the screen is, and puts it into the middle.
    pub fn set_bounds(&mut self, first: [i32; 2], last: [i32; 2]) {
        (self.first, self.last) = (first, last);
        self.center();
    }

    /// Puts it into the middle of where it can go.
    pub fn center(&mut self) {
        let middle = self.limits().map(|(lowest, highest)| highest.wrapping_add(lowest) / 2);
        self.move_to(middle);
    }

    /// Puts it into the middle of the screen, or as near as it can go, and takes the system's pointer along.
    pub fn center_on_screen(&mut self) {
        self.move_to([0, 1].map(|axis| self.last[axis].wrapping_add(self.first[axis]) / 2));
        self.moves_pointer = true;
    }

    /// Puts it somewhere, or as near as it can go.
    pub fn move_to(&mut self, position: [i32; 2]) {
        let limits = self.limits();
        // The highest place counts more if the margins leave nothing.
        self.position = [0, 1].map(|axis| {
            let (lowest, highest) = limits[axis];
            if position[axis] > highest { highest } else { position[axis].max(lowest) }
        });
        if self.shown_by > 0 {
            self.movements.push(at(self.position));
        }
    }

    /// Follows the system's pointer, which is at `position` now.
    pub fn follow_mouse(&mut self, position: [i32; 2], is_gamepad_connected: bool) {
        let tolerance = self.settings.mouse_tolerance;
        let goes_far =
            [0, 1].into_iter().any(|axis| position[axis].wrapping_sub(self.position[axis]).wrapping_abs() > tolerance);
        if !is_gamepad_connected || (self.follows_mouse_beside_gamepad && goes_far) {
            self.move_to(position);
        }
    }

    /// Follows a stick that is this far to the right and up, for a while in seconds.
    pub fn follow_stick(&mut self, stick: [f32; 2], seconds: f32) {
        let [right, up] = stick;
        let way = [right, -up].map(|way| if way.abs() >= self.settings.gamepad_deadzone { way } else { 0.0 });
        let speed = self.own_speed.unwrap_or(self.settings.gamepad_speed);
        let [x, y] = self.position;
        let moved = |from: i32, way: f32| truncated(seconds * way * speed + from as f32);
        self.move_to([moved(x, way[0]), moved(y, way[1])]);
    }

    /// Keeps it out of these parts of the screen.
    pub fn set_margins(&mut self, margins: Margins) {
        self.margins = margins;
        self.move_to(self.position);
    }

    /// Keeps it inside of an area. This must lie within the bounds: the original has no useful result for others.
    pub fn keep_within(&mut self, corner: [u32; 2], size: [u32; 2]) {
        for axis in [0, 1] {
            let (first, last) = (self.first[axis].cast_unsigned(), self.last[axis].cast_unsigned());
            let part = 1.0 / last.wrapping_sub(first).cast_signed() as f32;
            self.margins.before[axis] = corner[axis].wrapping_sub(first) as f32 * part;
            self.margins.behind[axis] = last.wrapping_sub(corner[axis]).wrapping_sub(size[axis]) as f32 * part;
        }
        self.move_to(self.position);
    }

    /// Lets it go everywhere. It stays where it is.
    pub fn clear_margins(&mut self) {
        self.margins = Margins::default();
    }

    /// Tells movies where it is, if somebody shows it.
    pub fn refresh(&mut self) {
        if self.shown_by > 0 {
            self.movements.push(at(self.position));
        }
    }

    /// Says that one menu more shows it. Movies learn where it is.
    pub fn show(&mut self) {
        self.shown_by = self.shown_by.saturating_add(1);
        self.refresh();
    }

    /// Says that one menu less shows it. After the last one, it is nowhere for movies.
    pub fn hide(&mut self) {
        /// A place outside of every movie.
        const NOWHERE: [i32; 2] = [-1, -1];

        if self.shown_by == 1 {
            self.movements.push(at(NOWHERE));
        }
        self.shown_by = self.shown_by.saturating_sub(1);
    }

    /// Takes the movements that no movie knows yet.
    pub(crate) fn take_movements(&mut self) -> impl Iterator<Item = Input> + use<> {
        mem::take(&mut self.movements).into_iter()
    }

    /// The lowest and the highest place that it can go to, to the right and down.
    fn limits(&self) -> [(i32, i32); 2] {
        [0, 1].map(|axis| {
            let (first, last) = (self.first[axis], self.last[axis]);
            let length = last.wrapping_sub(first) as f32;
            let lowest = truncated(length * self.margins.before[axis] + first as f32);
            let highest = truncated(last as f32 - length * self.margins.behind[axis]);
            (lowest, highest)
        })
    }
}

fn at(position: [i32; 2]) -> Input {
    Input::MouseMoved(position.map(|place| place as f32))
}

/// Cuts off what comes after the point, as processors do: what does not fit is the lowest number.
fn truncated(value: f32) -> i32 {
    const TOO_HIGH: f32 = 2_147_483_648.0;
    if (-TOO_HIGH..TOO_HIGH).contains(&value) { value as i32 } else { i32::MIN }
}

/// The picture of the mouse.
///
/// Its messages say [where](place) it is drawn. They come from the stack, when another menu is on top.
#[derive(Clone, Copy, Debug, Default)]
pub struct CursorMenu;

impl CursorMenu {
    /// Describes the menu `CursorMenu` of the game.
    pub fn kind<E: Surroundings>() -> MenuKind<E> {
        let features = Features::ALLOWS_SAVING | Features::LEFT_OUT_OF_PICTURE;
        let functions: [&str; 0] = [];
        MenuKind::new("CursorMenu", "root1.Cursor_mc", Depth::Cursor, features, functions, |_| Box::new(Self))
    }
}

impl<E: Surroundings> Menu<E> for CursorMenu {
    fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, E>) -> Value {
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => {
                reach.cursor.show();
                refresh_keys(reach.engine);
                follow(reach.behavior, &message.payload);
            }
            MessageKind::ShowAgain => follow(reach.behavior, &message.payload),
            // What is meant for the menu on top is not for this one.
            MessageKind::Update if message.menu == *names::CURSOR => {
                refresh_keys(reach.engine);
                follow(reach.behavior, &message.payload);
            }
            MessageKind::Hide => {
                reach.cursor.hide();
                while reach.engine.remove_keys(Context::Cursor) {}
            }
            MessageKind::ForceHide => reach.cursor.hide(),
            MessageKind::Update
            | MessageKind::InventoryUpdate
            | MessageKind::InputDeviceChanged
            | MessageKind::Custom => {}
        }
        Reaction::PassOn
    }

    fn point(&mut self, _: Input, _: &mut Reach<'_, E>) -> Reaction {
        Reaction::PassOn
    }
}

/// Lets a stick move the mouse, unless it does already in what the player does now.
fn refresh_keys(engine: &mut impl Surroundings) {
    static MOVE: LazyLock<Name> = LazyLock::new(|| Name::new("Cursor"));

    while engine.remove_keys(Context::Cursor) {}
    if !engine.has_button_for(*MOVE) {
        engine.add_keys(Context::Cursor);
    }
}

/// What the picture of the mouse has to know of the menu that wants it: where it is drawn, if that is its business.
pub(crate) fn place(menu: &Behavior) -> Payload {
    if !menu.features.contains(Features::DRAWS_CURSOR) {
        return Payload::None;
    }
    match menu.surface {
        Surface::Screen => Payload::Bool(false),
        Surface::Model(name) => Payload::Named(name, Box::new(Payload::Bool(true))),
    }
}

/// Goes where a [message](place) says.
fn follow(cursor: &mut Behavior, place: &Payload) {
    match place {
        Payload::Bool(false) => cursor.surface = Surface::Screen,
        Payload::Named(name, _) => cursor.surface = Surface::Model(*name),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{Cursor, Input, Margins};

    #[test]
    fn it_stays_out_of_its_margins_and_tells_movies_while_it_is_shown() {
        let mut cursor = Cursor::default();
        cursor.set_bounds([0, 0], [1000, 500]);
        assert_eq!(cursor.position(), [500, 250]);
        cursor.set_margins(Margins { before: [0.25, 0.0], behind: [0.25, 0.5] });
        cursor.move_to([900, 400]);
        assert_eq!(cursor.position(), [750, 250]);
        assert_eq!(cursor.take_movements().count(), 0);

        cursor.show();
        cursor.move_to([0, 0]);
        cursor.hide();
        let movements = [[750.0, 250.0], [250.0, 0.0], [-1.0, -1.0]].map(Input::MouseMoved);
        assert!(cursor.take_movements().eq(movements));
    }

    #[test]
    fn a_stick_moves_it_by_its_speed() {
        let mut cursor = Cursor::default();
        cursor.set_bounds([0, 0], [1000, 1000]);
        // Up is a smaller number, and 0.05 is too near the middle of the stick.
        cursor.follow_stick([0.05, 0.5], 0.1);
        assert_eq!(cursor.position(), [500, 430]);
        cursor.own_speed = Some(100.0);
        cursor.follow_stick([1.0, 0.0], 0.5);
        assert_eq!(cursor.position(), [550, 430]);
    }
}
