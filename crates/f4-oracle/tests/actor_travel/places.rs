//! Where people stand, where they get to if they stand badly, and where they fall.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::{
    agents::saved::Spot,
    controller::Errand,
    travel::{
        crash::{self, Site},
        flight::{Journey, Landing, Maneuver},
        safe_place::{Advice, Area, Finder, Lost, Neighbor, Rescue, Stroll},
        spot::{Ground, KnownSpot, Stance, is_over_water, is_too_narrow},
    },
};
use f4_forms::{FormId, Link, navigation::Navigation};
use f4_navigation::{Footing, Hazard, HazardKind, Moves, Outcome, Path, PathPoint, Stop, Surface, follow::Course};
use f4_oracle::game::{Game, game};
use f4_save::actor::Attention;
use glam::{Vec2, Vec3};

use super::{
    original::{Address, Choices, MANY_USERS, begin, bits, call, get, is_complete, memory, object, put},
    requests::{self, Asked},
    stage::{self, Actor, Did, Restored, cell, functions, log, made, note, place, process, put_place, stand_in},
};

/// What the meshes say. It depends only on the question, so that both get the same answers.
#[derive(Clone, Copy, Debug, Default)]
struct MadeUp(u32);

impl MadeUp {
    fn roll(self, position: Vec3, salt: impl IntoIterator<Item = u32>) -> u32 {
        let words = bits(position).into_iter().chain(salt).chain([self.0]);
        words.fold(0x811c_9dc5_u32, |hash, word| (hash ^ word).wrapping_mul(0x0100_0193).rotate_left(13))
    }

    /// A position nearby, or none.
    fn near(self, position: Vec3, farthest: f32, salt: impl IntoIterator<Item = u32>) -> Option<Vec3> {
        let roll = self.roll(position, salt);
        let part = |shift: u32| (roll >> shift & 0xff) as f32 / 128.0 - 1.0;
        (!roll.is_multiple_of(4)).then(|| position + Vec3::new(part(8), part(16), part(24)) * farthest)
    }
}

/// Everything that the game asks here.
#[derive(Clone, Debug, Default)]
struct Scene {
    meshes: MadeUp,
    water: f32,
    sits: u32,
    can_move: bool,
    fights: bool,
    is_posted: bool,
    /// Whether they are at the place of their package, the kind of that place, and its size.
    at_post: bool,
    begins_in_furniture: bool,
    is_covered: bool,
    way_out: Option<Vec3>,
    advice: Advice,
    is_loaded: bool,
    request: Option<usize>,
    found: Option<Course>,
    others: Vec<Neighbor>,
    player: Option<Neighbor>,
    corner: Option<Vec2>,
    /// The surface of the triangle that is found.
    surface: u32,
    generation: usize,
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::default();
}

fn scene<R>(ask: impl FnOnce(&Scene) -> R) -> R {
    SCENE.with_borrow(ask)
}

fn vector(from: Address) -> Vec3 {
    get::<[f32; 3]>(from, 0).into()
}

/// What tells questions about the meshes from each other.
const ON_MESH: u32 = 1;
const STROLL: u32 = 2;
const CLOSEST: u32 = 3;
const ROOM: u32 = 4;

/// Our side of the meshes.
struct Ours {
    scene: Scene,
    done: Vec<Did>,
}

fn stroll(meshes: MadeUp, Stroll { from, distance, moves, only_roads }: &Stroll) -> Option<Vec3> {
    let salt = [STROLL, distance[0].to_bits(), distance[1].to_bits(), moves.bits().into(), (*only_roads).into()];
    // Some are further away than they should be.
    meshes.near(*from, distance[1] * 1.2, salt)
}

fn room(meshes: MadeUp, from: Vec3, numbers: [f32; 2], moves: u8, hazards: &[[u32; 6]]) -> Option<Vec3> {
    let salt = [ROOM, numbers[0].to_bits(), numbers[1].to_bits(), moves.into()];
    meshes.near(from, 200.0, salt.into_iter().chain(hazards.iter().flatten().copied()))
}

impl Finder for Ours {
    fn way_out(&mut self) -> Option<Vec3> {
        self.scene.way_out
    }

    fn path(&mut self, errand: &Errand) -> Option<Course> {
        self.done.push(Did::Ask(Box::new(requests::theirs(errand, None, None))));
        self.scene.found.clone()
    }

    fn advice(&mut self) -> Advice {
        self.scene.advice
    }

    fn on_mesh(&mut self, position: Vec3, moves: Moves, below: f32, above: f32) -> Option<Vec3> {
        self.scene.meshes.near(position, 30.0, [ON_MESH, moves.bits().into(), below.to_bits(), above.to_bits()])
    }

    fn stroll(&mut self, wanted: &Stroll) -> Option<Vec3> {
        stroll(self.scene.meshes, wanted)
    }

    fn closest(&mut self, near: Vec3, position: Vec3) -> Option<Vec3> {
        self.scene.meshes.near(position, 100.0, [CLOSEST].into_iter().chain(bits(near)))
    }

    fn is_loaded(&mut self, _: Vec3) -> bool {
        self.scene.is_loaded
    }

    fn room(&mut self, from: Vec3, within: f32, radius: f32, moves: Moves, hazards: &[Hazard]) -> Option<Vec3> {
        let hazards: Vec<_> = hazards
            .iter()
            .map(|hazard| {
                assert_eq!(hazard.kind, HazardKind::Sphere);
                let [x, y, z] = bits(hazard.position);
                [x, y, z, hazard.radius.to_bits(), hazard.cost.to_bits(), 0]
            })
            .collect();
        room(self.scene.meshes, from, [within, radius], moves.bits(), &hazards)
    }
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn sits(_: Address) -> u32 {
        scene(|scene| scene.sits)
    }

    pub unsafe extern "win64" fn can_move(_: Address) -> bool {
        scene(|scene| scene.can_move)
    }

    pub unsafe extern "win64" fn fights(_: Address) -> bool {
        scene(|scene| scene.fights)
    }

    pub unsafe extern "win64" fn at_post(_: Address, _: Address, _: u32, _: f32, _: bool) -> bool {
        scene(|scene| scene.at_post)
    }

    /// The marker of a package, whose form says whether it has a heading.
    pub unsafe extern "win64" fn marker(_: Address, _: Address) -> Address {
        let (marker, form) = (memory(0x200), object(&[(0xf0 / 8, is_heading_marker as *const c_void)]));
        put(marker, 0xe0, form);
        marker
    }

    pub unsafe extern "win64" fn is_heading_marker(_: Address) -> bool {
        scene(|scene| scene.is_posted)
    }

    pub unsafe extern "win64" fn kind_of_place(_: Address) -> u32 {
        3
    }

    pub unsafe extern "win64" fn size_of_place(_: Address, _: Address) -> u32 {
        u32::from(!scene(|scene| scene.is_posted))
    }

    pub unsafe extern "win64" fn way_out(_: Address, place: Address) -> bool {
        let way_out = scene(|scene| scene.way_out);
        if let Some(way_out) = way_out {
            put(place, 0, way_out.to_array());
        }
        way_out.is_some()
    }

    pub unsafe extern "win64" fn menu() -> Address {
        ptr::dangling_mut()
    }

    pub unsafe extern "win64" fn is_covered(_: Address, _: Address) -> bool {
        scene(|scene| scene.is_covered)
    }

    pub unsafe extern "win64" fn begins_in_furniture(_: Address) -> bool {
        scene(|scene| scene.begins_in_furniture)
    }

    pub unsafe extern "win64" fn request(_: Address, request: *mut Address) -> bool {
        let now = scene(|scene| scene.request).map_or(ptr::null_mut(), ptr::with_exposed_provenance_mut);
        // SAFETY: the game passes an empty smart pointer.
        unsafe { request.write(now) };
        !now.is_null()
    }

    pub unsafe extern "win64" fn build(_: Address, request: *const Address, path: *const Address) -> bool {
        // SAFETY: the game passes two smart pointers.
        let (request, path) = unsafe { (*request, *path) };
        WAITING.with_borrow_mut(|waiting| {
            put(request, 8, get::<u32>(request, 8) + 1);
            waiting.push(request);
        });
        let found = scene(|scene| scene.found.clone());
        let Some(Course { path: found, .. }) = found else { return false };
        let nodes = memory(0x48 * found.points.len().max(1));
        for (number, point) in found.points.iter().enumerate() {
            put(nodes, 0x48 * number, point.position.to_array());
            put(nodes, 0x48 * number + 0x38, point.tangent.to_array());
        }
        put(path, 0, get::<u32>(path, 0) + MANY_USERS);
        put(path, 0x80, found.stops.len() as u32);
        put(path, 0x90, nodes);
        put(path, 0x98, found.points.len() as u32);
        put(path, 0xa0, found.points.len() as u32);
        true
    }

    /// `BSPathingSolution::IsValid`, which would look at the stops.
    pub unsafe extern "win64" fn is_valid(_: Address) -> bool {
        true
    }

    pub unsafe extern "win64" fn running(_: Address) -> Address {
        if scene(|scene| scene.advice == Advice::None) { ptr::null_mut() } else { memory(0x100) }
    }

    /// Lets the package say where they begin.
    pub unsafe extern "win64" fn ask_package(_: Address, _: Address, _: Address, visitor: Address) {
        let area = match scene(|scene| scene.advice) {
            Advice::None => unreachable!("they have no package"),
            Advice::Stay => {
                put(visitor, 0x20, false);
                return;
            }
            Advice::Begin(area) => area,
        };
        put(visitor, 0x20, true);
        let has_place = area.center.is_some() || area.heading.is_some();
        put(visitor, 0x1c, area.center.is_some() || area.only_roads);
        put(visitor, 0x1e, area.only_roads);
        let place = object(&[
            (0x28 / 8, has_center as *const c_void),
            (0x30 / 8, heading as *const c_void),
            (0x38 / 8, center as *const c_void),
            (0x40 / 8, has_size as *const c_void),
            (0x48 / 8, has_size as *const c_void),
            (0x58 / 8, radius as *const c_void),
            (0x68 / 8, has_heading as *const c_void),
            (0xa8 / 8, height as *const c_void),
        ]);
        put(visitor, 8, if has_place { place } else { ptr::null_mut() });
    }

    fn area() -> Area {
        match scene(|scene| scene.advice) {
            Advice::Begin(area) => area,
            Advice::None | Advice::Stay => std::process::abort(),
        }
    }

    unsafe extern "win64" fn has_center(_: Address, _: Address) -> bool {
        area().center.is_some()
    }

    unsafe extern "win64" fn center(_: Address) -> Address {
        let center = memory(16);
        put(center, 0, area().center.unwrap_or_default().to_array());
        center
    }

    unsafe extern "win64" fn has_size(_: Address) -> usize {
        area().radius.is_some().into()
    }

    unsafe extern "win64" fn radius(_: Address) -> f32 {
        area().radius.unwrap_or_else(|| std::process::abort())
    }

    unsafe extern "win64" fn has_heading(_: Address) -> bool {
        area().heading.is_some()
    }

    unsafe extern "win64" fn heading(_: Address) -> f32 {
        area().heading.unwrap_or_else(|| std::process::abort())
    }

    unsafe extern "win64" fn height(_: Address) -> f32 {
        area().height
    }

    pub unsafe extern "win64" fn nothing() {}

    pub unsafe extern "win64" fn nowhere(_: Address) -> Address {
        ptr::null_mut()
    }

    pub unsafe extern "win64" fn resolve(spot: Address, filter: Address) -> bool {
        // What takes any triangle is asked for the end, where the answer does not matter.
        const ANY_HEIGHT: usize = 0x1_42c4_9170;
        if get::<usize>(filter, 0) == ANY_HEIGHT {
            return true;
        }
        let [below, above]: [f32; 2] = get(filter, 8);
        let moves: u8 = get(filter, 0x10);
        let salt = [ON_MESH, moves.into(), below.to_bits(), above.to_bits()];
        let found = scene(|scene| scene.meshes).near(vector(spot), 30.0, salt);
        if let Some(found) = found {
            put(spot, 0, found.to_array());
        }
        found.is_some()
    }

    /// `Pathing::FindClosePointViaNavMesh`.
    pub unsafe extern "win64" fn stroll(_: Address, request: *const Address, place: Address) -> bool {
        // SAFETY: the game passes a smart pointer.
        let request = unsafe { *request };
        assert_eq!(get::<[u32; 3]>(request, 0x10), get::<[u32; 3]>(request, 0x148));
        assert!(get::<bool>(request, 0x182));
        let only_roads = get(request, 0x180);
        // Who stays on roads does not stay off them.
        assert!(!only_roads || !get::<bool>(request, 0x181));
        let wanted = Stroll {
            from: vector(super::super::original::part(request, 0x10)),
            distance: get(request, 0x178),
            moves: Moves::from_bits_truncate(get(request, 0xdc)),
            only_roads,
        };
        let found = super::stroll(scene(|scene| scene.meshes), &wanted);
        if let Some(found) = found {
            put(place, 0, found.to_array());
        }
        found.is_some()
    }

    /// `Pathing::GetPathingCell` for a position. The cell remembers the position.
    pub unsafe extern "win64" fn cell_around(
        _: Address,
        near: Address,
        _: Address,
        _: Address,
        cell: *mut Address,
    ) -> bool {
        let around = object(&[]);
        put(around, 0x100, vector(near).to_array());
        // SAFETY: the game passes an empty smart pointer.
        unsafe { cell.write(around) };
        true
    }

    pub unsafe extern "win64" fn closest(_: Address, cell: *const Address, position: Address, place: Address) -> bool {
        // SAFETY: the game passes a smart pointer.
        let near: [f32; 3] = get(unsafe { *cell }, 0x100);
        let salt = [CLOSEST].into_iter().chain(bits(near));
        let found = scene(|scene| scene.meshes).near(vector(position), 100.0, salt);
        if let Some(found) = found {
            put(place, 0, found.to_array());
        }
        found.is_some()
    }

    pub unsafe extern "win64" fn is_loaded(_: Address, _: Address) -> bool {
        scene(|scene| scene.is_loaded)
    }

    /// `Pathing::MakePathingLocation` for a position near somebody.
    pub unsafe extern "win64" fn spot_near(_: Address, spot: Address, position: Address, _: Address) -> Address {
        put_place(spot, vector(position), stage::actor(|actor| actor.place));
        spot
    }

    pub unsafe extern "win64" fn has_mesh(_: Address) -> bool {
        false
    }

    pub unsafe extern "win64" fn person(handle: *const u32, person: *mut Address) {
        // SAFETY: the game passes a handle and an empty smart pointer.
        unsafe { person.write(other(*handle)) };
    }

    /// Somebody else, by their place in the list and one more.
    fn other(number: u32) -> Address {
        let neighbor = scene(|scene| scene.others[number as usize - 1]);
        let other = memory(0x1000);
        put(other, 0x28, MANY_USERS);
        put(other, place::POSITION, neighbor.position.to_array());
        functions(other, place::STATE, &[(0x58 / 8, radius_of as *const c_void)]);
        put(other, 0x200, neighbor.radius);
        other
    }

    pub unsafe extern "win64" fn radius_of(state: Address) -> f32 {
        get(state, 0x200 - place::STATE)
    }

    pub unsafe extern "win64" fn no() -> bool {
        false
    }

    /// `NavMeshSearchFitSphere::FindClosestLocationForSphere`.
    pub unsafe extern "win64" fn room(
        _: Address,
        from: Address,
        within: f32,
        radius: f32,
        place: Address,
        hazards: Address,
        moves: u8,
        in_water: bool,
    ) -> bool {
        assert!(in_water);
        let list: Address = get(hazards, 0);
        let hazards: Vec<[u32; 6]> = (0..get::<u32>(hazards, 0x10) as usize)
            .map(|number| {
                let node = super::super::original::part(list, 0x24 * number);
                let [x, y, z] = bits(vector(node));
                let [radius, cost, kind]: [u32; 3] = get(node, 0x18);
                [x, y, z, radius, cost, kind]
            })
            .collect();
        let found = super::room(scene(|scene| scene.meshes), vector(from), [within, radius], moves, &hazards);
        if let Some(found) = found {
            put(place, 0, found.to_array());
        }
        found.is_some()
    }

    pub unsafe extern "win64" fn stand(_: Address, place: Address) {
        log("stand", bits(vector(place)));
    }

    pub unsafe extern "win64" fn model(_: Address, _: Address, _: Address, _: Address, heading: f32, _: bool, _: bool) {
        log("model", [heading.to_bits()]);
    }

    pub unsafe extern "win64" fn float(_: Address, place: Address, _: bool) {
        log("float", bits(vector(place)));
    }
}

thread_local! {
    /// Requests of the game that it has searched a path for.
    static WAITING: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
}

const PLAYER_RADIUS: usize = 0x200;

fn prepare(game: &mut Game) -> [Restored; 2] {
    let player: Address = vec![0_u128; 0x200].leak().as_mut_ptr().cast();
    // SAFETY: the game has pointers there. The second is the list of who is near.
    unsafe {
        *game.global::<Address>(stage::PLAYER) = player;
        *game.global::<Address>(NEAR) = vec![0_u128; 0x40].leak().as_mut_ptr().cast();
    }
    let body = stage::prepare(game);
    let others = stand_in! { *game,
        0x1_40d8_9c60 => answers::can_move,
        0x1_4071_aa30 => answers::marker,
        0x1_4072_6610 => answers::kind_of_place,
        0x1_4071_a940 => answers::size_of_place,
        0x1_40d9_8f10 => answers::way_out,
        0x1_4204_b1f0 => answers::menu,
        0x1_4204_2160 => answers::is_covered,
        0x1_4071_7d60 => answers::begins_in_furniture,
        0x1_40f2_1130 => answers::request,
        0x1_4248_c870 => answers::build,
        0x1_4249_ca00 => answers::is_valid,
        0x1_40e7_2d30 => answers::running,
        0x1_40e2_8af0 => answers::ask_package,
        0x1_4071_6e10 => answers::nothing,
        0x1_4248_9fb0 => answers::resolve,
        0x1_4076_8f60 => answers::stroll,
        0x1_4076_c2b0 => answers::cell_around,
        0x1_4076_8b20 => answers::closest,
        0x1_400f_7200 => answers::is_loaded,
        0x1_4076_8700 => answers::spot_near,
        0x1_4248_9a90 => answers::has_mesh,
        0x1_4002_3740 => answers::person,
        0x1_4002_4370 => answers::no,
        0x1_4078_58f0 => answers::room,
        0x1_4040_c060 => answers::stand,
        0x1_40d5_b990 => answers::model,
        0x1_4040_f290 => answers::nowhere,
        0x1_40e0_f3d0 => answers::no,
        0x1_40ea_2270 => answers::no,
        0x1_40e7_53a0 => no_handle,
        0x1_4077_9cf0 => no_keys,
    };
    [body, others]
}

/// Where the game has the address of the list of who is near.
const NEAR: usize = 0x1_458c_ee98;

unsafe extern "win64" fn no_handle(_: Address, handle: Address) -> Address {
    put(handle, 0, 0_u32);
    handle
}

unsafe extern "win64" fn no_keys(keys: Address, _: Address, _: bool) -> Address {
    put(keys, 0, get::<Address>(object(&[]), 0));
    put(keys, 8, MANY_USERS);
    keys
}

fn any_course(choices: &mut Choices, from: Vec3, place: f4_forms::navmesh::Place) -> Course {
    let mut position = from;
    let points: Vec<_> = (0..choices.one_of(&[0, 1, 2, 4, 7]))
        .map(|_| {
            position += choices.vector(300.0);
            PathPoint {
                footing: Footing::Unknown,
                position,
                tangent: choices.vector(200.0),
                is_in_water: false,
                action: None,
                is_not_loaded: false,
            }
        })
        .collect();
    let stop = Stop { position, place, mesh: None, triangle: None, is_exact: true, door: None };
    Course::from(Path { stops: vec![stop; 2], loaded: None, points, outcome: Outcome::Complete })
}

fn any_scene(choices: &mut Choices, actor: &Actor) -> Scene {
    let mut flag = |one_in| choices.one_in(one_in);
    let [is_seated, is_held, fights, is_posted, at_post, begins_in_furniture, is_open, is_away] =
        [8, 4, 3, 2, 2, 3, 3, 4].map(&mut flag);
    let [only_roads, has_radius, has_center, has_heading] = [3, 2, 4, 2].map(&mut flag);
    let advice = match choices.0.below(8) {
        0 => Advice::None,
        1 => Advice::Stay,
        _ => Advice::Begin(Area {
            center: (!has_center).then(|| actor.position + choices.vector(900.0)),
            radius: (has_radius && !has_center).then(|| choices.one_of(&[0.0, 90.0, 600.0, 9000.0])),
            heading: has_heading.then(|| choices.between(-3.0, 3.0)),
            height: choices.between(0.0, 200.0),
            only_roads: only_roads && !has_center,
        }),
    };
    let mut neighbor =
        |reach| Neighbor { position: actor.position + choices.vector(reach), radius: choices.between(5.0, 90.0) };
    Scene {
        others: (0..3).map(|_| neighbor(250.0)).collect(),
        player: Some(neighbor(900.0)).filter(|_| !is_away),
        meshes: MadeUp(choices.0.number()),
        sits: u32::from(is_seated) * 3,
        can_move: !is_held,
        fights,
        is_posted,
        at_post,
        begins_in_furniture,
        is_covered: !is_open,
        way_out: choices.one_in(8).then(|| choices.vector(5000.0)),
        advice,
        is_loaded: !choices.one_in(4),
        ..Scene::default()
    }
}

/// Gives the game the player and the others who are near.
fn put_neighbors(game: &Game, now: &Scene) {
    // SAFETY: the test has put objects there.
    unsafe {
        let (player, near) = (*game.global::<Address>(stage::PLAYER), *game.global::<Address>(NEAR));
        let neighbor = now.player;
        put(player, place::CELL, if neighbor.is_some() { memory(0x20) } else { ptr::null_mut() });
        put(player, place::POSITION, neighbor.map_or(Vec3::ZERO, |it| it.position).to_array());
        functions(player, place::STATE, &[(0x58 / 8, answers::radius_of as *const c_void)]);
        put(player, PLAYER_RADIUS, neighbor.map_or(0.0, |it| it.radius));
        let handles = memory(0x10);
        (0..now.others.len()).for_each(|number| put(handles, 4 * number, number as u32 + 1));
        put(near, 0x40, handles);
        put(near, 0x50, now.others.len() as u32);
        *game.global::<bool>(LOADING) = false;
    }
}

#[test]
#[ignore = "needs the game"]
fn people_get_to_the_same_safe_places() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(41);
    let mut rescued = [0; 3];
    for _ in 0..60_000 {
        begin();
        WAITING.take();
        let mut actor = Actor::any(&mut choices);
        (actor.nature.is_fixed, actor.nature.floats) = (choices.one_in(12), choices.one_in(5));
        if !actor.nature.floats {
            actor.float_height = 0.0;
        }
        let swims = choices.one_in(3);
        let mut now = any_scene(&mut choices, &actor);
        let goer = requests::any_goer(&actor);
        let errand = requests::any_errand(&mut choices, &actor);
        let (has_errand, has_package) = (choices.one_in(2), !choices.one_in(5));
        if !has_package {
            now.advice = Advice::None;
        }
        now.found = (!choices.one_in(4)).then(|| any_course(&mut choices, actor.position, actor.place.unwrap()));
        let request = memory(0x140);
        put_place(super::original::part(request, 0x10), errand.search.request.start.position, Some(goer.place));
        let goal = errand.search.request.goal;
        put_place(super::original::part(request, 0x58), goal.position, Some(goal.place));
        put(request, 8, MANY_USERS);
        put(request, 0, get::<Address>(object(&[]), 0));
        now.request = has_errand.then(|| request.expose_provenance());
        SCENE.replace(now.clone());

        let virtual_functions =
            [(0x650 / 8, answers::float as *const c_void), (0x7f0 / 8, answers::fights as *const c_void)];
        let me = made(&actor, &virtual_functions, &[]);
        functions(
            me,
            place::STATE,
            &[(0x120 / 8, answers::sits as *const c_void), (0x58 / 8, own_radius as *const c_void)],
        );
        let race: Address = get(me, place::RACE);
        put(race, 0x1a0, get::<u32>(race, 0x1a0) | u32::from(swims) << 6);
        // The kind of package that has markers, or another one. The kind with steps has to say where they begin.
        let by_marker = choices.one_in(2) && now.advice == Advice::None;
        let package = object(&[(0x250 / 8, answers::at_post as *const c_void)]);
        let has_steps = now.advice != Advice::None;
        put(
            package,
            0x24,
            if has_steps {
                0x12_u8
            } else if by_marker {
                6
            } else {
                3
            },
        );
        put(package, 0x38, memory(0x10));
        put(process(me), 0x20, if has_package { package } else { ptr::null_mut() });
        put_neighbors(&game, &now);
        let is_forced = choices.one_in(2);
        let has_moved = call!(game, 0x1_40d9_9110, (Address, bool) -> bool, me, is_forced);

        let lost = Lost {
            goer: &goer,
            heading: actor.angles.z,
            radius: actor.radius,
            swims,
            is_seated: now.sits != 0,
            can_move: now.can_move,
            fights: now.fights,
            is_posted: has_package && now.at_post && now.is_posted,
            begins_in_furniture: has_package && now.begins_in_furniture,
            is_covered: now.is_covered,
            errand: has_errand.then_some(&errand),
            others: &now.others,
            player: now.player,
        };
        let mut ours = Ours { scene: now.clone(), done: Vec::new() };
        // The request of the game begins at the same place in the same cell as ours.
        let rescue = lost.rescue(is_forced, &mut ours);
        let did = match rescue {
            None => Vec::new(),
            Some(Rescue::Stand(place, heading)) => {
                vec![Did::Other("stand", bits(place).into()), Did::Other("model", vec![heading.to_bits()])]
            }
            Some(Rescue::Float(place)) => vec![Did::Other("float", bits(place).into())],
        };
        rescued[did.len()] += 1;
        let theirs = stage::done();
        assert!(is_same(&did, &theirs), "{did:?} and not {theirs:?}: {rescue:?} {is_forced} {now:?} {lost:?}");
        assert_eq!(has_moved, matches!(rescue, Some(Rescue::Stand(..))));
        let asked = WAITING.with_borrow(|waiting| waiting.first().map(|request| requests::read(&game, *request)));
        let wanted = ours.done.first().map(|did| match did {
            Did::Ask(asked) => Asked { keys: Some((0, false)), kind: requests::Kind::Any, ..*asked.clone() },
            did => panic!("{did:?}"),
        });
        assert_eq!(asked, wanted);
        assert!(is_complete());
    }
    assert!(rescued.iter().all(|count| *count > 1000), "{rescued:?}");
}

/// Whether both did the same. Where somebody gets to on a path follows from a distance, for which the original adds up
/// the squares in another order. This changes the last bit.
fn is_same(ours: &[Did], theirs: &[Did]) -> bool {
    const CLOSE: f32 = 0.01;
    let is_same = |(ours, theirs): (&Did, &Did)| match (ours, theirs) {
        (Did::Other("stand", ours), Did::Other("stand", theirs)) => {
            let close = |(a, b): (&u32, &u32)| (f32::from_bits(*a) - f32::from_bits(*b)).abs() <= CLOSE;
            ours.iter().zip(theirs).all(close)
        }
        _ => ours == theirs,
    };
    ours.len() == theirs.len() && ours.iter().zip(theirs).all(is_same)
}

/// Where the game notes that the loading screen is shown.
const LOADING: usize = 0x1_458d_08b3;

unsafe extern "win64" fn own_radius(_: Address) -> f32 {
    stage::actor(|actor| actor.radius)
}

impl Ground for Scene {
    fn find(&self, stance: &Stance) -> Spot {
        let roll = self.find_roll(stance.position, stance.water, stance.moves);
        let has_mesh = !roll.is_multiple_of(4);
        Spot {
            mesh: has_mesh.then(|| Link::new(FormId(roll % 3 + 1))),
            triangle: has_mesh.then_some((roll >> 8) as u16 % 5),
            ..Spot::new(stance.position, stage::actor(|actor| actor.place.unwrap()))
        }
    }

    fn span(&self, spot: &Spot) -> Option<[f32; 2]> {
        let roll = self.meshes.roll(spot.position, [20, spot.triangle?.into()]);
        let low = spot.position.z + (roll % 160) as f32 - 80.0;
        (!roll.is_multiple_of(5)).then_some([low, low + (roll >> 8) as f32 % 200.0])
    }

    fn rise(&self, spot: &Spot, position: Vec3) -> Option<f32> {
        let roll = self.meshes.roll(position, [21, spot.triangle?.into()]);
        let is_there = self.surface >> 5 & 1 == 0 && self.loading(spot.mesh?).is_some();
        (is_there && !roll.is_multiple_of(4)).then_some((roll % 120) as f32 - 90.0)
    }

    fn surface(&self, spot: &Spot) -> Option<Surface> {
        spot.triangle.map(|_| {
            let bit = |place: u32, surface| if self.surface >> place & 1 != 0 { surface } else { Surface::empty() };
            bit(0, Surface::NOT_FOR_LARGE) | bit(WATER, Surface::WATER)
        })
    }

    fn loading(&self, mesh: Link<Navigation>) -> Option<u32> {
        (mesh.id.0 != 3).then_some(self.generation as u32)
    }
}

/// The place of the flag for water in a triangle.
const WATER: u32 = 2;

impl Scene {
    fn find_roll(&self, position: Vec3, water: Option<f32>, moves: Moves) -> u32 {
        self.meshes.roll(position, [22, water.map_or(0, f32::to_bits), moves.bits().into()])
    }
}

mod meshes {
    use super::*;

    pub unsafe extern "win64" fn water(_: Address) -> f32 {
        scene(|scene| scene.water)
    }

    pub unsafe extern "win64" fn cell_of(_: Address, _: Address, around: *mut Address) -> bool {
        // SAFETY: the game passes an empty smart pointer.
        unsafe { around.write(cell(stage::actor(|actor| actor.place))) };
        true
    }

    pub unsafe extern "win64" fn spot(spot: Address, position: Address, around: *const Address) -> Address {
        put_place(spot, vector(position), None);
        // SAFETY: the game passes a smart pointer.
        put(spot, 0x20, unsafe { *around });
        spot
    }

    /// The same in the cell of another place.
    pub unsafe extern "win64" fn spot_like(spot: Address, position: Address, _: Address, filter: Address) -> Address {
        put_place(spot, vector(position), stage::actor(|actor| actor.place));
        // SAFETY: the same arguments.
        unsafe { find(spot, filter) };
        spot
    }

    /// Finds the mesh of a place. A filter for water knows how high that is.
    pub unsafe extern "win64" fn find(spot: Address, filter: Address) -> bool {
        const FOR_WATER: usize = 0x1_4302_ded8;
        let water = (get::<usize>(filter, 0) == FOR_WATER).then(|| get::<f32>(filter, 0x18));
        let moves: u8 = get(filter, 0x10);
        let reach: [f32; 2] = get(filter, 8);
        assert_eq!(reach, [if moves & 8 != 0 { f32::MAX } else { 0.0 }, 64.0]);
        let roll = scene(|scene| scene.find_roll(vector(spot), water, Moves::from_bits_truncate(moves)));
        let has_mesh = !roll.is_multiple_of(4);
        if has_mesh {
            put(spot, 0x10, info(roll % 3 + 1));
            put(spot, 0x28, (roll >> 8) as u16 % 5);
        }
        has_mesh
    }

    /// What the game knows about a mesh, which is the same object each time.
    fn info(number: u32) -> Address {
        INFOS.with_borrow(|infos| infos[number as usize - 1])
    }

    pub unsafe extern "win64" fn span(spot: Address, span: Address) -> bool {
        let ours = Spot { triangle: Some(get(spot, 0x28)), position: vector(spot), ..Spot::default() };
        let has_mesh = !get::<Address>(spot, 0x10).is_null();
        let found = scene(|scene| scene.span(&ours)).filter(|_| has_mesh);
        if let Some(found) = found {
            put(span, 0, found);
        }
        found.is_some()
    }

    pub unsafe extern "win64" fn mesh(spot: Address, mesh: *mut Address) -> bool {
        let info: Address = get(spot, 0x10);
        let found: Address = if info.is_null() { ptr::null_mut() } else { get(info, 0x40) };
        // SAFETY: the game passes an empty smart pointer.
        unsafe { mesh.write(found) };
        !found.is_null()
    }

    pub unsafe extern "win64" fn rise(_: Address, triangle: u16, position: Address, rise: *mut f32) -> bool {
        let ours = Spot { mesh: Some(Link::new(FormId(1))), triangle: Some(triangle), ..Spot::default() };
        let found = scene(|scene| scene.rise(&ours, vector(position)));
        if let Some(found) = found {
            // SAFETY: the game passes a place for a number.
            unsafe { rise.write(found) };
        }
        found.is_some()
    }

    /// A mesh and a triangle, which the game reads itself.
    pub unsafe extern "win64" fn mesh_and_triangle(spot: Address, both: Address) -> bool {
        // SAFETY: the first place is for a pointer.
        let found = unsafe { mesh(spot, both.cast()) };
        put(both, 8, get::<u16>(spot, 0x28));
        found
    }
}

thread_local! {
    /// What the game knows about each of the three meshes. The last one is not loaded.
    static INFOS: RefCell<[Address; 3]> = const { RefCell::new([ptr::null_mut(); 3]) };
}

/// Loads the meshes, again each time.
fn load_meshes(surface: u32) {
    let triangles = memory(0x18 * 5);
    // The second of these says what it is like, and the first has a bit for triangles that are gone.
    (0..5).for_each(|number| put(triangles, 0x18 * number + 0x10, [surface; 2]));
    let mesh = || {
        let mesh = object(&[]);
        put(mesh, 0x28, triangles);
        put(mesh, 0x38, 5_u32);
        mesh
    };
    let all = [mesh(), mesh(), ptr::null_mut()];
    INFOS.with_borrow_mut(|infos| {
        for (number, (info, mesh)) in infos.iter_mut().zip(all).enumerate() {
            if info.is_null() {
                *info = memory(0x80);
                put(*info, 0, number as u32 + 1);
            }
            put(*info, 0x40, mesh);
        }
    });
}

#[test]
#[ignore = "needs the game"]
fn people_stand_on_the_same_triangles() {
    let mut game = game();
    let _body = stage::prepare(&mut game);
    let _meshes = stand_in! { game,
        0x1_4041_0b80 => meshes::water,
        0x1_4076_c070 => meshes::cell_of,
        0x1_4248_8fd0 => meshes::spot,
        0x1_4248_9ab0 => meshes::find,
        0x1_4248_9490 => meshes::span,
        0x1_4248_9830 => meshes::mesh,
        0x1_424b_3180 => meshes::rise,
    };
    let mut choices = Choices::new(42);
    for _ in 0..3_000 {
        begin();
        INFOS.take();
        let mut actor = Actor::any(&mut choices);
        let me = made(&actor, &[], &[]);
        let near = stage::near_data(me);
        // `BSPathingLocation` as the game makes it.
        put(near, 0x278, [f32::MAX; 3]);
        put(near, 0x278 + 0x28, u16::MAX);
        let mut known = KnownSpot::default();
        let mut now = Scene { generation: 1, ..Scene::default() };
        load_meshes(0);
        for _ in 0..30 {
            if choices.one_in(3) {
                now.meshes = MadeUp(choices.0.number());
            }
            if choices.one_in(4) {
                now.generation += 1;
                now.surface = choices.0.number() & 0x3ff & !(1 << 5) | u32::from(choices.one_in(4)) << 5;
                load_meshes(now.surface);
            }
            let way = match choices.0.below(4) {
                0 => Vec3::ZERO,
                1 => Vec3::Z * choices.one_of(&[7.0, 8.0, 9.0, -9.0]),
                _ => choices.vector(50.0),
            };
            actor.position += way;
            now.water = actor.position.z + choices.one_of(&[-50.0, 0.0, 50.0]);
            SCENE.replace(now.clone());
            stage::set_actor(&actor);
            put(me, place::POSITION, actor.position.to_array());
            if choices.one_in(20) {
                known.forget();
                call!(game, 0x1_40e4_9230, (Address), process(me));
            }
            let found = memory(0x30);
            put(found, 0x28, u16::MAX);
            assert!(call!(game, 0x1_40e4_8eb0, (Address, Address, Address) -> bool, process(me), me, found));
            let stance = Stance::new(actor.position, requests::any_goer(&actor).moves, now.water);
            let ours = known.get(&stance, &now);
            let info: Address = get(found, 0x10);
            let mesh = (!info.is_null()).then(|| Link::new(FormId(get(info, 0))));
            let triangle: u16 = get(found, 0x28);
            assert_eq!(bits(ours.position), bits(vector(found)));
            assert_eq!((ours.mesh, ours.triangle.unwrap_or(u16::MAX)), (mesh, triangle), "{stance:?} {now:?}");
        }
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn people_are_on_the_same_kinds_of_triangles() {
    let mut game = game();
    let _body = stage::prepare(&mut game);
    let _meshes = stand_in! { game,
        0x1_4041_0b80 => meshes::water,
        0x1_4076_8570 => spot_of_somebody,
        0x1_4248_9ab0 => meshes::find,
        0x1_4248_9170 => meshes::spot_like,
        0x1_4248_9990 => meshes::mesh_and_triangle,
    };
    let mut choices = Choices::new(43);
    let mut counts = [0; 2];
    for _ in 0..20_000 {
        begin();
        INFOS.take();
        let actor = Actor::any(&mut choices);
        let me = made(&actor, &[], &[]);
        let surface = choices.0.number() & 0xdf;
        load_meshes(surface);
        let water = actor.position.z + choices.one_of(&[-50.0, 0.0, 50.0]);
        let now = Scene { surface, water, meshes: MadeUp(choices.0.number()), ..Scene::default() };
        SCENE.replace(now.clone());
        let stance = Stance::new(actor.position, requests::any_goer(&actor).moves, water);
        // The third mesh is not loaded, and nobody knows its triangles.
        let is_known = |stance: &Stance| now.find(stance).mesh != Some(Link::new(FormId(3)));
        if !is_known(&stance) || !is_known(&Stance { moves: stance.moves - Moves::LARGE, water: None, ..stance }) {
            continue;
        }
        let is_wet = is_over_water(&stance, &now);
        assert_eq!(call!(game, 0x1_40da_f8c0, (Address) -> bool, me), is_wet);
        let has_triangle = choices.one_in(3);
        HAS_TRIANGLE.set(has_triangle);
        let here = Spot { triangle: has_triangle.then_some(1), ..Spot::default() };
        let is_narrow = is_too_narrow(&stance, &here, &now);
        assert_eq!(call!(game, 0x1_40da_f9c0, (Address) -> bool, me), is_narrow, "{stance:?}");
        HAS_TRIANGLE.set(false);
        counts[0] += u32::from(is_wet);
        counts[1] += u32::from(is_narrow);
    }
    assert!(counts.iter().all(|count| *count > 200), "{counts:?}");
}

thread_local! {
    static HAS_TRIANGLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

unsafe extern "win64" fn spot_of_somebody(_: Address, spot: Address, _: Address) -> Address {
    stage::actor(|actor| put_place(spot, actor.position, actor.place));
    if HAS_TRIANGLE.get() {
        put(spot, 0x28, 1_u16);
    }
    spot
}

mod crashes {
    use super::*;

    pub unsafe extern "win64" fn package(_: Address) -> Address {
        match LANDS.get() {
            None => ptr::null_mut(),
            Some(lands) => {
                let package = memory(0x100);
                put(package, 0x2a, u16::from(lands) << 13);
                package
            }
        }
    }

    pub unsafe extern "win64" fn current_cell(_: Address) -> Address {
        if scene(|scene| scene.corner.is_some()) { ptr::dangling_mut() } else { ptr::null_mut() }
    }

    pub unsafe extern "win64" fn corner(_: Address, x: *mut f32, y: *mut f32) {
        let corner = scene(|scene| scene.corner).unwrap_or_else(|| std::process::abort());
        // SAFETY: the game passes places for two numbers.
        unsafe {
            x.write(corner.x);
            y.write(corner.y);
        }
    }

    pub unsafe extern "win64" fn land(_: Address, position: Address, height: *mut f32) -> bool {
        let found = height_of_land(scene(|scene| scene.meshes), vector(position));
        if let Some(found) = found {
            // SAFETY: the game passes a place for a number.
            unsafe { height.write(found) };
        }
        found.is_some()
    }

    pub unsafe extern "win64" fn stop_fighting(_: Address) {
        log("stop fighting", []);
    }

    pub unsafe extern "win64" fn ignore_fights(_: Address, _: bool) {
        log("ignore fights", []);
    }

    pub unsafe extern "win64" fn new_package(kind: u32) -> Address {
        log("package", [kind]);
        memory(0x100)
    }

    pub unsafe extern "win64" fn nothing() {}

    pub unsafe extern "win64" fn forget(_: Address) {
        log("forget", []);
    }

    /// `IMovementSetGoal::SetPath`.
    pub unsafe extern "win64" fn set_path(_: Address, path: *const Address, request: *const Address) {
        // SAFETY: the game passes two smart pointers.
        let (path, request) = unsafe { (*path, *request) };
        // SAFETY: the test that calls the game has it.
        let asked = READ.with_borrow(|read| read.as_ref().map(|read| read(request)));
        note(Did::Ask(Box::new(asked.unwrap_or_else(|| std::process::abort()))));
        let nodes: Address = get(path, 0x90);
        let points = (0..get::<u32>(path, 0xa0) as usize).flat_map(|number| {
            let node = super::super::original::part(nodes, 0x48 * number);
            [bits(vector(node)), bits(Vec3::from(get::<[f32; 3]>(node, 0x38)))]
        });
        log("points", points.flatten().collect::<Vec<_>>());
        log("stops", [get::<u32>(path, 0x80), get(path, 0x88), get(path, 0x8c)]);
    }

    pub unsafe extern "win64" fn model(_: Address) -> Address {
        ptr::null_mut()
    }

    pub unsafe extern "win64" fn set_layer(_: Address, layer: u32) {
        log("layer", [layer]);
    }
}

type Reader = Box<dyn Fn(Address) -> Asked>;

thread_local! {
    static LANDS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static READ: RefCell<Option<Reader>> = const { RefCell::new(None) };
}

fn height_of_land(meshes: MadeUp, position: Vec3) -> Option<f32> {
    let roll = meshes.roll(position, [30]);
    (!roll.is_multiple_of(4)).then_some((roll % 3000) as f32 - 1500.0)
}

#[test]
#[ignore = "needs the game"]
fn people_fall_out_of_the_sky_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let _crash = stand_in! { game,
        0x1_40e2_a710 => crashes::package,
        0x1_400f_5320 => crashes::current_cell,
        0x1_403b_10f0 => crashes::corner,
        0x1_400f_9fe0 => crashes::land,
        0x1_40e2_9f80 => crashes::ignore_fights,
        0x1_4071_7660 => crashes::new_package,
        0x1_4071_8fd0 => crashes::nothing,
        0x1_40e2_9120 => crashes::nothing,
        0x1_40da_eec0 => crashes::forget,
        0x1_4076_8690 => spot_in_cell,
        0x1_403b_49a0 => crashes::model,
        0x1_40d6_fd00 => crashes::model,
        0x1_41d8_da30 => crashes::set_layer,
    };
    let kinds = requests::Kinds::new(&game);
    READ.replace(Some(Box::new(move |request| requests::read_with(&kinds, request))));
    let mut choices = Choices::new(44);
    for _ in 0..20_000 {
        begin();
        let actor = Actor::any(&mut choices);
        let goer = requests::any_goer(&actor);
        let meshes = MadeUp(choices.0.number());
        let corner = (!choices.one_in(4)).then(|| choices.vector(9000.0).truncate());
        let player = choices.vector(9000.0);
        let lands = choices.0.below(4);
        LANDS.set((lands != 0).then_some(lands == 1));
        let maneuver = if choices.one_in(2) {
            Maneuver::Land { animation: None, ground: Vec3::ZERO, landing: Landing::Any }
        } else {
            Maneuver::Cruise
        };
        let request = memory(0x200);
        let create = if maneuver == Maneuver::Cruise { 0x1_4079_2510 } else { 0x1_4079_4f40 };
        // SAFETY: the constructors take the memory, which is large enough.
        unsafe { game.function::<unsafe extern "win64" fn(Address) -> Address>(create)(request) };
        put(request, 8, MANY_USERS);
        let has_request = choices.one_in(2);
        let scene =
            Scene { meshes, corner, request: has_request.then(|| request.expose_provenance()), ..Scene::default() };
        SCENE.replace(scene);
        let goals = object(&[(3, crashes::set_path as *const c_void)]);
        let more = [(0x800 / 8, crashes::stop_fighting as *const c_void), (0x7d0 / 8, crashes::nothing as _)];
        let me = made(&actor, &more, &[(stage::SETS_GOAL, goals)]);
        let (is_in_sky, level) = (choices.one_in(2), choices.0.below(4) as u8);
        let cell = memory(0x100);
        put(cell, 0x10, u32::from(is_in_sky) << 13);
        put(me, place::CELL, cell);
        put(process(me), place::LEVEL, level);
        // SAFETY: the test has put the player there.
        put(unsafe { *game.global::<Address>(stage::PLAYER) }, place::POSITION, player.to_array());
        let falls = call!(game, 0x1_40da_d3c0, (Address) -> bool, me);

        let attention =
            [Attention::High, Attention::MiddleHigh, Attention::MiddleLow, Attention::Low][usize::from(level)];
        assert_eq!(falls, crash::can_fall(Some(attention), LANDS.get()));
        if !falls {
            assert_eq!(stage::done(), []);
            continue;
        }
        let errand = requests::any_errand(&mut choices, &actor);
        let journey = has_request.then_some(Journey { errand, maneuver: Some(maneuver) });
        let land = |position| height_of_land(meshes, position);
        let crash = crash::fall(&goer, actor.radius, is_in_sky, journey.as_ref(), Site { player, corner }, land);
        let did = |name, numbers: &[u32]| Did::Other(name, numbers.to_vec());
        let mut ours = vec![did("stop fighting", &[]), did("ignore fights", &[])];
        // The kind of package for landing.
        ours.extend(crash.gets_package.then(|| did("package", &[0x27])));
        ours.extend(crash.forgets_path.then(|| did("forget", &[])));
        let asked = requests::theirs(&crash.errand, None, None);
        ours.push(Did::Ask(Box::new(Asked { kind: requests::Kind::Any, ..asked })));
        let path = &crash.course.path;
        let points = path.points.iter().flat_map(|point| [bits(point.position), bits(point.tangent)]).flatten();
        ours.push(did("points", &points.collect::<Vec<_>>()));
        let loaded = path.loaded.clone().unwrap();
        ours.push(did("stops", &[path.stops.len() as u32, *loaded.start() as u32, *loaded.end() as u32]));
        ours.push(did("layer", &[8]));
        assert_eq!(ours, stage::done());
        assert!(is_complete());
    }
}

/// `Pathing::MakePathingLocation` for a position in the cell of somebody.
unsafe extern "win64" fn spot_in_cell(_: Address, spot: Address, position: Address, _: Address) -> Address {
    put_place(spot, vector(position), stage::actor(|actor| actor.place));
    spot
}
