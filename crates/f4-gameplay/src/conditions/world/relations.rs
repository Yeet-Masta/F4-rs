//! Questions about kinds of relationships, and about what the player did wrong.

use f4_ai::conditions::{
    ParameterKind::{Form, Reference},
    Question,
};
use f4_forms::{Link, faction::Faction, relationship::Association};
use f4_world::ActorKey;

use super::{Function, both, form, one, people::crime::Crime, subject, two};

/// What these questions have to know.
pub trait Relations: Crime {
    /// What two people are to each other, such as siblings, if there is a relationship between them that says it.
    fn association(&self, one: ActorKey, other: ActorKey) -> Option<Link<Association>>;

    /// Whether somebody is this to anybody.
    fn has_association(&self, actor: ActorKey, kind: Link<Association>) -> bool;

    /// What the relationship between the player and somebody is worth, as settings say it for each level.
    fn regard(&self, actor: ActorKey) -> i32;

    /// What a friendship is worth in the same way.
    fn worth_of_friendship(&self) -> i32;

    /// What all crimes against a faction cost that the player ever did, also those that are paid.
    fn infamy(&self, faction: Link<Faction>) -> Infamy;

    /// For how many days the player was in jail.
    fn days_in_jail(&self) -> u32;

    /// How many stolen things the player sold.
    fn stolen_items_sold(&self) -> i32;
}

/// What the player's crimes cost, in caps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Infamy {
    /// All of them.
    pub total: u32,
    /// Those with violence.
    pub violent: u32,
    /// The others.
    pub nonviolent: u32,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Relations>(id: u16) -> Option<Function<W>> {
    Some(match id {
        190 => {
            Function::<W>::asked("GetAmountSoldStolen", |world, _| world.stolen_items_sold() as f32).without_subject()
        }
        // These never change.
        225 => Function::<W>::whether_asked("GetPersuasionNumber", |_, _| false).without_subject(),
        315 => Function::<W>::whether_asked("GetTotalPersuasionNumber", |_, _| false).without_subject(),
        258 => Function::<W>::whether_asked("HasAssociationType", |world, question| {
            let association = both(world, question).and_then(|(one, other)| world.association(one, other));
            association.is_some() && association == form(question, 1)
        })
        .with(two(Reference, Form)),
        // Of the player, whoever is asked.
        499 => Function::<W>::how_much("GetDaysInJail", |world, _| world.days_in_jail() as f32),
        533 => about_infamy("GetInfamy", |world, question| caps(world, question, |infamy| infamy.total)),
        534 => about_infamy("GetInfamyViolent", |world, question| caps(world, question, |infamy| infamy.violent)),
        535 => about_infamy("GetInfamyNonViolent", |world, question| caps(world, question, |infamy| infamy.nonviolent)),
        617 => Function::<W>::whether_asked("HasAssociationTypeAny", |world, question| {
            subject(world, question)
                .zip(form(question, 0))
                .is_some_and(|(actor, kind)| world.has_association(actor, kind))
        })
        .with(one(Form)),
        638 => Function::<W>::whether("IsInFriendStatewithPlayer", |world, actor| {
            world.is_bribed(actor) || world.is_intimidated(actor) || world.regard(actor) >= world.worth_of_friendship()
        }),
        _ => return None,
    })
}

const fn about_infamy<W: Relations>(name: &'static str, caps: fn(&W, &Question<'_>) -> f32) -> Function<W> {
    Function::asked(name, caps).with(one(Form)).without_subject()
}

/// What the crimes against the faction in the parameter cost, or against the one that hears of crimes against the
/// subject.
fn caps(world: &impl Relations, question: &Question<'_>, which: fn(Infamy) -> u32) -> f32 {
    let faction = form(question, 0).or_else(|| world.crime_faction(subject(world, question)?));
    faction.map_or(0.0, |faction| which(world.infamy(faction)) as f32)
}
