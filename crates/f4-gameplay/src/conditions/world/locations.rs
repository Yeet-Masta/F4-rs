//! Questions about cells, worldspaces and locations.

use f4_ai::conditions::{
    ParameterKind::{Form, Number, Reference},
    Question,
};
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Link,
    cell::Cell,
    keyword::{Keyword, LocationRefType},
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
};
use f4_world::{ActorKey, ReferenceKey};

use super::{
    Function, any, form, means, number,
    objects::{Objects, cell_of},
    one,
    people::{life::Life, things::Things},
    reference, two,
};

/// What these questions have to know.
///
/// Most of it is in [`f4_world::places::locations`]. Where somebody is now says [`Things::location`].
pub trait Places: Objects + Things + Life {
    /// The location in which something was at the beginning.
    fn first_location(&self, reference: ReferenceKey) -> Option<Link<WorldLocation>>;

    /// Whether a location is the other one, or somewhere inside it.
    fn is_inside(&self, location: Link<WorldLocation>, other: Link<WorldLocation>) -> bool;

    /// The nearest location with a keyword, from this one outwards. Without a keyword, it is the location itself.
    fn nearest_with(
        &self,
        location: Link<WorldLocation>,
        keyword: Option<Link<Keyword>>,
    ) -> Option<Link<WorldLocation>>;

    /// Whether a location itself has a keyword.
    fn location_has_keyword(&self, location: Link<WorldLocation>, keyword: Link<Keyword>) -> bool;

    /// Whether a location has anything for a role.
    fn location_has_role(&self, location: Link<WorldLocation>, role: Link<LocationRefType>) -> bool;

    /// How many of those with a role in a location are there and alive.
    fn alive_at(&self, location: Link<WorldLocation>, role: Link<LocationRefType>) -> u32;

    /// Whether a location is cleared.
    fn is_cleared(&self, location: Link<WorldLocation>) -> bool;

    /// Whether any cell of a location is loaded.
    fn is_loaded(&self, location: Link<WorldLocation>) -> bool;

    /// The number that scripts wrote down for a keyword at a location, or 0.
    fn keyword_value(&self, location: Link<WorldLocation>, keyword: Option<Link<Keyword>>) -> f32;

    /// Whether the encounter zone of a location, or of one around it, never resets.
    fn never_resets(&self, location: Link<WorldLocation>) -> bool;

    /// Whether something has a role in a location.
    fn has_role(&self, reference: ReferenceKey, role: Link<LocationRefType>) -> bool;

    /// The worldspace that something is in, if it is outside.
    fn worldspace(&self, reference: ReferenceKey) -> Option<Link<World>>;

    /// Whether a cell is inside a building.
    fn is_interior(&self, cell: Link<Cell>) -> bool;

    /// To whom a cell belongs: a person or a faction.
    fn owner_of_cell(&self, cell: Link<Cell>) -> Option<Link<Any>>;

    /// Whether a cell belongs to somebody, by themselves or by their faction.
    fn owns_cell(&self, actor: ActorKey, cell: Link<Cell>) -> bool;

    /// The encounter zone of a cell.
    fn zone_of_cell(&self, cell: Link<Cell>) -> Option<Link<EncounterZone>>;

    /// The encounter zone of a worldspace.
    fn zone_of_world(&self, world: Link<World>) -> Option<Link<EncounterZone>>;

    /// Whether two things are in the same cell, or in the same worldspace outside.
    fn are_in_same_space(&self, one: ReferenceKey, other: ReferenceKey) -> bool;
}

/// Which location of something is meant.
#[derive(Clone, Copy, Debug)]
enum Which {
    /// Where it is now.
    Now,
    /// Where it was at the beginning.
    First,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Places>(id: u16) -> Option<Function<W>> {
    about_cells(id).or_else(|| about_locations(id)).or_else(|| about_aliases(id))
}

fn about_cells<W: Places>(id: u16) -> Option<Function<W>> {
    Some(match id {
        32 => Function::<W>::whether_asked("GetInSameCell", |world, question| {
            let cells = question.subject.zip(reference(question, 0)).map(|both| {
                let (one, other) = both;
                (cell_of(world, one), cell_of(world, other))
            });
            cells.is_some_and(|(one, other)| one.is_some() && one == other)
        })
        .with(one(Reference)),
        67 => {
            Function::<W>::whether_asked("GetInCell", |world, question| is_in_cell(world, question, question.subject))
                .with(one(Form))
        }
        146 => Function::<W>::whether("IsInMyOwnedCell", |world, actor| {
            cell_of(world, actor.into()).is_some_and(|cell| world.owns_cell(actor, cell))
        }),
        230 => Function::<W>::whether_asked("GetInCellParam", |world, question| {
            is_in_cell(world, question, reference(question, 1).or(question.subject))
        })
        .with(two(Form, Reference))
        .without_subject(),
        280 => Function::<W>::whether_asked("IsCellOwner", |world, question| {
            form(question, 0).and_then(|cell| world.owner_of_cell(cell)) == form(question, 1)
        })
        .with(two(Form, Form))
        .without_subject(),
        300 => Function::<W>::whether_asked("IsInInterior", |world, question| {
            question.subject.and_then(|whose| cell_of(world, whose)).is_some_and(|cell| world.is_interior(cell))
        }),
        310 => Function::<W>::whether_asked("GetInWorldspace", |world, question| {
            let worldspace = question.subject.and_then(|whose| world.worldspace(whose));
            form(question, 0).zip(worldspace).is_some_and(|(named, worldspace)| means(world, named, any(worldspace)))
        })
        .with(one(Form)),
        445 => Function::<W>::whether_asked("GetInZone", |world, question| {
            let zone = question.subject.and_then(|whose| zone(world, whose));
            zone.is_some() && zone == form(question, 0)
        })
        .with(one(Form)),
        804 => Function::<W>::whether_asked("IsInSameSpace", |world, question| {
            question.subject.zip(reference(question, 0)).is_some_and(|(one, other)| world.are_in_same_space(one, other))
        })
        .with(one(Reference)),
        _ => return None,
    })
}

fn about_locations<W: Places>(id: u16) -> Option<Function<W>> {
    Some(match id {
        180 => Function::<W>::whether_asked("HasSameEditorLocationAsRef", |world, question| {
            shares_location(world, question, reference(question, 0), Which::First)
        })
        .with(two(Reference, Form)),
        250 => Function::<W>::whether_asked("GetLocationCleared", |world, question| {
            form(question, 0).is_some_and(|location| world.is_cleared(location))
        })
        .with(one(Form))
        .without_subject(),
        359 => Function::<W>::whether_asked("GetInCurrentLocation", |world, question| {
            is_at(world, question, form(question, 0), Which::Now)
        })
        .with(one(Form)),
        444 => Function::<W>::whether_asked("GetInCurrentLocationFormList", is_at_any).with(one(Form)),
        561 => Function::<W>::whether_asked("HasRefType", |world, question| {
            question.subject.zip(form(question, 0)).is_some_and(|(whose, role)| world.has_role(whose, role))
        })
        .with(one(Form)),
        562 => Function::<W>::whether_asked("LocationHasKeyword", |world, question| {
            let asked = location(world, question).zip(form(question, 0));
            asked.is_some_and(|(location, keyword)| world.location_has_keyword(location, keyword))
        })
        .with(one(Form)),
        563 => Function::<W>::whether_asked("LocationHasRefType", |world, question| {
            let asked = location(world, question).zip(form(question, 0));
            asked.is_some_and(|(location, role)| world.location_has_role(location, role))
        })
        .with(one(Form)),
        565 => Function::<W>::whether_asked("GetIsEditorLocation", |world, question| {
            is_at(world, question, form(question, 0), Which::First)
        })
        .with(one(Form)),
        592 => Function::<W>::asked("GetRefTypeAliveCount", |world, question| {
            alive(world, form(question, 0), form(question, 1))
        })
        .with(two(Form, Form))
        .without_subject(),
        603 => Function::<W>::whether_asked("IsInSameCurrentLocationAsRef", |world, question| {
            shares_location(world, question, reference(question, 0), Which::Now)
        })
        .with(two(Reference, Form)),
        606 => Function::<W>::asked("GetKeywordDataForLocation", |world, question| {
            form(question, 0).map_or(0.0, |location| world.keyword_value(location, form(question, 1)))
        })
        .with(two(Form, Form))
        .without_subject(),
        625 => Function::<W>::whether_asked("IsLocationLoaded", |world, question| {
            form(question, 0).is_some_and(|location| world.is_loaded(location))
        })
        .with(one(Form))
        .without_subject(),
        651 => Function::<W>::asked("GetKeywordDataForCurrentLocation", |world, question| {
            location(world, question).map_or(0.0, |location| world.keyword_value(location, form(question, 0)))
        })
        .with(one(Form)),
        797 => Function::<W>::whether_asked("GetCurrentLocationCleared", |world, question| {
            location(world, question).is_some_and(|location| world.is_cleared(location))
        }),
        // What is in no location may be reset.
        805 => Function::<W>::whether_asked("LocationAllowsReset", |world, question| {
            question.subject.is_some() && location(world, question).is_none_or(|location| !world.never_resets(location))
        }),
        _ => return None,
    })
}

/// Functions about an alias of the quest that the conditions belong to, whose number is the first parameter.
fn about_aliases<W: Places>(id: u16) -> Option<Function<W>> {
    Some(match id {
        181 => Function::<W>::whether_asked("HasSameEditorLocationAsRefAlias", |world, question| {
            shares_location(world, question, reference_in_alias(world, question), Which::First)
        })
        .with(two(Number, Form)),
        360 => Function::<W>::whether_asked("GetInCurrentLocationAlias", |world, question| {
            is_at(world, question, location_in_alias(world, question), Which::Now)
        })
        .with(one(Number)),
        567 => Function::<W>::whether_asked("GetIsEditorLocationAlias", |world, question| {
            is_at(world, question, location_in_alias(world, question), Which::First)
        })
        .with(one(Number)),
        598 => Function::<W>::whether_asked("GetLocationAliasCleared", |world, question| {
            location_in_alias(world, question).is_some_and(|location| world.is_cleared(location))
        })
        .with(one(Number))
        .without_subject(),
        601 => Function::<W>::asked("GetLocationAliasRefTypeAliveCount", |world, question| {
            alive(world, location_in_alias(world, question), form(question, 1))
        })
        .with(two(Number, Form))
        .without_subject(),
        604 => Function::<W>::whether_asked("IsInSameCurrentLocationAsRefAlias", |world, question| {
            shares_location(world, question, reference_in_alias(world, question), Which::Now)
        })
        .with(two(Number, Form)),
        // An empty alias is the same as no location.
        605 => Function::<W>::whether_asked("LocationAliasIsLocation", |world, question| {
            location_in_alias(world, question) == form(question, 1)
        })
        .with(two(Number, Form))
        .without_subject(),
        608 => Function::<W>::asked("GetKeywordDataForAlias", |world, question| {
            location_in_alias(world, question).map_or(0.0, |location| world.keyword_value(location, form(question, 1)))
        })
        .with(two(Number, Form))
        .without_subject(),
        610 => Function::<W>::whether_asked("LocationAliasHasKeyword", |world, question| {
            let asked = location_in_alias(world, question).zip(form(question, 1));
            asked.is_some_and(|(location, keyword)| world.location_has_keyword(location, keyword))
        })
        .with(two(Number, Form))
        .without_subject(),
        626 => Function::<W>::whether_asked("IsLocationAliasLoaded", |world, question| {
            location_in_alias(world, question).is_some_and(|location| world.is_loaded(location))
        })
        .with(one(Number))
        .without_subject(),
        _ => return None,
    })
}

/// The location that the subject is in now.
fn location(world: &impl Places, question: &Question<'_>) -> Option<Link<WorldLocation>> {
    place(world, question.subject?, Which::Now)
}

/// The location that fills the alias in the first parameter.
fn location_in_alias(world: &impl Places, question: &Question<'_>) -> Option<Link<WorldLocation>> {
    world.location_in_alias(question, number(question, 0)).map(|location| Link::new(location.id))
}

/// What fills the alias in the first parameter.
fn reference_in_alias(world: &impl Places, question: &Question<'_>) -> Option<ReferenceKey> {
    world.alias(question.scope.quest?, number(question, 0))
}

fn place(world: &impl Places, whose: ReferenceKey, which: Which) -> Option<Link<WorldLocation>> {
    match which {
        Which::Now => world.location(whose).map(|location| Link::new(location.id)),
        Which::First => world.first_location(whose),
    }
}

/// Whether the subject is at a location, or somewhere inside it.
fn is_at(world: &impl Places, question: &Question<'_>, asked: Option<Link<WorldLocation>>, which: Which) -> bool {
    question
        .subject
        .and_then(|whose| place(world, whose, which))
        .zip(asked)
        .is_some_and(|(location, asked)| world.is_inside(location, asked))
}

/// Whether the subject is at any location of a list. Other forms in it do not count.
fn is_at_any(world: &impl Places, question: &Question<'_>) -> bool {
    let Some(list) = form(question, 0) else { return false };
    world
        .forms_in(list)
        .into_iter()
        .filter(|&form| world.type_of(form) == Some(Tag(*b"LCTN")))
        .any(|location| is_at(world, question, Some(Link::new(location.id)), Which::Now))
}

/// Whether the same location with the keyword in the second parameter is around the subject and something else.
/// Without a keyword, both have to be at the very same location.
fn shares_location(world: &impl Places, question: &Question<'_>, other: Option<ReferenceKey>, which: Which) -> bool {
    let around = |whose: Option<ReferenceKey>| world.nearest_with(place(world, whose?, which)?, form(question, 1));
    let [ours, theirs] = [question.subject, other].map(around);
    ours.is_some() && ours == theirs
}

fn alive(world: &impl Places, location: Option<Link<WorldLocation>>, role: Option<Link<LocationRefType>>) -> f32 {
    location.zip(role).map_or(0.0, |(location, role)| world.alive_at(location, role) as f32)
}

/// Whether something is in the cell in the first parameter.
fn is_in_cell(world: &impl Places, question: &Question<'_>, whose: Option<ReferenceKey>) -> bool {
    form(question, 0).is_some_and(|cell| whose.and_then(|whose| cell_of(world, whose)) == Some(cell))
}

/// The encounter zone that something is in: that of its cell, or else that of its worldspace.
fn zone(world: &impl Places, whose: ReferenceKey) -> Option<Link<EncounterZone>> {
    cell_of(world, whose)
        .and_then(|cell| world.zone_of_cell(cell))
        .or_else(|| world.zone_of_world(world.worldspace(whose)?))
}
