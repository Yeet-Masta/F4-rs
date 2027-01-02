//! Every quest of the owner can begin, come to all of its stages, and end.

use f4_core::random::Random;
use f4_forms::{
    FormId, Forms,
    alias::{Alias, AliasKind, Fill},
    quest::Quest,
};
use f4_gameplay::quests::{
    AliasId, Quests, Request, Start, Surroundings,
    event::{Event, EventKind, KINDS, Member, Told},
    world::Status,
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    facts::{Facts, Ours, Place, Thing, facts},
    made_up::is_made_up,
    original::originals,
};

/// The references without a meaning for a place, in a world in which every quest finds what it looks for.
const USUAL: u32 = 60;
/// The places of it.
const PLACES: u32 = 6;

fn reference(number: u32) -> FormId {
    FormId(0x0e00_0000 + number)
}

fn place(number: u32) -> FormId {
    FormId(0x0d00_1000 + number)
}

/// What another quest already has, where an alias takes over that of another quest.
fn lent(alias: &Alias, forms: &Forms) -> FormId {
    match alias.kind {
        // Only a place that there is can be lent.
        AliasKind::Location => forms.locations.iter().nth(alias.number as usize).unwrap().id,
        AliasKind::Reference | AliasKind::References(_) => FormId(0x0d00_3000 + alias.number),
    }
}

/// A world with all that a quest looks for, in which all conditions hold.
fn generous_world(quest: &Quest, forms: &Forms) -> Facts {
    /// How many references have each meaning.
    const WITH_MEANING: usize = 4;
    /// How many each reference is linked to.
    const LINKS: usize = 8;

    let mut world = Facts { one_fails_of: u32::MAX, days: 1.0, ..Facts::default() };
    let mut has_links = false;
    let (mut labels, mut meanings, mut places) = (Vec::new(), Vec::new(), (0..PLACES).map(place).collect::<Vec<_>>());
    for (number, alias) in quest.aliases.iter().enumerate() {
        match alias.fill {
            Fill::Unique(Some(person)) => {
                let id = FormId(0x0d00_2000 + number as u32);
                world.references.insert(id, Thing { base: person.id, status: Status::ACTOR, ..Thing::default() });
                world.lists.entry("loaded actors").or_default().push(id);
            }
            Fill::Forced(Some(form)) if alias.kind == AliasKind::Location => places.push(form.id),
            Fill::Forced(Some(form)) => {
                world.references.insert(form.id, Thing { place: Some(place(0)), ..Thing::default() });
            }
            Fill::Near { .. } => has_links = true,
            Fill::External { .. } if alias.kind == AliasKind::Location => places.push(lent(alias, forms)),
            Fill::External { .. } => {
                let thing = Thing { status: Status::ACTOR, place: Some(place(0)), ..Thing::default() };
                world.references.insert(lent(alias, forms), thing);
            }
            Fill::FromAlias { filter: Some(filter), .. } if alias.kind == AliasKind::Location => labels.push(filter.id),
            // An alias can take all references with a meaning, so those with another one are others.
            Fill::FromAlias { filter: Some(filter), .. } => meanings.extend([filter.id; WITH_MEANING]),
            _ => {}
        }
    }
    let usual: Vec<_> = (0..USUAL).map(reference).collect();
    // Each place has others.
    let mut next = (USUAL..).map(reference);
    let of_places: Vec<Vec<_>> =
        places.iter().map(|_| meanings.iter().map(|&meaning| (meaning, next.next().unwrap())).collect()).collect();
    for &id in usual.iter().chain(of_places.iter().flatten().map(|(_, id)| id)) {
        world.references.insert(id, Thing { status: Status::ACTOR, place: Some(place(0)), ..Thing::default() });
    }
    if has_links {
        // Each has others that it is linked to, and others that are linked to it.
        let ids: Vec<_> = world.references.keys().copied().collect();
        for id in ids {
            let links: Vec<_> = next.by_ref().take(LINKS).collect();
            for &link in &links {
                world.references.insert(link, Thing { place: Some(place(0)), ..Thing::default() });
            }
            for link in next.by_ref().take(LINKS) {
                world.references.insert(link, Thing { links: vec![id], place: Some(place(0)), ..Thing::default() });
            }
            if let Some(thing) = world.references.get_mut(&id) {
                thing.links = links;
            }
        }
    }
    world.lists.entry("loaded actors").or_default().extend(&usual);
    for name in ["loaded", "actors", "persistent"] {
        world.lists.insert(name, usual.clone());
    }
    for (id, special) in places.into_iter().zip(of_places) {
        let (keywords, marker) = (labels.clone(), Some(reference(0)));
        world.places.insert(id, Place { keywords, marker, special, ..Place::default() });
    }
    world.variables = forms.globals.iter().map(|global| (global.id, global.data.value)).collect();
    world
}

/// An event of the kind that a quest begins with, or that its aliases are filled from.
fn event_for(quest: &Quest) -> Option<Event> {
    let from_alias = quest.aliases.iter().find_map(|alias| match alias.fill {
        Fill::FromEvent { event, .. } => Some(event),
        _ => None,
    });
    let kind = EventKind::named(quest.event.or(from_alias)?)?;
    let told = kind.members.iter().enumerate().map(|(number, (_, member))| match member {
        Member::Reference => Told::Form(Some(reference(number as u32))),
        Member::Place => Told::Form(Some(place(number as u32))),
        Member::Form | Member::Keyword => Told::Form(None),
        Member::Number => Told::Number(1),
    });
    Some(Event { kind, told: told.collect() })
}

/// The aliases of other quests that aliases of this one take over, with what they stand for.
fn lenders(quest: &Quest, forms: &Forms) -> Vec<(AliasId, AliasKind, FormId)> {
    let lender = |alias: &Alias| {
        let Fill::External { quest: Some(other), alias: number } = alias.fill else { return None };
        let other = forms.quests.get(other.id)?;
        let kind = other.data.aliases.iter().find(|alias| alias.number == number)?.kind;
        Some((AliasId { quest: other.id, number }, kind, lent(alias, forms)))
    };
    quest.aliases.iter().filter_map(lender).collect()
}

#[test]
#[ignore = "needs the game's files"]
fn every_quest_can_begin_and_end() {
    // The made-up world is the same for all tests, so only one of them may run.
    let originals = originals();
    let forms = originals.forms;
    let mut ours = Quests::new(forms);
    let (mut stages, mut stuck) = (0, Vec::new());
    let quests: Vec<_> = forms.quests.iter().filter(|quest| !is_made_up(quest.id, forms)).collect();
    for quest in &quests {
        let record = &quest.data;
        *facts() = generous_world(record, forms);
        let mut world = Ours::default();
        let mut random = Random::new(quest.id.0);
        let with = &mut Surroundings { forms, world: &mut world, random: &mut random };
        let event = event_for(record);
        // Those that start with the game are on from the beginning.
        ours.stop(quest.id);
        let lenders = lenders(record, forms);
        for &(alias, kind, lent) in &lenders {
            match kind {
                AliasKind::Reference => ours.force_reference(alias, lent, with),
                AliasKind::References(_) => ours.add_reference(alias, lent, with),
                AliasKind::Location => ours.force_place(alias, lent, with),
            }
        }
        // An alias for several can take all for whom its conditions hold, so that none is left for the next one. Then they
        // have to hold for some only.
        let is_filled = [u32::MAX, 8, 4].into_iter().chain([2; 40]).zip(0..).any(|(one_fails_of, seed)| {
            (facts().one_fails_of, facts().seed) = (one_fails_of, seed);
            ours.fill_aliases(quest.id, event.as_ref(), with)
        });
        facts().one_fails_of = u32::MAX;
        if !is_filled {
            stuck.push(format!("{} {:?}", quest.id, quest.name));
            continue;
        }
        assert_eq!(ours.start_now(quest.id, with), Start::Begins, "{}", quest.id);
        ours.loaded(quest.id, with);
        for _ in 0..3 {
            ours.update(|| true, with);
            stages += finish_entries(&mut ours);
        }
        assert!(ours.running().contains(&quest.id), "{} {:?}", quest.id, quest.name);
        for stage in &record.stages {
            ours.set_stage(quest.id, stage.number, with);
            stages += finish_entries(&mut ours);
            assert!(ours.get(quest.id).unwrap().is_stage_done(record, stage.number));
        }
        ours.stop(quest.id);
        for _ in 0..3 {
            ours.update(|| true, with);
            stages += finish_entries(&mut ours);
        }
        for (alias, kind, _) in lenders {
            match kind {
                AliasKind::Reference => ours.clear_reference(alias, with),
                AliasKind::References(_) => ours.clear_references(alias, with),
                AliasKind::Location => ours.clear_place(alias, with),
            }
        }
        let state = ours.get(quest.id).unwrap();
        assert!(!state.is_enabled() && !ours.running().contains(&quest.id), "{}", quest.id);
        for alias in &record.aliases {
            assert!(state.references(record, alias.number).is_empty() && state.place(alias.number).is_none());
        }
        for &reference in facts().references.keys() {
            let is_out = ours.roles(reference).iter().all(|role| role.quest != quest.id);
            assert!(is_out, "{} still has {reference}", quest.id);
        }
    }
    println!("{} quests, {stages} entries of stages", quests.len());
    assert!(stuck.is_empty(), "{} cannot begin: {stuck:#?}", stuck.len());
}

/// Lets the scripts of all entries end at once, and says how many there were.
fn finish_entries(ours: &mut Quests) -> usize {
    let entries: Vec<_> = ours
        .requests
        .drain(..)
        .filter_map(|request| match request {
            Request::Entry { quest, stage, entry } => Some((quest, stage, entry)),
            _ => None,
        })
        .collect();
    entries.iter().for_each(|&(quest, stage, entry)| ours.entry_done(quest, stage, entry));
    entries.len()
}

#[test]
#[ignore = "needs the game's executable"]
fn events_are_those_of_the_game() {
    /// The function that gives the object with all kinds of events.
    const KINDS_OF_EVENTS: usize = 0x1_4038_ad70;
    let game = game();
    // SAFETY: the signature is that of the original. The object has a list of kinds first, and each a list of members.
    let theirs = unsafe {
        let address = game.function::<unsafe extern "win64" fn() -> usize>(KINDS_OF_EVENTS)();
        GameForm { address }.array::<[usize; 5]>(0)
    };
    assert_eq!(KINDS.len(), theirs.len());
    for (ours, [letters, members, _, _, is_urgent]) in KINDS.iter().zip(theirs) {
        assert_eq!(u32::from_le_bytes(ours.letters), letters as u32);
        assert_eq!(ours.is_urgent, is_urgent & 0xff != 0);
        // SAFETY: as above.
        let members = unsafe { GameForm { address: members }.array::<[u32; 6]>(0) };
        let numbered = ours.members.iter().map(|(letters, member)| {
            let kind = match member {
                Member::Reference => 0,
                Member::Form => 1,
                Member::Place => 2,
                Member::Number => 3,
                Member::Keyword => 4,
            };
            [kind, u32::from_le_bytes(*letters)]
        });
        assert!(numbered.eq(members.iter().map(|member| [member[0], member[1]])), "{ours:?}");
    }
}
