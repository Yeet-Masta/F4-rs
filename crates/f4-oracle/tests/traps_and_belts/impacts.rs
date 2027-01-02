//! What is heard of things that hit each other: `FOCollisionListener` of the game listens to a world of its own, in which the
//! same things fly against each other as in ours.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{Change, Event, Filter, Layers, METER, Physics, Pose, event::Impact};
use f4_world::physics::impacts::{Aftermath, ImpactSounds};
use glam::Vec3;

use crate::{
    both::{Kind, any_turn, any_vector, number, samples},
    original::{Number, bits},
    theirs, worlds,
};

/// What the game did with an impact.
#[derive(Clone, Debug, Default)]
struct Heard {
    bodies: [Number; 2],
    /// Where they were pushed in the middle and how hard, as the event of Havok has it.
    point: Vec3,
    impulse: f32,
    /// The materials, where, and how fast.
    sound: Option<([u32; 2], Vec3, f32)>,
    /// How many grenades heard of it.
    grenades: usize,
    /// Whether the original has anything to damage afterwards.
    damages: bool,
}

thread_local! {
    static ARE_GRENADES: Cell<bool> = const { Cell::new(true) };
    static HEARD: RefCell<Vec<Heard>> = const { RefCell::new(Vec::new()) };
    /// The `FOCollisionListener`, an object that stands for each collision, and a thing that stands for what it belongs to.
    static OBJECTS: RefCell<Option<[usize; 3]>> = const { RefCell::new(None) };
}

fn with_last(action: impl FnOnce(&mut Heard)) {
    HEARD.with_borrow_mut(|heard| action(heard.last_mut().unwrap()));
}

/// Where the two bodies of a `hknpContactImpulseEvent` were pushed, and how hard.
///
/// # Safety
///
/// It must be one, of the world.
unsafe fn push(event: *const u8, world: usize) -> (Vec3, f32) {
    const IMPULSES: usize = 0x30;
    const POSITIONS: usize = 0x40;
    let mut contact = Memory::new();
    // SAFETY: the signature of `calculateContactPointPositions`, which fills a `hkcdManifold4`, and the event has an impulse for
    // each point.
    let impulses = unsafe {
        let places: unsafe extern "win64" fn(*const u8, usize, *mut Memory) = std::mem::transmute(0x1_416d_bd90_usize);
        places(event, world, &raw mut *contact);
        event.add(IMPULSES).cast::<[f32; 4]>().read()
    };
    let count = contact.get::<i32>(0) as usize;
    let pushed = (0..count).filter(|&point| impulses[point] > 0.0);
    let impulse: f32 = pushed.clone().map(|point| impulses[point]).sum();
    let place = |point: usize| Vec3::from(contact.get::<[f32; 3]>(POSITIONS + point * 16));
    (pushed.map(|point| place(point) * impulses[point]).sum::<Vec3>() / impulse, impulse)
}

/// Lets the game's function hear of the event, in the place of the listener that a cell has.
unsafe extern "win64" fn listen(input: *const c_void, event: *const [u32; 4]) {
    const COUNT: usize = 0x20;
    let [listener, ..] = OBJECTS.with_borrow(|objects| objects.unwrap());
    // SAFETY: the bodies come after the first two numbers, and the signature of `OnContactImpulseEvent`.
    unsafe {
        let [_, _, one, other] = *event;
        let (point, impulse) = push(event.cast(), *input.cast::<usize>());
        HEARD.with_borrow_mut(|heard| heard.push(Heard { bodies: [one, other], point, impulse, ..Heard::default() }));
        let hear: unsafe extern "win64" fn(usize, *const c_void, *const [u32; 4]) =
            std::mem::transmute(0x1_4063_0c70_usize);
        hear(listener, input, event);
        with_last(|heard| heard.damages = *((listener + COUNT) as *const u32) != 0);
    }
}

/// Stands for what makes sounds: `BSTEventSource::Notify`.
unsafe extern "win64" fn sound(_: usize, sound: *const ([u32; 2], [f32; 3], f32)) {
    // SAFETY: a `BGSCollisionSoundEvent` has both materials, the place and the speed.
    let (surfaces, point, speed) = unsafe { *sound };
    with_last(|heard| heard.sound = Some((surfaces, point.into(), speed)));
}

extern "win64" fn collision() -> usize {
    OBJECTS.with_borrow(|objects| objects.unwrap()[1])
}

unsafe extern "win64" fn thing() -> usize {
    const REFERENCES: usize = 0x28;
    let thing = OBJECTS.with_borrow(|objects| objects.unwrap()[2]);
    // SAFETY: a made-up reference, which counts who has it.
    unsafe { *((thing + REFERENCES) as *mut u32) = 0x101 };
    thing
}

extern "win64" fn itself(object: usize) -> usize {
    object
}

/// Only what is no projectile could be damaged.
extern "win64" fn projectile(object: usize) -> usize {
    if ARE_GRENADES.get() { object } else { 0 }
}

extern "win64" fn nobody() -> usize {
    0
}

extern "win64" fn grenade() {
    with_last(|heard| heard.grenades += 1);
}

fn replace(game: &mut Game) {
    const MANAGER: usize = 0x1_459d_a120;
    const MODEL: usize = 0x10;
    /// That something can be broken.
    const FLAGS: (usize, u32) = (0x10, 1 << 24);
    for (address, function) in [
        (0x1_41d7_f270, collision as *const c_void),
        (0x1_4040_8580, thing as *const c_void),
        (0x1_40fb_92b0, grenade as *const c_void),
        // `bhkNPCollisionObject::GetMass`, which would look for a real one. Nothing weighs that much by chance.
        (0x1_41d8_03e0, heavy as *const c_void),
    ] {
        // SAFETY: the signatures of these functions, as far as their stand-ins look at the arguments.
        unsafe { game.replace(address, function) };
    }
    let [listener, collision, functions, thing, manager, notify] = [(); 6].map(|()| Box::leak(Memory::new()));
    // `AsProjectile`, `IsGrenade`, and who caused it.
    functions.set(0x5b0, projectile as *const c_void);
    functions.set(0x638, itself as *const c_void);
    functions.set(0x330, nobody as *const c_void);
    thing.set(0, functions.address());
    thing.set(FLAGS.0, FLAGS.1);
    collision.set(MODEL, thing.address());
    // How many have it. Nobody has to destroy it.
    collision.set(8, 1_u32);
    notify.set(8, sound as *const c_void);
    manager.set(0x10, notify.address());
    // SAFETY: the signature of the constructor of the listener, and the place of a manager.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4063_0bd0)(listener);
        game.global::<usize>(MANAGER).write(manager.address());
    }
    OBJECTS.set(Some([listener.address(), collision.address(), thing.address()]));
}

extern "win64" fn heavy() -> f32 {
    500.0
}

fn any_filter(random: &mut Random) -> Filter {
    const LAYERS: [u8; 6] = [4, 5, Layers::BIPED, Layers::DEAD_BIPED, Layers::BIPED_ALONE, Layers::WATER];
    Filter {
        layer: LAYERS[random.below(6) as usize],
        part: 16 + random.below(3) as u8,
        group: 20 + random.below(3) as u16,
        ..Filter::default()
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn the_same_is_heard_of_impacts() {
    const IMPACT: i32 = 3;
    let mut game = game();
    replace(&mut game);
    let movers = samples(&game, 29, Kind::Solid);
    let mut random = Random::new(7);
    let (mut all, mut others, mut kinds, mut near, mut fast) = (0, 0, [0; 3], 0, 0);
    for round in 0..160 {
        // Every other world has things that could be broken, and that are fast enough for it.
        let (are_grenades, fastest) = if round % 2 == 0 { (true, 2.0) } else { (false, 15.0) };
        ARE_GRENADES.set(are_grenades);
        let heard_by = if are_grenades { 2 } else { 0 };
        let mut both = worlds::both(&game);
        both.theirs.listen(IMPACT, listen);
        for index in 0..6 {
            let sample = &movers[random.below(movers.len() as u32) as usize];
            both.add(sample, Pose { position: any_vector(&mut random) * 0.7 * METER, rotation: any_turn(&mut random) });
            both.set_speed(index, any_vector(&mut random) * fastest, any_vector(&mut random) * 3.0);
            let (body, filter) = (both.body(index), any_filter(&mut random));
            both.ours.change(body, Change::Filter(filter));
            both.theirs.set_filter(number(body), bits(filter));
        }
        for _ in 0..12 {
            HEARD.take();
            let mut events = Vec::new();
            both.ours.begin_step(theirs::SECONDS, &mut events);
            both.ours.end_step(&mut events);
            let collided = theirs::collide(&mut both.theirs);
            theirs::solve(&mut both.theirs, collided);
            let impacts = events.iter().filter_map(|event| match event {
                Event::Hit(impact) => Some(*impact),
                _ => None,
            });
            let mut ours: Vec<_> = impacts.collect();
            for heard in HEARD.take() {
                assert!(!heard.damages, "the original never remembers any damage");
                let filters = heard.bodies.map(|body| both.ours.world().filter(both.body(body as usize - 1)).unwrap());
                if !both.ours.world().layers().collide(filters[0], filters[1]) {
                    // The world of the game has no rules here about what collides with what.
                    continue;
                }
                // First what the same push means, and then whether our world tells of it.
                let bodies = heard.bodies.map(|body| both.body(body as usize - 1));
                let (point, impulse) = (heard.point * METER, heard.impulse * METER);
                let impact = Impact { bodies, point, normal: Vec3::Z, impulse, surfaces: [0; 2] };
                match (ImpactSounds::default().aftermath(&both.ours, &impact), heard.sound) {
                    (Aftermath::Sound(bump), Some((_, point, speed))) => {
                        assert!(bump.point.abs_diff_eq(point, 0.01) && (bump.speed - speed).abs() < 0.005 * speed);
                        assert_eq!(heard.grenades, heard_by);
                        (kinds[0], fast) = (kinds[0] + 1, fast + usize::from(speed > 500.0));
                    }
                    (Aftermath::Silence, None) if heard.grenades == heard_by => kinds[1] += 1,
                    (Aftermath::Nothing, None) if heard.grenades == 0 => kinds[2] += 1,
                    (after, _) => panic!("{after:?} and {heard:?}"),
                }
                let Some(index) = ours.iter().position(|impact| impact.bodies == bodies) else {
                    others += 1;
                    continue;
                };
                let own = ours.remove(index);
                all += 1;
                near += usize::from(own.point.distance(point) < 1.0);
                if let Some((surfaces, ..)) = heard.sound {
                    assert_eq!(own.surfaces, surfaces);
                }
            }
            others += ours.len();
            worlds::follow(&mut both);
        }
    }
    println!(
        "{all} impacts in both, {near} at the same place, and {others} in one; {kinds:?} are heard, silent, and nothing"
    );
    assert!(kinds.iter().all(|&kind| kind > 20) && fast > 20, "{kinds:?}, {fast} are fast enough to do damage");
    // Things that begin in each other are pushed out at another place now and then, as the tests of the solver say.
    assert!(others * 10 < all && near * 4 > all * 3, "{others} of {all}, {near}");
}
