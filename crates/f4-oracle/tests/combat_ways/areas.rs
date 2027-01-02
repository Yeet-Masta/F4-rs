//! Areas in which somebody has to be, or likes to be.

use f4_ai::combat::{
    shapes::{Member, Solid},
    ways::{Area, Areas, Digging, Request},
};
use f4_core::{maths::Sphere, random::Random};
use f4_forms::navmesh::Place;
use f4_navigation::{Destination, Start};
use f4_oracle::{game::game, records::GameForm};
use glam::Vec3;

use crate::{
    fighter::{IS_PREFERRED, SHAPE, areas_in_game, prepare_shapes, write_shape},
    room,
};

/// Where a request has its areas.
const AREAS: usize = 0x158;

fn any_position(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 300.0))
}

fn any_area(random: &mut Random) -> Area {
    let ball = Sphere { center: any_position(random), radius: random.between(20.0, 600.0) };
    let member =
        Member { id: random.below(3) as u16, shape: Solid::Ball(ball).into(), is_forbidden: random.below(3) == 0 };
    Area { member, is_preferred: false }
}

/// The number, the flags and the ball of each area that a request of the game has.
unsafe fn areas_of(request: usize) -> Vec<(u16, u8, [f32; 4])> {
    // SAFETY: the caller has a request. Its areas have a list with room for two in itself.
    unsafe {
        let areas = GameForm { address: GameForm { address: request }.get(AREAS) };
        if areas.address == 0 {
            return Vec::new();
        }
        let is_inside = areas.get::<u32>(0x10) >> 31 == 1;
        let shapes = if is_inside { areas.address + 0x18 } else { areas.get(0x18) };
        let shape = |number: usize| {
            let shape = GameForm { address: shapes + number * SHAPE };
            (shape.get(0), shape.get(3), shape.get(4))
        };
        (0..areas.get::<u32>(0x158) as usize).map(shape).collect()
    }
}

fn numbers(areas: &Areas) -> Vec<(u16, u8, [f32; 4])> {
    let number = |area: &Area| {
        let Solid::Ball(Sphere { center, radius }) = area.member.shape.solid else { panic!("{area:?}") };
        let flags = u8::from(area.member.is_forbidden) | if area.is_preferred { IS_PREFERRED } else { 0 };
        (area.member.id, flags, [center.x, center.y, center.z, radius])
    };
    areas.all.iter().map(number).collect()
}

/// Gives requests areas and takes them away in both programs, and asks where somebody may be and likes to be.
#[test]
#[ignore = "needs the game's executable"]
fn areas_are_the_same() {
    type Add = unsafe extern "win64" fn(usize, *const u8, u16, bool);
    type AddFrom = unsafe extern "win64" fn(usize, usize, u16);
    type Remove = unsafe extern "win64" fn(usize, u16);
    type Check = unsafe extern "win64" fn(usize, *const [f32; 3], f32) -> bool;
    const ADD: usize = 0x1_411e_dee0;
    const ADD_PREFERRED: usize = 0x1_411e_e140;
    const ADD_FROM: usize = 0x1_411e_dfd0;
    const REMOVE: usize = 0x1_411e_e260;
    const IS_ALLOWED: usize = 0x1_4086_c1f0;
    const IS_PREFERRED_PLACE: usize = 0x1_4086_c350;
    let mut game = game();
    prepare_shapes(&mut game);
    let mut random = Random::new(1);
    let mut counts = [0; 4];
    for case in 0..300 {
        let mut ours = Areas::default();
        let request = Box::leak(room(0x168)).as_mut_ptr().expose_provenance();
        for step in 0..random.below(8) {
            let (mut area, is_only) = (any_area(&mut random), random.below(2) == 0);
            let mut shape = room(SHAPE);
            let shape = shape.as_mut_ptr().cast::<u8>();
            // SAFETY: the signatures are those of the original, and these are a request, a shape and areas.
            unsafe {
                write_shape(&game, shape, &area);
                match random.below(5) {
                    0 | 1 => {
                        ours.add(area, is_only);
                        game.function::<Add>(ADD)(request, shape, area.member.id, is_only);
                    }
                    2 => {
                        area.is_preferred = true;
                        ours.add(area, is_only);
                        game.function::<Add>(ADD_PREFERRED)(request, shape, area.member.id, is_only);
                    }
                    3 => {
                        let others = Areas { all: (0..1 + random.below(4)).map(|_| any_area(&mut random)).collect() };
                        let id = random.below(3) as u16;
                        ours.add_from(&others, id);
                        game.function::<AddFrom>(ADD_FROM)(request, areas_in_game(&game, &others.all), id);
                    }
                    _ => {
                        ours.remove(area.member.id);
                        game.function::<Remove>(REMOVE)(request, area.member.id);
                    }
                }
                assert_eq!(numbers(&ours), areas_of(request), "case {case}, step {step}");
            }
        }
        // SAFETY: as above.
        let theirs: usize = unsafe { GameForm { address: request }.get(AREAS) };
        if theirs == 0 {
            continue;
        }
        for _ in 0..20 {
            let (place, radius) = (any_position(&mut random), random.between(0.0, 60.0));
            // SAFETY: as above.
            let [is_allowed, is_liked] = [IS_ALLOWED, IS_PREFERRED_PLACE]
                .map(|address| unsafe { game.function::<Check>(address)(theirs, &place.into(), radius) });
            let answers = (ours.allow(place, radius), ours.prefer(place, radius));
            assert_eq!(answers, (is_allowed, is_liked), "{place} {radius} {ours:?}");
            counts[usize::from(is_allowed)] += 1;
            counts[2 + usize::from(is_liked)] += 1;
        }
    }
    assert!(counts.iter().all(|&count| count > 200), "{counts:?}");
}

/// A new request has the same limits in both programs: none.
#[test]
#[ignore = "needs the game's executable"]
fn new_requests_have_the_same_limits() {
    const CREATE: usize = 0x1_411f_2320;
    const FLAGS: usize = 0x144;
    const LIMITS: usize = 0x148;
    let game = game();
    let place = Box::leak(room(0x168)).as_mut_ptr().cast::<u8>();
    // SAFETY: the signature is that of the constructor of `CombatPathingRequestStandard`, which is this large.
    let (flags, limits) = unsafe {
        game.function::<unsafe extern "win64" fn(*mut u8)>(CREATE)(place);
        let request = GameForm { address: place.expose_provenance() };
        (request.get::<u32>(FLAGS), request.get::<[f32; 3]>(LIMITS))
    };
    let spot = Place::Cell(None);
    let start = Start { position: Vec3::ZERO, place: spot, heading: None };
    let ours = Request::new(f4_navigation::Request::new(start, Destination::new(Vec3::ZERO, spot)));
    assert_eq!((flags, limits), (0, [ours.target_height, ours.farthest, ours.longest]));
    assert!(!(ours.never_straight || ours.looks_at_goal || ours.keeps_to_triangles) && ours.digging == Digging::Never);
}
