//! Saves that are made here, and a world of plugins that are made in the tests of cells.

use std::time::SystemTime;

use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Found, LoadOrder},
};
use f4_save::{
    ChangedActor, ChangedForm, ChangedObject, ChangedReference, Extra, LongList, ReferenceChanges, SavedPlugins,
    actor::{OnlyActor, SavedPlayer},
    base_actor::FactionRank,
    cell::{self, CellChanges, CellFlags, ChangedCell, Left, Outdoors, SkyCell},
    extra,
    inventory::{self, Stack},
    location::{ChangedEncounterZone, EncounterZoneChanges, Visits},
    reference::{ChangedPlace, CreatedFlags, CreatedReference, FarPlace, FormFlags, Place as SavedPlace, Position},
};
use glam::Vec3;

use super::{
    Loading, PlayerPlace, SavedCell, SavedCells, SavedReference, SavedReferences, SavedZone, SavedZones,
    references::SavedForms,
};
use crate::{
    Reference, ReferenceKey,
    actor::CrimeFaction,
    cells::{
        Cells, Change, Game, Place, Zones,
        reset::ZoneTimes,
        tests::{CONTAINER, ITEM, PERSON, ROOM, WORLD, World, bases, field, lock, room, rooms, square, thing, world},
    },
    item::Item,
    ownership::{Owner, Who},
};

const OTHER_ROOM: FormId = FormId(0xb00);
const CREATED: FormId = FormId(0xff00_0801);
/// Something in `ROOM` that is only there with its cell, a container beside it, and somebody.
const BALL: FormId = FormId(0xc01);
const CHEST: FormId = FormId(0xc02);
const GUARD: FormId = FormId(0xc03);
/// Something that is only there with the ball.
const LAMP: FormId = FormId(0xc04);

/// Two rooms, and a world with a square that has something in it.
fn game() -> World {
    let things = [
        thing(BALL.0, ITEM, 0, [1.0; 2], &[]),
        thing(CHEST.0, CONTAINER, 0, [2.0; 2], &[lock(50)]),
        thing(GUARD.0, PERSON, 0, [3.0; 2], &[]),
        thing(LAMP.0, ITEM, 0, [4.0; 2], &[field(b"XESP", &[BALL.0.to_le_bytes(), [0; 4]].concat())]),
    ];
    let inside = rooms(&[
        room(ROOM.0, &[], &things),
        room(OTHER_ROOM.0, &[], &[]),
        room(0xb01, &[], &[]),
        room(0xb02, &[], &[]),
        room(0xb03, &[], &[]),
    ]);
    let persistent = square(0x901, 0x400, [0, 0], &[], &[]);
    let outside = world(persistent, &[square(0x902, 0, [0, 0], &[], &[thing(0xd01, ITEM, 0, [5.0; 2], &[])])]);
    World::new(&[("first.esm", [bases(), inside, outside].concat())])
}

fn with<R>(world: &mut World, action: impl FnOnce(&mut Loading<'_, '_>) -> R) -> R {
    let sky = [SkyCell { world: WORLD, cell: FormId(0xff00_0777) }];
    world.go(|cells, game| action(&mut Loading { cells, game, sky: &sky, plugins: &SavedPlugins::default() }))
}

fn load(world: &mut World, saved: &[SavedReference]) -> (SavedReferences, Vec<ReferenceKey>) {
    with(world, |loading| SavedReferences::load(saved.to_vec(), loading))
}

/// Does something with cells, and lets what waits for them follow.
fn go(
    world: &mut World,
    saved: &mut SavedReferences,
    go_on: impl FnOnce(&mut Cells, &mut Game<'_>) -> Vec<Change>,
) -> Vec<ReferenceKey> {
    with(world, |loading| {
        let changes = go_on(loading.cells, loading.game);
        saved.follow(&changes, loading)
    })
}

fn enter(world: &mut World, saved: &mut SavedReferences, room: FormId) -> Vec<ReferenceKey> {
    go(world, saved, |cells, game| cells.enter_room(Link::new(room), game))
}

fn saved_of(world: &World, saved: &SavedReferences) -> SavedForms {
    saved.saved(&world.cells, &world.references, |_| None)
}

fn at(location: FormId, x: f32) -> Position {
    Position { location, position: [x, 1.0, 0.0], angles: [0.0, 0.0, 0.5] }
}

fn object(
    id: FormId,
    changes: ReferenceChanges,
    place: Option<SavedPlace>,
    reference: ChangedReference,
) -> SavedReference {
    let place = ChangedPlace { place, physics: None };
    SavedReference { id, changes, contents: ChangedForm::Object(Box::new(ChangedObject { place, reference })) }
}

/// The ball, which somebody put to another place in its room, and hid.
fn moved_ball() -> SavedReference {
    let form_flags = Some(FormFlags { record: Reference::DISABLED | 0x0080_0000, game: 7 });
    let reference = ChangedReference { form_flags, ..ChangedReference::default() };
    let changes = ReferenceChanges::MOVED | ReferenceChanges::FORM_FLAGS;
    object(BALL, changes, Some(SavedPlace::Near(at(ROOM, 7.0))), reference)
}

#[test]
fn what_waits_comes_with_its_cell() {
    let mut world = game();
    let (mut saved, changed) = load(&mut world, &[moved_ball()]);
    assert_eq!((changed, saved.is_waiting(BALL)), (vec![], true));
    assert_eq!(saved_of(&world, &saved).references, [moved_ball()]);

    let changed = enter(&mut world, &mut saved, ROOM);
    assert_eq!((changed, saved.is_waiting(BALL)), (vec![world.key(BALL.0)], false));
    let ball = world.references.get(world.key(BALL.0)).unwrap();
    assert_eq!((ball.position, ball.angle.z, ball.is_disabled()), (Vec3::new(7.0, 1.0, 0.0), 0.5, true));
    assert_eq!(saved_of(&world, &saved).references, [moved_ball()]);

    // Also when its cell is not there any more.
    (1..4).for_each(|room| drop(enter(&mut world, &mut saved, FormId(0xb00 + room))));
    assert!(!world.is_there(BALL.0));
    assert_eq!(saved_of(&world, &saved).references, [moved_ball()]);
}

#[test]
fn what_happens_afterwards_is_in_the_next_save() {
    let mut world = game();
    world.enter(ROOM);
    let (saved, changed) = load(&mut world, &[moved_ball()]);
    let [ball] = changed[..] else { panic!("{changed:?}") };
    world.references.get_mut(ball).unwrap().set_disabled(false);
    world.references.get_mut(ball).unwrap().position.x = 8.0;
    world.references.set_locked(world.key(CHEST.0), false);

    let references = saved_of(&world, &saved).references;
    let [ball, chest] = &references[..] else { panic!("{references:?}") };
    let ChangedForm::Object(ball) = &ball.contents else { panic!("no object") };
    assert_eq!(ball.place.place, Some(SavedPlace::Near(Position { position: [8.0, 1.0, 0.0], ..at(ROOM, 8.0) })));
    // What the world does not know about the flags is as it was.
    assert_eq!(ball.reference.form_flags, Some(FormFlags { record: 0x0080_0000, game: 7 }));

    let unlocked = extra::Lock { level: 50, flags: 0, key: FormId(0), tries: 0 };
    let expected = ChangedReference { extra: Some(vec![Extra::Lock(unlocked)]), ..ChangedReference::default() };
    assert_eq!(*chest, object(CHEST, ReferenceChanges::from_bits_retain(1 << 12), None, expected));
}

#[test]
fn what_is_in_another_room_is_not_in_its_own() {
    let mut world = game();
    let far = |now| SavedPlace::Far(FarPlace { now, original: ROOM, original_cell: [0, 0] });
    let ball = object(BALL, ReferenceChanges::CELL, Some(far(at(OTHER_ROOM, 4.0))), ChangedReference::default());
    // It stays where it is, but has to be there always.
    let promoted = ChangedReference { extra: Some(Vec::new()), ..ChangedReference::default() };
    let chest = object(CHEST, ReferenceChanges::PROMOTED, Some(far(at(ROOM, 2.0))), promoted);
    let both = [ball, chest];
    let (mut saved, changed) = load(&mut world, &both);
    assert_eq!(changed, [world.key(CHEST.0)]);
    assert!(!world.is_there(BALL.0) && !saved.is_waiting(BALL));
    assert_eq!(saved_of(&world, &saved).references, both);

    enter(&mut world, &mut saved, ROOM);
    assert!(!world.is_there(BALL.0) && world.is_there(GUARD.0));
    enter(&mut world, &mut saved, OTHER_ROOM);
    let ball = world.key(BALL.0);
    assert_eq!(world.cells.place(ball), Some(Place::Room(Link::new(OTHER_ROOM))));
    assert!(world.cells.record(ball).is_some(), "nobody knows its record");
    assert_eq!(saved_of(&world, &saved).references, both);
}

#[test]
fn what_is_only_there_with_something_follows_it() {
    let lamp = |is_disabled| {
        let record = if is_disabled { Reference::DISABLED } else { 0 };
        let form_flags = Some(FormFlags { record, game: 0 });
        let reference = ChangedReference { form_flags, ..ChangedReference::default() };
        object(LAMP, ReferenceChanges::FORM_FLAGS, None, reference)
    };
    let is_disabled = |world: &World, id: FormId| world.references.get(world.key(id.0)).map(Reference::is_disabled);
    // Somebody hid the ball. The save says nothing about the lamp, or that it is there.
    for saved in [vec![moved_ball()], vec![moved_ball(), lamp(false)]] {
        let mut world = game();
        world.enter(ROOM);
        let (rest, _) = load(&mut world, &saved);
        assert_eq!([BALL, LAMP].map(|id| is_disabled(&world, id)), [Some(true); 2]);
        // Nobody did that to the lamp, so it is no change.
        assert_eq!(saved_of(&world, &rest).references.len(), saved.len());
    }
    // It is the same if they come with their cell.
    let mut world = game();
    let (mut rest, _) = load(&mut world, &[moved_ball(), lamp(false)]);
    enter(&mut world, &mut rest, ROOM);
    assert_eq!([BALL, LAMP].map(|id| is_disabled(&world, id)), [Some(true); 2]);
}

#[test]
fn places_that_cannot_be_are_not_believed() {
    let near =
        |position| object(BALL, ReferenceChanges::MOVED, Some(SavedPlace::Near(position)), ChangedReference::default());
    let nowhere = Position { position: [f32::NAN, 0.0, 0.0], ..at(ROOM, 0.0) };
    // It says itself that it is in its own room, and then names another one.
    for place in [at(OTHER_ROOM, 5.0), nowhere] {
        let mut world = game();
        world.enter(ROOM);
        load(&mut world, &[near(place)]);
        let ball = world.key(BALL.0);
        assert_eq!(world.references.get(ball).unwrap().position, Vec3::new(1.0, 1.0, 0.0));
        assert_eq!(world.cells.place(ball), Some(Place::Room(Link::new(ROOM))));
    }
}

#[test]
fn what_physics_moves_is_saved_where_it_is() {
    let mut world = game();
    world.enter(ROOM);
    let ball = world.references.get_mut(world.references.key(BALL).unwrap()).unwrap();
    ball.changes = ReferenceChanges::MOVED_BY_PHYSICS | ReferenceChanges::ANIMATION | ReferenceChanges::INVENTORY;
    let saved = saved_of(&world, &SavedReferences::default()).references;
    let position = Position { location: ROOM, position: [1.0, 1.0, 0.0], angles: [0.0; 3] };
    let place = Some(SavedPlace::Near(position));
    // How it moves, what its animation does and what it has in it is not known, so nothing is said of that.
    assert_eq!(saved, [object(BALL, ReferenceChanges::MOVED, place, ChangedReference::default())]);
}

#[test]
fn what_the_game_made_comes_back() {
    let mut world = game();
    world.enter(ROOM);
    let created = |id, location, flags| {
        let place = CreatedReference { position: at(location, 9.0), flags, base: FormId(ITEM) };
        object(id, ReferenceChanges::empty(), Some(SavedPlace::Created(place)), ChangedReference::default())
    };
    let here = created(CREATED, ROOM, CreatedFlags::CREATED);
    let elsewhere = created(FormId(CREATED.0 + 1), OTHER_ROOM, CreatedFlags::CREATED | CreatedFlags::PERSISTENT);
    // The cell of the sky belongs to its world, whose square is not loaded.
    let in_sky = created(FormId(CREATED.0 + 2), FormId(0xff00_0777), CreatedFlags::CREATED);
    let nowhere = created(FormId(CREATED.0 + 3), FormId(0x0500_0800), CreatedFlags::CREATED);
    let all = [here, elsewhere, in_sky, nowhere];
    let (saved, changed) = load(&mut world, &all);
    assert_eq!(changed, [CREATED.0, CREATED.0 + 1].map(|id| world.key(id)));
    assert_eq!(world.references.get(changed[0]).unwrap().base, FormId(ITEM).link());
    assert_eq!(world.cells.kept().next().unwrap().place, Place::Square(Link::new(WORLD), [0, 0]));
    assert!(saved.is_waiting(FormId(CREATED.0 + 3)), "its place is gone with a plugin");
    assert_eq!(saved_of(&world, &saved).references, all);
}

#[test]
fn what_somebody_took_stays_away() {
    let mut world = game();
    world.enter(ROOM);
    let form_flags = Some(FormFlags { record: 0x20, game: 0 });
    let reference = ChangedReference { form_flags, ..ChangedReference::default() };
    let taken = object(BALL, ReferenceChanges::FORM_FLAGS, None, reference);
    let (mut saved, changed) = load(&mut world, std::slice::from_ref(&taken));
    assert_eq!((changed, world.is_there(BALL.0)), (vec![], false));
    enter(&mut world, &mut saved, OTHER_ROOM);
    enter(&mut world, &mut saved, ROOM);
    assert!(!world.is_there(BALL.0));
    assert_eq!(saved_of(&world, &saved).references, [taken]);
}

#[test]
fn a_reset_wins_over_the_save() {
    let mut world = game();
    world.hours = 200;
    let chest = ChangedReference {
        extra: Some(Vec::new()),
        inventory: Some(LongList(vec![inventory::Item {
            base: FormId(ITEM),
            stacks: LongList(vec![Stack { extra: Vec::new(), count: 3, flags: 0 }]),
        }])),
        ..ChangedReference::default()
    };
    let changes = ReferenceChanges::INVENTORY | ReferenceChanges::from_bits_retain(1 << 12);
    let chest = object(CHEST, changes, None, chest);
    let (mut saved, _) = load(&mut world, &[moved_ball(), chest]);
    // The player was there long ago.
    let left = ChangedCell { left: Some(Left::Indoors { time: 100 }), ..ChangedCell::default() };
    let cell = SavedCell { id: ROOM, changes: CellChanges::LEFT, contents: left };
    SavedCells::default().load([cell], &mut world.cells.states, &world.forms);

    enter(&mut world, &mut saved, ROOM);
    let [ball, chest] = [BALL, CHEST].map(|id| world.key(id.0));
    assert_eq!(world.references.get(ball).unwrap().position.x, 1.0);
    // The lock that somebody had taken away is there again. Filling the chest is not a matter of cells.
    assert_eq!(world.references.lock(chest).map(|lock| lock.level), Some(50));
    assert_eq!(saved.take_inventory(CHEST).unwrap().0.len(), 1);
    assert_eq!(saved.take_inventory(CHEST), None);
    saved.keep_inventory(CHEST, LongList(Vec::new()));
    let left = saved_of(&world, &saved).references;
    let [SavedReference { id: CHEST, changes: ReferenceChanges::INVENTORY, contents: ChangedForm::Object(chest) }] =
        &left[..]
    else {
        panic!("{left:?}")
    };
    assert_eq!(chest.reference.inventory, Some(LongList(Vec::new())));
}

#[test]
fn people_need_what_a_save_says_about_them() {
    let mut world = game();
    world.enter(ROOM);
    let guard = world.key(GUARD.0);
    world.references.get_mut(guard).unwrap().set_disabled(true);
    let nothing = SavedReferences::default();
    assert_eq!(saved_of(&world, &nothing), SavedForms { references: vec![], left_out: vec![GUARD] });

    let extra = vec![
        Extra::Promoters(vec![FormId(0x28a)]),
        Extra::Ghost(true),
        Extra::Voice(FormId(0x77)),
        Extra::Scene(FormId(0x78)),
    ];
    let actor = ChangedActor {
        place: ChangedPlace { place: None, physics: None },
        attention: None,
        flags: 5,
        reference: ChangedReference { extra: Some(extra), ..ChangedReference::default() },
        actor: Some(OnlyActor { flags: 3, player: Some(Box::new(SavedPlayer::default())), ..OnlyActor::default() }),
    };
    let contents = ChangedForm::Actor(Box::new(actor.clone()));
    let (saved, _) = load(&mut world, &[SavedReference { id: GUARD, changes: ReferenceChanges::GAME_ONLY, contents }]);
    let key = world.references.actor(guard).unwrap();
    let state = &mut world.references.extra.actors[key];
    assert_eq!((state.is_ghost, state.voice), (true, FormId(0x77).link()));
    state.is_ghost = false;
    state.is_essential = Some(false);

    let SavedForms { references, left_out } = saved_of(&world, &saved);
    assert_eq!(left_out, []);
    let ChangedForm::Actor(again) = &references[0].contents else { panic!("nobody") };
    let essential =
        extra::Essential { is_essential: extra::Override(Some(false)), is_protected: extra::Override(None) };
    // What the world does not know keeps its place, what is gone leaves it, and what is new comes last.
    let [promoters, _, voice, scene] = actor.reference.extra.as_deref().unwrap() else { panic!("another list") };
    let expected = [promoters.clone(), voice.clone(), scene.clone(), Extra::Essential(essential)];
    assert_eq!(again.reference.extra.as_deref(), Some(&expected[..]));
    assert_eq!((again.flags, &again.actor), (5, &actor.actor));
}

#[test]
fn extra_data_has_its_meaning_in_the_world() {
    const QUEST: FormId = FormId(0x66);
    let of_quest = |message, quest, instance| {
        let source = extra::NameSource::Quest { message: FormId(message), quest, instance };
        Extra::Name(extra::ChangedName { source, flags: 0, replacements: Vec::new() })
    };
    let links = [(0, 0x31), (0x30, 0x32)];
    let links = links
        .map(|(keyword, reference)| extra::LinkedReference { keyword: FormId(keyword), reference: FormId(reference) });
    let teleport = extra::Teleport { position: [1.0, 2.0, 3.0], angles: [0.0, 0.0, 4.0], flags: 2, door: CHEST };
    let factions = extra::ChangedFactions {
        ranks: vec![FactionRank { faction: FormId(0x40), rank: -1 }],
        crime_faction: FormId(0),
        has_no_crime_faction: true,
    };
    let part = extra::Mod { form: FormId(0x55), place: 1, rank: 2, is_disabled: true };
    let all = vec![
        Extra::Count(0xffff),
        Extra::Owner(extra::Owner { owner: FormId(0), reference: GUARD, is_free_to_take: true }),
        Extra::OwnerGlobal(FormId(0x50)),
        Extra::OwnerRank(3),
        Extra::Poison(extra::Poison { poison: FormId(0x51), count: 4 }),
        Extra::Enchantment(extra::Enchantment { enchantment: FormId(0x52), charge: 5 }),
        Extra::Teleport(teleport),
        // Without a record, there is nothing that a map could show.
        Extra::MapMarker(3),
        Extra::Links(links.to_vec()),
        Extra::PowerLinks(vec![extra::PowerLink { reference: BALL, number: 6 }]),
        Extra::EncounterZone(FormId(0x53)),
        Extra::Factions(factions),
        Extra::Mods(extra::Mods { combination: 2, mods: LongList(vec![part]) }),
        Extra::ModRank(4),
        of_quest(0x54, FormId(0), -1),
    ];
    let mut world = game();
    world.enter(ROOM);
    let guard = world.key(GUARD.0);
    let references = &mut world.references;
    let changes = ReferenceChanges::all();
    let order = references.take_over(guard, &all, changes, &SavedPlugins::default());

    assert_eq!(references.count(guard), -1);
    let owner = references.extra.ownerships[guard];
    assert_eq!(owner.owner, Some(Owner { who: Who::Actor(GUARD), is_no_crime: true }));
    assert_eq!((references.other_door(guard), references.cell_behind(guard)), (Some(world.key(CHEST.0)), ROOM.link()));
    let references = &world.references;
    assert_eq!(references.linked(guard, FormId(0x30).link()), FormId(0x32).link());
    assert_eq!(references.extra.links.children(FormId(0x31)).len(), 1);
    let actor = &references.extra.actors[references.actor(guard).unwrap()];
    assert_eq!(actor.crime_faction, CrimeFaction::Nobody);
    assert_eq!(references.extra.map_markers.get(guard), None);
    assert_eq!(order.arrange(references.extra_data(guard)), all);

    // A quest knows which of its runs a name is from.
    let mut item = Item::default();
    assert!(item.take_over(&of_quest(0x54, QUEST, 7), &SavedPlugins::default()));
    assert_eq!(item.name.as_ref().unwrap().quest, Some((Link::new(QUEST), 7)));
    assert_eq!(item.saved(), [of_quest(0x54, QUEST, 7)]);

    // A save that says nothing of all that takes it away, and what is linked to others too.
    world.references.take_over(guard, &[], changes, &SavedPlugins::default());
    assert_eq!(world.references.extra_data(guard), []);
    assert_eq!(world.references.extra.links.children(FormId(0x31)).len(), 0);
}

#[test]
fn names_say_who_gave_them() {
    let name = |text: &str, flags| {
        let source = extra::NameSource::Given(super::extra::as_text(text));
        Extra::Name(extra::ChangedName { source, flags, replacements: Vec::new() })
    };
    let mut item = Item::default();
    let order = super::Order::new(&[name("Pipe Pistol", 0)], |extra| item.take_over(extra, &SavedPlugins::default()));
    assert_eq!(order.arrange(item.saved()), [name("Pipe Pistol", 0)]);
    item.rename("Old Faithful");
    assert_eq!(order.arrange(item.saved()), [name("Old Faithful", 1)]);
}

#[test]
fn leveled_lists_move_with_their_plugins() {
    let found = |name: &str, masters: &[&str]| Found {
        name: name.to_owned(),
        written: SystemTime::UNIX_EPOCH,
        header: Header { masters: masters.iter().map(|&name| name.to_owned()).collect(), ..Header::default() },
    };
    // The first add-on was not there when the game was saved.
    let plugins = vec![
        found("Fallout4.esm", &[]),
        found("DLCRobot.esm", &["Fallout4.esm"]),
        found("DLCCoast.esm", &["DLCRobot.esm"]),
    ];
    let today = LoadOrder::new(plugins, &[], "").unwrap();
    let plugins = SavedPlugins::new(&[b"Fallout4.esm", b"DLCCoast.esm", b"gone.esm"], &[], &today);
    let list = |saved| {
        let mut item = Item::default();
        assert!(item.take_over(&Extra::LeveledItem(saved), &plugins));
        item.leveled_list
    };
    assert_eq!([0x0100_0800, 0x0200_0800].map(list), [Some(FormId(0x0200_0800)), None]);
}

#[test]
fn cells_know_what_the_world_does_not() {
    let world = game();
    let mut cells = Cells::default();
    let seen = Some(cell::Seen::Outdoors([1; 8]));
    let left = Left::Outdoors(Outdoors { world: 2, cell: [0, 0], time: 30 });
    let outside = ChangedCell { left: Some(left), seen, ..ChangedCell::default() };
    let changes = CellChanges::LEFT | CellChanges::OUTDOORS | CellChanges::SEEN;
    let outside = SavedCell { id: FormId(0x902), changes, contents: outside };
    let flags = ChangedCell { flags: Some(CellFlags::from_bits_retain(0x0001)), ..ChangedCell::default() };
    let inside = SavedCell { id: ROOM, changes: CellChanges::FLAGS, contents: flags };
    let gone = ChangedCell { owner: Some(FormId(7)), ..ChangedCell::default() };
    let gone = SavedCell { id: FormId(0x0500_0001), changes: CellChanges::OWNER, contents: gone };
    let all = [outside.clone(), inside, gone];
    let mut saved = SavedCells::default();
    saved.load(all.clone(), &mut cells.states, &world.forms);
    let mut worlds = vec![FormId(0x3c), WORLD];
    assert_eq!(saved.saved(&cells, &world.forms, &mut worlds), all);
    assert_eq!(worlds, [FormId(0x3c), WORLD]);

    // The player comes there again, somebody gives the room a name, and the next save has no world yet.
    let record = |id| world.forms.cells.get(id).unwrap();
    cells.states.get_or_add(record(FormId(0x902))).left_at = 31;
    cells.states.get_or_add(record(ROOM)).title = Some("Home".to_owned());
    let mut worlds = Vec::new();
    let again = saved.saved(&cells, &world.forms, &mut worlds);
    let left = Left::Outdoors(Outdoors { world: 1, cell: [0, 0], time: 31 });
    assert_eq!((again[0].contents.left, &again[0].contents.seen), (Some(left), &outside.contents.seen));
    assert_eq!(again[1].changes, CellChanges::FLAGS | CellChanges::NAME);
    assert_eq!(again[1].contents.name.as_ref().map(|name| &*name.0), Some(&b"Home"[..]));
    assert_eq!(worlds, [WORLD]);
}

#[test]
fn squares_without_a_record_keep_their_numbers() {
    let world = Some(Link::new(WORLD));
    let mut created = vec![FormId(0); 9];
    // The second column, in the north.
    created[5] = CREATED;
    let deaths = vec![cell::Deaths { base: FormId(7), count: 2 }];
    let loaded = cell::LoadedCells { deaths, side: 3, created, waiting: vec![BALL] };
    let mut saved = SavedCells::default();
    saved.load_around(&loaded, world, [10, 20]);
    assert_eq!(saved.saved_around(world, [10, 20], 3), loaded);
    // One square to the north, it is in the middle of its column.
    let places = saved.saved_around(world, [10, 21], 3).created;
    assert_eq!(places.iter().position(|&id| id == CREATED), Some(4));
    assert_eq!(saved.saved_around(None, [10, 20], 3).created, [FormId(0); 9]);
}

#[test]
fn the_player_goes_where_the_save_has_them() {
    let mut world = game();
    let place = |location, position| cell::PlayerPlace {
        next_form: 0xff00_0900,
        world: WORLD,
        middle: [1, 0],
        location,
        position,
    };
    // Just behind the border, so the grid is still around the cell before.
    let outside = place(WORLD, [4000.0, 50.0, 6.0]);
    let player = PlayerPlace::load(&outside, &world.forms).unwrap();
    assert_eq!(player.place, Place::Square(Link::new(WORLD), [0, 0]));
    world.go(|cells, game| player.enter(cells, game));
    assert_eq!(world.cells.nearby().loaded().unwrap().first, [-1, -2]);
    let mut player = PlayerPlace { middle: [0; 2], world: None, ..player };
    player.update(&world.cells, player.position);
    assert_eq!(player.saved(), outside);

    let inside = place(ROOM, [1.0, 2.0, 3.0]);
    let player = PlayerPlace::load(&inside, &world.forms).unwrap();
    assert_eq!((player.place, player.saved()), (Place::Room(Link::new(ROOM)), inside));
    assert_eq!(PlayerPlace::load(&place(FormId(0x0500_0001), [0.0; 3]), &world.forms), None);
}

#[test]
fn areas_keep_their_level() {
    let visits = Visits { left: 5, entered: 4, reset: 3, level: 12, unused: [1, 2] };
    let contents = ChangedEncounterZone { visits: Some(visits), ..ChangedEncounterZone::default() };
    let gone = SavedZone { id: FormId(0x0500_0001), changes: EncounterZoneChanges::VISITS, contents };
    let mut zones = Zones::default();
    let mut saved = SavedZones::load([gone.clone()], &mut zones, &Forms::default());
    assert_eq!(saved.saved(&zones), [gone]);

    let here = Link::new(FormId(0x800));
    zones.set_times(here, ZoneTimes { entered: 9, left: 0, reset: 9 });
    saved.set_level(here.id, 30);
    assert_eq!((saved.level(here.id), saved.level(FormId(0x801))), (Some(30), None));
    let visits = saved.saved(&zones)[0].contents.visits.clone().unwrap();
    assert_eq!((visits.entered, visits.left, visits.reset, visits.level), (9, 0, 9, 30));
}
