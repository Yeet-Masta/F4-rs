//! Functions of `EncounterZone`: areas with enemies.

use f4_forms::{Link, keyword, zone};
use f4_script::{Call, Handle, Natives, Object};
use f4_world::{ActorKey, Reference, References, places::zones::Zones};

use super::{
    Basics,
    classes::{Actor, EncounterZone, Keyword},
    link,
};

/// What is known about areas and who is in them.
pub trait ZonePeople: Basics {
    /// What is in the world.
    fn references(&self) -> &References;

    /// What happened in all areas.
    fn zones_mut(&mut self) -> &mut Zones;

    /// All actors who do something now, those first of whom the game takes the most care.
    fn busy_actors(&self) -> Vec<ActorKey>;

    /// The area that somebody belongs to.
    fn zone_of(&self, who: ActorKey) -> Option<Link<zone::EncounterZone>>;

    /// Whether somebody is dead. Who cannot die but lies on the ground counts as dead.
    fn is_dead(&self, who: ActorKey) -> bool;

    /// Whether somebody is linked to something for a keyword, by themselves or by an alias of a quest.
    fn has_link(&self, who: ActorKey, keyword: Link<keyword::Keyword>) -> bool;
}

/// Adds the functions of this class.
pub fn add_to<W: ZonePeople>(natives: &mut Natives<W>) {
    natives
        .class::<EncounterZone>()
        .method("CountActors", count_actors)
        .method("GetActors", actors)
        .method("Reset", reset);
}

/// A keyword for a link that actors need or must not have.
type Purpose = Option<Object<Keyword>>;

/// `int Function CountActors(Keyword apRequiredLinkedRefKeyword = None, Keyword apExcludeLinkedRefKeyword = None) native`
fn count_actors<W: ZonePeople>(
    _: &mut Call<'_>,
    world: &mut W,
    zone: Object<EncounterZone>,
    needed: Purpose,
    excluded: Purpose,
) -> u32 {
    u32::try_from(living(world, zone, needed, excluded).count()).unwrap_or(u32::MAX)
}

/// `Actor[] Function GetActors(Keyword apRequiredLinkedRefKeyword = None, Keyword apExcludeLinkedRefKeyword = None)
/// native`
fn actors<W: ZonePeople>(
    _: &mut Call<'_>,
    world: &mut W,
    zone: Object<EncounterZone>,
    needed: Purpose,
    excluded: Purpose,
) -> Vec<Option<Object<Actor>>> {
    living(world, zone, needed, excluded).map(|actor| Some(Object::new(Handle::Form(actor.id())))).collect()
}

/// Those in an area who are there and alive.
fn living<W: ZonePeople>(
    world: &W,
    zone: Object<EncounterZone>,
    needed: Purpose,
    excluded: Purpose,
) -> impl Iterator<Item = &Reference> {
    const IS_DELETED: u32 = 1 << 5;

    let (zone, needed, excluded) = (link(Some(zone)), link(needed), link(excluded));
    world.busy_actors().into_iter().filter_map(move |who| {
        let actor = world.references().get(who.into())?;
        let is_there = !actor.is_disabled() && actor.flags & IS_DELETED == 0;
        let counts = is_there
            && world.zone_of(who) == zone
            && !world.is_dead(who)
            && needed.is_none_or(|keyword| world.has_link(who, keyword))
            && !excluded.is_some_and(|keyword| world.has_link(who, keyword));
        counts.then_some(actor)
    })
}

/// `Function Reset() native`. Its enemies come back when the player comes there again.
fn reset<W: ZonePeople>(_: &mut Call<'_>, world: &mut W, zone: Object<EncounterZone>) {
    if let Some(zone) = link(Some(zone)) {
        world.zones_mut().get_or_add(zone).reset();
    }
}
