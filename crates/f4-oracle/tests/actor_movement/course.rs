//! Stances: the game's own and ours get the same people.

use std::ffi::c_void;

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    Filter, METER, Physics, Pose, Ray, Sought, Stance,
    character::{Following, Skills, Temper},
    engine::walker::{
        Ground, Hold,
        course::{Below, Contact, Course, Fall, Push, Scene, Water},
    },
};
use glam::{Quat, Vec3, Vec4};

use crate::{
    both::{Both, Kind, any_turn, any_vector, samples},
    original::{bits, vector},
    original_controller::{MadeUp, at, bhk_world, flag, stance, stance_number, states},
    worlds,
};

const STANCES: [Stance; 7] =
    [Stance::Ground, Stance::Jump, Stance::Air, Stance::Climb, Stance::Fly, Stance::Swim, Stance::Hover];
const SECONDS: f32 = 1.0 / 60.0;
const FILTER: Filter = Filter { layer: 30, part: 0, group: 77, is_linked: false, is_off: false };

/// Somebody who can be in any situation, near to where things may be.
fn any_course(near: Vec3, random: &mut Random) -> Course {
    let mut is = |parts: u32| random.below(parts) == 0;
    let footing = Contact { is_supported: is(2), touches_ground: is(2), can_jump: is(2), is_above_slope: is(4) };
    let follows =
        [Following::Nothing, Following::Bones, Following::Ragdoll][if is(4) { 1 } else { usize::from(is(6)) * 2 }];
    let skills = Skills {
        ignores_gravity_on_ground: is(5),
        lands: is(2),
        swims_at_surface: is(2),
        gravity: if is(2) { 1.0 } else { 0.7 },
        acrobatics: if is(4) { 0.0 } else { 0.8 },
        ..Skills::default()
    };
    let (is_still, is_flat, has_gap, is_pushed, rests) = (is(5), is(4), is(2), is(4), is(8));
    let (has_wish, falls_long, is_new, covers_shoulders, is_dry) = (is(3), is(2), is(5), is(2), is(4));
    let feet = near + any_vector(random) * 1.5;
    let gap = if random.below(2) == 0 { 0.05 } else { 0.0 };
    let normal = if is_flat { Vec3::Z } else { (any_vector(random) + Vec3::Z * 1.5).normalize() };
    let velocity = if is_still { Vec3::ZERO } else { any_vector(random) * 5.0 };
    let steps = [0.5, 1.5, 3.0][random.below(3) as usize];
    Course {
        stance: STANCES[random.below(7) as usize],
        wanted: has_wish.then(|| STANCES[random.below(7) as usize]),
        facing: Quat::from_rotation_z(random.angle()) * Vec3::Y,
        wish: any_vector(random) * 4.0,
        velocity,
        moved: if random.below(3) == 0 { any_vector(random) * 4.0 } else { velocity },
        feet,
        gap,
        height: 1.8,
        ground: Ground {
            hold: Hold::None,
            normal: (any_vector(random) + Vec3::Z * 2.0).normalize(),
            velocity: if random.below(2) == 0 { any_vector(random) } else { Vec3::ZERO },
            gap: if has_gap { random.unit() * 0.1 - 0.05 } else { 0.0 },
            is_loose: false,
        },
        normal,
        footing,
        is_rising: false,
        has_landed: false,
        rests_in_air: rests.then(|| feet + any_vector(random)),
        push: is_pushed.then(|| Push { velocity: any_vector(random) * 20.0, seconds: random.unit() * 0.2 }),
        jump_height: random.unit() * 2.0,
        fall: Fall {
            start: if is_new { 0.0 } else { feet.z + (random.unit() - 0.3) * if falls_long { 9.0 } else { 0.01 } },
            seconds: steps,
        },
        water: Water {
            height: if is_dry { f32::MIN } else { feet.z + random.unit() * 2.0 - 0.5 },
            float_height: [0.0, 0.3, 0.6, 0.9][random.below(4) as usize],
            covers_shoulders,
        },
        skills,
        follows,
        steepest: Temper::default().steepest,
    }
}

fn flags_of(course: &Course) -> u32 {
    let set = |is_set: bool, flag: u32| if is_set { flag } else { 0 };
    let Course { footing, skills, water, .. } = course;
    set(skills.ignores_gravity_on_ground, flag::NO_GRAVITY_ON_GROUND)
        | set(footing.is_above_slope, flag::ABOVE_SLOPE)
        | set(course.has_landed, flag::LANDED)
        | set(footing.is_supported, flag::SUPPORTED)
        | set(footing.touches_ground, flag::TOUCHES_GROUND)
        | set(footing.can_jump, flag::CAN_JUMP)
        | set(course.follows == Following::Bones, flag::FOLLOWS_BONES)
        | set(course.follows == Following::Ragdoll, flag::FOLLOWS_RAGDOLL)
        | set(course.is_rising, flag::RISES)
        | set(skills.lands, flag::LANDS)
        | set(water.covers_shoulders, flag::SHOULDERS)
        | set(skills.swims_at_surface, flag::AT_SURFACE)
}

/// Gives somebody to the game. Havok's characters look backward.
fn write(course: &Course, states: *const c_void, to: &mut MadeUp) {
    to.put(course.feet, course.moved);
    let memory = &mut to.memory;
    memory.set(at::STATES, states);
    memory.set(at::FORWARD, vector(-course.facing));
    memory.set(at::SECONDS, SECONDS);
    memory.set(at::VELOCITY, vector(course.velocity));
    memory.set(at::WISH, vector(course.wish));
    memory.set(at::CENTER, vector(Vec3::new(0.1, -0.2, 0.9)));
    memory.set(at::REST_START, vector(course.rests_in_air.unwrap_or_default()));
    memory.set(at::RESTS_IN_AIR, course.rests_in_air.is_some());
    memory.set(at::NORMAL, vector(course.normal));
    memory.set(at::GROUND + 4, course.ground.gap);
    memory.set(at::GROUND + 0x10, vector(course.ground.normal));
    memory.set(at::GROUND + 0x20, vector(course.ground.velocity));
    memory.set(at::STANCE, stance_number(Some(course.stance)));
    memory.set(at::WANTED, stance_number(course.wanted));
    memory.set(at::FLAGS, flags_of(course));
    memory.set(at::PUSH, vector(course.push.map_or(Vec3::ZERO, |push| push.velocity)));
    memory.set(at::PUSH_SECONDS, course.push.map_or(0.0, |push| push.seconds));
    memory.set(at::ACROBATICS, course.skills.acrobatics);
    memory.set(at::GAP, course.gap);
    memory.set(at::HEIGHT, course.height);
    memory.set(at::WATER, course.water.height);
    memory.set(at::FLOAT_HEIGHT, course.water.float_height);
    memory.set(at::JUMP_HEIGHT, course.jump_height);
    memory.set(at::FALL_START, course.fall.start * METER);
    memory.set(at::FALL_SECONDS, course.fall.seconds);
    memory.set(at::GRAVITY, course.skills.gravity);
    memory.set(at::STEEPEST, course.steepest);
    memory.set(at::HIGHER_STEPS, 0.0_f32);
}

/// `bhkNPCollisionObject::GetCollisionFilterInfo`
unsafe extern "win64" fn filter(_: *const Memory, to: *mut u32) -> *mut u32 {
    // SAFETY: only the game calls it, with a place for the result.
    unsafe { *to = bits(FILTER) };
    to
}

/// What a step changes, as the game has it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Outcome {
    stance: Option<Stance>,
    wanted: Option<Stance>,
    flags: u32,
    needs_higher_steps: bool,
    rests_in_air: bool,
    velocity: Vec3,
    moved: Vec3,
    fall: Vec3,
}

impl Outcome {
    fn theirs(from: &MadeUp) -> Self {
        let memory = &from.memory;
        Self {
            stance: stance(memory.get(at::STANCE)),
            wanted: stance(memory.get(at::WANTED)),
            flags: memory.get(at::FLAGS),
            needs_higher_steps: memory.get::<f32>(at::HIGHER_STEPS) > 0.0,
            rests_in_air: memory.get::<u8>(at::RESTS_IN_AIR) != 0,
            velocity: memory.get::<Vec4>(at::VELOCITY).truncate(),
            moved: from.moved(),
            fall: Vec3::new(memory.get::<f32>(at::FALL_START) / METER, memory.get(at::FALL_SECONDS), 0.0),
        }
    }

    fn ours(course: &Course, needs_higher_steps: bool) -> Self {
        Self {
            stance: Some(course.stance),
            wanted: course.wanted,
            flags: flags_of(course),
            needs_higher_steps,
            rests_in_air: course.rests_in_air.is_some(),
            velocity: course.velocity,
            moved: course.moved,
            fall: Vec3::new(course.fall.start, course.fall.seconds, 0.0),
        }
    }

    /// How far two are apart, or nothing if they are of another kind.
    fn apart(&self, other: &Self) -> Option<f32> {
        let kind = |of: &Self| (of.stance, of.wanted, of.flags, of.needs_higher_steps, of.rests_in_air);
        let scale = 1.0 + self.velocity.length();
        (kind(self) == kind(other)).then(|| {
            (self.velocity.distance(other.velocity) / scale)
                .max(self.moved.distance(other.moved))
                .max(self.fall.distance(other.fall))
        })
    }
}

/// `bhkCharacterState::Update` of the state that somebody is in.
fn update(game: &Game, controller: &mut MadeUp) {
    const UPDATE: usize = 9;
    let stance: u32 = controller.memory.get(at::STANCE);
    // SAFETY: the signature of `hknpCharacterStateManager::getState`, and of the function that each state has at this place.
    unsafe {
        let states: *const c_void = controller.memory.get(at::STATES);
        let state = states.byte_add(0x10).cast::<*const *const usize>().add(stance as usize).read();
        let update: unsafe extern "win64" fn(*const c_void, *mut Memory) =
            std::mem::transmute((*state).add(UPDATE).read());
        let _ = game;
        update(state.cast(), &raw mut *controller.memory);
    }
}

fn look(both: &Both, from: Vec3, to: Vec3) -> Option<Below> {
    let sought = Sought { filter: FILTER, layers: None };
    let hit = both.ours.ray(&Ray { from: from * METER, to: to * METER, sought })?;
    let is_moved = both.ours.motion(hit.body).is_some_and(|motion| motion.is_keyframed());
    Some(Below { fraction: hit.distance / METER / from.distance(to), normal: hit.normal, is_moved })
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn stances_change_in_the_same_way() {
    const CASES: usize = 200_000;
    const THINGS: usize = 24;
    let mut game = game();
    // SAFETY: the signature of `bhkNPCollisionObject::GetCollisionFilterInfo`, with the place for its result second. It asks
    // for the body, which the made-up controller has not.
    unsafe { game.replace(0x1_41d8_0640, filter as *const c_void) };
    let game = game;
    let samples = samples(&game, 29, Kind::Solid);
    let mut random = Random::new(23);
    let mut both = worlds::both(&game);
    for place in 0..THINGS {
        let sample = &samples[random.below(samples.len() as u32) as usize];
        let position = Vec3::new(place as f32 * 6.0, 0.0, 0.0) * METER;
        both.add(sample, Pose { position, rotation: any_turn(&mut random) });
    }
    let states = states(&game);
    let world = bhk_world(&mut both.theirs);
    let mut controller = MadeUp::new(&world);
    let gravity = game.havok().gravity();
    let mut by_stance = [[0_usize; 2]; 7];
    let (mut apart, mut largest) = (Vec::new(), 0.0_f32);
    for _ in 0..CASES {
        let near = Vec3::new(random.below(THINGS as u32) as f32 * 6.0, 0.0, 0.5);
        let mut course = any_course(near, &mut random);
        let before = course.clone();
        write(&course, states, &mut controller);
        update(&game, &mut controller);
        let scene = Scene { seconds: SECONDS, gravity, look: &|from, to| look(&both, from, to) };
        let progress = course.advance(&scene);
        let [ours, theirs] = [Outcome::ours(&course, progress.needs_higher_steps), Outcome::theirs(&controller)];
        let difference = ours.apart(&theirs).filter(|apart| *apart < 1e-3);
        let counts = &mut by_stance[stance_number(Some(before.stance)) as usize];
        counts[usize::from(difference.is_none())] += 1;
        match difference {
            Some(difference) => largest = largest.max(difference),
            None if apart.len() < 6 => apart.push((before, ours, theirs)),
            None => {}
        }
    }
    for (before, ours, theirs) in &apart {
        println!("{before:?}\n  ours   {ours:?}\n  theirs {theirs:?}");
    }
    println!("the same and others, by stance: {by_stance:?}, up to {largest} apart");
    assert!(by_stance.iter().all(|[same, others]| *same > 10_000 && *others == 0));
}
