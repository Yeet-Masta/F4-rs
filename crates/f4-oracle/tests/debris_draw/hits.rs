//! Which material a hit meets, and what flies off it, compared with the game.

use std::{env, fs, sync::Arc};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_forms::{Link, impact::ImpactSet};
use f4_game::debris::{Bullet, Debris, Materials, Moment};
use f4_gameplay::{debris::Preferences, impact::impact_on};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    Body, Filter, Motion, Pose, Ray, Shape, Sought, System, World,
    body::{Damping, Mass, TopSpeed},
    shape::Material,
};
use f4_platform::files::Files;
use f4_scene::collision;
use glam::{Quat, Vec3};

use crate::{forms::Both, world};

/// `BGSMaterialType::GetMaterialFromID`.
const MATERIAL_WITH_NUMBER: usize = 0x1_404b_3580;

#[test]
#[ignore = "needs the game and its plugins"]
fn numbers_of_surfaces_lead_to_the_same_materials() {
    let mut game = game();
    let both = Both::get(&mut game);
    let ours = Materials::new(&both.ours);
    // SAFETY: the signature, and all materials are loaded.
    let theirs = |number| unsafe {
        both.id_of(game.function::<unsafe extern "win64" fn(u32) -> usize>(MATERIAL_WITH_NUMBER)(number))
    };
    let mut found = 0;
    for material in &both.ours.material_types {
        // SAFETY: a `BGSMaterialType` has its number here.
        let number = unsafe { *((both.theirs[&material.id] + 0x68) as *const u32) };
        let ours = ours.of_surface(number).map(|link| link.id);
        assert!(ours.is_some(), "{}", material.data.name);
        assert_eq!(ours, theirs(number), "{}", material.data.name);
        found += 1;
    }
    let mut random = Random::new(5);
    for number in (0..1000).map(|_| random.number()).chain([0, u32::MAX]) {
        assert_eq!(ours.of_surface(number).map(|link| link.id), theirs(number), "{number}");
    }
    println!("{found} materials");
    assert!(found > 100);
}

/// What `Projectile::GetMaterialAtImpact` says for a body in a world, and the part of it with a key.
fn material_at(game: &Game, world: usize, body: u32, key: u32) -> usize {
    const CELL: usize = 0xb8;
    const WORLD: usize = 0x60;
    const NO_LIMB: u32 = u32::MAX;
    /// Where the game has the address of the place that has the world for everything outside.
    const OUTSIDE: usize = 0x1_458d_0a90;
    type Ask = unsafe extern "win64" fn(*const Memory, usize, *const Vec3, u32, u32, u32, usize, u32) -> usize;

    let [mut projectile, cell, mut around] = [(); 3].map(|()| Memory::new());
    projectile.set(CELL, cell.address());
    around.set(WORLD, world);
    let place = around.address();
    // SAFETY: the signature and the type of the global, which is as before afterwards. The objects have all that it reads.
    unsafe {
        let outside = game.global::<*const usize>(OUTSIDE);
        let before = outside.replace(&raw const place);
        let ask: Ask = game.function(0x1_40fd_1da0);
        let material = ask(&raw const *projectile, 0, &Vec3::ZERO, 0, body, key, 0, NO_LIMB);
        outside.write(before);
        material
    }
}

/// Shoots at meshes from all sides. Every 400th is enough; with `F4_ALL_DEBRIS`, which is from 0 to 19, it is one of 20
/// parts of all, as the game never frees what it reads.
#[test]
#[ignore = "needs the game, its plugins and meshes"]
fn hits_meet_the_same_materials() {
    const RAYS: usize = 12;
    let (first, step) = match env::var("F4_ALL_DEBRIS") {
        Ok(part) => (part.parse().unwrap(), 20),
        Err(_) => (0, 400),
    };
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let meshes = archive.entries().iter().filter(|entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif"));
    let mut game = game();
    let both = Both::get(&mut game);
    let materials = Materials::new(&both.ours);
    let mut originals = world::Originals::new(&game);
    let mut random = Random::new(9);
    let (mut same, mut other, mut elsewhere) = (0, 0, 0);
    let mut kinds = std::collections::BTreeSet::new();
    for entry in meshes.skip(first).step_by(step) {
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
        let files = mesh.blocks.iter().filter_map(|block| match block {
            Block::BhkPhysicsSystem(system) => Some(&*system.data),
            _ => None,
        });
        for file in files {
            let Ok(system) = collision::system(file) else { continue };
            let numbers = originals.add(file, &Transform::IDENTITY);
            let shapes = game.havok().load_collision(file).shapes();
            for ((body, number), shape) in system.bodies.iter().zip(numbers).zip(shapes) {
                let Some(shape) = shape else { continue };
                // Alone and where it was made, so that nothing else is in the way.
                let alone = Body { pose: Pose::default(), filter: Filter::default(), ..body.clone() };
                let mut ours = world::empty();
                let key = ours.add(&System { bodies: vec![alone], joints: Vec::new() }, &Transform::IDENTITY);
                let bounds = ours.bounds(ours.bodies(key)[0]).unwrap();
                let (middle, half) = ((bounds.min + bounds.max) * 0.5, (bounds.max - bounds.min) * 0.5);
                for _ in 0..RAYS {
                    let any = |random: &mut Random| Vec3::from_array([(); 3].map(|()| random.signed_unit()));
                    let way = any(&mut random).normalize_or(Vec3::X) * (half.length() + 1.0) * 2.0;
                    let target = middle + any(&mut random) * half;
                    let (from, to) = (target - way, target + way);
                    let scale = game.havok().scale();
                    let theirs = shape.cast_ray(from * scale, to * scale);
                    let ours = ours.ray(&Ray { from, to, sought: Sought::default() });
                    let (Some(theirs), Some(ours)) = (theirs, ours) else { continue };
                    if (theirs.position / scale).distance(ours.point) > 0.1 {
                        elsewhere += 1;
                        continue;
                    }
                    let theirs = both.id_of(material_at(&game, originals.address(), number, theirs.key));
                    let ours = materials.of_surface(ours.surface).map(|link| link.id);
                    kinds.extend(ours);
                    // At an edge, or where two surfaces are at the same place, either can be the first.
                    *if ours == theirs { &mut same } else { &mut other } += 1;
                }
            }
        }
    }
    println!("{same} the same, {other} others, {elsewhere} elsewhere, {} materials", kinds.len());
    assert!(same > 500 && kinds.len() > 10);
    assert!(other * 100 <= same && elsewhere * 50 <= same);
}

/// The material of walls of concrete.
pub const CONCRETE: &str = "Concrete";

/// A list of ours in the format of `nvdebris.txt`, which is not among the files for tests.
pub const LIST: &str = r"DT_STONE, debris\roundrock1.nif, 0.3, 0.5, 120, 40, 1, 20
DT_STONE, debris\flatrock1.nif, 0.3, 0.5, 120, 40, 1, 20
DT_STONE_CONCRETE, debris\flatrock1.nif, 0.3, 0.5, 120, 40, 1, 20
DT_STONE_CONCRETE, debris\lg_concrete_1.nif, 0.3, 0.3, 120, 40, 1, 20
DT_STONE_CONCRETE, debris\roundrock2.nif, 0.3, 0.2, 120, 40, 1, 20
DT_WOOD, debris\splinter1.nif, 0.3, 0.5, 100, 40, 1, 20
DT_WOOD, debris\woodplank1.nif, 0.3, 0.5, 100, 40, 1, 20
DT_METAL, debris\missing.nif, 0.3, 0.5, 100, 40, 1, 20
DT_METAL, debris\metaldebris01.nif, 0.3, 0.5, 100, 40, 1, 20
";

/// Debris that has read [`LIST`] and its models.
pub fn debris(both: &Both, name: &str) -> Debris {
    let mut files = Files::new(data::folder());
    files.add_archive("Fallout4 - Nvflex.ba2").unwrap();
    let list = env::temp_dir().join(format!("f4-{name}-{}.txt", std::process::id()));
    fs::write(&list, LIST).unwrap();
    let preferences = Preferences { is_on: true, ..Preferences::default() };
    let mut debris = Debris::new(preferences, list.clone(), Arc::new(files), Materials::new(&both.ours));
    debris.wait();
    // The result must not depend on the computer.
    debris.limit_time(f32::INFINITY);
    fs::remove_file(list).unwrap();
    debris
}

/// A block that never moves, of a material with this name.
pub fn block(world: &mut World, [low, high]: [Vec3; 2], material: &str) {
    let surface = f4_core::crc::crc32(0, material.bytes().map(|letter| letter.to_ascii_lowercase()));
    let body = Body {
        shape: Arc::new(Shape::block((high - low) * 0.5)),
        materials: vec![Material { surface, ..Material::default() }],
        pose: Pose { position: (low + high) * 0.5, rotation: Quat::IDENTITY },
        motion: Motion::Fixed,
        mass: Mass::default(),
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter { layer: 1, ..Filter::default() },
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    };
    world.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
}

/// The first set of impacts with effects of bullets on both concrete and metal.
pub fn of_bullets(both: &Both) -> Link<ImpactSet> {
    let forms = &both.ours;
    let has = |set: Link<ImpactSet>, material: &str, effect: &str| {
        let material = forms.material_types.iter().find(|form| form.data.name == material).unwrap();
        let impact = impact_on(forms, set, Link::new(material.id));
        let model = impact.and_then(|impact| forms.get(impact)?.data.model.path.as_deref());
        model.is_some_and(|path| path.to_ascii_lowercase().starts_with(effect))
    };
    let mut sets = forms.impact_sets.iter().map(|set| Link::new(set.id));
    let is_wanted = |set: &Link<ImpactSet>| {
        has(*set, CONCRETE, r"effects\impactballisticstone") && has(*set, "MetalSolid", r"effects\impactballisticmetal")
    };
    sets.find(is_wanted).unwrap()
}

#[test]
#[ignore = "needs the game, its plugins and meshes"]
fn bullets_make_debris_of_what_they_hit() {
    let mut game = game();
    let both = Both::get(&mut game);
    let impacts = of_bullets(both);
    drop(game);
    for (material, models) in [
        (CONCRETE, &["flatrock1", "lg_concrete_1", "roundrock2"][..]),
        ("Wood", &["splinter1", "woodplank1"]),
        ("MetalSolid", &["metaldebris01"]),
        ("Water", &[]),
    ] {
        let mut debris = debris(both, material);
        // The list names one that is not there.
        assert_eq!(debris.problems.len(), 1, "{:?}", debris.problems);
        let mut world = world::empty();
        block(&mut world, [Vec3::new(100.0, -500.0, 0.0), Vec3::new(120.0, 500.0, 400.0)], material);
        block(&mut world, [Vec3::new(-9e3, -9e3, -20.0), Vec3::new(9e3, 9e3, 0.0)], "Dirt");
        let (from, way) = (Vec3::new(0.0, 0.0, 100.0), Vec3::X);
        let bullet = Bullet { impacts, force: 8.0, mark: 10.0, way, thing: "", material: None };
        let hit = world.ray(&Ray { from, to: from + way * 300.0, sought: Sought::default() }).unwrap();
        for frame in 0..480 {
            if frame % 30 == 0 && frame < 120 {
                debris.hit(&bullet, &hit, (&world, &both.ours));
            }
            debris.go_on(Moment { seconds: 1.0 / 60.0, time_scale: 1.0, player: from }, &world);
            if frame == 90 {
                let count: usize = debris.instances().iter().map(|pieces| pieces.places.len()).sum();
                assert_eq!(count, if models.is_empty() { 0 } else { 32 }, "{material}");
            }
        }
        // Some may be too far away by now.
        let pieces = debris.instances();
        assert_eq!(pieces.is_empty(), models.is_empty(), "{material}");
        for pieces in &pieces {
            let name = pieces.model.trim_start_matches(r"debris\").trim_end_matches(".nif");
            assert!(models.contains(&name), "{name} of {material}");
            for place in &pieces.places {
                // They are on the floor, and none has got into the wall.
                let place = place.translation;
                assert!((-2.0..20.0).contains(&place.z) && !(102.0..118.0).contains(&place.x), "{name} at {place}");
            }
        }
    }
}
