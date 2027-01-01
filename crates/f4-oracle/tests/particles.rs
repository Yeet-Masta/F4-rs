//! `f4_scene::particles` against the game, which loads and runs the same meshes.

use std::{
    cmp::Reverse,
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::{maths::Transform, random::Random};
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
    const OTHERS: [&str; 19] = [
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

/// Tells a system of the game how far the camera is.
fn set_distance(system: SceneObject, distance: f32) {
    const SHADER: usize = 0x138;
    const NODE: usize = 0x48;
    const PART_OF_7200: usize = 0x1b8;
    let (shader, node): (&mut Memory, &mut Memory) = (Box::leak(Memory::new()), Box::leak(Memory::new()));
    node.set(PART_OF_7200, distance / 7200.0);
    shader.set(NODE, node.address());
    // SAFETY: a `NiParticleSystem` has its shader here, and it has none yet, as the meshes are loaded without.
    unsafe { system.set(SHADER, shader.address()) };
}

/// Runs both for some seconds.
fn compare(
    mut ours: System,
    theirs: SceneObject,
    surroundings: &Surroundings,
    random: &mut Random,
) -> Result<usize, String> {
    /// How much they may differ, and by which part. The game has faster but less exact roots and sines.
    const TOLERANCE: (f32, f32) = (0.02, 0.005);
    const STEPS: u16 = 220;
    let is_far = |(a, b): (&Vec4, &Vec4)| a.distance(*b) > TOLERANCE.0 + TOLERANCE.1 * b.length();
    let mut most = 0;
    for step in 0..STEPS {
        let time = f32::from(step) * 0.031;
        theirs.update(Some(time));
        ours.update(time, surroundings, random);
        let (found, expected) = (ours.particles(), original(theirs));
        if found.len() != expected.len() {
            return Err(format!("{} instead of {} particles in step {step}", found.len(), expected.len()));
        }
        most = most.max(found.len());
        // Where particles hit something or swirl, such a difference can grow. It does for a few.
        let pairs = || found.iter().map(numbers).zip(&expected);
        let mut far = pairs().filter(|(found, expected)| found.iter().zip(*expected).any(is_far));
        let first = far.next();
        if 1 + far.count() > 1 + found.len() / 10
            && let Some((found, expected)) = first
        {
            return Err(format!("{found:?} instead of {expected:?} in step {step}"));
        }
    }
    Ok(most)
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

/// The mesh with the steps of a system in the wrong order. Those of the game are in the right one.
fn mix_up(mesh: &Nif, system: usize) -> Nif {
    let mut mixed = mesh.clone();
    if let Block::NiParticleSystem(system) = &mut mixed.blocks[system] {
        system.modifiers.sort_by_key(|&link| Reverse(mesh.get(link).and_then(Block::modifier).map(|step| step.order)));
    }
    mixed
}

#[test]
#[ignore = "needs the game's executable and files"]
fn particles_move_as_in_the_game() {
    let world =
        Transform { rotation: Mat3::from_rotation_z(0.7), translation: Vec3::new(1000.0, -2000.0, 300.0), scale: 1.5 };
    let surroundings = [
        Surroundings::default(),
        Surroundings { wind: Vec3::new(f32::cos(0.5), f32::sin(0.5), 0.0) * 40.0, distance: 2500.0 },
    ];
    let (systems, particles, skipped) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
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
        for surroundings in &surroundings {
            let game = game();
            let root = game.load_scene(contents.clone(), is_needed);
            root.place(&place);
            // Twice, as particles go by where things were the last time.
            root.update(None);
            root.update(None);
            // SAFETY: the signature of `BSWindModifier::SetWind`, which takes a hundredth of the speed.
            unsafe {
                let set_wind: unsafe extern "win64" fn(f32, f32) = game.function(0x1_41cb_bb10);
                set_wind(surroundings.wind.length() / 100.0, surroundings.wind.y.atan2(surroundings.wind.x));
            }
            let theirs: Vec<_> = root.all().into_iter().filter(|object| object.is("NiParticleSystem")).collect();
            for (number, block) in mesh.blocks.iter().enumerate() {
                let Block::NiParticleSystem(block) = block else { continue };
                let name = &*block.geometry.placed.object.name;
                let same_name: Vec<_> = theirs.iter().filter(|system| system.name() == name).collect();
                let Some(ours) = System::new(&mix_up(&mesh, number), Link(Some(number)), &world) else { continue };
                let &[&theirs] = &same_name[..] else { continue };
                if does_more(&mesh, block) {
                    continue;
                }
                set_distance(theirs, surroundings.distance);
                let seed = number as u32;
                seed_game(&game, seed);
                let most = compare(ours, theirs, surroundings, &mut Random::new(seed))
                    .map_err(|error| format!("{name} with {surroundings:?}: {error}"))?;
                systems.fetch_add(1, Ordering::Relaxed);
                particles.fetch_add(most, Ordering::Relaxed);
            }
        }
        Ok(())
    });
    let (systems, particles) = (systems.into_inner(), particles.into_inner());
    println!("{systems} systems with {particles} particles, {} meshes skipped", skipped.into_inner());
    assert!(systems > 250 && particles > 5000, "only {systems} systems with {particles} particles");
}
