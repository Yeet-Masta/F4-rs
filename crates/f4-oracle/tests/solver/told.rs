//! What the game hears of pushes.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{METER, Pose, engine::solver::Push};
use glam::Vec3;

use crate::{
    both::{Kind, any_turn, any_vector, number, samples},
    original::{Body, World, lists},
    worlds,
};

/// A `hknpContactImpulseEvent`.
#[repr(C)]
struct Event {
    size: u16,
    filter: u8,
    family: u8,
    kind: u16,
    bodies: [u32; 2],
    contact: *const c_void,
    place: u8,
    solver: u8,
    unknown: [u8; 6],
    status: u8,
    held: f32,
    unknown_too: [u8; 8],
    impulses: [f32; 4],
}

const _: () = assert!(size_of::<Event>() == 0x40);

/// What is left of it for who listens, worked out as `FOCollisionListener` does.
#[derive(Clone, Copy, Debug)]
struct Told {
    bodies: [u32; 2],
    point: Vec3,
    impulse: f32,
    held: f32,
    status: u8,
}

thread_local! {
    /// The world that takes its step now, and what it told.
    static TOLD: RefCell<(usize, Vec<Told>)> = const { RefCell::new((0, Vec::new())) };
}

/// Takes the place of `hknpEventMergeAndDispatcher::exec`, and remembers pushes.
unsafe extern "win64" fn listen(_: *mut c_void, event: *const Event) {
    /// Events of physics, and among them those of pushes.
    const PUSH: (u8, u16) = (3, 3);
    const DISTANCES: usize = 0x30;
    const POSITIONS: usize = 0x40;

    // SAFETY: all events begin like this one, and those of this kind are one. Then `calculateContactPointPositions` of the
    // event fills a `hkcdManifold4`, which is smaller than its place.
    unsafe {
        if ((*event).family, (*event).kind) != PUSH {
            return;
        }
        let Event { bodies, status, held, impulses, .. } = event.read();
        TOLD.with_borrow_mut(|(world, told)| {
            let mut contact = Memory::new();
            let places: unsafe extern "win64" fn(*const Event, usize, *mut Memory) =
                std::mem::transmute(0x1_416d_bd90_usize);
            places(event, *world, &raw mut *contact);
            let count = contact.get::<i32>(0) as usize;
            assert!(contact.get::<f32>(DISTANCES).is_finite());
            let pushing = (0..count).filter(|&point| impulses[point] > 0.0);
            let impulse: f32 = pushing.clone().map(|point| impulses[point]).sum();
            let place = |point: usize| contact.get::<[f32; 3]>(POSITIONS + point * 16);
            let sum: Vec3 = pushing.map(|point| Vec3::from(place(point)) * impulses[point]).sum();
            told.push(Told { bodies, point: sum / impulse, impulse, held, status });
        });
    }
}

/// Lets a body of the game say when it is pushed.
fn let_tell(world: &mut World, body: u32) {
    const TELLS: u32 = 0x80;
    // SAFETY: the body is in the list of this world.
    unsafe { (*world.memory.get::<*mut Body>(lists::BODIES).add(body as usize)).flags |= TELLS };
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn the_game_hears_of_each_push_that_begins() {
    const BEGINS: u8 = 1;
    let mut game = game();
    let movers = samples(&game, 29, Kind::Compound);
    let action = |game: &Game| {
        let mut random = Random::new(23);
        let (mut same, mut others) = (0, 0);
        let [mut points, mut impulses] = [(); 2].map(|()| Vec::new());
        for _ in 0..60 {
            let mut both = worlds::both(game);
            for index in 0..6 {
                let sample = &movers[random.below(movers.len() as u32) as usize];
                let position = any_vector(&mut random) * 0.7 * METER;
                both.add(sample, Pose { position, rotation: any_turn(&mut random) });
                both.set_speed(index, any_vector(&mut random) * 2.0, any_vector(&mut random) * 3.0);
                let body = number(both.body(index));
                let_tell(&mut both.theirs, body);
            }
            for _ in 0..12 {
                TOLD.with_borrow_mut(|told| *told = (both.theirs.memory.address(), Vec::new()));
                worlds::step(&mut both);
                let (_, told) = TOLD.take();
                assert!(told.iter().all(|told| told.status == BEGINS), "{told:?}");
                let mut ours: Vec<&Push> = both.ours.pushes().iter().filter(|push| push.begins).collect();
                for told in told {
                    let is_it =
                        |push: &&Push| push.bodies.map(number) == told.bodies && push.point.distance(told.point) < 0.01;
                    let Some(own) = ours.iter().position(is_it).map(|place| ours.remove(place)) else {
                        others += 1;
                        continue;
                    };
                    same += 1;
                    points.push(own.point.distance(told.point));
                    impulses.push((own.impulse - told.impulse).abs() / told.impulse);
                    assert_eq!([own.held, told.held], [0.0; 2], "friction begins one step later");
                }
                others += ours.len();
                worlds::follow(&mut both);
            }
        }
        println!("{same} pushes are told by both, {others} by one only");
        for (name, all) in [("points", &mut points), ("impulses", &mut impulses)] {
            all.sort_by(f32::total_cmp);
            println!("{name}: {:?}", [0.5, 0.9].map(|part| all[(all.len() as f32 * part) as usize]));
        }
        assert!(same > 100 && others * 5 < same);
        assert!(points[same / 2] < 1e-5 && points[same * 9 / 10] < 1e-3);
        assert!(impulses[same / 2] < 1e-4 && impulses[same * 9 / 10] < 0.05);
    };
    // SAFETY: the signature of `hknpEventMergeAndDispatcher::exec`, whose events nobody else needs here.
    unsafe { game.with_replaced(0x1_4177_45f0, listen as *const c_void, action) };
}
