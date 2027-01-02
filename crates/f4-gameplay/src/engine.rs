//! Everything that scripts and menus can work on.

use std::sync::Arc;

use f4_forms::Forms;
use f4_physics::{Event, Physics};
use f4_script::Request;
use f4_world::{Clock, Message, References, calendar::Calendar, cells::Cells, weather::Course};

use crate::{
    commands::{anew::Tools, display::Display},
    people::{Inventories, People},
    saved::Globals,
    statistics::Statistics,
};

/// The state of the running game, one field for each of its parts.
///
/// Functions for scripts and menus get all of it. Everything else takes only the fields that it needs, so that one
/// can see what it changes, and jobs with different fields can run side by side.
///
/// What is above this crate is not in here. Scripts and menus are told something through the lists of
/// [requests](Self::requests) and [messages](Self::messages). Whoever runs them lends them this, so they cannot be in
/// it themselves.
#[derive(Default)]
pub struct Engine {
    /// What the plugins say. Nothing changes it after loading, so others can read it at any time.
    pub forms: Arc<Forms>,
    /// Seconds of play, by which people wait and remember.
    pub clock: Clock,
    /// What time it is in the world.
    pub calendar: Calendar,
    /// The values that global variables have now.
    pub globals: Globals,
    /// What the player did so far, in numbers.
    pub statistics: Statistics,
    /// Which weather there is, and which one comes.
    pub weather: Course,
    /// What is in the world now.
    pub references: References,
    /// The cells around the player, and what is remembered about the others.
    pub cells: Cells,
    /// How everybody is, and who they are.
    pub people: People,
    /// What people have, and what is in containers.
    pub inventories: Inventories,
    /// The world of physics that the player is in, if they are in one.
    pub physics: Option<Box<dyn Physics>>,
    /// What happened in the last steps of physics. Each frame begins with an empty list.
    pub physics_events: Vec<Event>,
    /// What scripts are asked for.
    pub requests: Vec<Request>,
    /// What menus are told.
    pub messages: Vec<Message>,
    /// What somebody has changed in the console about what one sees and hears.
    pub display: Display,
    /// What somebody who looks for an error wants to see.
    pub tools: Tools,
}

/// Jobs that run side by side borrow fields of it.
const _: () = {
    const fn can_be_shared<T: Send + Sync>() {}
    can_be_shared::<Engine>();
};
