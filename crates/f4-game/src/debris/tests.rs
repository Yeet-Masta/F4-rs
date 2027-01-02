//! Debris without the game's files: a wall, a floor, and a made-up piece that flies off.

use std::{path::PathBuf, sync::Arc};

use f4_core::maths::Transform;
use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Plugin, Slot},
};
use f4_gameplay::debris::{Debris as Engine, Kind, List, Model, Preferences};
use f4_physics::{
    Body, Filter, Layers, Motion, Pose, Ray, Shape, Sought, System, World,
    body::{Damping, Mass, TopSpeed},
    shape::Material,
};
use f4_platform::files::Files;
use glam::{Quat, Vec3};

use super::{Bullet, Debris, Loaded, Materials, Moment, State, obstruction};

const STONE: u32 = 0x801;
const WOOD: u32 = 0x802;
const ON_STONE: u32 = 0x811;
const ON_WOOD: u32 = 0x812;
const BULLETS: u32 = 0x821;
/// The checksum of `stone`, by another program.
const NUMBER_OF_STONE: u32 = 0xdf02_f237;

const ON: Preferences = Preferences {
    is_on: true,
    is_shown: true,
    quality: 2,
    low_distance: 2000.0,
    medium_distance: 3000.0,
    high_distance: 4000.0,
    low_balls: 6000,
    medium_balls: 16000,
    high_balls: 32768,
};

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

fn record(tag: &[u8; 4], id: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let numbers = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
    [tag, numbers.as_flattened(), &data].concat()
}

fn group(tag: &[u8; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let records = records.concat();
    let numbers = [records.len() as u32 + 24, u32::from_le_bytes(*tag), 0, 0, 0].map(u32::to_le_bytes);
    [b"GRUP", numbers.as_flattened(), &records].concat()
}

/// Bullets that only have an effect of bullets on stone.
fn forms() -> Forms {
    let pair = |from: u32, to: u32| field(b"PNAM", [from, to].map(u32::to_le_bytes).as_flattened());
    let data = [
        record(b"TES4", 0, &[]),
        group(
            b"MATT",
            &[
                record(b"MATT", STONE, &[field(b"MNAM", b"Stone\0")]),
                record(b"MATT", WOOD, &[field(b"MNAM", b"Wood\0")]),
            ],
        ),
        group(
            b"IPCT",
            &[
                record(b"IPCT", ON_STONE, &[field(b"MODL", b"Effects\\ImpactBallisticStone01.nif\0")]),
                record(b"IPCT", ON_WOOD, &[field(b"MODL", b"Effects\\ImpactBlade01.nif\0")]),
            ],
        ),
        group(b"IPDS", &[record(b"IPDS", BULLETS, &[pair(STONE, ON_STONE), pair(WOOD, ON_WOOD)])]),
    ];
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &data.concat(), None).unwrap();
    forms
}

/// A piece of four balls.
fn plate() -> Model {
    let points = [[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 5.0]].map(|[x, y]| Vec3::new(x, y, 0.0));
    Model { points: points.to_vec(), triangles: vec![[0, 1, 2], [0, 2, 3]] }
}

/// Debris that was read from a made-up list.
pub fn debris(forms: &Forms) -> Debris {
    let list = List::read("DT_STONE, a.nif, 1, 1, 100, 10, 1, 20");
    let mut engine = Engine::new(ON, list, |_| Some(plate()));
    // The result must not depend on the computer.
    engine.limit_time(f32::INFINITY);
    let loaded = Loaded { debris: engine, materials: Materials::new(forms), problems: Vec::new() };
    Debris { state: State::On(Box::new(loaded)), ..Debris::default() }
}

/// A wide floor whose top is at a height of 0, of a surface with this number.
fn floor(surface: u32) -> World {
    let half = Vec3::new(5000.0, 5000.0, 10.0);
    let body = Body {
        shape: Arc::new(Shape::block(half)),
        materials: vec![Material { surface, ..Material::default() }],
        pose: Pose { position: Vec3::Z * -half.z, rotation: Quat::IDENTITY },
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
    let mut world = World::new(Layers { collides: [u64::MAX; 64], triggers: 0 });
    world.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);
    world
}

fn go_on(debris: &mut Debris, world: &World, frames: u32) {
    for _ in 0..frames {
        debris.go_on(Moment { seconds: 1.0 / 60.0, time_scale: 1.0, player: Vec3::ZERO }, world);
    }
}

/// Shoots down at the floor.
fn shoot(debris: &mut Debris, world: &World, forms: &Forms, material: Option<u32>) {
    let (from, way) = (Vec3::Z * 100.0, Vec3::NEG_Z);
    let hit = world.ray(&Ray { from, to: -from, sought: Sought::default() }).unwrap();
    let impacts = Link::new(FormId(BULLETS));
    let material = material.map(|material| Link::new(FormId(material)));
    debris.hit(&Bullet { impacts, force: 5.0, mark: 0.0, way, thing: "", material }, &hit, (world, forms));
}

pub fn count(debris: &Debris) -> usize {
    debris.instances().iter().map(|instances| instances.places.len()).sum()
}

#[test]
fn what_flies_off_a_floor_comes_to_rest_on_it() {
    let (forms, world) = (forms(), floor(NUMBER_OF_STONE));
    let mut debris = debris(&forms);
    shoot(&mut debris, &world, &forms, None);
    go_on(&mut debris, &world, 1);
    assert_eq!(count(&debris), 5);
    assert_eq!(debris.instances()[0].model, "a.nif");
    // They begin 20 above it, up to 10 more or less.
    let heights = |debris: &Debris| -> Vec<f32> {
        debris.instances()[0].places.iter().map(|place| place.translation.z).collect()
    };
    assert!(heights(&debris).iter().all(|height| (9.0..=31.0).contains(height)), "{:?}", heights(&debris));
    go_on(&mut debris, &world, 600);
    assert!(heights(&debris).iter().all(|height| (-0.5..9.0).contains(height)), "{:?}", heights(&debris));
    debris.clear();
    assert_eq!(count(&debris), 0);
}

#[test]
fn only_effects_of_bullets_make_debris() {
    let forms = forms();
    for (surface, material, pieces) in [
        (NUMBER_OF_STONE, None, 5),
        // What was hit can be something else than its body, such as somebody who bleeds.
        (NUMBER_OF_STONE, Some(WOOD), 0),
        (0, Some(STONE), 5),
        // Nobody knows this surface.
        (0, None, 0),
    ] {
        let (mut debris, world) = (debris(&forms), floor(surface));
        shoot(&mut debris, &world, &forms, material);
        go_on(&mut debris, &world, 1);
        assert_eq!(count(&debris), pieces, "{surface:#x}, {material:?}");
    }
}

#[test]
fn materials_are_found_by_the_checksum_of_their_name() {
    let materials = Materials::new(&forms());
    assert_eq!(materials.of_surface(NUMBER_OF_STONE), Some(Link::new(FormId(STONE))));
    assert_eq!(materials.of_surface(NUMBER_OF_STONE + 1), None);
}

#[test]
fn without_a_list_there_is_no_debris_and_a_problem() {
    let (forms, world) = (forms(), floor(NUMBER_OF_STONE));
    let nowhere = PathBuf::from("no folder/nvdebris.txt");
    let files = || Arc::new(Files::new("no folder"));
    let mut debris = Debris::new(ON, nowhere.clone(), files(), Materials::new(&forms));
    debris.wait();
    assert_eq!(debris.problems.len(), 1);
    shoot(&mut debris, &world, &forms, None);
    go_on(&mut debris, &world, 1);
    assert_eq!(count(&debris), 0);

    // Off, nobody even looks for it.
    let mut off = Debris::new(Preferences { is_on: false, ..ON }, nowhere, files(), Materials::new(&forms));
    off.wait();
    assert!(off.problems.is_empty() && matches!(off.state, State::Off));
}

#[test]
fn blows_make_debris_too() {
    let (forms, world) = (forms(), floor(NUMBER_OF_STONE));
    let mut debris = debris(&forms);
    let hit =
        f4_gameplay::debris::Hit { kind: Kind::Stone, count: 2, mark: 0.0, place: Vec3::ZERO, direction: Vec3::Z };
    debris.blow(hit);
    go_on(&mut debris, &world, 1);
    assert_eq!(count(&debris), 2);
}

#[test]
fn what_is_in_the_way_is_at_a_part_of_it() {
    let world = floor(NUMBER_OF_STONE);
    let found = obstruction(&world, Vec3::Z * 10.0, Vec3::Z * -30.0).unwrap();
    assert!((found.fraction - 0.25).abs() < 1e-5 && found.normal.distance(Vec3::Z) < 1e-5, "{found:?}");
    assert_eq!(obstruction(&world, Vec3::Z * 30.0, Vec3::Z * 10.0), None);
}
