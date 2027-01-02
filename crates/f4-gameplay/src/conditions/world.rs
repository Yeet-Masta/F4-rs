//! Questions about things, places, quests, time and weather, and about what people do there.
//!
//! | Module | What is asked |
//! |---|---|
//! | [`behavior`] | What people do now, and what they would do |
//! | [`camera`] | The camera, and the picture |
//! | [`commands`] | Commands of the player, and the action for which an idle is looked for |
//! | [`game`] | Global variables, chance, menus and the platform |
//! | [`health`] | Hits, wounds and causes of death |
//! | [`items`] | What somebody or something has in it, and what an item is |
//! | [`locations`] | Cells, worldspaces and locations |
//! | [`motion`] | How somebody moves and lies |
//! | [`objects`] | What something is, and in what state |
//! | [`perks`] | What an entry of a perk is about, and templates of objects |
//! | [`positions`] | Where things are, how far apart, and water |
//! | [`quests`] | Stages of quests, and the event that began one |
//! | [`relations`] | Kinds of relationships, and what the player did wrong |
//! | [`scenes`] | Scenes, talk and persuasion |
//! | [`scripts`] | Variables of scripts |
//! | [`time`] | The time of the day, and time that passes |
//! | [`vats`] | The shot in V.A.T.S. that a perk is about |
//! | [`weather`] | Rain, snow and wind |
//! | [`workshops`] | Workshops of settlements, and building robots |

pub mod behavior;
pub mod camera;
pub mod commands;
pub mod game;
pub mod health;
pub mod items;
pub mod locations;
pub mod motion;
pub mod objects;
pub mod perks;
pub mod positions;
pub mod quests;
pub mod relations;
pub mod scenes;
pub mod scripts;
pub mod time;
pub mod vats;
pub mod weather;
pub mod workshops;

use f4_ai::conditions::{Argument, ParameterKind, Question, Signature};
use f4_formats::plugin::Tag;
use f4_forms::{Any, Link, condition::Condition};

use super::{
    Function, actor, both, form, number, one,
    people::{self, Player},
    reference, subject, truth, two,
};

/// As the game has it, which is a little less than it should be.
const DEGREES_IN_RADIAN: f32 = 57.295_776;

/// Everything that the functions here have to know about the world.
pub trait World:
    behavior::Behavior
    + camera::Camera
    + commands::Commands
    + game::Game
    + health::Health
    + items::Items
    + locations::Places
    + motion::Motion
    + objects::Objects
    + perks::Perks
    + positions::Positions
    + quests::Quests
    + relations::Relations
    + scenes::Scenes
    + scripts::Scripts
    + time::Clock
    + vats::VatsShots
    + weather::Sky
    + workshops::Workshops
{
}

impl<W> World for W where
    W: behavior::Behavior
        + camera::Camera
        + commands::Commands
        + game::Game
        + health::Health
        + items::Items
        + locations::Places
        + motion::Motion
        + objects::Objects
        + perks::Perks
        + positions::Positions
        + quests::Quests
        + relations::Relations
        + scenes::Scenes
        + scripts::Scripts
        + time::Clock
        + vats::VatsShots
        + weather::Sky
        + workshops::Workshops
{
}

/// The function with this number, if it is one of those here.
pub fn function<W: World>(id: u16) -> Option<Function<W>> {
    quests::function(id)
        .or_else(|| objects::function(id))
        .or_else(|| scripts::function(id))
        .or_else(|| game::function(id))
        .or_else(|| locations::function(id))
        .or_else(|| positions::function(id))
        .or_else(|| items::function(id))
        .or_else(|| time::function(id))
        .or_else(|| weather::function(id))
        .or_else(|| scenes::function(id))
        .or_else(|| health::function(id))
        .or_else(|| behavior::function(id))
        .or_else(|| motion::function(id))
        .or_else(|| camera::function(id))
        .or_else(|| commands::function(id))
        .or_else(|| perks::function(id))
        .or_else(|| relations::function(id))
        .or_else(|| vats::function(id))
        .or_else(|| workshops::function(id))
}

/// What the function of a condition wants to know, if it is one of those here.
pub fn signature<W: World>(condition: &Condition) -> Option<Signature> {
    const GET_VATS_VALUE: u16 = 407;

    let mut signature = function::<W>(condition.function)?.signature;
    if condition.function == GET_VATS_VALUE && vats::asks_for_form(condition.parameters[0].number) {
        signature.parameters[1] = Some(ParameterKind::Form);
    }
    Some(signature)
}

/// The text in a parameter.
fn text<'a>(question: &Question<'a>, place: usize) -> Option<&'a str> {
    match question.arguments[place] {
        Argument::Text(text) => Some(text),
        Argument::Nothing | Argument::Reference(_) | Argument::Form(_) | Argument::Number(_) => None,
    }
}

/// The axis in a parameter, which is there as a letter. 0 is X.
fn axis(question: &Question<'_>, place: usize) -> Option<usize> {
    "XYZ".chars().position(|letter| u32::from(letter) == number(question, place))
}

/// Whether a condition means a form: because it names it, or a list of forms that has it.
fn means(world: &impl objects::Objects, named: Link<Any>, form: Link<Any>) -> bool {
    if world.type_of(named) == Some(Tag(*b"FLST")) { world.is_in_list(form, named) } else { named == form }
}

/// A link to the same form, which can be of any type.
fn any<T>(link: Link<T>) -> Link<Any> {
    Link::new(link.id)
}
