//! Our game behind the pages: whatever [`Host`] has beyond what they ask for is not there.

use f4_core::{name::Name, random::Random};
use f4_platform::input::controls::Context;
use f4_ui::{
    Movie,
    cursor::Cursor,
    menu::{Behavior, Depth, Features, Reach, Surface},
    pipboy::{
        Pipboy,
        arm::{Effect, Gesture, Wearer},
        menu::{Host, Request},
    },
    stack::{Change, Surroundings},
};
use f4_world::Message;

/// A made-up part of the game, with the Pip-Boy beside it.
pub struct Engine<W> {
    pub world: W,
    pub pipboy: Pipboy,
    /// What the player does with the Pip-Boy.
    pub gestures: Vec<Gesture>,
}

impl<W> Engine<W> {
    pub fn new(world: W) -> Self {
        Self { world, pipboy: Pipboy::default(), gestures: Vec::new() }
    }

    /// Lets a page do something with its movie.
    pub fn reach<R>(&mut self, movie: &mut dyn Movie, work: impl FnOnce(&mut Reach<'_, Self>) -> R) -> R {
        let mut behavior = Behavior {
            depth: Depth::Pipboy,
            features: Features::empty(),
            keys: None,
            surface: Surface::Screen,
            is_hidden: false,
        };
        let mut cursor = Cursor::default();
        work(&mut Reach {
            movie,
            engine: self,
            behavior: &mut behavior,
            cursor: &mut cursor,
            open: &[],
            functions: &[],
            added: &[],
        })
    }
}

impl<W> Surroundings for Engine<W> {
    fn messages(&mut self) -> &mut Vec<Message> {
        unreachable!("these pages send none")
    }
    fn add_keys(&mut self, _: Context) {
        unreachable!("these pages have no keys")
    }
    fn remove_keys(&mut self, _: Context) -> bool {
        unreachable!("these pages have no keys")
    }
    fn has_button_for(&self, _: Name) -> bool {
        unreachable!("these pages have no buttons")
    }
    fn uses_gamepad(&self) -> bool {
        unreachable!("these pages do not ask")
    }
    fn tell(&mut self, _: Change) {
        unreachable!("only open menus change something")
    }
}

impl<W> Wearer for Engine<W> {
    fn play(&mut self, gesture: Gesture) -> bool {
        self.gestures.push(gesture);
        true
    }
    fn apply(&mut self, _: Effect) {
        unreachable!("only the arm does")
    }
    fn may_use_pipboy(&self) -> bool {
        unreachable!("these pages do not ask")
    }
    fn is_in_power_armor(&self) -> bool {
        unreachable!("these pages do not ask")
    }
    fn is_light_on(&self) -> bool {
        unreachable!("these pages do not ask")
    }
    fn has_gamepad(&self) -> bool {
        unreachable!("these pages do not ask")
    }
    fn is_open(&self, _: Name) -> bool {
        unreachable!("these pages do not ask")
    }
    fn may_save(&self) -> bool {
        unreachable!("these pages do not ask")
    }
    fn is_camera_near(&self) -> bool {
        unreachable!("these pages do not ask")
    }
    fn now(&self) -> u64 {
        unreachable!("these pages do not ask")
    }
}

impl<W> Host for Engine<W> {
    fn pipboy(&mut self) -> &mut Pipboy {
        &mut self.pipboy
    }
    fn random(&mut self) -> &mut Random {
        unreachable!("nothing here is left to chance")
    }
    fn request(&mut self, _: Request) {
        unreachable!("these pages want nothing of the menu")
    }
    fn touch(&self, _: [i32; 2]) -> Option<[f32; 2]> {
        unreachable!("the menu has the mouse")
    }
}
