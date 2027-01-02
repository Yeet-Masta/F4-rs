//! Plugins that are made here, and what happens to the things in them. Tests of saves use them too.

use std::slice;

use f4_formats::plugin::{Header, Record};
use f4_forms::{
    FormId, Forms, Link,
    land::Land,
    load_order::{Plugin, Slot},
};
use f4_save::ObjectChanges;
use glam::{Vec2, Vec3};

use super::*;
use crate::ownership::Who;

pub(crate) const WORLD: FormId = FormId(0x900);
pub(crate) const ROOM: FormId = FormId(0xa00);
pub(crate) const CONTAINER: u32 = 0x801;
const DOOR: u32 = 0x802;
pub(crate) const ITEM: u32 = 0x803;
pub(crate) const PERSON: u32 = 0x804;

pub(crate) fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

pub(crate) fn record(tag: &[u8; 4], id: u32, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let numbers = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
    [tag, numbers.as_flattened(), &data].concat()
}

pub(crate) fn group(label: [u8; 4], kind: u32, contents: &[Vec<u8>]) -> Vec<u8> {
    let contents = contents.concat();
    let size = (contents.len() as u32 + 24).to_le_bytes();
    [&b"GRUP"[..], &size, &label, &kind.to_le_bytes(), &[0; 8], &contents].concat()
}

/// Something in a cell, at this place.
pub(crate) fn thing(id: u32, base: u32, flags: u32, position: [f32; 2], others: &[Vec<u8>]) -> Vec<u8> {
    let place: Vec<u8> =
        [position[0], position[1], 0.0, 0.0, 0.0, 0.0].iter().flat_map(|at| at.to_le_bytes()).collect();
    let fields = [&[field(b"NAME", &base.to_le_bytes())], others, &[field(b"DATA", &place)]].concat();
    let tag = if base == PERSON { b"ACHR" } else { b"REFR" };
    record(tag, id, flags, &fields)
}

pub(crate) fn lock(level: u8) -> Vec<u8> {
    field(b"XLOC", &[level, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
}

fn door_to(id: u32, x: f32) -> Vec<u8> {
    let place = [x, 0.0, 0.0, 0.0, 0.0, 0.0].map(f32::to_le_bytes);
    field(b"XTEL", &[&id.to_le_bytes()[..], place.as_flattened(), &[0; 8]].concat())
}

/// A cell with what is always there, and with the rest.
fn cell(id: u32, flags: u32, fields: &[Vec<u8>], always: &[Vec<u8>], others: &[Vec<u8>]) -> Vec<u8> {
    let [cell, always_there, temporary] = [6, 8, 9];
    let id_bytes = id.to_le_bytes();
    let groups = [group(id_bytes, always_there, always), group(id_bytes, temporary, others)];
    [record(b"CELL", id, flags, fields), group(id_bytes, cell, &groups)].concat()
}

pub(crate) fn room(id: u32, always: &[Vec<u8>], others: &[Vec<u8>]) -> Vec<u8> {
    cell(id, 0, &[field(b"DATA", &[1, 0])], always, others)
}

pub(crate) fn square(id: u32, flags: u32, [x, y]: [i32; 2], always: &[Vec<u8>], others: &[Vec<u8>]) -> Vec<u8> {
    let at = [x, y, 0].map(i32::to_le_bytes);
    cell(id, flags, &[field(b"DATA", &[0, 0]), field(b"XCLC", at.as_flattened())], always, others)
}

pub(crate) fn rooms(rooms: &[Vec<u8>]) -> Vec<u8> {
    group(*b"CELL", 0, &[group([0; 4], 2, &[group([0; 4], 3, rooms)])])
}

pub(crate) fn world(persistent: Vec<u8>, squares: &[Vec<u8>]) -> Vec<u8> {
    let blocks = group([0; 4], 4, &[group([0; 4], 5, squares)]);
    let record = record(b"WRLD", WORLD.0, 0, &[field(b"DATA", &[0])]);
    group(*b"WRLD", 0, &[record, group(WORLD.0.to_le_bytes(), 1, &[persistent, blocks])])
}

pub(crate) fn bases() -> Vec<u8> {
    let of = |tag: &[u8; 4], id, fields: &[Vec<u8>]| group(*tag, 0, &[record(tag, id, 0, fields)]);
    [
        of(b"CONT", CONTAINER, &[field(b"DATA", &[2, 0, 0, 0, 0])]),
        of(b"DOOR", DOOR, &[]),
        of(b"MISC", ITEM, &[]),
        of(b"NPC_", PERSON, &[]),
    ]
    .concat()
}

/// Reads plugins, of which each builds on all before it.
fn read(plugins: &[(&str, Vec<u8>)]) -> (Forms, Arc<CellRecords>) {
    let mut forms = Forms::default();
    let plugins: Vec<_> = (0_u8..)
        .zip(plugins)
        .map(|(number, (name, contents))| {
            let header = Header { masters: vec![String::new(); number.into()], ..Header::default() };
            let masters = (0..number).map(Slot::Normal).collect();
            let plugin = Plugin { name: (*name).to_owned(), header, slot: Slot::Normal(number), masters };
            (plugin, [record(b"TES4", 0, 0, &[]), contents.clone()].concat())
        })
        .collect();
    let mut records = CellRecords::default();
    plugins.iter().for_each(|(plugin, data)| forms.load(plugin, data, None).unwrap());
    for (plugin, data) in &plugins {
        records.add(plugin, data, Box::new(data.clone()), &forms).unwrap();
    }
    (forms, Arc::new(records))
}

/// A game with these plugins.
pub(crate) struct World {
    pub(crate) forms: Forms,
    pub(crate) cells: Cells,
    pub(crate) references: References,
    pub(crate) hours: u32,
}

impl World {
    pub(crate) fn new(plugins: &[(&str, Vec<u8>)]) -> Self {
        let (forms, records) = read(plugins);
        let (mut cells, mut references) = (Cells::default(), References::default());
        cells.start(records, &mut references, &forms);
        Self { forms, cells, references, hours: 1 }
    }

    pub(crate) fn go<R>(&mut self, go_on: impl FnOnce(&mut Cells, &mut Game<'_>) -> R) -> R {
        let clock = Clock { hours: self.hours, is_cleared: &|_| false, factors: None };
        go_on(&mut self.cells, &mut Game { references: &mut self.references, forms: &self.forms, clock })
    }

    pub(crate) fn enter(&mut self, room: FormId) -> Vec<Change> {
        self.go(|cells, game| cells.enter_room(Link::new(room), game))
    }

    /// Goes through so many other rooms that no room from before is there any more.
    pub(crate) fn go_away(&mut self) {
        (1..4).for_each(|room| drop(self.enter(FormId(0xb00 + room))));
    }

    fn enter_world(&mut self, x: f32) -> Vec<Change> {
        let Self { forms, cells, references, hours } = self;
        let clock = Clock { hours: *hours, is_cleared: &|_| false, factors: None };
        cells.enter_world(
            &forms.worlds.iter().next().unwrap().clone(),
            Vec2::new(x, 0.0),
            &mut Game { references, forms, clock },
        )
    }

    pub(crate) fn key(&self, id: u32) -> ReferenceKey {
        self.references.key(FormId(id)).unwrap()
    }

    pub(crate) fn is_there(&self, id: u32) -> bool {
        self.references.key(FormId(id)).is_some()
    }
}

/// What was reset in a room that was entered.
fn reset_of(changes: &[Change]) -> Option<&Reset> {
    changes.iter().find_map(|change| match change {
        Change::Loaded { reset, .. } => reset.as_ref(),
        _ => None,
    })
}

#[test]
fn later_plugins_say_what_is_in_a_cell() {
    const AWAY: u32 = Record::DELETED;
    let first = rooms(&[
        room(
            ROOM.0,
            &[thing(0xc00, ITEM, 0x400, [0.0; 2], &[])],
            &[
                thing(0xc01, ITEM, 0, [1.0; 2], &[]),
                thing(0xc02, ITEM, 0, [2.0; 2], &[]),
                thing(0xc03, ITEM, 0, [3.0; 2], &[]),
                thing(0xc04, ITEM, Record::IGNORED, [4.0; 2], &[]),
            ],
        ),
        room(0xb00, &[], &[]),
    ]);
    // The second plugin moves one thing within the room, one to another room, takes one away, and adds one.
    let second = rooms(&[
        room(
            ROOM.0,
            &[],
            &[
                thing(0xc01, ITEM, 0, [5.0; 2], &[]),
                thing(0xc03, ITEM, AWAY, [3.0; 2], &[]),
                thing(0x0100_0c05, ITEM, 0, [6.0; 2], &[]),
            ],
        ),
        room(0xb00, &[], &[thing(0xc02, ITEM, 0, [7.0; 2], &[])]),
    ]);
    let (_, records) = read(&[("first.esm", [bases(), first.clone()].concat()), ("second.esm", second)]);
    let of = |records: &CellRecords, room| -> Vec<u32> {
        records.read(Place::Room(Link::new(room))).unwrap().iter().map(|thing| thing.id().0).collect()
    };
    assert_eq!(of(&records, ROOM), [0xc01, 0x0100_0c05]);
    assert_eq!(of(&records, FormId(0xb00)), [0xc02]);
    assert_eq!(records.always().map(|(_, thing)| thing.id().0).collect::<Vec<_>>(), [0xc00]);

    // Something that was always there can be there only with its cell.
    let second = rooms(&[room(ROOM.0, &[], &[thing(0xc00, ITEM, 0, [9.0; 2], &[])])]);
    let (_, records) = read(&[("first.esm", [bases(), first.clone()].concat()), ("second.esm", second)]);
    assert_eq!(of(&records, ROOM), [0xc01, 0xc02, 0xc03, 0xc00]);
    assert_eq!(records.always().count(), 0);

    // What belongs to a plugin that is no master is always there, and so is what it changes.
    let third = rooms(&[room(
        ROOM.0,
        &[],
        &[thing(0xc01, ITEM, 0, [8.0; 2], &[]), thing(0x0100_0c06, ITEM, 0, [9.0; 2], &[])],
    )]);
    let (_, records) = read(&[("first.esm", [bases(), first].concat()), ("third.esp", third)]);
    assert_eq!(of(&records, ROOM), [0xc02, 0xc03]);
    assert_eq!(records.always().map(|(_, thing)| thing.id().0).collect::<Vec<_>>(), [0xc00, 0xc01, 0x0100_0c06]);
}

#[test]
fn the_last_plugin_says_how_high_land_is() {
    const LAND: u32 = 0xe00;
    let land = |flags, height: f32| {
        const POINTS: usize = Land::POINTS;
        let heights = [&(height / 8.0).to_le_bytes()[..], &[0; POINTS + 3]].concat();
        record(b"LAND", LAND, flags, &[field(b"DATA", &Land::HAS_HEIGHTS.to_le_bytes()), field(b"VHGT", &heights)])
    };
    let plugin = |others: &[Vec<u8>]| {
        let persistent = square(0x901, 0x400, [0, 0], &[], &[]);
        world(persistent, &[square(0x902, 0, [0, 0], &[], others), square(0x903, 0, [1, 0], &[], &[])])
    };
    let height = |plugins: &[(&str, Vec<u8>)], at| {
        let (_, records) = read(plugins);
        let land = records.land(Place::Square(Link::new(WORLD), at)).unwrap();
        land.and_then(|land| Some(land.data.heights?.points[0]))
    };
    let first = ("first.esm", plugin(&[land(0, 80.0)]));
    assert_eq!(height(slice::from_ref(&first), [0, 0]), Some(80.0));
    assert_eq!(height(slice::from_ref(&first), [1, 0]), None);
    let second = ("second.esm", plugin(&[land(0, 160.0)]));
    assert_eq!(height(&[first.clone(), second.clone()], [0, 0]), Some(160.0));
    // All other things of such a plugin are always there.
    let third = ("third.esp", plugin(&[land(0, 240.0)]));
    assert_eq!(height(&[first.clone(), second, third], [0, 0]), Some(240.0));
    let ignored = ("second.esm", plugin(&[land(Record::IGNORED, 160.0)]));
    assert_eq!(height(&[first, ignored], [0, 0]), Some(80.0));
}

#[test]
fn a_cell_that_nobody_asked_for_is_read_when_it_is_needed() {
    let plugin = [bases(), rooms(&[room(ROOM.0, &[], &[thing(0xc01, ITEM, 0, [0.0; 2], &[])])])].concat();
    let (_, records) = read(&[("a.esm", plugin)]);
    let place = Place::Room(Link::new(ROOM));
    let mut reading = Reading::default();
    assert_eq!(reading.take(place, &records).unwrap().len(), 1);
    reading.ask(vec![place], &records);
    reading.forget(place);
    assert_eq!(reading.take(place, &records).unwrap().len(), 1);
}

#[test]
fn a_broken_file_leaves_an_empty_cell() {
    struct Broken;
    impl PluginData for Broken {
        fn part(&self, _: std::ops::Range<usize>) -> std::io::Result<std::borrow::Cow<'_, [u8]>> {
            Err(std::io::ErrorKind::NotFound.into())
        }
    }
    let things = [thing(0xc01, ITEM, 0, [0.0; 2], &[])];
    let data = [record(b"TES4", 0, 0, &[]), bases(), rooms(&[room(ROOM.0, &[], &things)])].concat();
    let plugin =
        Plugin { name: "a.esm".to_owned(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &data, None).unwrap();
    let mut records = CellRecords::default();
    records.add(&plugin, &data, Box::new(Broken), &forms).unwrap();
    let mut world = World::new(&[]);
    world.forms = forms;
    world.cells.start(Arc::new(records), &mut world.references, &world.forms);
    assert_eq!(world.enter(ROOM).len(), 2);
    assert_eq!(world.cells.problems.len(), 1);
    assert!(!world.is_there(0xc01));
}

fn one_room() -> World {
    let things = [
        thing(0xc01, CONTAINER, 0, [1.0; 2], &[lock(50)]),
        thing(0xc02, ITEM, 0, [2.0; 2], &[]),
        thing(0xc03, ITEM, 0, [3.0; 2], &[]),
        thing(0xc04, PERSON, 0, [4.0; 2], &[]),
    ];
    let always = [thing(0xc00, CONTAINER, 0x400, [0.0; 2], &[lock(25)])];
    let others = (0..3).map(|number| room(0xb00 + number, &[], &[]));
    let all: Vec<_> = std::iter::once(room(ROOM.0, &always, &things)).chain(others).collect();
    World::new(&[("a.esm", [bases(), rooms(&all)].concat())])
}

#[test]
fn a_room_is_as_one_left_it() {
    let mut world = one_room();
    assert!(world.is_there(0xc00) && !world.is_there(0xc01), "only some things are always there");
    world.enter(ROOM);
    let [chest, item, taken] = [0xc01, 0xc02, 0xc03].map(|id| world.key(id));
    assert_eq!(world.references.get(item).unwrap().cell, Some(Link::new(ROOM)));
    world.references.set_locked(chest, false);
    world.references.set_owner(chest, Some(Who::Base(Link::new(FormId(7)))));
    world.references.set_linked(chest, None, Some(Link::new(FormId(0xc02))));
    world.cells.delete(taken, &mut world.references);
    let made = world.references.add(Reference::object(FormId(0xff00_0001))).unwrap();
    assert_eq!(world.go(|cells, game| cells.move_to(made, Place::Room(Link::new(ROOM)), game)), Moved::Stays);

    // Without a record, it is remembered even if nothing says that it changed.
    world.references.get_mut(made).unwrap().changes = ReferenceChanges::empty();

    world.go_away();
    assert!([0xc01, 0xc02, 0xc03, 0xff00_0001].iter().all(|&id| !world.is_there(id)));
    assert!(world.is_there(0xc00));
    assert_eq!(world.cells.kept().count(), 3, "the item and the person are as the plugin says");
    assert!(world.references.extra.links.children(FormId(0xc02)).is_empty());

    world.enter(ROOM);
    let new = world.key(0xc01);
    assert_ne!(new, chest);
    assert!(!world.references.lock(new).unwrap().is_locked());
    assert_eq!(world.references.extra.ownerships[new].owner.unwrap().who, Who::Base(Link::new(FormId(7))));
    assert_eq!(world.references.linked(new, None), Some(Link::new(FormId(0xc02))));
    assert_eq!(world.references.extra.links.children(FormId(0xc02)).len(), 1);
    assert!(world.is_there(0xff00_0001) && world.is_there(0xc02) && !world.is_there(0xc03));
    assert_eq!(world.cells.contents(Place::Room(Link::new(ROOM))).len(), 5);
}

#[test]
fn a_room_is_reset_after_three_days() {
    let carried = Place::Room(Link::new(FormId(0xb00)));
    for (hours, is_reset) in [(72, false), (73, true)] {
        let mut world = one_room();
        world.hours = 10;
        world.enter(FormId(0xb00));
        world.enter(ROOM);
        for id in [0xc00, 0xc01] {
            let chest = world.key(id);
            world.references.set_locked(chest, false);
            world.references.get_mut(chest).unwrap().note_change(ObjectChanges::LOCK);
        }
        let taken = world.key(0xc03);
        world.cells.delete(taken, &mut world.references);
        let made = world.references.add(Reference::object(FormId(0xff00_0001))).unwrap();
        let place = Place::Room(Link::new(ROOM));
        assert_eq!(world.go(|cells, game| cells.move_to(made, place, game)), Moved::Stays);
        let item = world.key(0xc02);
        world.references.get_mut(item).unwrap().position = Vec3::X;
        assert_eq!(world.go(|cells, game| cells.move_to(item, carried, game)), Moved::Stays);
        world.go_away();
        assert!(!world.is_there(0xc02), "the room that it is in was forgotten as well");

        world.hours += hours;
        let changes = world.enter(ROOM);
        let locks = [0xc00, 0xc01].map(|id| world.references.lock(world.key(id)).unwrap().is_locked());
        assert_eq!(locks, [is_reset; 2], "{hours}");
        assert_eq!(world.is_there(0xc03), is_reset);
        assert!(world.is_there(0xff00_0001));
        assert!(!world.is_there(0xc02), "the other room was not reset yet");
        let reset = reset_of(&changes).cloned().unwrap_or_default();
        let containers = if is_reset { vec![world.key(0xc00), world.key(0xc01)] } else { Vec::new() };
        assert_eq!(reset.containers, containers);
        assert_eq!(reset.people, [world.key(0xc04)]);
        assert!(!reset.references.contains(&world.key(0xff00_0001)));

        // The other room leaves the item where it was put, but a reset gives it the coordinates of its first place.
        world.enter(FormId(0xb00));
        let item = world.key(0xc02);
        assert_eq!(world.cells.place(item), Some(carried));
        let position = if is_reset { Vec3::new(2.0, 2.0, 0.0) } else { Vec3::X };
        assert_eq!(world.references.get(item).unwrap().position, position);
    }
}

#[test]
fn scripts_can_reset_a_room_at_once() {
    let mut world = one_room();
    world.enter(ROOM);
    let made = world.references.add(Reference::object(FormId(0xff00_0001))).unwrap();
    let place = Place::Room(Link::new(ROOM));
    assert_eq!(world.go(|cells, game| cells.move_to(made, place, game)), Moved::Stays);
    world.go_away();
    let record = world.forms.cells.get(ROOM).unwrap().clone();
    world.cells.states.get_or_add(&record).left_at = reset::AT_ONCE;
    let changes = world.enter(ROOM);
    assert!(reset_of(&changes).is_some());
    assert!(!world.is_there(0xff00_0001));
    assert_eq!(world.cells.states.get(Link::new(ROOM)).unwrap().left_at, world.hours);
}

fn room_and_world() -> World {
    let far = |x: f32| [x * Cell::SIZE, 10.0];
    let here = [thing(0xc00, DOOR, 0x400, [0.0; 2], &[door_to(0xd00, 500.0)])];
    let there =
        [thing(0xd00, DOOR, 0x400, far(0.5), &[door_to(0xc00, 0.0)]), thing(0xd01, PERSON, 0x400, far(20.5), &[])];
    let persistent = square(0x901, 0x400, [0, 0], &there, &[]);
    let squares =
        [square(0x902, 0, [0, 0], &[], &[thing(0xd02, ITEM, 0, far(0.25), &[])]), square(0x903, 0, [1, 0], &[], &[])];
    let rooms = rooms(&[room(ROOM.0, &here, &[thing(0xc01, PERSON, 0, [0.0; 2], &[])])]);
    World::new(&[("a.esm", [bases(), rooms, world(persistent, &squares)].concat())])
}

#[test]
fn doors_lead_to_another_cell() {
    let mut world = room_and_world();
    world.enter(ROOM);
    let door = world.key(0xc00);
    let changes = world.go(|cells, game| cells.go_through(door, game)).unwrap();
    assert_eq!(changes[0], Change::Detached(Place::Room(Link::new(ROOM))));
    assert_eq!(changes.iter().filter(|change| matches!(change, Change::Attached(_))).count(), 25);
    assert!(world.is_there(0xd02));
    let inside = Link::new(FormId(0x902));
    assert_eq!(world.references.get(world.key(0xd00)).unwrap().cell, Some(inside));
    // That square is not loaded. So it belongs to the cell of the whole world.
    assert_eq!(world.references.get(world.key(0xd01)).unwrap().cell, Some(Link::new(FormId(0x901))));

    let back = world.key(0xd00);
    let changes = world.go(|cells, game| cells.go_through(back, game)).unwrap();
    assert_eq!(changes.last(), Some(&Change::Attached(Place::Room(Link::new(ROOM)))));
    assert_eq!(world.cells.nearby().room(), Some(Link::new(ROOM)));
}

#[test]
fn what_moves_changes_its_cell() {
    let mut world = room_and_world();
    world.enter_world(0.0);
    let (item, walker) = (world.key(0xd02), world.key(0xd01));
    let at = |x| Place::Square(Link::new(WORLD), [x, 0]);
    let go = |world: &mut World, key, x: f32| {
        world.references.get_mut(key).unwrap().position = Vec3::new(x * Cell::SIZE, 0.0, 0.0);
        world.go(|cells, game| cells.follow(key, game))
    };
    assert_eq!(go(&mut world, item, 1.5), Moved::Stays);
    assert_eq!(world.cells.place(item), Some(at(1)));
    assert_eq!(world.references.get(item).unwrap().cell, Some(Link::new(FormId(0x903))));
    assert!(world.references.get(item).unwrap().changes.contains(ReferenceChanges::CELL));
    // A square without a record is a cell, too. What is always there stays if its square is not loaded.
    assert_eq!(go(&mut world, item, 2.5), Moved::Stays);
    assert_eq!(go(&mut world, walker, 30.5), Moved::Stays);
    assert_eq!(world.cells.place(walker), Some(at(30)));
    assert_eq!(go(&mut world, item, 29.5), Moved::Gone);
    assert!(!world.is_there(0xd02));
    world.enter_world(28.0 * Cell::SIZE);
    assert_eq!(world.cells.place(world.key(0xd02)), Some(at(29)));
}

#[test]
fn people_can_be_in_rooms_that_are_not_loaded() {
    let mut world = room_and_world();
    world.enter(ROOM);
    let person = world.key(0xc01);
    world.enter_world(0.0);
    let nowhere = Place::Square(Link::new(WORLD), [60, 60]);
    let other = Place::Room(Link::new(FormId(0xb77)));
    assert_eq!(world.go(|cells, game| cells.move_to(person, other, game)), Moved::Stays);
    assert_eq!(world.cells.contents(other), [person]);
    assert_eq!(world.go(|cells, game| cells.move_to(person, nowhere, game)), Moved::Gone);
    assert_eq!(world.cells.kept().count(), 1);
}

#[test]
fn what_is_only_there_with_something_else_follows_it() {
    const DISABLED: u32 = Reference::DISABLED;
    let with = |id: u32| field(b"XESP", &[&id.to_le_bytes()[..], &[0; 4]].concat());
    let always = [thing(0xc00, ITEM, 0x400 | DISABLED, [0.0; 2], &[])];
    let others = [
        thing(0xc01, ITEM, 0, [0.0; 2], &[with(0xc00)]),
        thing(0xc02, ITEM, 0, [0.0; 2], &[with(0xc01)]),
        thing(0xc03, ITEM, 0, [0.0; 2], &[with(0xc00)]),
    ];
    let mut world = World::new(&[("a.esm", [bases(), rooms(&[room(ROOM.0, &always, &others)])].concat())]);
    let are_disabled =
        |world: &World| [0xc01, 0xc02, 0xc03].map(|id| world.references.get(world.key(id)).unwrap().is_disabled());
    world.enter(ROOM);
    assert_eq!(are_disabled(&world), [true; 3]);
    // A script brings one of them, whatever it depends on.
    let own = world.key(0xc03);
    world.references.get_mut(own).unwrap().set_disabled(false);
    world.go_away();
    assert_eq!(world.cells.kept().count(), 1);

    world.enter(ROOM);
    assert_eq!(are_disabled(&world), [true, true, false]);
    world.go_away();
    let switch = world.key(0xc00);
    world.references.get_mut(switch).unwrap().set_disabled(false);
    world.enter(ROOM);
    assert_eq!(are_disabled(&world), [false; 3]);
}

#[test]
fn what_is_always_there_stays_away_once_it_is_taken() {
    let mut world = one_room();
    world.enter(ROOM);
    let chest = world.key(0xc00);
    world.cells.delete(chest, &mut world.references);
    world.go_away();
    world.hours += 1000;
    assert!(reset_of(&world.enter(ROOM)).is_some());
    assert!(!world.is_there(0xc00));
    assert!(world.cells.kept().any(|kept| kept.reference.id() == FormId(0xc00)));
}
