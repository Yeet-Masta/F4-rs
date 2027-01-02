//! `f4_scene::particles` against the game, which loads and runs the same meshes.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::{
    maths::{Sphere, Transform},
    random::Random,
};
use f4_formats::nif::{Block, Link, Nif, particles::ParticleSystem};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    scenes::SceneObject,
    shading::Memory,
};
use f4_scene::particles::{Particle, Surroundings, System};
use glam::{Mat3, Vec3, Vec4};

/// The classes that particles need.
fn is_needed(class: &str) -> bool {
    const OTHERS: [&str; 20] = [
        "NiNode",
        "NiSwitchNode",
        "NiBillboardNode",
        "BSValueNode",
        "BSOrderedNode",
        "BSMultiBoundNode",
        "NiParticleSystem",
        "BSWindModifier",
        "BSPSysInheritVelocityModifier",
        "BSPSysLODModifier",
        "BSPSysScaleModifier",
        "BSPSysSimpleColorModifier",
        "BSPSysSubTexModifier",
        "BSTriShape",
        "BSPositionData",
        "NiFloatInterpolator",
        "NiFloatData",
        "NiBoolInterpolator",
        "NiBoolTimelineInterpolator",
        "NiBoolData",
    ];
    class.starts_with("NiPSys") || OTHERS.contains(&class)
}

fn seed_game(game: &Game, seed: u32) {
    // SAFETY: the signature of `BSRandom::Init`.
    unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed) };
}

/// Particles as numbers: position and radius, speed and size, color, axis and angle, and then frame, age and life span.
type Numbers = [Vec4; 5];

fn numbers(particle: &Particle) -> Numbers {
    [
        particle.position.extend(particle.radius),
        particle.velocity.extend(particle.size),
        particle.color,
        particle.axis.extend(particle.angle),
        Vec4::new(particle.frame.into(), particle.age, particle.life_span, 0.0),
    ]
}

/// The particles of a system of the game.
fn original(system: SceneObject) -> Vec<Numbers> {
    /// An item of a list of the system, if there is one for this.
    unsafe fn item<T: Copy + Default>(data: SceneObject, list: usize, index: usize) -> T {
        // SAFETY: the caller vouches for it.
        unsafe {
            let list = data.get::<*const T>(list);
            if list.is_null() { T::default() } else { list.add(index).read_unaligned() }
        }
    }
    // SAFETY: these are the fields of `NiParticleSystem` and its `NiPSysData`, which has a list for each of these, or
    // none, with as many items.
    unsafe {
        let data = system.at(0x160);
        let particle = |index| {
            let [speed_x, speed_y, speed_z, age, life_span, ..]: [f32; 8] = item(data, 0x90, index);
            [
                item::<Vec3>(data, 0x38, index).extend(item(data, 0x48, index)),
                Vec4::new(speed_x, speed_y, speed_z, item(data, 0x50, index)),
                item::<Vec4>(data, 0x40, index),
                item::<Vec3>(data, 0x60, index).extend(item(data, 0x58, index)),
                Vec4::new(item::<u8>(data, 0x70, index).into(), age, life_span, 0.0),
            ]
        };
        (0..usize::from(data.get::<u16>(0x14))).map(particle).collect()
    }
}

/// What tells a system of the game how far the camera is.
struct Camera(&'static mut Memory);

impl Camera {
    fn of(system: SceneObject) -> Self {
        const SHADER: usize = 0x138;
        const NODE: usize = 0x48;
        let (shader, node): (&mut Memory, &mut Memory) = (Box::leak(Memory::new()), Box::leak(Memory::new()));
        shader.set(NODE, node.address());
        // SAFETY: a `NiParticleSystem` has its shader here, and it has none yet, as the meshes are loaded without.
        unsafe { system.set(SHADER, shader.address()) };
        Self(node)
    }

    fn set_distance(&mut self, distance: f32) {
        const PART_OF_7200: usize = 0x1b8;
        self.0.set(PART_OF_7200, distance / 7200.0);
    }
}

/// What is around the particles. In the second half, the camera can move.
#[derive(Debug)]
struct Course {
    wind: Vec3,
    /// How far the camera is in the first half, and at the end.
    distances: [f32; 2],
}

impl Course {
    const STEPS: u16 = 2 * Self::HALF;
    const HALF: u16 = 110;

    fn at(&self, step: u16) -> Surroundings {
        let [start, end] = self.distances;
        let part = f32::from(step.saturating_sub(Self::HALF)) / f32::from(Self::HALF);
        Surroundings { wind: self.wind, distance: start + (end - start) * part }
    }
}

/// Lets the game forget that the number of particles had another factor in its last turn. This is a mistake that
/// [`emitters_go_on_when_the_distance_changes`] shows, and without it both make the same particles.
fn forget_last_share(system: SceneObject) {
    const SHARE: usize = 0x188;
    const LAST_SHARE: usize = 0x18c;
    // SAFETY: a `NiParticleSystem` has both numbers.
    unsafe { system.set(LAST_SHARE, system.get::<f32>(SHARE)) };
}

/// The ball that particles of a system bounce off, in their space. Two real ones have one.
fn ball(mesh: &Nif, system: &ParticleSystem, root: SceneObject, theirs: SceneObject) -> Option<Sphere> {
    const WORLD: usize = 0x70;
    let (ball, object) = system.modifiers.iter().find_map(|&link| {
        let Block::NiPSysColliderManager(manager) = mesh.get(link)? else { return None };
        let Block::NiPSysSphericalCollider(ball) = mesh.get(manager.collider)? else { return None };
        Some((ball, &mesh.get(ball.collider.object)?.placed()?.object.name))
    })?;
    // SAFETY: everything in a scene has its place in the world here.
    let place = |object: SceneObject| unsafe { object.get::<[Vec4; 4]>(WORLD) }[3];
    let (object, space) = (place(root.all().into_iter().find(|found| found.name() == **object)?), place(theirs));
    assert!(system.world_space, "a ball whose particles move with their system");
    Some(Sphere { center: object.truncate() / space.w, radius: ball.radius * object.w / space.w })
}

/// Particles that have met a ball from outside. The original lets them fly in, and turns them on the far side. So they
/// fly somewhere else from then on.
#[derive(Default)]
struct Bounced {
    /// Where each was in the last step, by how old it gets. That is different for all of them.
    places: HashMap<u32, Vec3>,
    met: HashSet<u32>,
}

impl Bounced {
    /// Looks at a particle of ours, which must not be in the ball, and where the game has it. Says whether it has met the
    /// ball.
    fn has_met(&mut self, particle: &Particle, original: Vec3, ball: &Sphere) -> Result<bool, String> {
        const NEAR: f32 = 0.01;
        let id = particle.life_span.to_bits();
        let depth = ball.radius - particle.position.distance(ball.center);
        if depth > NEAR {
            return Err(format!("{particle:?} is {depth} deep in {ball:?}"));
        }
        if let Some(before) = self.places.insert(id, particle.position) {
            // How near it has come to the middle on its way.
            let way = original - before;
            let part = ((ball.center - before).dot(way) / way.length_squared()).clamp(0.0, 1.0);
            if (before + way * part).distance(ball.center) < ball.radius {
                self.met.insert(id);
            }
        }
        Ok(self.met.contains(&id))
    }
}

/// A system of ours and the same one of the game.
struct Pair<'a> {
    ours: System,
    theirs: SceneObject<'a>,
    /// What its particles bounce off, if that is round.
    ball: Option<Sphere>,
    /// The random numbers of ours. Those of the game are the same.
    random: Random,
}

impl Pair<'_> {
    /// Runs both for some seconds, and shows the particles of both after each step.
    fn run(
        &mut self,
        course: &Course,
        prepare: impl Fn(SceneObject),
        mut check: impl FnMut(u16, &[Particle], Vec<Numbers>) -> Result<(), String>,
    ) -> Result<(), String> {
        let Self { ours, theirs, random, .. } = self;
        let mut camera = Camera::of(*theirs);
        for step in 0..Course::STEPS {
            let (time, surroundings) = (f32::from(step) * 0.031, course.at(step));
            camera.set_distance(surroundings.distance);
            prepare(*theirs);
            theirs.update(Some(time));
            ours.update(time, &surroundings, random);
            check(step, ours.particles(), original(*theirs))?;
        }
        Ok(())
    }

    /// Compares both for some seconds, and gives the most particles at once and how many have met a ball.
    fn compare(&mut self, course: &Course) -> Result<[usize; 2], String> {
        /// How much they may differ, and by which part. The game has faster but less exact roots and sines.
        const TOLERANCE: (f32, f32) = (0.02, 0.005);
        let is_far = |(a, b): (&Vec4, &Vec4)| a.distance(*b) > TOLERANCE.0 + TOLERANCE.1 * b.length();
        let (ball, mut bounced, mut most) = (self.ball, Bounced::default(), 0);
        self.run(course, forget_last_share, |step, found, expected| {
            if found.len() != expected.len() {
                return Err(format!("{} instead of {} particles in step {step}", found.len(), expected.len()));
            }
            most = most.max(found.len());
            let mut pairs = Vec::new();
            for (found, expected) in found.iter().zip(&expected) {
                let has_met = ball.map(|ball| bounced.has_met(found, expected[0].truncate(), &ball)).transpose()?;
                if has_met != Some(true) {
                    pairs.push((numbers(found), expected));
                }
            }
            // Where particles hit something or swirl, such a difference can grow. It does for a few.
            let mut far = pairs.iter().filter(|(found, expected)| found.iter().zip(*expected).any(is_far));
            let first = far.next();
            if 1 + far.count() > 1 + pairs.len() / 10
                && let Some((found, expected)) = first
            {
                return Err(format!("{found:?} instead of {expected:?} in step {step}"));
            }
            Ok(())
        })?;
        Ok([most, bounced.met.len()])
    }
}

/// Whether a system does something that is not ported: particles take over the speed of their mesh, or start at an
/// angle that depends on where the camera looks.
fn does_more(mesh: &Nif, system: &ParticleSystem) -> bool {
    const ANGLE_FROM_CAMERA: u16 = 2;
    let inherits_speed = |&link: &Link| matches!(mesh.get(link), Some(Block::BSPSysInheritVelocityModifier(_)));
    let has_flag = match mesh.get(system.data) {
        Some(Block::NiPSysData(data)) => data.aspect_flags & ANGLE_FROM_CAMERA != 0,
        _ => false,
    };
    has_flag || system.modifiers.iter().any(inherits_speed)
}

/// Whether there are fewer particles in the distance, or more.
fn depends_on_distance(mesh: &Nif, system: &ParticleSystem) -> bool {
    system.modifiers.iter().any(|&link| matches!(mesh.get(link), Some(Block::BSPSysLODModifier(_))))
}

/// The mesh with the steps of a system in the wrong order. Those of the game are in the right one.
fn mix_up(mesh: &Nif, system: usize) -> Nif {
    let mut mixed = mesh.clone();
    if let Block::NiParticleSystem(system) = &mut mixed.blocks[system] {
        system.modifiers.sort_by_key(|&link| Reverse(mesh.get(link).and_then(Block::modifier).map(|step| step.order)));
    }
    mixed
}

/// Runs each system of the game's meshes that is ported, each time with one of these around it.
fn each_system(
    courses: &[Course],
    is_wanted: impl Fn(&Nif, &ParticleSystem) -> bool + Sync,
    check: impl Fn(&Course, Pair<'_>) -> Result<(), String> + Sync,
) {
    let world =
        Transform { rotation: Mat3::from_rotation_z(0.7), translation: Vec3::new(1000.0, -2000.0, 300.0), scale: 1.5 };
    let skipped = AtomicUsize::new(0);
    check_archived(".nif", |_, contents| {
        const CLASS: &[u8] = b"NiParticleSystem";
        if !contents.windows(CLASS.len()).any(|bytes| bytes == CLASS) {
            return Ok(());
        }
        let mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
        let root = mesh.get(mesh.roots[0]).ok_or("no root")?;
        // The game cannot load a system without one of its modifiers.
        let is_loadable = |block: &Block| is_needed(block.kind()) || block.modifier().is_none();
        if !is_needed(root.kind()) || !mesh.blocks.iter().all(is_loadable) {
            skipped.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let place = world * root.placed().ok_or("the root has no place")?.transform;
        for course in courses {
            let game = game();
            let root = game.load_scene(contents.clone(), is_needed);
            root.place(&place);
            // Twice, as particles go by where things were the last time.
            root.update(None);
            root.update(None);
            // SAFETY: the signature of `BSWindModifier::SetWind`, which takes a hundredth of the speed.
            unsafe {
                let set_wind: unsafe extern "win64" fn(f32, f32) = game.function(0x1_41cb_bb10);
                set_wind(course.wind.length() / 100.0, course.wind.y.atan2(course.wind.x));
            }
            let theirs: Vec<_> = root.all().into_iter().filter(|object| object.is("NiParticleSystem")).collect();
            for (number, block) in mesh.blocks.iter().enumerate() {
                let Block::NiParticleSystem(block) = block else { continue };
                let name = &*block.geometry.placed.object.name;
                let same_name: Vec<_> = theirs.iter().filter(|system| system.name() == name).collect();
                let Some(ours) = System::new(&mix_up(&mesh, number), Link(Some(number)), &world) else { continue };
                let &[&theirs] = &same_name[..] else { continue };
                if does_more(&mesh, block) || !is_wanted(&mesh, block) {
                    continue;
                }
                let seed = number as u32;
                seed_game(&game, seed);
                let pair = Pair { ours, theirs, ball: ball(&mesh, block, root, theirs), random: Random::new(seed) };
                check(course, pair).map_err(|error| format!("{name} with {course:?}: {error}"))?;
            }
        }
        Ok(())
    });
    println!("{} meshes skipped", skipped.into_inner());
}

#[test]
#[ignore = "needs the game's executable and files"]
fn particles_move_as_in_the_game() {
    let wind = Vec3::new(f32::cos(0.5), f32::sin(0.5), 0.0) * 40.0;
    let courses = [
        Course { wind: Vec3::ZERO, distances: [0.0, 0.0] },
        Course { wind, distances: [2500.0, 2500.0] },
        Course { wind: Vec3::ZERO, distances: [0.0, 5000.0] },
    ];
    let [systems, particles, bounced] = [(); 3].map(|()| AtomicUsize::new(0));
    each_system(
        &courses,
        |_, _| true,
        |course, mut pair| {
            let [most, met] = pair.compare(course)?;
            bounced.fetch_add(met, Ordering::Relaxed);
            systems.fetch_add(1, Ordering::Relaxed);
            particles.fetch_add(most, Ordering::Relaxed);
            Ok(())
        },
    );
    let [systems, particles, bounced] = [systems, particles, bounced].map(AtomicUsize::into_inner);
    println!("{systems} systems with {particles} particles, of which {bounced} bounced off a ball");
    assert!(systems > 375 && particles > 7500, "only {systems} systems with {particles} particles");
    assert!(bounced > 10, "only {bounced} bounced off a ball");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn emitters_go_on_when_the_distance_changes() {
    let courses = [[0.0, 5000.0], [5000.0, 0.0]].map(|distances| Course { wind: Vec3::ZERO, distances });
    // How many particles are born, ours and the game's, if the camera goes away and if it comes nearer.
    let births = [(); 2].map(|()| [(); 2].map(|()| AtomicUsize::new(0)));
    each_system(&courses, depends_on_distance, |course, mut pair| {
        let [ours, theirs] = &births[usize::from(course.distances[0] > course.distances[1])];
        pair.run(
            course,
            |_| {},
            |step, found, expected| {
                // Those that are as old as the time since the last step have just been born.
                const NEW: f32 = 0.032;
                if step > Course::HALF {
                    let found = found.iter().filter(|particle| particle.age < NEW).count();
                    let expected = expected.iter().filter(|[.., life]| life.y < NEW).count();
                    ours.fetch_add(found, Ordering::Relaxed);
                    theirs.fetch_add(expected, Ordering::Relaxed);
                }
                Ok(())
            },
        )
    });
    let [[away, their_away], [nearer, their_nearer]] = births.map(|births| births.map(AtomicUsize::into_inner));
    println!("farther away: {away}, and {their_away} in the game. Nearer: {nearer}, and {their_nearer} in the game");
    assert!(away > 100 && their_away * 5 < away * 4, "{away} and {their_away} farther away");
    assert!(nearer > 100 && their_nearer * 10 > nearer * 11, "{nearer} and {their_nearer} nearer");
}
