//! Questions about what people do now, and about what they would do.

use f4_ai::{
    conditions::{
        ParameterKind::{Form, Number, Reference},
        Question,
    },
    packages::rules::kind::Kind,
};
use f4_forms::{Any, Link, keyword::Keyword, magic::Delivery};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Function, both, form, number, one,
    people::{
        combat::Combat,
        equipment::{Equipment, GunState},
        magic::{Hand, Magic},
    },
    reference, subject, truth,
};

/// What these questions have to know.
pub trait Behavior: Combat + Equipment + Magic {
    /// The step of the package that somebody does now, by its number in the game's list of all steps.
    fn step(&self, actor: ActorKey) -> Option<u8>;

    /// The kind of a package that interrupts what somebody does otherwise.
    fn interrupting_kind(&self, actor: ActorKey) -> Option<Kind>;

    /// Whether the package of a guard warns others about anything of a list.
    fn warns_about(&self, actor: ActorKey, list: Link<Any>) -> bool;

    /// Whether somebody is alert, and has a weapon ready.
    fn is_alert(&self, actor: ActorKey) -> bool;

    /// Whether somebody waits where the player told them.
    fn is_waiting(&self, actor: ActorKey) -> bool;

    /// Whether somebody is where they must not be.
    fn is_trespassing(&self, actor: ActorKey) -> bool;

    /// Whether somebody trades or serves now.
    fn offers_services(&self, actor: ActorKey) -> bool;

    /// Whether somebody has nothing to tell about rumors.
    fn has_no_rumors(&self, actor: ActorKey) -> bool;

    /// Whether somebody would fight for somebody else.
    fn should_help(&self, actor: ActorKey, other: ActorKey) -> bool;

    /// Why somebody would not do what the player wants with something, as a number of the game. They would if it is 0.
    fn refusal(&self, actor: ActorKey, target: ReferenceKey) -> u32;

    /// Whether somebody begins to do what an animation asks for.
    fn is_starting_action(&self, actor: ActorKey) -> bool;

    /// Whether somebody is in the middle of it.
    fn is_in_action(&self, actor: ActorKey) -> bool;

    /// Whether somebody else is in the place with this keyword in the vehicle or the furniture of somebody.
    fn is_seat_occupied(&self, actor: ActorKey, seat: Link<Keyword>) -> bool;

    /// The state of a spell with which somebody protects themselves.
    fn ward(&self, actor: ActorKey) -> Ward;

    /// How a spell gets to its target.
    fn delivery(&self, spell: Link<Any>) -> Option<Delivery>;
}

/// The state of a spell with which somebody protects themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ward {
    /// There is none.
    #[default]
    None,
    /// It stops hits.
    Absorbing,
    /// It broke.
    Broken,
}

impl Ward {
    const ALL: [Self; 3] = [Self::None, Self::Absorbing, Self::Broken];
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Behavior>(id: u16) -> Option<Function<W>> {
    Some(match id {
        91 => Function::<W>::whether("GetIsAlerted", W::is_alert),
        111 => Function::<W>::whether("IsWaiting", W::is_waiting),
        118 => Function::<W>::whether("GetActorAggroRadiusViolated", |world, actor| {
            world.interrupting_kind(actor) == Some(Kind::Guard)
        }),
        132 => Function::<W>::asked("WouldRefuseCommand", |world, question| {
            let asked = subject(world, question).zip(reference(question, 0));
            asked.map_or(0.0, |(actor, target)| world.refusal(actor, target) as f32)
        })
        .with(one(Reference)),
        143 => Function::<W>::how_much("GetCurrentAIProcedure", |world, actor| {
            world.step(actor).map_or(0.0, number_of_step)
        }),
        145 => Function::<W>::whether("IsTrespassing", W::is_trespassing),
        255 => Function::<W>::whether("GetOffersServicesNow", W::offers_services),
        262 => Function::<W>::whether_asked("IsWarningAbout", |world, question| {
            let asked = subject(world, question).zip(form(question, 0));
            asked.is_some_and(|(actor, list)| world.warns_about(actor, list))
        })
        .with(one(Form)),
        320 => Function::<W>::whether("GetNoRumors", W::has_no_rumors),
        415 => Function::<W>::how_much("GetGroupMemberCount", |world, actor| {
            world.combat_group(actor).map_or(0.0, |group| group.members as f32)
        }),
        572 => Function::<W>::special("GetCurrentDeliveryType", |world, question| delivery(world, question))
            .with(one(Number)),
        602 => Function::<W>::special("IsWardState", |world, question| {
            let asked = *Ward::ALL.get(usize::try_from(number(question, 0)).ok()?)?;
            Some(truth(world.ward(subject(world, question)?) == asked))
        })
        .with(one(Number)),
        705 => Function::<W>::whether_asked("GetShouldHelp", |world, question| {
            both(world, question).is_some_and(|(actor, other)| world.should_help(actor, other))
        })
        .with(one(Reference)),
        773 => Function::<W>::whether("GetInIronSights", |world, actor| {
            matches!(world.gun(actor), GunState::Sighted | GunState::FiringSighted)
        })
        .with(one(Reference)),
        783 => Function::<W>::whether_asked("IsSeatOccupied", |world, question| {
            let asked = subject(world, question).zip(form(question, 0));
            asked.is_some_and(|(actor, seat)| world.is_seat_occupied(actor, seat))
        })
        .with(one(Form)),
        789 => Function::<W>::whether("IsStartingAction", W::is_starting_action),
        790 => Function::<W>::whether("IsMidAction", W::is_in_action),
        _ => return None,
    })
}

/// The number that conditions have for a step of a package. Those that were added later have none, and give -1.
fn number_of_step(step: u8) -> f32 {
    f32::from(match step {
        0 => 0,
        1 => 7,
        2 => 1,
        3 => 2,
        4 => 8,
        5..=7 => i16::from(step) + 5,
        8 => 14,
        9 => 16,
        10 => 18,
        11 => 4,
        12 => 3,
        13 => 19,
        14 => 15,
        15 => 5,
        16 => 20,
        17 => 9,
        19 => 6,
        21..=24 => step.into(),
        26..=36 | 38 | 39 => i16::from(step) + 1,
        40 => 47,
        42 => 46,
        43 => 41,
        46 => 44,
        48 => 43,
        49 => 42,
        50 => 49,
        51 => 50,
        54 => 51,
        55 => 17,
        _ => -1,
    })
}

/// How the spell works that somebody has chosen for a source. Without a spell there is no answer.
fn delivery(world: &impl Behavior, question: &Question<'_>) -> Option<f32> {
    let source = match number(question, 0) {
        0 => Hand::Left,
        1 => Hand::Right,
        2 => Hand::Voice,
        3 => Hand::Instant,
        _ => return None,
    };
    let spell = world.chosen_spell(subject(world, question)?, source)?;
    Some(world.delivery(spell).map_or(-1.0, |delivery| f32::from(delivery as u8)))
}

#[cfg(test)]
mod tests {
    use super::number_of_step;

    #[test]
    fn steps_that_came_later_have_no_number() {
        assert_eq!([0, 1, 7, 24, 26, 39, 55].map(number_of_step), [0.0, 7.0, 12.0, 24.0, 27.0, 40.0, 17.0]);
        assert_eq!([18, 20, 25, 37, 41, 56, 255].map(number_of_step), [-1.0; 7]);
    }
}
