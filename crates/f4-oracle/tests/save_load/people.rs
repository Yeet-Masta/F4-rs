//! People of the owner's saves go into the running game, and are the same when it is saved.

use std::mem;

use f4_ai::values::{Known, Layer};
use f4_gameplay::{Engine, people::SavedPerson};
use f4_save::{LongList, inventory};
use f4_world::ReferenceKey;

use super::*;

/// What a save says of somebody or something that is in the world.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    id: FormId,
    person: Option<OnlyActor>,
    items: Option<LongList<inventory::Item>>,
}

/// Puts the people of a save into a game, whose world is that of the save, and gives what the save said of them.
fn load(world: &mut World, save: &Contents<'_>) -> (Engine, Vec<Said>) {
    let mut engine = Engine { forms: Arc::clone(&world.plugins.forms), ..Engine::default() };
    engine.begin_with_people(1);
    let bases = save.forms(&[b"NPC_"]).into_iter().map(|(id, _, contents, _)| {
        let ChangedForm::BaseActor(contents) = contents else { panic!("no person") };
        (id, *contents)
    });
    engine.load_bases(&bases.collect::<Vec<_>>());
    (engine.references, engine.cells) = (mem::take(&mut world.references), mem::take(&mut world.cells));
    let mut all: Vec<_> = engine.references.iter().map(|(key, reference)| (reference.id(), key)).collect();
    all.sort_unstable();
    let said = load_all(&mut engine, &mut world.saved_references, &all, save);
    (engine, said)
}

fn load_all(
    engine: &mut Engine,
    saved: &mut SavedReferences,
    all: &[(FormId, ReferenceKey)],
    save: &Contents<'_>,
) -> Vec<Said> {
    let mut said = Vec::new();
    for &(id, key) in all {
        let items = saved.take_inventory(id);
        if let Some(items) = &items {
            engine.load_items(key, items.clone(), &save.plugins);
        }
        if let Some(who) = engine.references.actor(key) {
            engine.load_person(who, SavedPerson { only: saved.person(id), leveled: saved.leveled(id) });
        }
        said.push(Said { id, person: saved.person(id).cloned(), items });
    }
    engine.let_come(&all.iter().map(|&(_, key)| key).collect::<Vec<_>>());
    said
}

/// The same without values and perks of plugins that are not there, such as creations. The game forgets those too.
fn without_missing(said: &Said, forms: &Forms) -> Said {
    let mut said = said.clone();
    let is_there = |id: FormId| forms.type_of(id).is_some();
    let (condition, perks) = match &mut said.person {
        Some(OnlyActor::Idle { condition, circumstances, .. }) => (condition, circumstances.perks.as_mut()),
        Some(OnlyActor::Moving { condition, .. } | OnlyActor::Fighting { condition, .. }) => (condition, None),
        Some(OnlyActor::Thinking { .. }) | None => return said,
    };
    condition.values.bases.retain(|base| is_there(base.value));
    condition.values.modifiers.retain(|modifiers| is_there(modifiers.value));
    if let Some(perks) = perks {
        perks.ranks.retain(|rank| is_there(rank.perk));
        perks.permanent.retain(|&perk| is_there(perk));
        perks.temporary.retain(|temporary| is_there(temporary.perk));
    }
    said
}

/// What a save would say now of the same ones.
fn say_again(engine: &Engine, saved: &mut SavedReferences, said: &[Said]) -> Vec<Said> {
    engine.keep_people(saved);
    let again = said.iter().map(|&Said { id, ref items, .. }| {
        let now = saved.take_inventory(id);
        // Who is filled for the first time has things of which the save said nothing.
        let items = items.as_ref().and(now);
        Said { id, person: saved.person(id).cloned(), items }
    });
    again.collect()
}

/// Whether the plugins that are there say who somebody is.
fn has_base(engine: &Engine, id: FormId) -> bool {
    let who = engine.references.key(id).and_then(|key| engine.references.actor(key));
    who.is_some_and(|who| engine.person(who).is_some())
}

#[test]
#[ignore = "needs saves and plugins of the game"]
fn people_go_into_the_game_and_back() {
    let (mut idle, mut thinking, mut chosen, mut hurt) = (0, 0, 0, 0);
    for data in saves() {
        let save = Contents::read(&data);
        let mut world = World::load(&save);
        world.visit_places_that_wait(&save);
        let (mut engine, said) = load(&mut world, &save);
        let again = say_again(&engine, &mut world.saved_references, &said);
        for (before, after) in said.iter().zip(&again) {
            assert_eq!(&without_missing(before, &engine.forms), after);
        }
        for Said { id, person, .. } in &said {
            match person {
                Some(OnlyActor::Thinking { .. }) => thinking += 1,
                Some(_) => idle += 1,
                None => {}
            }
            let who = engine.references.key(*id).and_then(|key| engine.references.actor(key));
            let leveled = world.saved_references.leveled(*id);
            if let Some((who, leveled)) = who.zip(leveled) {
                let Some(person) = engine.person(who) else {
                    assert!(engine.forms.people.get(leveled.original).is_none(), "{id:?} is nobody");
                    continue;
                };
                let wanted = leveled.changed.configuration.as_ref().map(|configuration| configuration.level);
                assert_eq!(wanted.unwrap_or(person.data.stats.level), person.data.stats.level, "{id:?}");
                chosen += 1;
            }
        }

        // What changes is saved and loaded again, and nobody else is another one.
        let health = Known::Health.link();
        let is_known = |said: &&Said| !matches!(said.person, None | Some(OnlyActor::Thinking { .. }));
        let known: Vec<_> = said.iter().filter(is_known).filter(|said| has_base(&engine, said.id)).collect();
        let who = |engine: &Engine, id| engine.references.actor(engine.references.key(id).unwrap()).unwrap();
        let some: Vec<_> = known.iter().map(|said| said.id).filter(|&id| !engine.is_dead(who(&engine, id))).collect();
        for &id in &some {
            let who = who(&engine, id);
            engine.change_value(who, Layer::Damage, health, -3.0, None).unwrap();
        }
        for &id in some.iter().step_by(3) {
            engine.kill(who(&engine, id), None);
        }
        let state = |engine: &Engine, id| (engine.value(who(engine, id), health), engine.life(who(engine, id)));
        let after: Vec<_> = some.iter().map(|&id| state(&engine, id)).collect();
        let changed = say_again(&engine, &mut world.saved_references, &said);
        hurt += changed.iter().zip(&said).filter(|(now, before)| now.person != before.person).count();
        for Said { id, items, .. } in &changed {
            if let Some(items) = items {
                world.saved_references.keep_inventory(*id, items.clone());
            }
        }
        (world.references, world.cells) = (mem::take(&mut engine.references), mem::take(&mut engine.cells));
        let (engine, loaded) = load(&mut world, &save);
        assert_eq!(loaded, changed);
        assert_eq!(some.iter().map(|&id| state(&engine, id)).collect::<Vec<_>>(), after);
        assert_eq!(u32::from(engine.people.player_level()), save.save.header.level, "the level of the player");
        println!("{} in the world, the player has level {}", said.len(), engine.people.player_level());
    }
    println!("{idle} of whom all is known, {thinking} who think, {chosen} from leveled lists, {hurt} hurt");
    assert!(idle > 100 && chosen > 10 && hurt > 50);
}
