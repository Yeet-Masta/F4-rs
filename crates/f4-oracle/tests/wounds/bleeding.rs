//! Blood, with the impacts, materials and textures of the owner's plugins.

use std::cell::{Cell, RefCell};

use f4_core::{formulas::hits::ScreenBlood, random::Random};
use f4_forms::{Link, impact::ImpactSet, physics::MaterialType};
use f4_gameplay::{
    impact::{
        Contact,
        blow::{Arms, Attack, Attacker, Blow, Defender},
    },
    wounds::{
        Change,
        blood::{Bleeder, Blood, BloodRules, Shot, Spot, Strike, Surface, Surroundings, View},
        struck::{Thing, Touch},
    },
};
use f4_oracle::game::{Game, game};
use f4_scene::decals::facing;
use glam::{Mat3, Vec3};

use super::{
    falls::call,
    forms::Both,
    game_side::{Cast, Patch, at, cast, counted, object, place, prepare, prepare_with, write, zeros},
    stage::{Stage, chance, set_stage, vector},
};

/// What the stand-ins answer, and what the game did.
#[derive(Clone, Copy, Debug)]
struct Scene {
    attacker: usize,
    camera: Vec3,
    restraint: u32,
    is_visible: bool,
    is_in_picture: bool,
    flesh: usize,
    unarmed: usize,
    material: usize,
    spatter: usize,
    source: usize,
    projectile: usize,
    /// The parts near the place, by the number of the body that physics has found.
    parts: [Option<u8>; 3],
    parts_found: usize,
    asked_size: f32,
    surfaces: [Found; 3],
    surfaces_found: usize,
    /// The one that the game looks at.
    current: usize,
}

/// A surface that a ray has met.
#[derive(Clone, Copy, Debug)]
struct Found {
    part: f32,
    normal: Vec3,
    is_ground: bool,
    has_owner: bool,
    takes_decals: bool,
}

const NO_SURFACE: Found =
    Found { part: 0.0, normal: Vec3::ZERO, is_ground: false, has_owner: false, takes_decals: false };

const EMPTY: Scene = Scene {
    attacker: 0,
    camera: Vec3::ZERO,
    restraint: 0,
    is_visible: false,
    is_in_picture: false,
    flesh: 0,
    unarmed: 0,
    material: 0,
    spatter: 0,
    source: 0,
    projectile: 0,
    parts: [None; 3],
    parts_found: 0,
    asked_size: 0.0,
    surfaces: [NO_SURFACE; 3],
    surfaces_found: 0,
    current: 0,
};

/// What the game shows. Turns are compared as matrices.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    OnPicture(u32),
    OnBody { place: Vec3, normal: Vec3, size: [f32; 2], quarter: u8, textures: usize, parts: u32, by_player: bool },
    InAir { place: Vec3, direction: Vec3, model: usize, on: usize },
    OnSurface { place: Vec3, turn: Mat3, size: [f32; 3], quarter: u8, textures: usize },
}

thread_local! {
    static SCENE: Cell<Scene> = const { Cell::new(EMPTY) };
    static SHOWN: RefCell<Vec<Shown>> = const { RefCell::new(Vec::new()) };
    static WAY: Cell<[Vec3; 2]> = const { Cell::new([Vec3::ZERO; 2]) };
    static HURT: Cell<Option<f32>> = const { Cell::new(None) };
    static THING: Cell<Thing> = const { Cell::new(Thing {
        is_held: false, grenade: None, is_moved_by_telekinesis: false, mass: 0.0, speed: 0.0,
    }) };
    static TOUCHED: Cell<bool> = const { Cell::new(false) };
    static STAIN: Cell<Option<f32>> = const { Cell::new(None) };
}

fn show(shown: Shown) {
    SHOWN.with_borrow_mut(|all| all.push(shown));
}

fn change(action: impl FnOnce(&mut Scene)) {
    let mut scene = SCENE.get();
    action(&mut scene);
    SCENE.set(scene);
}

/// Reads a vector of the game.
///
/// # Safety
///
/// There has to be one.
unsafe fn vector_at(address: usize) -> Vec3 {
    // SAFETY: as the caller says.
    Vec3::from_array(unsafe { at(address) })
}

/// The turn of a decal. The game has the way from the world to the picture, so its rows are the axes of the picture.
///
/// # Safety
///
/// As for [`vector_at`].
unsafe fn turn_at(address: usize) -> Mat3 {
    // SAFETY: as the caller says.
    let rows: [[f32; 4]; 3] = unsafe { at(address) };
    let [x, y, z] = rows.map(|row| Vec3::from_slice(&row));
    Mat3::from_cols(x, y, z)
}

/// Numbers that stand for models of things that physics has met.
const MODELS: usize = 0x1000;
/// The list of bodies in the world of physics, and the size of each.
const BODY_SIZE: usize = 0x90;

crate::stand_ins! { bleeding:
    0x1_4002_3870 attacker(_handle: usize, to: &mut usize) -> bool { *to = SCENE.get().attacker; *to != 0 }
    0x1_401e_4d30 on_picture(count: u32, _: f32, _: u32) { show(Shown::OnPicture(count)); }
    0x1_40d3_c6b0 camera() -> usize {
        thread_local!(static CAMERA: usize = zeros(0x200));
        CAMERA.with(|camera| {
            // SAFETY: a node has its place there.
            unsafe { write(camera + 0xa0, SCENE.get().camera.to_array()) };
            *camera
        })
    }
    0x1_40da_ecd0 restraint(_actor: usize, _: f32) -> u32 { (SCENE.get().restraint - 1) << 2 }
    0x1_401c_f680 is_in_picture(_place: usize, _camera: usize, _: f32) -> bool { SCENE.get().is_in_picture }
    0x1_409c_cdd0 is_in_armor(_actor: usize, _kind: usize) -> bool { false }
    0x1_40d7_16f0 flesh(_actor: usize, _kind: u32) -> usize { SCENE.get().flesh }
    0x1_40df_fd80 unarmed(_actor: usize, to: &mut [usize; 2]) -> usize {
        *to = [SCENE.get().unarmed, 0];
        to.as_ptr().addr()
    }
    0x1_404b_3580 material(_number: u32) -> usize { SCENE.get().material }
    0x1_41da_5830 layers(_: u32, _: bool) -> u64 { 0 }
    0x1_41da_5b30 near(_world: usize, _place: usize, size: f32, collector: usize, _: u64) {
        change(|scene| scene.asked_size = size);
        collect(collector, SCENE.get().parts_found);
    }
    0x1_414b_2500 begin_reading(_check: usize) {}
    0x1_414b_2640 end_reading(_check: usize) {}
    0x1_4063_be50 closest(model: usize, _sphere: usize, _: bool) -> usize { model }
    0x1_40d9_cab0 limb(_actor: usize, model: usize) -> i32 {
        SCENE.get().parts[model - MODELS].map_or(-1, i32::from)
    }
    0x1_4040_8580 owner(model: usize) -> usize {
        if let Some(hit) = (0..3).find(|hit| met(*hit) == model) {
            return if SCENE.get().surfaces[hit].has_owner { cast().other } else { 0 };
        }
        // The last thing near the place is somebody else.
        if model - MODELS == 2 { cast().other } else { cast().actor }
    }
    0x1_403b_b610 on_body(_cell: usize, data: usize, by_player: bool) {
        // SAFETY: the places of `DECAL_CREATION_DATA`.
        unsafe {
            show(Shown::OnBody {
                place: vector_at(data + 0x30),
                normal: vector_at(data + 0x40),
                size: at(data + 0x8c),
                quarter: at(data + 0xcc),
                textures: at(data + 0x78),
                parts: at(data + 0xc8),
                by_player,
            });
        }
    }
    0x1_4000_ac90 source(_handle: usize, to: &mut usize) -> bool { *to = SCENE.get().source; *to != 0 }
    0x1_40fc_e8f0 touch(_projectile: usize, _whom: usize) -> usize { SCENE.get().projectile }
    0x1_4073_4560 in_air(
        _cell: usize, _: f32, model: usize, direction: usize, place: usize, _: f32, _: u32, on: usize
    ) -> usize {
        // SAFETY: the game gives both.
        let [direction, place] = [direction, place].map(|it| unsafe { vector_at(it) });
        show(Shown::InAir { place, direction, model, on });
        0
    }
    0x1_40d6_fdc0 parts(_actor: usize) -> usize { 1 }
    0x1_4055_f600 part(_parts: usize, _kind: u32) -> usize { 1 }
    0x1_4060_3d20 spatter(_race: usize, _part: usize) -> usize { SCENE.get().spatter }
    0x1_41d7_0640 pick(_world: usize, ray: usize) -> bool {
        // SAFETY: a `bhkPickData` has its start, its way with a fourth number, and what collects the hits there.
        unsafe {
            let scale: f32 = at(0x1_45ac_701c);
            let way: [f32; 4] = at(ray + 0x30);
            WAY.set([vector_at(ray + 0x20), Vec3::from_slice(&way) * way[3]].map(|it| it / scale));
            let list = collect(at(ray + 0xd0), SCENE.get().surfaces_found);
            for (hit, surface) in SCENE.get().surfaces.iter().enumerate().take(SCENE.get().surfaces_found) {
                write(list + hit * 0x60 + 0x10, surface.normal.to_array());
                write(list + hit * 0x60 + 0x40, hit as u32);
                write(list + hit * 0x60 + 0x4c, if surface.is_ground { 1u32 << 16 } else { 4 << 16 });
            }
        }
        true
    }
    0x1_41d7_3040 how_far(_ray: usize, hit: usize) -> f32 {
        // SAFETY: the list that `pick` has made.
        let hit = unsafe { at::<u32>(hit + 0x40) } as usize;
        change(|scene| scene.current = hit);
        SCENE.get().surfaces[hit].part
    }
    0x1_41d8_c5f0 model_of(_world: usize, hit: u32) -> usize { met(hit as usize) }
    0x1_41d7_f370 body(_model: usize) -> usize { 0 }
    0x1_4018_2510 takes_decals(_thing: usize) -> bool {
        let scene = SCENE.get();
        scene.surfaces[scene.current].takes_decals
    }
    0x1_400f_8c40 cell_at(_world: usize, _place: usize) -> usize { cast().cell }
    0x1_4018_0860 on_surface(_manager: usize, data: usize, _: bool, _: usize) {
        // SAFETY: as above.
        unsafe {
            show(Shown::OnSurface {
                place: vector_at(data + 0x30),
                turn: turn_at(data),
                size: at(data + 0x8c),
                quarter: at(data + 0xcc),
                textures: at(data + 0x78),
            });
        }
    }
}

/// Lets a collector of the game have this many hits, and returns where they are.
fn collect(collector: usize, count: usize) -> usize {
    let list = zeros(count.max(1) * 0x60);
    // SAFETY: the collector has its list there, and nobody frees a list with this.
    unsafe {
        for hit in 0..count {
            write(list + hit * 0x60 + 0x40, hit as u32);
        }
        write(collector + 0x20, list);
        write(collector + 0x28, count as u32);
        write(collector + 0x2c, 0x8000_0000u32);
    }
    list
}

/// A model that a ray has met. It is no real one, as nobody but the stand-ins looks at it, but for what kind it is.
fn met(hit: usize) -> usize {
    thread_local!(static THINGS: [usize; 3] = std::array::from_fn(|_| object(0x200, &[(0x50, no_node as _)])));
    THINGS.with(|things| things[hit])
}

extern "win64" fn no_node(_: usize) -> usize {
    0
}

/// The world around somebody, for our side.
struct Around;

impl Surroundings for Around {
    fn parts_near(&self, _: Vec3, radius: f32) -> Option<u32> {
        let scene = SCENE.get();
        assert_eq!(radius, scene.asked_size, "{scene:?}");
        // The last thing is somebody else.
        let own = scene.parts.iter().take(scene.parts_found.min(2)).flatten();
        (scene.parts_found > 0).then(|| own.fold(0, |all, kind| all | 1 << kind))
    }

    fn surface(&self, from: Vec3, way: Vec3) -> Option<Surface> {
        let scene = SCENE.get();
        let [their_from, their_way] = WAY.get();
        // Places go to meters and back.
        assert!(their_from.abs_diff_eq(from, 0.01) && their_way.abs_diff_eq(way, 0.01), "{their_way} {way}");
        let takes = |found: &&Found| found.is_ground || found.has_owner && found.takes_decals;
        let found = scene.surfaces.iter().take(scene.surfaces_found).find(takes)?;
        Some(Surface { place: from + way * found.part, normal: found.normal })
    }
}

/// A weapon of the game with these impacts.
fn weapon(both: &Both, arms: &Arms) -> usize {
    let address = zeros(0x400);
    // SAFETY: the places of a `TESObjectWEAP`.
    unsafe {
        write(address + 0x1a, 0x2bu8);
        write(address + 0x2cf, if arms.needs_ammo { 9u8 } else { 4 });
        write(address + 0x1f0, both.their(arms.impacts));
        write(address + 0x138 + 8, both.their(arms.bash_impacts));
    }
    address
}

fn one_of<'a, T>(random: &mut Random, all: &'a [T]) -> Option<&'a T> {
    all.get(random.below(all.len() as u32 + 3) as usize)
}

/// One hit, for our side.
struct Case {
    shot: Shot,
    view: View,
    bleeder: Bleeder,
    usual: Option<Link<ImpactSet>>,
}

/// The owner's sets and materials, of which a hit has some.
struct Choice {
    sets: Vec<Link<ImpactSet>>,
    materials: Vec<Link<MaterialType>>,
}

impl Choice {
    fn arms(&self, random: &mut Random) -> Arms {
        Arms {
            impacts: one_of(random, &self.sets).copied(),
            bash_impacts: one_of(random, &self.sets).copied(),
            block_material: None,
            needs_ammo: chance(random, 3),
        }
    }

    /// Somebody is hit by `attacker`, who is at that address.
    fn hit(&self, cast: &Cast, mine: &Stage, attacker: usize, random: &mut Random) -> Case {
        const DRY: [u32; 2] = [1 << 13, 1 << 14];
        let (held, fists) = (self.arms(random), self.arms(random));
        let projectile = chance(random, 2).then(|| Contact {
            path: Vec3::ZERO,
            normal: vector(random, 1.0),
            is_from_behind: chance(random, 2),
        });
        let shot = Shot {
            place: vector(random, 900.0),
            normal: if chance(random, 30) { Vec3::ZERO } else { vector(random, 1.0) },
            path: vector(random, 20.0),
            damage: random.between(0.0, 90.0),
            hits_player: mine.body.is_player,
            is_by_player: (attacker != 0).then_some((attacker == cast.actor) == mine.body.is_player),
            blow: Blow {
                attacker: Attacker {
                    weapon: chance(random, 2).then_some(held),
                    fists: (attacker != 0).then_some(fists),
                    ..Attacker::default()
                },
                defender: Defender { limb: one_of(random, &self.materials).copied(), ..Defender::default() },
                attack: Attack::Ordinary,
                block: None,
                has_ammo: chance(random, 2),
            },
            material: one_of(random, &self.materials).copied(),
            projectile,
            spatter: one_of(random, &self.sets).copied(),
        };
        let view = View {
            camera: shot.place + vector(random, 900.0),
            is_busy: chance(random, 2),
            restraint: 1 + random.below(4) as u8,
            is_body_visible: chance(random, 2),
            is_in_picture: chance(random, 2),
            fights: random.below(9),
        };
        let bleeder = Bleeder {
            race_flags: if chance(random, 8) { DRY[0] | DRY[1] } else { DRY[random.below(2) as usize] },
            is_child: chance(random, 20),
            is_bloodless: chance(random, 20),
            change: mine.wounds.change,
        };
        // The game always has one, and ends without it.
        let usual = Some(self.sets[random.below(self.sets.len() as u32) as usize]);
        Case { shot, view, bleeder, usual }
    }
}

/// What is around the hit.
fn random_scene(both: &Both, case: &Case, attacker: usize, random: &mut Random) -> Scene {
    let Case { shot, view, .. } = case;
    let surface = |random: &mut Random| Found {
        part: random.unit(),
        normal: vector(random, 1.0).normalize(),
        is_ground: chance(random, 3),
        has_owner: chance(random, 2),
        takes_decals: chance(random, 2),
    };
    let fists = shot.blow.attacker.fists.unwrap_or_default();
    Scene {
        attacker,
        camera: view.camera,
        restraint: view.restraint.into(),
        is_visible: view.is_body_visible,
        is_in_picture: view.is_in_picture,
        flesh: both.their(shot.blow.defender.limb),
        unarmed: weapon(both, &fists),
        material: both.their(shot.material),
        spatter: both.their(shot.spatter),
        source: if shot.projectile.is_some() { object(0x100, &[(0x5b0, itself as _)]) } else { 0 },
        projectile: zeros(0x60),
        parts: std::array::from_fn(|_| (!chance(random, 4)).then(|| random.below(26) as u8)),
        parts_found: random.below(4) as usize,
        surfaces: std::array::from_fn(|_| surface(random)),
        surfaces_found: random.below(4) as usize,
        ..EMPTY
    }
}

/// Writes the hit as the game has it, and what is around it. Returns where its `HitData` is.
fn write_hit(both: &Both, case: &Case, game: &Game, cast: &Cast) -> usize {
    let Case { shot, view, bleeder, usual } = case;
    let Scene { source, projectile, .. } = SCENE.get();
    let (hit, base, body, fights) = (zeros(0xe0), zeros(0x100), zeros(0x20), zeros(0x100));
    // SAFETY: the places of the original's fields, and numbers of the game.
    unsafe {
        write(body + 0x10, cast.bones[4]);
        if let Some(contact) = shot.projectile {
            write(projectile + 0xc, contact.normal.to_array());
            write(projectile + 0x28, body);
            write(projectile + 0x5b, contact.is_from_behind);
            write(source + place::COUNT, 1_000_000u32);
        }

        write(hit, shot.place.to_array());
        write(hit + 0x10, shot.normal.to_array());
        write(hit + 0x20, shot.path.to_array());
        write(hit + 0x58, shot.blow.attacker.weapon.map_or(0, |arms| weapon(both, &arms)));
        write(hit + 0x80, usize::from(shot.blow.has_ammo));
        write(hit + 0x90, shot.damage);
        write(hit + 0xcc, u32::from(shot.material.is_some()));
        write(hit + 0xd0, 3u32);

        write(cast.race + 0x1a0, bleeder.race_flags);
        write(base + 0x70, u32::from(bleeder.is_bloodless) << 16);
        write(cast.actor + 0xe0, base);
        IS_CHILD.set(bleeder.is_child);
        *game.global::<u32>(0x1_45aa_4258) = u32::from(view.is_busy);
        write(fights + 0x54, view.fights);
        *game.global::<usize>(0x1_459d_9dc8) = fights;
        *game.global::<usize>(0x1_459d_9a50) = both.their(*usual);
    }
    hit
}

/// Somebody is hit in both.
fn random_case(both: &Both, choice: &Choice, game: &Game, cast: &Cast, random: &mut Random) -> (Case, usize) {
    let mut mine = Stage::random(random);
    mine.body.has_model = true;
    mine.wounds.change = if chance(random, 20) { Change::Melting } else { Change::None };
    cast.set(game, &mine);
    set_stage(mine.clone());
    let attacker = match random.below(3) {
        0 => 0,
        1 if mine.body.is_player => cast.actor,
        _ => cast.other,
    };
    let case = choice.hit(cast, &mine, attacker, random);
    SCENE.set(random_scene(both, &case, attacker, random));
    let hit = write_hit(both, &case, game, cast);
    (case, hit)
}

thread_local!(static IS_CHILD: Cell<bool> = const { Cell::new(false) });

extern "win64" fn itself(this: usize) -> usize {
    this
}

extern "win64" fn is_child(_: usize) -> bool {
    IS_CHILD.get()
}

extern "win64" fn is_visible(_: usize) -> bool {
    SCENE.get().is_visible
}

/// What ours is in the terms of the game.
fn shown(both: &Both, blood: &Blood) -> Shown {
    let look = |spot: &Spot| {
        let impact = &both.ours.get(spot.impact).expect("an impact").data;
        (spot.quarter.unwrap_or(0xff), both.their(impact.textures))
    };
    match *blood {
        Blood::OnPicture { count } => Shown::OnPicture(count),
        Blood::OnBody { ref spot, parts, is_by_player } => {
            let (quarter, textures) = look(spot);
            Shown::OnBody {
                place: spot.place,
                normal: spot.normal,
                size: [spot.size; 2],
                quarter,
                textures,
                // The game counts parts from 1, as 0 is for what belongs to none.
                parts: parts << 1,
                by_player: is_by_player,
            }
        }
        Blood::InAir { impact, place, direction } => {
            /// Where an impact has its model.
            const MODEL: usize = 0x20;
            let model = both.their(Some(impact)) + MODEL;
            // SAFETY: the signature of `TESModel::GetModel`, which is in the table of each.
            let path = unsafe {
                let get: usize = at(at::<usize>(model) + 0x38);
                std::mem::transmute::<usize, unsafe extern "win64" fn(usize) -> usize>(get)(model)
            };
            let on = if SCENE.get().source == 0 { 0 } else { cast().bones[4] };
            Shown::InAir { place, direction, model: path, on }
        }
        Blood::OnSurface { ref spot, turn, depth } => {
            let (quarter, textures) = look(spot);
            let turn = facing(-spot.normal) * Mat3::from_rotation_z(-turn);
            Shown::OnSurface { place: spot.place, turn, size: [spot.size, spot.size, depth], quarter, textures }
        }
    }
}

/// Whether both are the same but for the last bits of directions, as the game divides in another way.
fn same(theirs: &Shown, ours: &Shown) -> bool {
    let near = |one: Vec3, other: Vec3| one.abs_diff_eq(other, 1e-5);
    match (*theirs, *ours) {
        (
            Shown::OnBody { normal: a, .. },
            Shown::OnBody { place, normal, size, quarter, textures, parts, by_player },
        ) => {
            near(a, normal) && *theirs == Shown::OnBody { place, normal: a, size, quarter, textures, parts, by_player }
        }
        (Shown::InAir { direction: a, .. }, Shown::InAir { place, direction, model, on }) => {
            near(a, direction) && *theirs == Shown::InAir { place, direction: a, model, on }
        }
        (Shown::OnSurface { place: a, turn: b, .. }, Shown::OnSurface { place, turn, size, quarter, textures }) => {
            place.abs_diff_eq(a, 2e-3)
                && turn.abs_diff_eq(b, 1e-3)
                && *theirs == Shown::OnSurface { place: a, turn: b, size, quarter, textures }
        }
        _ => theirs == ours,
    }
}

/// Lets the actor have what this asks for.
fn ready(cast: &Cast) {
    // SAFETY: the actor has a table of its own. The world of physics has a list of bodies, whose kind is that of
    // ragdolls, and which belong to models by numbers.
    unsafe {
        let table: usize = at(cast.actor);
        write(table + 0x3f0, is_child as *const std::ffi::c_void);
        write(table + 0x470, is_visible as *const std::ffi::c_void);
        let world = call_world();
        let (inner, bodies) = (zeros(0x800), zeros(BODY_SIZE * 3));
        for body in 0..3 {
            let holder = zeros(0x20);
            write(holder + 0x10, MODELS + body);
            write(bodies + body * BODY_SIZE + 0x44, 30u32);
            write(bodies + body * BODY_SIZE + 0x88, holder);
        }
        write(inner + 0x20, bodies);
        write(world + 0x60, inner);
    }
}

/// The world of physics that the stand-in gives for each cell.
fn call_world() -> usize {
    // SAFETY: the stand-in is there by now, and takes a cell that it does not look at.
    unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize) -> usize>(0x1_403b_49a0)(0) }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_blood_flows() {
    let mut game = game();
    let both = Both::get(&mut game);
    // Names are those of the forms.
    let (cast, _patch) = prepare_with(&mut game, &[0x1_41b4_1fe0]);
    let _more = Patch::new(&mut game, &bleeding());
    ready(&cast);
    let choice = Choice {
        sets: both.ours.impact_sets.iter().map(|form| Link::new(form.id)).collect(),
        materials: both.ours.material_types.iter().map(|form| Link::new(form.id)).collect(),
    };
    let mut random = Random::new(120);
    let mut counts = [0; 6];
    for number in 0..40_000u32 {
        let seed = if number % 2 == 0 { 0 } else { number };
        let on_picture: ScreenBlood = game.settings(seed);
        let rules = BloodRules { is_off: chance(&mut random, 50), ..game.settings(seed) };
        // SAFETY: the setting `bDisableAllGore`.
        unsafe { *game.global::<u8>(0x1_4379_28c8) = u8::from(rules.is_off) };
        let (Case { shot, view, bleeder, usual }, hit) = random_case(both, &choice, &game, &cast, &mut random);
        let seed = random.number();
        let mut dice = game.random(seed);
        SHOWN.take();
        call!(game, 0x1_40da_4a00, fn(usize, f32, usize), cast.actor, 1.0, hit);
        let bleeds = bleeder.bleeds(&rules);
        assert_eq!(call!(game, 0x1_40d7_1540, fn(usize) -> bool, cast.actor), bleeds, "{bleeder:?}");
        let ours = if bleeds {
            shot.bleed(&both.ours, usual, (&rules, &on_picture), &view, &Around, &mut dice)
        } else {
            counts[5] += 1;
            Vec::new()
        };
        let theirs = SHOWN.take();
        let mine: Vec<_> = ours.iter().map(|blood| shown(both, blood)).collect();
        let about = || format!("case {number}: {shot:#?} {view:?} {:#?}", SCENE.get());
        let is_same = theirs.len() == mine.len() && theirs.iter().zip(&mine).all(|(a, b)| same(a, b));
        assert!(is_same, "the game: {theirs:?}\nours: {mine:?}\n{}", about());
        if bleeds {
            // As many dice were thrown.
            // SAFETY: the signature of `BSRandom::UnsignedInt`.
            let next = unsafe { game.function::<unsafe extern "win64" fn(u32) -> u32>(0x1_41b1_2c80)(1 << 20) };
            assert_eq!(dice.below(1 << 20), next, "{}", about());
        }
        for blood in &ours {
            counts[match blood {
                Blood::OnPicture { .. } => 0,
                Blood::OnBody { .. } => 1,
                Blood::InAir { .. } => 2,
                Blood::OnSurface { .. } => 3,
            }] += 1;
        }
        counts[4] += usize::from(bleeds && ours.is_empty());
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
}

crate::stand_ins! { things:
    0x1_4000_ac90 grabbed(_handle: usize, to: &mut usize) -> bool {
        *to = if THING.get().is_held { REFERENCE.get() } else { 0 };
        *to != 0
    }
    0x1_4040_8580 reference(_model: usize) -> usize { REFERENCE.get() }
    0x1_40fb_94a0 report(_grenade: usize, _whom: usize, _place: usize, _normal: usize) { TOUCHED.set(true); }
    0x1_4063_c4c0 is_thrown(_body: usize) -> bool { false }
    0x1_4063_c0b0 is_telekinesis(_body: usize) -> bool { THING.get().is_moved_by_telekinesis }
    0x1_41d8_03e0 mass(_body: usize) -> f32 { THING.get().mass }
    0x1_4063_bd50 impact_damage(mass: f32, speed: f32) -> f32 {
        assert_eq!(mass, THING.get().mass);
        HURT.set(Some(speed));
        mass * speed
    }
    0x1_40fb_de20 make_hit(hit: usize) -> usize { hit }
    0x1_40fb_def0 free_hit(_hit: usize) {}
    0x1_40fb_f0e0 set_hit(hit: usize, _what: usize, _whom: usize, damage: f32, _touch: usize) {
        // SAFETY: a hit has what it takes from the health there.
        unsafe { write(hit + 0x90, damage) };
    }
    0x1_40e0_06c0 hit_me(_whom: usize, hit: usize) {
        // SAFETY: as above.
        STAIN.set(Some(unsafe { at(hit + 0x90) }));
    }

    0x1_40df_fd00 weapon_of(_actor: usize, to: &mut [usize; 2], _: u32) -> usize { *to = [1, 0]; to.as_ptr().addr() }
    0x1_40e7_0ef0 weapon_bone(_process: usize, _actor: usize, _worn: usize, _: u32) -> usize { cast().bones[18] }
    0x1_4073_8ec0 blood_of(_weapon: usize) -> usize { 1 }
    0x1_4073_9330 add_blood(_blood: usize, much: f32) { STAIN.set(Some(much)); STAINS.set(STAINS.get() + 1); }
    0x1_400a_cad0 take_worn(_to: usize, _from: usize) -> usize { 0 }
}

thread_local! {
    static REFERENCE: Cell<usize> = const { Cell::new(0) };
    static STAINS: Cell<u32> = const { Cell::new(0) };
}

extern "win64" fn as_grenade(this: usize) -> usize {
    if THING.get().grenade.is_some() { this } else { 0 }
}

extern "win64" fn still_reports(_: usize) -> bool {
    THING.get().grenade == Some(true)
}

extern "win64" fn worn(_: usize, _: bool) -> *const usize {
    thread_local!(static WORN: usize = counted(0x40));
    WORN.with(std::ptr::from_ref)
}

#[test]
#[ignore = "needs the game's executable"]
fn things_hurt_the_same() {
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &things());
    let mut random = Random::new(121);
    let reference = object(0x200, &[(0x5b0, as_grenade as _), (0x638, still_reports as _)]);
    REFERENCE.set(reference);
    let (body, touch) = (zeros(0x20), zeros(0x50));
    let touch = touch.next_multiple_of(16);
    let mut counts = [0; 3];
    for case in 0..10_000 {
        let mine = Stage::random(&mut random);
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let way = vector(&mut random, 9.0);
        let thing = Thing {
            is_held: chance(&mut random, 5),
            grenade: chance(&mut random, 3).then(|| chance(&mut random, 2)),
            is_moved_by_telekinesis: chance(&mut random, 3),
            mass: if chance(&mut random, 9) { 0.0 } else { random.between(0.0, 30.0) },
            speed: way.length(),
        };
        THING.set(thing);
        TOUCHED.set(false);
        STAIN.set(None);
        HURT.set(None);
        // SAFETY: the places of a `DamageImpactData` and of a reference.
        unsafe {
            write(reference + place::COUNT, 1_000_000u32);
            write(body + 0x10, 1usize);
            write(touch + 0x20, way.to_array());
            write(touch + 0x30, body);
        }
        let visitor = [cast.actor];
        call!(game, 0x1_40de_65a0, fn(*const [usize; 1], usize, usize) -> u32, &raw const visitor, 0, touch);
        let ours = thing.touch(mine.body.is_player, |mass, speed| mass * speed);
        let about = format!("case {case}: {thing:?} {}", mine.body.is_player);
        assert_eq!(TOUCHED.get(), ours == Touch::Grenade, "{about}");
        match ours {
            Touch::Hit(damage) if damage > 0.0 => {
                let theirs = STAIN.get().unwrap_or_else(|| panic!("{about}"));
                assert!((theirs - damage).abs() < damage * 1e-6, "{theirs} {damage} {about}");
            }
            _ => assert_eq!(STAIN.get(), None, "{about}"),
        }
        counts[match ours {
            Touch::None => 0,
            Touch::Grenade => 1,
            Touch::Hit(_) => 2,
        }] += 1;
    }
    assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn weapons_get_the_same_blood() {
    const BASH: u32 = 1 << 15;
    const MELEE: u32 = 1 << 18;
    const NO_WEAPON_BLOOD: u32 = 1 << 25;
    let mut game = game();
    let (cast, _patch) = prepare(&mut game);
    let _more = Patch::new(&mut game, &things());
    // SAFETY: both have tables of their own.
    unsafe {
        write(at::<usize>(cast.player) + 0x508, worn as *const std::ffi::c_void);
        write(at::<usize>(cast.player) + 0x510, worn as *const std::ffi::c_void);
        write(at::<usize>(cast.actor) + 0x510, worn as *const std::ffi::c_void);
        write(at::<usize>(cast.actor) + 0x508, worn as *const std::ffi::c_void);
        write(cast.other + place::RACE, cast.race);
    }
    let mut random = Random::new(122);
    let mut stained = 0;
    for case in 0..10_000u32 {
        let mut mine = Stage::random(&mut random);
        mine.body.thinks = true;
        cast.set(&game, &mine);
        set_stage(mine.clone());
        let rules: BloodRules = game.settings(if case % 3 == 0 { 0 } else { case });
        let strike = Strike {
            damage: random.between(0.0, 6.0),
            is_melee: !chance(&mut random, 4),
            is_bash: chance(&mut random, 4),
            race_flags: if chance(&mut random, 4) { NO_WEAPON_BLOOD } else { 0 },
        };
        let mut hit = [0u32; 0x38];
        hit[0xc4 / 4] = if strike.is_bash { BASH } else { 0 } | if strike.is_melee { MELEE } else { 0 };
        // SAFETY: a race has its flags there.
        unsafe { write(cast.race + 0x1a0, strike.race_flags) };
        STAIN.set(None);
        STAINS.set(0);
        let mut dice = game.random(case);
        call!(
            game,
            0x1_40da_5e20,
            fn(usize, f32, *const u32, usize),
            cast.actor,
            strike.damage,
            hit.as_ptr(),
            cast.other
        );
        let ours = strike.stain(&rules, &mut dice);
        assert_eq!(STAIN.get(), ours, "{strike:?} {rules:?}");
        // The player has the weapon in two models.
        let models = if mine.body.is_player { 2 } else { 1 };
        assert_eq!(STAINS.get(), ours.map_or(0, |_| models));
        stained += usize::from(ours.is_some());
    }
    assert!(stained > 500, "{stained}");
}
