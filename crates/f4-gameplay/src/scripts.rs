//! What scripts can ask of the game: a file for each class with its functions.
//!
//! The functions work on any part of the game that says what they need, in a small trait for each class. All of them
//! build on [`Basics`]. [`add_small_classes`] adds those of the classes whose functions are all here:
//!
//! | File | Classes | Trait |
//! |---|---|---|
//! | [`encounter_zone`] | `EncounterZone` | [`ZonePeople`](encounter_zone::ZonePeople) |
//! | [`form`] | `Form` | [`FormFacts`](form::FormFacts) |
//! | [`form_list`] | `FormList` | [`ChangingLists`](form_list::ChangingLists) |
//! | [`global_variable`] | `GlobalVariable` | [`Variables`](global_variable::Variables) |
//! | [`instance_naming_rules`] | `InstanceNamingRules` | [`ChangingRules`](instance_naming_rules::ChangingRules) |
//! | [`keyword`] | `Keyword` | [`StoryTeller`](keyword::StoryTeller) |
//! | [`leveled_list`] | `LeveledActor`, `LeveledItem`, `LeveledSpell` | [`ChangingLeveledLists`](leveled_list::ChangingLeveledLists) |
//! | [`message`] | `Message` | [`Screen`](message::Screen) |
//! | [`terminal`] | `Terminal` | [`Pipboy`](terminal::Pipboy) |
//! | [`topic`], [`topic_info`] | `Topic`, `TopicInfo` | [`Talk`](topic::Talk) |
//! | [`utility`] | `Utility` | [`TimeAndChance`](utility::TimeAndChance) |
//! | [`weapon`] | `Weapon` | [`Shooting`](weapon::Shooting) |
//! | [`activator`], [`furniture`], [`math`], [`misc_object`], [`package`] | as the files | none |

pub mod activator;
pub mod actor;
pub mod classes;
pub mod debug;
pub mod encounter_zone;
pub mod form;
pub mod form_list;
pub mod frame;
pub mod furniture;
pub mod global_variable;
pub mod instance_naming_rules;
pub mod keyword;
pub mod later;
pub mod leveled_list;
pub mod math;
pub mod message;
pub mod misc_object;
pub mod package;
pub mod reference;
pub mod terminal;
pub mod topic;
pub mod topic_info;
pub mod utility;
pub mod weapon;

use f4_forms::{FormId, Forms, Link};
use f4_script::{Call, Handle, Natives, Object, Request, Surroundings, native::Severity};

use self::{
    encounter_zone::ZonePeople, form::FormFacts, form_list::ChangingLists, global_variable::Variables,
    instance_naming_rules::ChangingRules, keyword::StoryTeller, leveled_list::ChangingLeveledLists, message::Screen,
    terminal::Pipboy, topic::Talk, utility::TimeAndChance, weapon::Shooting,
};

/// What the functions of nearly all classes need of the game.
pub trait Basics: Surroundings + 'static {
    /// What the plugins say.
    fn forms(&self) -> &Forms;

    /// What the machine for scripts is asked for. It gets all of it after the function.
    fn requests(&mut self) -> &mut Vec<Request>;
}

/// Adds the functions of all small classes.
///
/// Before the first script runs, the machine has to be [told of them](f4_script::Machine::expect_natives).
pub fn add_small_classes<W>(natives: &mut Natives<W>)
where
    W: ChangingLeveledLists
        + ChangingLists
        + ChangingRules
        + FormFacts
        + Pipboy
        + Screen
        + TimeAndChance
        + Shooting
        + StoryTeller
        + Talk
        + Variables
        + ZonePeople,
{
    activator::add_to(natives);
    encounter_zone::add_to(natives);
    form::add_to(natives);
    form_list::add_to(natives);
    furniture::add_to(natives);
    global_variable::add_to(natives);
    instance_naming_rules::add_to(natives);
    keyword::add_to(natives);
    leveled_list::add_to(natives);
    math::add_to(natives);
    message::add_to(natives);
    misc_object::add_to(natives);
    package::add_to(natives);
    terminal::add_to(natives);
    topic::add_to(natives);
    topic_info::add_to(natives);
    utility::add_to(natives);
    weapon::add_to(natives);
}

/// The number of a form or a reference.
fn number<K>(object: Object<K>) -> Option<FormId> {
    match object.handle {
        Handle::Form(form) => Some(form),
        Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
    }
}

/// The form that a script gave, if it gave one.
fn link<K, T>(object: Option<Object<K>>) -> Option<Link<T>> {
    number(object?).map(Link::new)
}

/// What scripts get for a form or a reference, if there is one.
fn object<K, T>(form: Option<Link<T>>) -> Option<Object<K>> {
    form.map(|form| Object::new(Handle::Form(form.id)))
}

/// A number without its fraction. What does not fit becomes the lowest one, as on x86.
fn whole(number: f32) -> i32 {
    const LIMIT: f32 = 2_147_483_648.0;
    if number.abs() < LIMIT { number as i32 } else { i32::MIN }
}

/// Writes into the log that something is wrong with a form.
fn complain_about(call: &mut Call<'_>, world: &impl Surroundings, form: FormId, text: &str) {
    call.complain(Severity::Error, format!("{}: {text}.", world.describe(Some(Handle::Form(form)))));
}
