//! What belongs to something: what it is linked to, what is linked to it, what is used together with it, and what is
//! near it.

use std::{cmp::Ordering, collections::HashSet};

use f4_forms::{Any, FormId, FormType, Link, cell::Cell, keyword, list::FormList, world::World as WorldSpace};
use f4_save::ReferenceChanges;
use f4_script::{Call, Natives, Object, native::Severity};
use f4_world::{
    ActorKey, ReferenceKey,
    cells::{CellRecords, grid::Place},
};
use glam::{Vec2, Vec3, Vec3Swizzles};

use super::{
    IS_DELETED, ObjectReference, Reference, Things,
    classes::{Actor, Form, Keyword},
    find,
    keywords::{Labels, as_keyword, thing_has_keyword},
    known, link, number, object,
};

/// What the functions need to know about what belongs to something.
pub trait Links: Labels {
    /// What an alias of a quest links something to for a keyword, or without one. It goes before links that things have
    /// themselves.
    fn linked_by_alias(&self, thing: ReferenceKey, keyword: Option<Link<keyword::Keyword>>) -> Option<FormId>;

    /// What something is used together with: when one of these is used, it is used too.
    fn used_with(&self, thing: ReferenceKey) -> Vec<FormId>;

    /// Whether somebody is dead. Who cannot die but lies on the ground counts as dead.
    fn is_dead(&self, who: ActorKey) -> bool;
}

/// Adds the functions of this file.
pub(super) fn add_to<W: Links>(natives: &mut Natives<W>) {
    natives
        .class::<ObjectReference>()
        .method("CountActorsLinkedToMe", count_actors_linked_to_me)
        .method("CountLinkedRefChain", count_linked_ref_chain)
        .method("CountRefsLinkedToMe", count_refs_linked_to_me)
        .method("FindAllReferencesOfType", find_all_references_of_type)
        .method("FindAllReferencesWithKeyword", find_all_references_with_keyword)
        .method("GetActorsLinkedToMe", actors_linked_to_me)
        .method("GetLinkedRef", linked_ref)
        .method("GetLinkedRefChain", linked_ref_chain)
        .method("GetLinkedRefChildren", linked_ref_children)
        .method("GetNthLinkedRef", nth_linked_ref)
        .method("GetRefsLinkedToMe", refs_linked_to_me)
        .method("IsActivateChild", is_activate_child)
        .method("SetLinkedRef", set_linked_ref);
}

/// A keyword that says what a link is for, as scripts name it.
type Purpose = Option<Object<Keyword>>;

/// What something is linked to for a keyword, or without one. It may be something that is not in the world now.
fn linked(world: &impl Links, thing: ReferenceKey, purpose: Option<Link<keyword::Keyword>>) -> Option<FormId> {
    let by_itself = || world.references().linked(thing, purpose).map(|other| other.id);
    world.linked_by_alias(thing, purpose).or_else(by_itself)
}

/// `ObjectReference Function GetLinkedRef(Keyword apKeyword = NONE) native`
fn linked_ref(_: &mut Call<'_>, world: &mut impl Links, thing: Reference, purpose: Purpose) -> Option<Reference> {
    linked(world, find(world, thing)?, link(purpose)).map(object)
}

/// `Function SetLinkedRef(ObjectReference akLinkedRef, Keyword apKeyword = NONE) native`
///
/// Nothing happens if an alias of a quest links it to the same.
fn set_linked_ref(
    _: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    other: Option<Reference>,
    purpose: Purpose,
) {
    let Some(key) = find(world, thing) else { return };
    let (other, purpose) = (link::<_, Any>(other), link(purpose));
    if linked(world, key, purpose) == other.map(|other| other.id) {
        return;
    }
    let references = world.parts().references;
    references.set_linked(key, purpose, other);
    // Also if only the link of an alias is another one.
    if let Some(thing) = references.get_mut(key) {
        thing.changes |= ReferenceChanges::LINKS;
    }
}

/// `ObjectReference Function GetNthLinkedRef(int aiLinkedRef, Keyword apKeyword = NONE) native`
///
/// Follows so many links in a row. If there are fewer, it is the last one, and the thing itself if there is none.
fn nth_linked_ref(
    _: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    place: u32,
    purpose: Purpose,
) -> Option<Reference> {
    let purpose = link(purpose);
    let place = place as usize;
    let mut way = vec![number(thing)?];
    while way.len() <= place
        && let Some(next) = way.last().and_then(|&last| linked(world, world.references().key(last)?, purpose))
    {
        // In a circle, one can say at once where so many steps end.
        if let Some(start) = way.iter().position(|&other| other == next) {
            return way.get(start + (place - start) % (way.len() - start)).copied().map(object);
        }
        way.push(next);
    }
    way.last().copied().map(object)
}

/// `ObjectReference[] Function GetLinkedRefChain(Keyword apKeyword = None, int iMaxExpectedLinkedRefs = 100) native`
fn linked_ref_chain(
    call: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    purpose: Purpose,
    most: u32,
) -> Vec<Option<Reference>> {
    chain(call, world, thing, purpose, most).into_iter().map(|other| Some(object(other))).collect()
}

/// `int Function CountLinkedRefChain(Keyword apKeyword = None, int iMaxExpectedLinkedRefs = 100) native`
fn count_linked_ref_chain(
    call: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    purpose: Purpose,
    most: u32,
) -> u32 {
    count(&chain(call, world, thing, purpose, most))
}

fn count<T>(all: &[T]) -> u32 {
    u32::try_from(all.len()).unwrap_or(u32::MAX)
}

/// What something is linked to, what that is linked to, and so on, up to the first one that came already.
fn chain(call: &mut Call<'_>, world: &impl Links, thing: Reference, purpose: Purpose, most: u32) -> Vec<FormId> {
    const LONGEST: u32 = 128;
    if most > LONGEST {
        // The original has forgotten how many the script wanted when it writes this.
        let text = format!("Limiting max chain length to {LONGEST} - {LONGEST} is too large");
        call.complain(Severity::Warning, text);
    }
    let most = most.min(LONGEST) as usize;
    let purpose = link(purpose);
    let mut chain = Vec::new();
    let mut place = find(world, thing);
    while let Some(next) = place.and_then(|key| linked(world, key, purpose))
        && chain.len() < most
        && !chain.contains(&next)
    {
        chain.push(next);
        place = world.references().key(next);
    }
    chain
}

/// `ObjectReference[] Function GetLinkedRefChildren(Keyword apKeyword) native`
///
/// What is linked to something for a keyword, also if it is not there for now.
fn linked_ref_children(
    _: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    purpose: Purpose,
) -> Vec<Option<Reference>> {
    children(world, thing, purpose).map(|child| known(world, child)).collect()
}

/// What is linked to something for a keyword, as far as it is in the world.
fn children(world: &impl Links, thing: Reference, purpose: Purpose) -> impl Iterator<Item = ReferenceKey> {
    let purpose = link(purpose);
    let all = number(thing).map(|id| world.references().extra.links.children(id)).unwrap_or_default();
    all.iter().filter(move |child| child.keyword == purpose).filter_map(|child| world.references().key(child.child))
}

/// What is linked to something for a keyword, and is there. What is linked to anything for the other keyword does not
/// count, if there is one.
fn linked_to(
    world: &impl Links,
    thing: Reference,
    purpose: Purpose,
    excluded: Purpose,
) -> impl Iterator<Item = ReferenceKey> {
    let excluded = link(excluded);
    children(world, thing, purpose).filter(move |&child| {
        let is_gone =
            world.references().get(child).is_none_or(|child| child.is_disabled() || child.flags & IS_DELETED != 0);
        !is_gone && excluded.is_none_or(|excluded| linked(world, child, Some(excluded)).is_none())
    })
}

/// The same for people who are alive.
fn actors_linked_to(
    world: &impl Links,
    thing: Reference,
    purpose: Purpose,
    excluded: Purpose,
) -> impl Iterator<Item = ReferenceKey> {
    linked_to(world, thing, purpose, excluded)
        .filter(|&child| world.references().actor(child).is_some_and(|who| !world.is_dead(who)))
}

/// `ObjectReference[] Function GetRefsLinkedToMe(Keyword apLinkKeyword = None, Keyword apExcludeKeyword = None) native`
fn refs_linked_to_me(
    _: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    purpose: Purpose,
    excluded: Purpose,
) -> Vec<Option<Reference>> {
    linked_to(world, thing, purpose, excluded).map(|child| known(world, child)).collect()
}

/// `int Function CountRefsLinkedToMe(Keyword apLinkKeyword = None, Keyword apExcludeKeyword = None) native`
fn count_refs_linked_to_me(
    _: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    purpose: Purpose,
    excluded: Purpose,
) -> u32 {
    count(&linked_to(world, thing, purpose, excluded).collect::<Vec<_>>())
}

/// `Actor[] Function GetActorsLinkedToMe(Keyword apLinkKeyword = None, Keyword apExcludeKeyword = None) native`
fn actors_linked_to_me(
    _: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    purpose: Purpose,
    excluded: Purpose,
) -> Vec<Option<Object<Actor>>> {
    actors_linked_to(world, thing, purpose, excluded).map(|child| known(world, child)).collect()
}

/// `int Function CountActorsLinkedToMe(Keyword apLinkKeyword = None, Keyword apExcludeKeyword = None) native`
fn count_actors_linked_to_me(
    _: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    purpose: Purpose,
    excluded: Purpose,
) -> u32 {
    count(&actors_linked_to(world, thing, purpose, excluded).collect::<Vec<_>>())
}

/// `bool Function IsActivateChild(ObjectReference akChild) native`
///
/// Whether the other thing is used when this one is, maybe through others.
fn is_activate_child(_: &mut Call<'_>, world: &mut impl Links, thing: Reference, child: Option<Reference>) -> bool {
    let (Some(parent), Some(child)) = (number(thing), child.and_then(|child| find(world, child))) else {
        return false;
    };
    let mut seen = HashSet::from([child]);
    let mut open = vec![child];
    while let Some(next) = open.pop() {
        for other in world.used_with(next) {
            if other == parent {
                return true;
            }
            open.extend(world.references().key(other).filter(|&key| seen.insert(key)));
        }
    }
    false
}

/// `ObjectReference[] Function FindAllReferencesOfType(Form akObjectOrList, float afRadius) native`
///
/// What is near something and has this base, or one of those in a list.
fn find_all_references_of_type(
    call: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    wanted: Option<Object<Form>>,
    radius: f32,
) -> Vec<Option<Reference>> {
    let Some(bases) = wanted_forms(world, wanted, |world, id| {
        world.forms().type_of(id).filter(|kind| CAN_BE_PLACED.contains(&&kind.0)).map(|_| id)
    }) else {
        call.complain(Severity::Error, "None or invalid form passed in to FindAllReferencesOfType");
        return Vec::new();
    };
    found(world, thing, radius, |key| {
        let base = world.references().get(key).and_then(|other| other.base);
        base.is_some_and(|base| bases.contains(&base.id))
    })
}

/// `ObjectReference[] Function FindAllReferencesWithKeyword(Form akKeywordOrList, float afRadius) native`
///
/// What is near something and has this keyword, or all of those in a list. Without a keyword in the list, nothing is
/// found.
fn find_all_references_with_keyword(
    call: &mut Call<'_>,
    world: &mut impl Links,
    thing: Reference,
    wanted: Option<Object<Form>>,
    radius: f32,
) -> Vec<Option<Reference>> {
    let Some(keywords) = wanted_forms(world, wanted, |world, id| as_keyword(world.forms(), id)) else {
        call.complain(Severity::Error, "None or invalid form passed in to FindAllReferencesWithKeyword");
        return Vec::new();
    };
    let has_all = |key| keywords.iter().all(|&keyword| thing_has_keyword(world, key, keyword));
    if keywords.is_empty() { Vec::new() } else { found(world, thing, radius, has_all) }
}

/// What a script looks for: a single form of the right kind, or those in a list. Nothing if it is neither.
fn wanted_forms<W: Links, T>(
    world: &W,
    wanted: Option<Object<Form>>,
    is_right: impl Fn(&W, FormId) -> Option<T>,
) -> Option<Vec<T>> {
    /// Forms from here on are made by the game. Scripts can add them to lists, but nobody looks for them.
    const MADE_BY_GAME: FormId = FormId(0xff00_0000);

    let wanted = number(wanted?)?;
    if world.forms().type_of(wanted) == Some(FormList::TAG) {
        let all = world.forms_in(Link::new(wanted)).into_iter().filter(|&form| form < MADE_BY_GAME);
        return Some(all.filter_map(|form| is_right(world, form)).collect());
    }
    is_right(world, wanted).map(|form| vec![form])
}

/// What is near something, for scripts.
fn found(
    world: &impl Things,
    thing: Reference,
    radius: f32,
    is_wanted: impl Fn(ReferenceKey) -> bool,
) -> Vec<Option<Reference>> {
    let Some(center) = find(world, thing).and_then(|key| world.references().get(key)).map(|thing| thing.position)
    else {
        return Vec::new();
    };
    near(world, center, radius).into_iter().filter(|&key| is_wanted(key)).map(|key| known(world, key)).collect()
}

/// Everything around a point in the cells that one can see, in the order of the original: in each cell, what came last
/// is first. Of each thing, only the place counts, and not how large it is.
fn near(world: &impl Things, center: Vec3, radius: f32) -> Vec<ReferenceKey> {
    let cells = world.cells();
    let nearby = cells.nearby();
    let is_near = |&key: &ReferenceKey| {
        world.references().get(key).is_some_and(|other| {
            let [x, y, z] = (other.position - center).to_array();
            // Everything is near if the radius is no number, as in the original.
            (x * x + y * y + z * z).partial_cmp(&(radius * radius)) != Some(Ordering::Greater)
        })
    };
    let in_cell = |place| cells.contents(place).iter().rev().copied().filter(is_near);
    if let Some(room) = nearby.room() {
        return in_cell(Place::Room(room)).collect();
    }
    let Some((space, loaded)) = nearby.world().zip(nearby.loaded()) else { return Vec::new() };
    let [lowest, highest] = [center.xy() - radius, center.xy() + radius];
    let is_touched = |square: [i32; 2]| {
        let corner = Vec2::from(square.map(|place| place as f32 * Cell::SIZE));
        corner.cmplt(highest).all() && lowest.cmplt(corner + Cell::SIZE).all()
    };
    let squares = loaded.iter().filter(|&square| is_touched(square)).filter_map(|square| {
        let [x, y] = square.map(|place| i16::try_from(place).ok());
        Some(Place::Square(space, [x?, y?])).filter(|&place| nearby.is_attached(place))
    });
    let mut all: Vec<_> = squares.flat_map(in_cell).collect();
    all.extend(always_there(world, space).into_iter().filter(is_near));
    all
}

/// What is always there in a world, as far as its cell is not. Those with the highest numbers are first, as the order
/// of the original is that in which the game read them.
fn always_there(world: &impl Things, space: Link<WorldSpace>) -> Vec<ReferenceKey> {
    let cells = world.cells();
    let mut all: Vec<_> = world
        .references()
        .iter()
        .filter(|(key, thing)| {
            let is_outside = || match cells.place(*key) {
                Some(place @ Place::Square(other, _)) => other == space && !cells.nearby().is_attached(place),
                Some(Place::Room(_)) | None => false,
            };
            thing.flags & CellRecords::IS_ALWAYS_THERE != 0 && is_outside()
        })
        .map(|(key, thing)| (thing.id(), key))
        .collect();
    all.sort_unstable_by(|one, other| other.cmp(one));
    all.into_iter().map(|(_, key)| key).collect()
}

/// Kinds of forms that scripts can look for in the world. That of some is never there, such as spells.
#[rustfmt::skip]
const CAN_BE_PLACED: [&[u8; 4]; 39] = [
    b"ACTI", b"ADDN", b"ALCH", b"AMMO", b"ARMO", b"ARTO", b"ASPC", b"BNDS", b"BOOK", b"CMPO",
    b"CONT", b"DOOR", b"ENCH", b"EXPL", b"FLOR", b"FURN", b"GRAS", b"HAZD", b"IDLM", b"INGR",
    b"KEYM", b"LIGH", b"LVLI", b"LVLN", b"LVSP", b"MISC", b"MSTT", b"NOTE", b"NPC_", b"PROJ",
    b"SCOL", b"SOUN", b"SPEL", b"STAT", b"TACT", b"TERM", b"TREE", b"TXST", b"WEAP",
];
