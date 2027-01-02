//! To find objects.

use std::ffi::c_void;

use f4_ai::packages::{
    inputs::{Inputs, Value},
    places::{Area, Nearness},
    rules::objects::ObjectKind,
    targets::found::{Access, Found, FoundObjects},
    tree::{
        Outcome, Turn,
        use_object::search::{Candidate, Item, Order, Search, Seeker, Sort},
    },
};
use f4_core::random::Random;
use f4_forms::{
    Any, FormId, Link,
    keyword::Keyword,
    package::{PackageTarget, TargetChoice},
};
use f4_world::ReferenceKey;

use super::stage::{
    Choose, LAST, ME, Ours, TestArea, Theirs, Thing, area_number, area_of, class, form, game_with_stage, given, inputs,
    key, link, number, number_of, object, our_area, part, read, room, same_bytes, theirs, write,
};

const PROCESS: usize = 0x1_406d_1c60;
const INIT: usize = 0x1_406d_1b70;
const LOAD: usize = 0x1_406d_29b0;
const SAVE: usize = 0x1_406d_28d0;
/// Whether so much happens in the scene that nobody looks for anything, and how long a frame takes.
const IS_BUSY: usize = 0x1_45aa_4258;
const FRAME: usize = 0x1_45b5_b6d0;

/// The player, whose things nobody looks at.
const PLAYER: u32 = 2;
/// Forms from here on are factions.
const FACTIONS: u32 = 0x300;

/// What is known of a reference in this test only.
#[derive(Clone, Debug, PartialEq)]
pub struct Found1 {
    is_deleted: bool,
    is_disabled: bool,
    is_temporary: bool,
    /// The form type and the number of what it is one of, and a switch of that.
    base: (u8, u32),
    can_be_taken: bool,
    leveled_base: u32,
    is_own: bool,
    is_free: bool,
    suits_child: bool,
    count: i16,
    distance: f32,
    holds_items: bool,
    shares_faction: Option<bool>,
    is_member: bool,
    has_keyword: bool,
    can_interact: bool,
    has_free_place: bool,
    /// Whether it has a list of its own, or only that of its record.
    has_own_list: bool,
    items: Vec<(u32, bool)>,
}

/// The facts of this test.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    things: Vec<(u32, Found1)>,
    is_child: bool,
    is_busy: bool,
    may_search: bool,
    searches: u32,
    /// Whether the area is a room, and whether everything around its middle is in it.
    is_room: bool,
}

impl Facts {
    fn of(&self, number: u32) -> &Found1 {
        &self.things.iter().find(|(other, _)| *other == number).unwrap().1
    }
}

const ACTOR: u8 = 0x41;
const REFERENCE: u8 = 0x40;
const BOOK: u8 = 0x1e;
const CONTAINER: u8 = 0x1f;
const LIGHT: u8 = 0x22;
const MISC: u8 = 0x23;
const FURNITURE: u8 = 0x2a;
const TERMINAL: u8 = 0x37;
const PERSON: u8 = 0x2d;

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_406a_2e20, may_search as _),
        (0x1_406a_2e40, count_search as _),
        (0x1_403b_a850, for_each_around as _),
        (0x1_4049_7b20, for_each_around as _),
        (0x1_4047_f770, is_owner as _),
        (0x1_40da_7680, suits_child as _),
        (0x1_4008_f820, leveled_base as _),
        (0x1_4032_8bd0, can_interact as _),
        (0x1_4047_c410, free_place as _),
        (0x1_401a_6c20, is_worn as _),
        (0x1_4071_e0c0, is_of_kind as _),
        (0x1_4008_b350, count as _),
        (0x1_4040_f620, distance as _),
        (0x1_4040_11f0, container as _),
        (0x1_403f_b480, count_items as _),
        (0x1_4047_ed80, faction as _),
        (0x1_4047_c9a0, no as _),
        (0x1_4072_93f0, target as _),
        (0x1_406d_33f0, for_each_in_record as _),
        (0x1_401a_5f80, nothing as _),
    ]
}

fn fact<T>(who: usize, read: impl FnOnce(&Found1) -> T) -> T {
    theirs(|stage| read(stage.search.of(number_of(who))))
}

unsafe extern "win64" fn nothing() {}

unsafe extern "win64" fn no(_: usize) -> bool {
    false
}

unsafe extern "win64" fn may_search(_: usize) -> bool {
    theirs(|stage| stage.search.may_search)
}

unsafe extern "win64" fn count_search(_: usize) {
    theirs(|stage| stage.search.searches += 1);
}

/// Stands for the search through a cell, and for the one through a world.
unsafe extern "win64" fn for_each_around(
    place: usize,
    middle: usize,
    radius: f32,
    _: usize,
    _: f32,
    look: usize,
    about: usize,
) {
    if radius == f32::MAX {
        super::doors::for_each_door(middle, look);
        return;
    }
    assert_eq!(radius, 64.0);
    assert_eq!(area_of(middle) as u32, theirs(|stage| stage.area.unwrap().number));
    // SAFETY: a room has its flags there, and a world of `stage` has others.
    assert_eq!(unsafe { read::<u8>(place, 0x40) } & 1 != 0, theirs(|stage| stage.search.is_room));
    for number in theirs(|stage| stage.search.things.iter().map(|(number, _)| *number).collect::<Vec<_>>()) {
        // SAFETY: this is the function that the game gave, with what it gave for it.
        unsafe {
            let look = std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize) -> bool>(look);
            assert!(!look(object(number), about));
        }
    }
}

unsafe extern "win64" fn is_owner(what: usize, _: usize, by_faction: bool, needs_owner: bool) -> bool {
    assert!(by_faction);
    fact(what, |found| if needs_owner { found.is_own } else { found.is_free })
}

unsafe extern "win64" fn suits_child(_: usize, what: usize) -> bool {
    fact(what, |found| found.suits_child)
}

/// The list of extra data is the reference itself here.
unsafe extern "win64" fn leveled_base(extra: usize) -> usize {
    form(fact(extra, |found| found.leveled_base))
}

unsafe extern "win64" fn can_interact(_: usize, what: usize) -> bool {
    fact(what, |found| found.can_interact)
}

unsafe extern "win64" fn free_place(what: usize, _: usize, counts_reserved: bool) -> u32 {
    assert!(counts_reserved);
    if fact(what, |found| found.has_free_place) { 1 } else { u32::MAX }
}

unsafe extern "win64" fn is_worn(item: usize, _: u32) -> bool {
    // SAFETY: an item of ours has it there.
    unsafe { read(item, 8) }
}

/// A form is of the kind if the last digits of its number say so.
unsafe extern "win64" fn is_of_kind(object: usize, kind: u32) -> bool {
    is_kind(number_of(object), kind)
}

fn is_kind(object: u32, kind: u32) -> bool {
    // The game knows no kinds after the last of ours.
    ObjectKind::from_number(kind).is_some() && (object ^ kind).is_multiple_of(2)
}

unsafe extern "win64" fn count(extra: usize) -> i16 {
    fact(extra, |found| found.count)
}

unsafe extern "win64" fn distance(_: usize, what: usize) -> f32 {
    fact(what, |found| found.distance)
}

unsafe extern "win64" fn container(what: usize) -> usize {
    if fact(what, |found| found.holds_items) { what } else { 0 }
}

unsafe extern "win64" fn count_items(what: usize, item: usize) -> i32 {
    inside(number_of(what), number_of(item))
}

fn inside(holder: u32, item: u32) -> i32 {
    (holder * 7 + item) as i32 % 50
}

unsafe extern "win64" fn faction(what: usize) -> usize {
    if fact(what, |found| found.shares_faction).is_some() { form(FACTIONS) } else { 0 }
}

unsafe extern "win64" fn target(_: usize, found: *mut u32, _: usize) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = theirs(|stage| stage.target()).map_or(0, |target| target.number) };
    found
}

/// Stands for the loop over the items in a record. It calls what the game would call for each.
unsafe extern "win64" fn for_each_in_record(holder: usize, action: usize) {
    const LOOK: usize = 0x1_406d_3790;
    let items = list_of_items(&fact(holder, |found| found.items.clone()));
    // SAFETY: the action has the functor as its second part, and this is the function for it.
    unsafe {
        let functor: usize = read(action, 8);
        let look = std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize) -> u32>(LOOK);
        for item in items {
            if look(functor, item) != 1 {
                break;
            }
        }
    }
}

/// Items as an inventory has them, one behind the other.
fn list_of_items(items: &[(u32, bool)]) -> Vec<usize> {
    let all = room(items.len().max(1) * 16);
    (0..items.len())
        .map(|place| {
            // SAFETY: there is so much room.
            unsafe {
                write(all, place * 16, form(items[place].0));
                write(all, place * 16 + 8, items[place].1);
            }
            all + place * 16
        })
        .collect()
}

/// Whether somebody is in a faction: that of an owner, or the one that is looked for.
unsafe extern "win64" fn is_in_faction(who: usize, faction: usize) -> bool {
    if number_of(faction) == FACTIONS && number_of(who) == ME {
        // The owner was the last that the game asked about, and only one reference at a time has such a faction.
        return theirs(|stage| stage.search.things.iter().any(|(_, found)| found.shares_faction == Some(true)));
    }
    fact(who, |found| found.is_member)
}

unsafe extern "win64" fn is_child(_: usize) -> bool {
    theirs(|stage| stage.search.is_child)
}

unsafe extern "win64" fn has_keyword(part_of: usize, _: usize, _: usize) -> bool {
    fact(part_of - 0x50, |found| found.has_keyword)
}

unsafe extern "win64" fn is_dead(who: usize, _: bool) -> bool {
    theirs(|stage| stage.things[&number_of(who)].is_dead)
}

/// Puts the facts into the objects of the game.
fn show(facts: &Facts) {
    thread_local! {
        static CLASSES: (usize, usize) = (
            class(&[
                (0x3f0, is_child as _),
                (0x600, is_dead as _),
                (0x850, is_in_faction as _),
            ]),
            class(&[(0x8, has_keyword as _)]),
        );
    }
    for &(number, ref found) in &facts.things {
        let (object, base) = (object(number), form(found.base.1));
        let (own_class, keywords) = CLASSES.with(|&classes| classes);
        // SAFETY: the objects have these places.
        unsafe {
            write(object, 0, own_class);
            write(object, 0x50, keywords);
            let flags = u32::from(found.is_deleted) << 5
                | u32::from(found.is_disabled) << 11
                | u32::from(found.is_temporary) << 14;
            write(object, 0x10, flags);
            write(object, part::TYPE, if found.base.0 == PERSON { ACTOR } else { REFERENCE });
            write(object, 0xe0, base);
            write(object, 0x100, object);
            write(base, part::TYPE, found.base.0);
            write(base, 0x154, u32::from(found.can_be_taken) << 1);
            if found.base.0 == BOOK {
                write(base, 0x170, u8::from(!found.can_be_taken) << 1);
            }
            let list = if found.has_own_list { room(0x80) } else { 0 };
            if list != 0 {
                let items = list_of_items(&found.items);
                write(list, 0x58, items.first().copied().unwrap_or(0));
                write(list, 0x68, items.len() as u32);
            }
            write(object, 0xf8, list);
        }
    }
}

impl Seeker for Ours {
    fn is_scene_busy(&self) -> bool {
        self.stage.search.is_busy
    }
    fn may_search(&self) -> bool {
        self.stage.search.may_search
    }
    fn count_search(&mut self) {
        self.stage.search.searches += 1;
    }
    fn found(&mut self) -> Option<&mut FoundObjects> {
        self.found.as_mut()
    }
    fn stands_for(&self, _: &PackageTarget) -> Option<ReferenceKey> {
        let number = self.stage.target()?.number;
        self.stage.things.contains_key(&number).then(|| key(number))
    }
    fn references_in(&self, area: &Area) -> Vec<ReferenceKey> {
        assert_eq!(area_number(area), self.stage.area.unwrap().number);
        self.stage.search.things.iter().map(|&(number, _)| key(number)).collect()
    }
    fn is_child(&self) -> bool {
        self.stage.search.is_child
    }
    fn candidate(&self, reference: ReferenceKey) -> Candidate {
        let number = number(reference);
        let found = self.stage.search.of(number);
        let can_be_taken = found.can_be_taken;
        Candidate {
            is_absent: found.is_deleted || found.is_disabled || found.is_temporary,
            base: link(found.base.1),
            leveled_base: link(found.leveled_base),
            sort: match found.base.0 {
                PERSON => Sort::Actor { is_dead: self.stage.things[&number].is_dead, is_player: number == PLAYER },
                LIGHT => Sort::Light { can_be_taken },
                BOOK => Sort::Book { can_be_taken },
                FURNITURE | TERMINAL => Sort::Furniture,
                CONTAINER => Sort::Container,
                _ => Sort::Other,
            },
            is_own: found.is_own,
            is_free: found.is_free,
            suits_child: found.suits_child,
            count: found.count.into(),
            distance: found.distance,
            holds_items: found.holds_items,
            shares_faction: found.shares_faction,
        }
    }
    fn is_of_kind(&self, object: Link<Any>, kind: ObjectKind) -> bool {
        let number = (1..).find(|&number| ObjectKind::from_number(number) == Some(kind)).unwrap();
        is_kind(object.id.0, number)
    }
    fn has_keyword(&self, reference: ReferenceKey, _: Link<Keyword>) -> bool {
        self.stage.search.of(number(reference)).has_keyword
    }
    fn is_member(&self, who: ReferenceKey, faction: Link<Any>) -> Option<bool> {
        (faction.id.0 >= FACTIONS).then(|| self.stage.search.of(number(who)).is_member)
    }
    fn can_interact(&self, reference: ReferenceKey) -> bool {
        self.stage.search.of(number(reference)).can_interact
    }
    fn has_free_place(&self, reference: ReferenceKey) -> bool {
        self.stage.search.of(number(reference)).has_free_place
    }
    fn items(&self, reference: ReferenceKey) -> Vec<Item> {
        let found = self.stage.search.of(number(reference));
        if !found.has_own_list && !found.holds_items {
            return Vec::new();
        }
        found.items.iter().map(|&(object, is_worn)| Item { object: Link::new(FormId(object)), is_worn }).collect()
    }
    fn count_items(&self, reference: ReferenceKey, object: Link<Any>) -> i32 {
        inside(number(reference), object.id.0)
    }
}

/// Forms that things can be one of, each of one type.
fn base(random: &mut Random) -> (u8, u32) {
    let place = random.below(10);
    let types = [PERSON, PERSON, LIGHT, BOOK, FURNITURE, TERMINAL, CONTAINER, CONTAINER, MISC, MISC];
    (types[place as usize], 0x100 + place)
}

fn made_up(number: u32, random: &mut Random, can_share: bool) -> Found1 {
    Found1 {
        is_deleted: random.one_in(12),
        is_disabled: random.one_in(12),
        is_temporary: random.one_in(12),
        base: if matches!(number, ME | PLAYER) { (PERSON, 0x100) } else { base(random) },
        can_be_taken: false,
        leveled_base: 0x100 + random.below(3),
        is_own: random.one_in(2),
        is_free: random.one_in(2),
        suits_child: random.one_in(2),
        count: random.below(9) as i16 - 1,
        distance: random.one_of(&[10.0, 20.0, random_distance(number)]),
        holds_items: random.one_in(2),
        shares_faction: if can_share { random.maybe(|random| random.one_in(2)) } else { None },
        is_member: random.one_in(2),
        has_keyword: random.one_in(2),
        can_interact: random.one_in(2),
        has_free_place: random.one_in(2),
        has_own_list: random.one_in(2),
        items: (0..random.below(4)).map(|_| (0x104 + random.below(8), random.one_in(3))).collect(),
    }
}

fn random_distance(number: u32) -> f32 {
    number as f32 * 13.0
}

fn their_list(list: usize) -> Vec<Found> {
    const SIZE: usize = 0x30;
    // SAFETY: the list has its items there, and each item these parts.
    unsafe {
        let (items, count): (usize, u32) = (read(list, 0x20), read(list, 0x30));
        (0..count as usize)
            .map(|place| {
                let item = items + place * SIZE;
                Found {
                    reference: key(read(item, 0x10)),
                    item: link(number_of(read(item, 0x18))),
                    count: read(item, 0x20),
                    access: match read::<u32>(item, 0x24) {
                        0 => Access::Own,
                        1 => Access::Free,
                        2 => Access::FreeInside,
                        3 => Access::Theft,
                        4 => Access::TheftInside,
                        5 => Access::TheftWorn,
                        _ => Access::Unknown,
                    },
                    distance: read(item, 0x28),
                    radius: read(item, 0x2c),
                }
            })
            .collect()
    }
}

#[test]
#[ignore = "needs private/kit"]
fn the_same_objects_are_found() {
    const GOES_ON_AT_ONCE: usize = 0x32;
    let game = game_with_stage();
    let [mut found, mut stolen, mut inside, mut at_once, mut waited] = [0; 5];
    for seed in 1..6000 {
        let nearness: Nearness = game.settings(seed);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        let list_radius = random.one_of(&[0.0, 150.0]);
        let mut list = None;
        if !random.one_in(20) {
            let object = room(0x40);
            // SAFETY: there is so much room, and a list has its radius there.
            unsafe { write(object, 0x38, list_radius) };
            list = Some(object);
            ours.found = Some(FoundObjects::new(list_radius));
        }
        let wanted = PackageTarget {
            who: match random.below(8) {
                0 => TargetChoice::Alias(3),
                1 => TargetChoice::Myself,
                2 | 3 => {
                    TargetChoice::Object(link(if random.one_in(3) { FACTIONS + 1 } else { 0x100 + random.below(12) }))
                }
                4..6 => TargetChoice::Kind(random.below(31)),
                _ => TargetChoice::Keyword(random.maybe(|_| Link::new(FormId(0x400)))),
            },
            value: 0,
        };
        let mut values: Inputs = inputs([
            (3, random.maybe(|random| Value::Bool(random.one_in(3)))),
            (4, random.maybe(|random| Value::Bool(random.one_in(2)))),
            (5, random.maybe(|random| Value::Bool(random.one_in(3)))),
        ]);
        let state = room(0x20);
        let theirs_side = Theirs::new(state, &[0]);
        theirs_side.set_inputs(&values);
        if !random.one_in(20) {
            theirs_side.set_found_input(1, &wanted);
            values.set(1, Value::Target(wanted));
        }
        if let Some(list) = list {
            theirs_side.set(2, list + 8);
        }
        // SAFETY: the procedure begins with its table of functions.
        unsafe { write(theirs_side.procedure, 0, class(&[(0x48, INIT as *const c_void)])) };
        let order = Order::from(given(&values));
        let mut search = Search::default();
        let is_shared = random.one_in(2);
        for frame in 0..6 {
            let stage = &mut ours.stage;
            stage.level = if random.one_in(4) { random.below(4) as u8 } else { 0 };
            if frame == 0 || random.one_in(4) {
                // Areas whose number can be divided by 4 are outdoors.
                stage.area = Some(TestArea { number: random.index_between(1, 60), is_valid: !random.one_in(6) });
            }
            let sharer = random.index_between(3, LAST + 1);
            stage.search = Facts {
                things: (1..=LAST)
                    .filter(|&number| number == ME || !random.one_in(4))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|number| (number, made_up(number, random, is_shared && number == sharer)))
                    .collect(),
                is_child: random.one_in(4),
                is_busy: random.one_in(8),
                may_search: !random.one_in(4),
                searches: 0,
                is_room: !super::stage::is_outdoors(stage.area.map_or(0, |area| area.number)),
            };
            // Things of one kind share their record.
            let can_be_taken = random.one_in(2);
            stage.search.things.iter_mut().for_each(|(_, found)| found.can_be_taken = can_be_taken);
            stage.things = stage
                .search
                .things
                .iter()
                .map(|&(number, _)| (number, Thing { is_dead: random.one_in(2), ..Thing::default() }))
                .collect();
            stage.targets = vec![super::stage::TestTarget {
                number: random.index_between(1, LAST + 1),
                object: 0,
                count: 1,
                access: Access::Free,
            }];
            let seconds = random.between(0.0, 2.0);
            show(&stage.search);
            // SAFETY: the game has both there, and the state its switch.
            unsafe {
                *game.global::<u32>(IS_BUSY) = stage.search.is_busy.into();
                *game.global::<f32>(FRAME) = seconds;
                write(state, 0x14, search.is_urgent);
            }
            if let Some(area) = &mut search.area {
                // A place can be gone later, which both sides see.
                let known = ours.stage.area.unwrap();
                let is_valid = known.is_valid && known.number == area_number(area);
                *area = our_area(TestArea { number: area_number(area), is_valid });
            }

            let their_outcome = theirs_side.go_on(&game, PROCESS, &ours.stage, 0.1);
            let mut turn = Turn::default();
            let outcome = search.go_on(&order, &nearness, seconds, &mut ours, &mut turn);
            let about = format!("seed {seed}, frame {frame}, {order:?}");
            assert_eq!(outcome, their_outcome, "{about}");
            if let (Some(ours), Some(list)) = (&ours.found, list) {
                assert_eq!(ours.objects(), their_list(list), "{about}");
                let has = |access| ours.objects().iter().any(|found| found.access == access);
                found += u32::from(outcome == Outcome::Succeeded);
                stolen += u32::from(has(Access::Theft) || has(Access::TheftInside) || has(Access::TheftWorn));
                inside += u32::from(has(Access::FreeInside));
            }
            assert_eq!(ours.stage.search.searches, theirs(|stage| stage.search.searches), "{about}");
            // SAFETY: the state has its parts there.
            unsafe {
                let (area, left, is_urgent) = (read::<usize>(state, 8), read::<f32>(state, 0x10), read(state, 0x14));
                assert_eq!(search.area.as_ref().map_or(0, area_number), area_of(area) as u32, "{about}");
                assert_eq!((search.seconds_left.to_bits(), search.is_urgent), (left.to_bits(), is_urgent), "{about}");
                let goes_on: bool = read(theirs_side.shared, GOES_ON_AT_ONCE);
                assert_eq!(turn.goes_on_at_once, goes_on, "{about}");
                write(theirs_side.shared, GOES_ON_AT_ONCE, false);
                at_once += u32::from(goes_on);
            }
            waited += u32::from(search.seconds_left > 3.0);
            search.is_urgent = random.one_in(5);
        }
    }
    let seen = [found, stolen, inside, at_once, waited];
    assert!(seen.iter().all(|&count| count > 300), "{seen:?}");
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_search() {
    let mut game = game_with_stage();
    for (area, seconds_left) in [(None, 0.0), (None, 4.25), (Some(5), 3.5), (Some(7), -0.25)] {
        let area = area.map(|number| our_area(TestArea { number, is_valid: false }));
        let search = Search { area, seconds_left, is_urgent: false };
        let state = same_bytes(
            &mut game,
            0.0,
            (LOAD, SAVE),
            |writer, world| search.save(world, writer),
            |reader, world| Search::load(world, reader),
            |loaded| assert_eq!(*loaded, search),
        );
        // SAFETY: the state has the time there.
        assert_eq!(unsafe { read::<f32>(state, 0x10) }, seconds_left);
    }
}
