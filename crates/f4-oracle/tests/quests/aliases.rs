//! Aliases are filled the same way.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_forms::{FormId, Forms, alias::Fill, quest::Quest};
use f4_gameplay::quests::{
    Quests, Surroundings,
    describe::Names,
    event::{Event, KINDS, Member, Told},
    flags::AliasFlags,
    world::{PLAYER, Status},
};

use crate::{
    facts::{Facts, Ours, Place, Thing, facts, once_in, pick},
    original::{
        ACTORS, FIRST_ACTOR, FIRST_THING, Made, NOTHING_SPECIAL, Object, Originals, THINGS, call, object, originals,
    },
};

/// The persons, labels, meanings and places that a quest names.
#[derive(Default)]
struct Named {
    people: Vec<FormId>,
    references: Vec<FormId>,
    /// What [`Fill::FromAlias`] looks for, which is a label or a meaning.
    filters: Vec<FormId>,
    places: Vec<FormId>,
}

fn named(quest: &Quest, forms: &Forms) -> Named {
    let mut named = Named::default();
    for alias in &quest.aliases {
        match alias.fill {
            Fill::Unique(Some(person)) => named.people.push(person.id),
            Fill::FromAlias { filter: Some(filter), .. } => named.filters.push(filter.id),
            Fill::Forced(Some(form)) if forms.locations.get(form.id).is_some() => named.places.push(form.id),
            Fill::Forced(Some(form)) if form.id != PLAYER => named.references.push(form.id),
            _ => {}
        }
    }
    named
}

/// A world with everything that a quest may look for, and some of what it does not. Some people may be known only to places,
/// as they are not loaded.
pub fn make_world(random: &mut Random, quest: &Quest, forms: &Forms, has_unloaded: bool) -> Facts {
    let named = named(quest, forms);
    let mut world = Facts {
        seed: random.number(),
        one_fails_of: pick(random, &[2, 4, 8, 1000, 1000]),
        days: random.between(0.0, 100.0),
        ..Facts::default()
    };
    let actors: Vec<_> = (0..ACTORS).map(|number| FormId(FIRST_ACTOR + number)).collect();
    let things: Vec<_> = (0..THINGS).map(|number| FormId(FIRST_THING + number)).collect();
    let references: Vec<_> = actors.iter().chain(&things).chain(&named.references).copied().collect();
    let gone = pick(random, &[3, 20, 1000]);
    for &id in &references {
        let is_actor = crate::original::is_actor(id);
        let mut status = if is_actor { Status::ACTOR } else { Status::empty() };
        for (flag, is_possible) in [
            (Status::DELETED, true),
            (Status::DEAD, is_actor),
            (Status::DISABLED, true),
            (Status::DESTROYED, true),
            (Status::COMES_BACK, is_actor),
        ] {
            status.set(flag, is_possible && once_in(random, gone));
        }
        let links =
            if once_in(random, 3) { vec![pick(random, &references), pick(random, &references)] } else { vec![] };
        let position = std::array::from_fn(|_| random.between(-1000.0, 1000.0));
        world.references.insert(id, Thing { status, position, links, base: NOTHING_SPECIAL, ..Thing::default() });
    }
    // Everybody but the persons that the quest names is of no kind that one could look for.
    for (number, &person) in named.people.iter().enumerate() {
        if let Some(thing) = actors.get(number).and_then(|actor| world.references.get_mut(actor)) {
            thing.base = person;
        }
    }

    let count = if has_unloaded { random.below(ACTORS) } else { ACTORS };
    let (loaded, others) = actors.split_at(count as usize);
    let (near, far) = things.split_at(random.below(THINGS) as usize);
    // The player is always among them, but no alias finds them by its conditions.
    world.lists.insert("loaded actors", [loaded, &[PLAYER]].concat());
    world.lists.insert("loaded", [loaded, &[PLAYER], near].concat());
    world.lists.insert("actors", if once_in(random, 2) { actors.clone() } else { loaded.to_vec() });
    world.lists.insert("persistent", [far, &loaded[..loaded.len() / 2]].concat());

    let all_places: Vec<_> = crate::original::made_up_places().chain(named.places.iter().copied()).collect();
    for (number, &id) in all_places.iter().enumerate() {
        let mut place = Place { is_cleared: once_in(random, 4), ..Place::default() };
        place.parent =
            (number > 0 && once_in(random, 2)).then(|| all_places[number - 1]).filter(|&parent| parent != id);
        place.marker = (!once_in(random, 4)).then(|| pick(random, &things));
        for &filter in &named.filters {
            if forms.keywords.get(filter).is_some() && once_in(random, 2) {
                place.keywords.push(filter);
            }
            for _ in 0..random.below(4) {
                place.special.push((filter, pick(random, &references)));
            }
        }
        world.places.insert(id, place);
    }
    // Who is not loaded is known to one place.
    for &actor in others {
        let base = world.references[&actor].base;
        if base != NOTHING_SPECIAL {
            let place = pick(random, &all_places);
            world.places.entry(place).or_default().people.push((base, actor));
        }
    }
    for &id in &references {
        let place = (!once_in(random, 5)).then(|| pick(random, &all_places));
        if let Some(thing) = world.references.get_mut(&id) {
            thing.place = place;
        }
    }
    for global in &quest.text_globals {
        world.variables.insert(global.id, random.between(-50.0, 50.0).round() / 4.0);
    }
    world
}

/// Something that happened in this world, which the quest can begin with if it begins with an event.
pub fn make_event(random: &mut Random, kind: [u8; 4]) -> Option<Event> {
    let kind = KINDS.iter().find(|known| known.letters == kind)?;
    let world = facts();
    let references: Vec<_> = world.references.keys().copied().collect();
    let places: Vec<_> = world.places.keys().copied().collect();
    let labels: Vec<_> = world.places.values().flat_map(|place| place.keywords.clone()).collect();
    let told = kind.members.iter().map(|(_, member)| match member {
        Member::Number => Told::Number(random.below(5) as i32),
        _ if once_in(random, 8) => Told::Form(None),
        Member::Reference => Told::Form(Some(pick(random, &references))),
        Member::Place => Told::Form(Some(pick(random, &places))),
        Member::Keyword => Told::Form((!labels.is_empty()).then(|| pick(random, &labels))),
        Member::Form => Told::Form(None),
    });
    Some(Event { told: told.collect(), kind })
}

/// Empties a quest of the game, whatever it was doing.
pub fn clear(originals: &Originals, quest: Object) {
    call!(originals.game, 0x1_405d_aa60, fn(Object), quest);
}

/// The aliases of a quest and what they stand for, one in each line.
pub fn shown(record: &Quest, ours: &Quests, quest: FormId) -> String {
    let state = ours.get(quest).unwrap();
    let lines = record.aliases.iter().enumerate().map(|(place, alias)| {
        let filled = (state.references(record, alias.number), state.place(alias.number));
        let flags = AliasFlags::from_bits_retain(alias.flags);
        let count = alias.conditions.as_ref().map_or(0, |conditions| conditions.0.len());
        let (number, kind, fill, to) = (alias.number, alias.kind, alias.fill, alias.added_to);
        format!("{place}: {number} {kind:?} {fill:?} {flags:?}, {count} conditions, to {to:?}: {filled:?}\n")
    });
    lines.collect()
}

pub fn same_filling(ours: &Quests, world: &Ours, quest: FormId, originals: &Originals) {
    let record = &originals.forms.quests.get(quest).unwrap().data;
    let state = ours.get(quest).unwrap();
    let theirs = object(quest);
    let made =
        |&reference: &FormId| world.creation(reference).map_or(Made::Known(reference), |made| Made::New(made.object));
    let filled: Vec<Vec<Made>> =
        record.aliases.iter().map(|alias| state.references(record, alias.number).iter().map(made).collect()).collect();
    assert_eq!(filled, originals.filled(theirs), "{quest}:\n{}", shown(record, ours, quest));
    let places: BTreeMap<u32, FormId> =
        record.aliases.iter().filter_map(|alias| Some((alias.number, state.place(alias.number)?))).collect();
    assert_eq!(places, originals.places(theirs), "{quest}:\n{}", shown(record, ours, quest));
    same_description(ours, world, quest, originals);
}

/// What the game calls things in its console.
struct GameNames<'a> {
    world: &'a Ours,
    originals: &'a Originals,
}

impl Names for GameNames<'_> {
    fn form(&self, form: FormId) -> Option<String> {
        if self.world.creation(form).is_some() {
            return Some(String::new());
        }
        Some(object(form)).filter(|&object| object != 0).map(|object| self.originals.editor_name(object))
    }

    fn kind(&self, _: [u8; 4]) -> String {
        String::new()
    }

    fn event(&self, _: &Event) -> String {
        String::new()
    }
}

/// Compares what the console says about the aliases of a quest.
fn same_description(ours: &Quests, world: &Ours, quest: FormId, originals: &Originals) {
    let names = GameNames { world, originals };
    let mut lines = ours.describe_aliases(quest, originals.forms, &names).unwrap();
    // What is not made yet has no number in the game.
    let record = &originals.forms.quests.get(quest).unwrap().data;
    let state = ours.get(quest).unwrap();
    let references = record.aliases.iter().flat_map(|alias| state.references(record, alias.number));
    for made in references.filter(|&&reference| world.creation(reference).is_some()) {
        let number = format!("({:08X})", made.0);
        lines.iter_mut().for_each(|line| *line = line.replace(&number, "(00000000)"));
    }
    // Names are spelled as the game saw them first, in any form.
    let small = |lines: Vec<String>| lines.iter().map(|line| line.to_lowercase()).collect::<Vec<_>>();
    // For an alias without a name, the original prints what C says about nothing.
    let theirs = originals.describe_aliases(object(quest)).iter().map(|line| line.replace("'(null)'", "''")).collect();
    assert_eq!(small(lines), small(theirs));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn aliases_stand_for_the_same() {
    const WORLDS: u32 = 12;
    let originals = originals();
    let forms = originals.forms;
    let mut counts = BTreeMap::<bool, u32>::new();
    let mut ours = Quests::new(forms);
    let quests: Vec<_> = forms.quests.iter().filter(|quest| !quest.data.aliases.is_empty()).collect();
    // Another test may have left somebody in them.
    quests.iter().for_each(|quest| clear(&originals, object(quest.id)));
    for (number, quest) in quests.iter().enumerate() {
        for seed in 0..WORLDS {
            let mut random = Random::new(number as u32 * 1000 + seed);
            let world = make_world(&mut random, &quest.data, forms, true);
            crate::original::enter(&world);
            *facts() = world;
            let kind = quest.data.event.unwrap_or(pick(&mut random, &KINDS).letters);
            let event = if once_in(&mut random, 10) { None } else { make_event(&mut random, kind) };
            let theirs = object(quest.id);
            let their_event = event.as_ref().map_or(0, |event| originals.event(event));
            clear(&originals, theirs);

            let mut asked = Ours::default();
            let mut dice = originals.game.random(seed + 1);
            let with = &mut Surroundings { forms, world: &mut asked, random: &mut dice };
            let is_filled = ours.fill_aliases(quest.id, event.as_ref(), with);
            let they_fill = call!(
                originals.game,
                0x1_405d_a140,
                fn(Object, Object, Object, Object) -> bool,
                theirs,
                their_event,
                0,
                0
            );
            assert_eq!(
                is_filled,
                they_fill,
                "{} {:?} {seed}:\n{}{:?}",
                quest.id,
                quest.name,
                shown(&quest.data, &ours, quest.id),
                originals.filled(theirs)
            );
            *counts.entry(is_filled).or_default() += 1;
            same_filling(&ours, &asked, quest.id, &originals);
            let next = [dice.number(), call!(originals.game, 0x1_41b1_2cf0, fn() -> u32)];
            assert_eq!(next[0], next[1], "{} {seed}:\n{}", quest.id, shown(&quest.data, &ours, quest.id));
            clear(&originals, theirs);
            ours.clear_aliases(quest.id, &mut Surroundings { forms, world: &mut asked, random: &mut dice });
        }
    }
    println!("{} quests, filled or not: {counts:?}", quests.len());
}
