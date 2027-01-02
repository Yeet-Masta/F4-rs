//! Questions about the player alone.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_forms::{Any, Link, region::Region};
use f4_world::ReferenceKey;

use super::{Function, Player, form, number, one, reference, two};

/// What these questions have to know.
pub trait PlayerState: Player {
    /// Whether the player sleeps or waits.
    fn is_asleep(&self) -> bool;

    /// Whether the player feeds on somebody, as vampires do.
    fn feeds_as_vampire(&self) -> bool;

    /// Whether the player is about to come to another place.
    fn travel(&self) -> TravelState;

    /// Whether any of the controls with these bits works.
    fn are_controls_enabled(&self, controls: u32) -> bool;

    /// A number of the statistics that the player sees, by the checksum of its name.
    fn statistic(&self, checksum: u32) -> Option<i32>;

    /// The number of what the player did last that others may react to, or 0.
    fn last_action(&self) -> i32;

    /// Whether others can still react to an action of the player, by its number.
    fn is_action_recent(&self, action: i32) -> bool;

    /// What the player carries in front of them.
    fn carried(&self) -> Option<ReferenceKey>;

    /// Whether the player knows something, such as an effect of an ingredient.
    fn knows(&self, form: Link<Any>) -> bool;

    /// The regions that the cell of the player is in.
    fn regions(&self) -> Vec<Link<Region>>;

    /// How many companions the player has.
    fn companions(&self) -> i32;

    /// Whether one sees the player from behind.
    fn is_seen_from_behind(&self) -> bool;

    /// Whether the shots of V.A.T.S. go on.
    fn is_in_vats(&self) -> bool;

    /// What the camera goes back to after the shots of V.A.T.S., if it shows them now.
    fn camera_after_vats(&self) -> Option<CameraAfterVats>;
}

/// Whether the player is about to come to another place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TravelState {
    /// Whether they go through a door that leads to another cell.
    pub changes_cell: bool,
    /// Whether they are put somewhere else.
    pub is_moved: bool,
}

impl TravelState {
    fn is_on_the_way(self) -> bool {
        self.changes_cell || self.is_moved
    }
}

/// What the camera goes back to after the shots of V.A.T.S.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CameraAfterVats {
    /// The eyes of the player.
    FirstPerson,
    /// Anything else.
    Other,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: PlayerState>(id: u16) -> Option<Function<W>> {
    Some(match id {
        98 => alone::<W>("GetPlayerControlsDisabled", are_controls_enabled).with(two(Number, Number)),
        117 => alone::<W>("IsPlayerInRegion", is_in_region).with(one(Form)),
        175 => alone::<W>("IsPCSleeping", |world, _| world.is_asleep()),
        226 => alone::<W>("GetVampireFeed", |world, question| {
            question.subject == Some(world.player().into()) && world.feeds_as_vampire()
        }),
        312 => Function::<W>::asked("GetPCMiscStat", |world, question| {
            world.statistic(number(question, 0)).map_or(0.0, |count| count as f32)
        })
        .with(one(Number))
        .without_subject(),
        358 => alone::<W>("IsPlayerMovingIntoNewSpace", |world, _| world.travel().is_on_the_way()),
        367 => Function::<W>::asked("GetLastPlayerAction", |world, _| world.last_action() as f32).without_subject(),
        368 => alone::<W>("IsPlayerActionActive", |world, question| world.is_action_recent(number(question, 0) as i32))
            .with(one(Number)),
        391 => alone::<W>("IsPC1stPerson", is_first_person),
        454 => Function::<W>::asked("GetPlayerTeammateCount", |world, _| world.companions() as f32).without_subject(),
        463 => alone::<W>("IsPlayerGrabbedRef", |world, question| {
            reference(question, 0).is_some_and(|thing| world.carried() == Some(thing))
        })
        .with(one(Reference)),
        493 => alone::<W>("PlayerKnows", |world, question| form(question, 0).is_some_and(|thing| world.knows(thing)))
            .with(one(Form)),
        // The program is the one for PCs, not for a console.
        521 => alone::<W>("IsWindowsPC", |_, _| true),
        // The original has no answer but this one.
        530 => alone::<W>("GetXPForNextLevel", |_, _| false),
        _ => return None,
    })
}

/// A function that is about the player, whoever else is there.
const fn alone<W: PlayerState>(name: &'static str, is_true: fn(&W, &Question<'_>) -> bool) -> Function<W> {
    Function::whether_asked(name, is_true).without_subject()
}

/// Despite the name of the function, it says whether the controls work, as in the original.
fn are_controls_enabled(world: &impl PlayerState, question: &Question<'_>) -> bool {
    world.are_controls_enabled(number(question, 0))
}

/// Who is on the way to another place is in no region.
fn is_in_region(world: &impl PlayerState, question: &Question<'_>) -> bool {
    form(question, 0).is_some_and(|region| !world.travel().is_on_the_way() && world.regions().contains(&region))
}

fn is_first_person(world: &impl PlayerState, _: &Question<'_>) -> bool {
    if world.is_in_vats() {
        world.camera_after_vats() == Some(CameraAfterVats::FirstPerson)
    } else {
        !world.is_seen_from_behind()
    }
}
