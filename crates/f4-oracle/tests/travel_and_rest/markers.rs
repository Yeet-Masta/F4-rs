//! The markers of the map, and the one that the player puts there.

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_forms::{FormId, Link, world::World};
use f4_gameplay::player::travel::{
    Space,
    markers::{Aim, NewMarkers, PlayerMarker, TravelMarkers, markers_of},
};
use f4_oracle::game::{Game, game};
use f4_world::{Reference, ReferenceKey, References, extra::MapMarker};

use crate::{
    original::{Address, Choices, MANY_USERS, begin, get, memory, put},
    plugins::owned,
    scene::{key, number},
    stand_ins::{self, Restored, global, handle},
};

/// The number of what all markers are made of.
const MAP_MARKER: u32 = 0x10;

thread_local! {
    /// The world that the player is in, and what the map is told.
    static WORLD: RefCell<Address> = const { RefCell::new(std::ptr::null_mut()) };
    static TOLD: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    static WAY: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn world(_: Address) -> Address {
        WORLD.with_borrow(|world| *world)
    }

    pub unsafe extern "win64" fn marker(thing: Address) -> Address {
        if get(thing, 0x80) { thing } else { std::ptr::null_mut() }
    }

    /// The handle of a marker is its number here.
    pub unsafe extern "win64" fn handle_of(thing: Address, handle: *mut u32) -> *mut u32 {
        // SAFETY: the game passes a place for a handle.
        unsafe { handle.write(get(thing, 0x14)) };
        handle
    }

    pub unsafe extern "win64" fn tell(_: Address, event: *const bool) {
        // SAFETY: the game passes an event.
        TOLD.with_borrow_mut(|told| told.push(unsafe { *event }));
    }
}

/// The owner's worlds as the game has them, with what is always there.
struct Theirs {
    worlds: HashMap<Link<World>, Address>,
}

impl Theirs {
    fn new(game: &Game) -> Self {
        const MARKER_BASE: usize = 0x1_459d_6f30;
        const ALL: usize = 0x1_458c_f080;
        let owned = owned();
        let base = memory(0x40);
        let worlds: HashMap<_, _> = owned.forms.worlds.iter().map(|form| (Link::new(form.id), memory(0x200))).collect();
        for form in &owned.forms.worlds {
            let world = Link::new(form.id);
            let object = worlds[&world];
            put(object, 0x14, form.id.0);
            put(object, 0x1a, 0x4a_u8);
            put(object, 0x8a, form.data.parent_uses);
            put(object, 0x188, form.data.parent.map_or(std::ptr::null_mut(), |parent| worlds[&parent]));
            // A world without such things has no cell for them in the game.
            let Some(things) = owned.things.get(&world) else { continue };
            let (cell, list) = (memory(0x100), memory(8 * things.len()));
            for (place, thing) in things.iter().enumerate() {
                let object = memory(0xf0);
                put(object, 0x14, thing.id.0);
                put(object, 0x28, MANY_USERS);
                put(object, 0x80, thing.marker.is_some());
                put(object, 0xe0, if thing.base.0 == MAP_MARKER { base } else { std::ptr::null_mut() });
                put(list, 8 * place, object);
            }
            put(cell, 0x70, list);
            put(cell, 0x80, things.len() as u32);
            put(object, 0x70, cell);
        }
        let (all, list) = (memory(0x800), memory(8 * worlds.len()));
        for (place, form) in owned.forms.worlds.iter().enumerate() {
            put(list, 8 * place, worlds[&Link::new(form.id)]);
        }
        put(all, 0x758, list);
        put(all, 0x768, worlds.len() as u32);
        // SAFETY: variables of the game with these types.
        unsafe {
            game.global::<Address>(MARKER_BASE).write(base);
            game.global::<Address>(ALL).write(all);
        }
        Self { worlds }
    }
}

/// The same things in the port.
fn placed() -> (References, HashMap<Link<World>, Vec<ReferenceKey>>) {
    let mut references = References::default();
    let mut always_there = HashMap::new();
    for (&world, things) in &owned().things {
        let keys = things.iter().map(|thing| {
            let mut reference = Reference::object(thing.id);
            reference.base = (thing.base.0 != 0).then(|| Link::new(thing.base));
            let key = references.add(reference).unwrap();
            if let Some(flags) = thing.marker {
                references.extra.map_markers.insert(key, MapMarker { flags });
            }
            key
        });
        let keys: Vec<_> = keys.collect();
        always_there.insert(world, keys);
    }
    (references, always_there)
}

fn replaced(game: &mut Game) -> Restored {
    Restored::replace(
        game,
        &[
            (0x1_4040_f290, answers::world as *const c_void),
            (0x1_4047_fcc0, answers::marker as *const c_void),
            (0x1_4041_1410, answers::handle_of as *const c_void),
            (0x1_40ee_8bf0, answers::tell as *const c_void),
        ],
    )
}

/// The numbers in a list of the game.
fn numbers(list: Address) -> Vec<FormId> {
    let (first, count): (Address, u32) = (get(list, 0), get(list, 0x10));
    (0..count as usize).map(|place| FormId(get(first, 4 * place))).collect()
}

/// The markers of each of the owner's worlds, in their order, and for a player who goes from world to world.
#[test]
#[ignore = "needs the game and the owner's files in private/"]
fn worlds_have_the_same_markers() {
    const BUILD: usize = 0x1_4049_6120;
    const REFRESH: usize = 0x1_40eb_76e0;
    const CLEAR: usize = 0x1_40eb_7830;
    const MARKERS: usize = 0x738;
    let mut game = game();
    begin();
    let _replaced = replaced(&mut game);
    let theirs = Theirs::new(&game);
    let forms = &owned().forms;
    let (references, always_there) = placed();
    let things = |world: Link<World>| always_there.get(&world).map_or(&[][..], Vec::as_slice);
    let ids = |keys: &[ReferenceKey]| keys.iter().map(|&key| references.get(key).unwrap().id()).collect::<Vec<_>>();

    let mut most = 0;
    for (&world, &object) in &theirs.worlds {
        let list = memory(0x20);
        // SAFETY: the signature is that of the original, and the list is empty.
        unsafe { game.function::<unsafe extern "win64" fn(Address, Address, bool)>(BUILD)(object, list, false) };
        let ours = ids(&markers_of(world, &references, things, forms));
        assert_eq!(ours, numbers(list), "markers of {}", world.id);
        most = most.max(ours.len());
    }
    assert!(most > 300, "{most} markers are on one map");

    let me = memory(0x1000);
    // SAFETY: a variable of the game with this type.
    unsafe { game.global::<Address>(global::PLAYER).write(me) };
    let mut ours = TravelMarkers::default();
    let worlds: Vec<_> = forms.worlds.iter().map(|world| Link::new(world.id)).collect();
    let mut choices = Choices::new(6);
    let mut counts = [0; 2];
    for step in 0..400 {
        // Most worlds have a parent only by accident of the choice, so the one that has most of them comes up often.
        let world = (!choices.one_in(5)).then(|| choices.one_of(&worlds));
        WORLD.replace(world.map_or(std::ptr::null_mut(), |world| theirs.worlds[&world]));
        if choices.one_in(8) {
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(Address)>(CLEAR)(me) };
            ours.clear();
        }
        // SAFETY: as above.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(REFRESH)(me) };
        let told = ours.refresh(world, &references, things, forms);
        let told: Vec<_> = told.into_iter().map(|NewMarkers { are_others }| are_others).collect();
        assert_eq!(told, TOLD.take(), "step {step}");
        assert_eq!(ids(ours.all()), numbers(me.wrapping_byte_add(MARKERS)), "step {step}");
        told.iter().for_each(|&are_others| counts[usize::from(are_others)] += 1);
    }
    assert!(counts.iter().all(|&count| count > 10), "{counts:?}");
}

/// What the marker of the player points to, as long as it is there.
#[test]
#[ignore = "needs the game in private/"]
fn the_marker_of_the_player_points_to_the_same() {
    const AIM: usize = 0x1_40ea_71a0;
    const MARKER: usize = 0xbc4;
    const DOORS: usize = 0xbc8;
    mod doors {
        use super::*;

        pub unsafe extern "win64" fn handle_of(handle: *mut u32, door: Address) -> *mut u32 {
            // SAFETY: the game passes a place for a handle.
            unsafe { handle.write(stand_ins::handle(Some(get(door, 0x14)))) };
            handle
        }
    }
    let mut game = game();
    begin();
    let _replaced = Restored::replace(&mut game, &[(0x1_4000_a8a0, doors::handle_of as *const c_void)]);
    let mut choices = Choices::new(9);
    for _ in 0..200 {
        let me = memory(0x1000);
        let (space, position) = (crate::scene::any_space(&mut choices), choices.vector(1000.0));
        let way: Vec<_> = (0..choices.0.below(3)).map(|place| 30 + place).collect();
        let mut ours = PlayerMarker::default();
        let is_there = !choices.one_in(4);
        if is_there {
            ours.put(space, position, way.iter().copied().map(key).collect());
        }
        let list = memory(8 * way.len() + 8);
        way.iter().enumerate().for_each(|(place, &door)| {
            let object = memory(0x100);
            put(object, 0x14, door);
            // A door with no users left would count as gone.
            put(object, 0x28, MANY_USERS + 1);
            put(list, 8 * place, object);
        });
        let doors = memory(0x40);
        put(doors, 0x18, list);
        put(doors, 0x28, if is_there { way.len() as u32 } else { 0 });
        put(me, DOORS, doors);
        put(me, MARKER, handle(is_there.then_some(5)));
        let mut aim = 0_u32;
        // SAFETY: the signature is that of the original, which writes a handle.
        unsafe { game.function::<unsafe extern "win64" fn(Address, *mut u32)>(AIM)(me, &raw mut aim) };
        let expected = match ours.aim() {
            Some(Aim::Door(door)) => handle(Some(number(door))),
            Some(Aim::Marker(in_space, at)) => {
                assert_eq!((in_space, at), (space, position));
                handle(Some(5))
            }
            None => handle(None),
        };
        assert_eq!(aim, expected);
        let _: Option<(Space, _)> = ours.place();
        ours.remove();
        assert_eq!(ours.aim(), None);
    }
}

/// Where the marker is put, moved to and taken away from, and that the map hears of it each time.
#[test]
#[ignore = "needs the game in private/"]
fn the_player_puts_and_takes_their_marker() {
    const PUT: usize = 0x1_40ea_7220;
    const REMOVE: usize = 0x1_40ea_7250;
    const MARKER: usize = 0xbc4;
    const DOORS: usize = 0xbc8;
    thread_local! {
        /// The object of the marker, whether the doors were looked for and forgotten, and how often the map was told.
        static STATE: RefCell<(Address, Vec<&'static str>)> = const { RefCell::new((std::ptr::null_mut(), Vec::new())) };
    }
    fn note(what: &'static str) {
        STATE.with_borrow_mut(|(_, did)| did.push(what));
    }
    unsafe extern "win64" fn marker(_: *const u32, found: *mut Address) -> bool {
        // SAFETY: the game passes a place for a reference.
        unsafe { found.write(STATE.with_borrow(|state| state.0)) };
        true
    }
    unsafe extern "win64" fn persistent_cell(world: Address) -> Address {
        get(world, 0x70)
    }
    unsafe extern "win64" fn find_way(_: Address, _: Address, _: Address, _: bool, is_in_room: bool) {
        note(if is_in_room { "way into a room" } else { "way" });
    }
    unsafe extern "win64" fn forget_way(_: Address) {
        note("no way");
    }
    unsafe extern "win64" fn tell(_: Address, _: Address) {
        note("told");
    }
    let mut game = game();
    begin();
    let _replaced = Restored::replace(
        &mut game,
        &[
            (0x1_4000_ab60, marker as *const c_void),
            (0x1_4049_5a00, persistent_cell as *const c_void),
            (0x1_4040_c270, find_way as *const c_void),
            (0x1_4078_0110, forget_way as *const c_void),
            (0x1_40ee_5bf0, tell as *const c_void),
        ],
    );
    let mut choices = Choices::new(13);
    let (me, object) = (memory(0x1000), memory(0x200));
    put(me, DOORS, memory(0x40));
    put(me, MARKER, handle(Some(5)));
    STATE.replace((object, Vec::new()));
    let mut ours = PlayerMarker::default();
    for _ in 0..500 {
        put(object, 0x28, MANY_USERS);
        let (space, position) = (crate::scene::any_space(&mut choices), choices.vector(1000.0));
        let cell = memory(0x40);
        let (theirs, way) = match space {
            Space::World(_) => {
                let world = memory(0x80);
                put(world, 0x1a, 0x4a_u8);
                put(world, 0x70, cell);
                (world, "way")
            }
            Space::Room(_) => {
                put(cell, 0x1a, 0x3f_u8);
                (cell, "way into a room")
            }
        };
        let at = position.to_array();
        // SAFETY: the signature is that of the original.
        unsafe {
            game.function::<unsafe extern "win64" fn(Address, *const [f32; 3], Address)>(PUT)(
                me,
                &raw const at,
                theirs,
            );
        }
        ours.put(space, position, Vec::new());
        assert_eq!(ours.place().map(|(_, at)| at.to_array()), Some(get(object, 0xd0)));
        assert_eq!(get::<Address>(object, 0xb8), cell);
        assert_eq!(STATE.with_borrow_mut(|(_, did)| std::mem::take(did)), [way, "told"]);
    }
    // The object is not in the list of handles, so that nothing has to be destroyed.
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn(Address)>(REMOVE)(me) };
    ours.remove();
    assert_eq!((ours.place(), get::<u32>(me, MARKER)), (None, handle(None)));
    assert_eq!(STATE.with_borrow_mut(|(_, did)| std::mem::take(did)), ["no way", "told"]);
}
