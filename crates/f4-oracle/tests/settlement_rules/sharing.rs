//! Which containers are for building.

use std::sync::{Mutex, PoisonError};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Link, keyword::Keyword, world_location::WorldLocation};
use f4_gameplay::settlement::sharing::{Settlement, containers};
use f4_oracle::game::Game;
use f4_world::places::linked::LocationLinks;

use crate::{
    loaded::write_array,
    original::{Object, call, id_of, known_form, make_thing, read, room, world, write},
    stage::{
        COLLECT_CONTAINERS, CURRENT_WORKSHOP, add_settlement, alone, build_at, link, rarely, with_all, write_handle,
    },
};

const FIRST: u32 = 0xff00_0100;
const FIRST_CONTAINER: u32 = 0xff00_0200;
const PLAYER: FormId = FormId(0x14);
/// Where the game has the forms that it knows by these names, and all workbenches.
const CONTAINER_LINK: usize = 0x1_458d_ffe8;
const LOCATION_LINK: usize = 0x1_458d_ffb0;
const SHARES: usize = 0x1_458e_01e0;
const PLAYER_PLACE: usize = 0x1_45aa_4388;
const ALL_WORKBENCHES: usize = 0x1_458e_09b0;

/// The location of each settlement in these tests, by its workbench.
extern "win64" fn location(workbench: Object) -> Object {
    world().owners.get(&workbench).copied().unwrap_or(0)
}

/// The next location with a keyword. Some locations of these tests are in another one that has it.
extern "win64" fn with_label(location: Object, label: Object) -> Object {
    assert_eq!(label, known_form(LOCATION_LINK));
    world().owners.get(&location).copied().unwrap_or(0)
}

/// The links between the locations of settlements. `LocationLinks` is compared with the game elsewhere.
static LINKS: Mutex<Option<LocationLinks>> = Mutex::new(None);

fn label() -> Link<Keyword> {
    Link::new(FormId(0x0200_0000))
}

/// `BGSLocation::CollectLinkedLocations`.
extern "win64" fn linked_locations(location: Object, _: Object, found: Object) {
    /// Where a list for a short time has its items, its room and their number.
    const ITEMS: usize = 8;
    const ROOM: usize = 0x10;
    const COUNT: usize = 0x18;
    /// `ScrapHeap::Allocate`: the game frees the list.
    const ALLOCATE: usize = 0x1_41b1_3f70;
    let links = LINKS.lock().unwrap_or_else(PoisonError::into_inner);
    let linked = links.as_ref().unwrap().reachable(Link::new(id_of(location)), label());
    if linked.is_empty() {
        return;
    }
    // SAFETY: the test that runs holds the game, which called this. The signature is that of the original.
    let allocate: unsafe extern "win64" fn(Object, usize, usize) -> Object = unsafe { std::mem::transmute(ALLOCATE) };
    // SAFETY: as above. The heap is not looked at in tests.
    let items = unsafe { allocate(0, linked.len() * 8, 8) };
    for (place, location) in linked.iter().enumerate() {
        write(items, place * 8, world().forms[&location.id.0]);
    }
    write(found, ITEMS, items);
    write(found, ROOM, linked.len() as u32);
    write(found, COUNT, linked.len() as u32);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_containers_are_shared() {
    const SETTLEMENTS: u32 = 6;
    let mut game = alone();
    for place in [CONTAINER_LINK, LOCATION_LINK, SHARES] {
        write(place, 0, game.create_form(Tag(*b"KYWD")).unwrap().address);
    }
    let mut shared = 0;
    for seed in 1..=2_000 {
        let mut random = Random::new(seed);
        let mut world_of_links = LocationLinks::default();
        let (mut settlements, mut workbenches) = (Vec::new(), Vec::new());
        for number in 0..SETTLEMENTS {
            settlements.push(make_settlement(&game, number, &mut random));
            workbenches.push(world().forms[&(FIRST + number)]);
        }
        for _ in 0..random.below(7) {
            let [one, other] = [(); 2].map(|()| FormId(0x0300_0000 + random.below(SETTLEMENTS)));
            if one != other {
                world_of_links.add(Link::new(one), Link::new(other), label());
            }
        }
        *LINKS.lock().unwrap_or_else(PoisonError::into_inner) = Some(world_of_links.clone());
        let handles = workbenches.iter().map(|workbench| {
            let handle = room(4);
            write_handle(&game, *workbench, handle);
            read::<u32>(handle, 0)
        });
        write_array(ALL_WORKBENCHES, handles.collect());
        let (player, is_skipped) = (make_thing(&game, PLAYER, 0), random.below(2) == 0);
        write(PLAYER_PLACE, 0, player);
        let current = (random.below(10) != 0).then(|| random.below(SETTLEMENTS) as usize);
        match current {
            Some(current) => build_at(&game, workbenches[current]),
            None => write(CURRENT_WORKSHOP, 0, 0_u32),
        }

        let list = room(0x20);
        let functions =
            [(0x1_4040_eff0, location as _), (0x1_4037_f0b0, with_label as _), (0x1_4038_1630, linked_locations as _)];
        with_all(&mut game, &functions, |game| {
            call!(game, COLLECT_CONTAINERS, fn(Object, bool), list, is_skipped);
        });
        let items: Object = read(list, 8);
        let count = read::<u32>(list, 0x18) as usize;
        let theirs: Vec<_> = (0..count).map(|place| id_of(read(items, place * 8))).collect();

        let current = current.map(|current| settlements[current]);
        let player = (!is_skipped).then_some(PLAYER);
        let ours = containers(current, &settlements, &world_of_links, label(), player);
        assert_eq!(ours, theirs, "{seed}: {settlements:?} {world_of_links:?}");
        shared += usize::from(ours.len() > 3);
        write(PLAYER_PLACE, 0, 0_usize);
    }
    write_array(ALL_WORKBENCHES, Vec::<u32>::new());
    assert!(shared > 200, "only {shared} share with several");
}

/// A workbench with its container and its location, which is also how the game has them.
fn make_settlement(game: &Game, number: u32, random: &mut Random) -> Settlement {
    let (is_container, has_container) = (rarely(random, 4), random.below(6) != 0);
    let base = game.create_form(Tag(if is_container { *b"CONT" } else { *b"ACTI" })).unwrap().address;
    let workbench = make_thing(game, FormId(FIRST + number), base);
    add_settlement(game, workbench);
    let container = FormId(FIRST_CONTAINER + number);
    if has_container && !is_container {
        link(game, workbench, make_thing(game, container, base), known_form(CONTAINER_LINK));
    }
    let id = FormId(0x0300_0000 + number);
    let (has_location, is_inside) = (random.below(8) != 0, rarely(random, 3));
    let place = make_thing(game, id, 0);
    let inner = if is_inside { room(0x20) } else { place };
    let mut known = world();
    known.owners.remove(&workbench);
    if has_location {
        known.owners.extend([(workbench, inner), (inner, place)]);
    }
    let container = if is_container { Some(id_of(workbench)) } else { has_container.then_some(container) };
    Settlement { location: has_location.then(|| Link::<WorldLocation>::new(id)), container }
}
