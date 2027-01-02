//! Shots begin and go where they do in the game.

use std::{
    cell::Cell,
    f32::consts::{PI, TAU},
};

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    random::Random,
};
use f4_gameplay::armed::muzzle::{Goal, Node, PlayersAim, Start, from_bone, start, start_of_thing};
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec2, Vec3};

use super::{
    forms::loaded,
    scene::{self, Person, at, chance},
    stage::{Object, offset, replaced},
};

/// What the stand-ins answer about a shot.
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    muzzle: usize,
    bone: usize,
    outer_muzzle: usize,
    camera: usize,
    camera_place: [f32; 3],
    turns_freely: bool,
    is_seen_from_behind: bool,
    raised: Option<[f32; 3]>,
    fights: bool,
    flees: bool,
    enemy: Option<[f32; 3]>,
    target: Option<[f32; 3]>,
    aim: [f32; 2],
}

thread_local! {
    static KNOWN: Cell<Known> = const { Cell::new(Known {
        muzzle: 0, bone: 0, outer_muzzle: 0, camera: 0, camera_place: [0.0; 3], turns_freely: false,
        is_seen_from_behind: false, raised: None, fights: false, flees: false, enemy: None, target: None, aim: [0.0; 2],
    }) };
    /// A place that the game gets by its address.
    static PLACE: Cell<[f32; 3]> = const { Cell::new([0.0; 3]) };
}

macro_rules! answers {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        const ANSWERS: &[(usize, *const std::ffi::c_void)] = &[$(($address, $name as *const _)),*];
    };
}

fn counted(size: usize) -> usize {
    let object = scene::leaked(size);
    // SAFETY: the object is never freed, and counts who holds on to it in one of these two places.
    unsafe {
        ((object + 8) as *mut u32).write(1_000_000);
        ((object + 0x28) as *mut u32).write(0x200);
    }
    object
}

fn write_place(to: &mut [f32; 3], place: Option<[f32; 3]>) -> bool {
    if let Some(place) = place {
        *to = place;
    }
    place.is_some()
}

answers! {
    0x1_40d9_79b0 fire_node(_actor: usize, _index: u32) -> usize { KNOWN.get().muzzle }
    0x1_40e7_0ef0 weapon_bone(_process: usize, _actor: usize, _body: usize, _index: u32) -> usize { KNOWN.get().bone }
    0x1_4034_cf40 node_of_weapon(_weapon: usize, _model: usize, _bone: usize, _: bool) -> usize {
        KNOWN.get().outer_muzzle
    }
    0x1_4124_9d70 camera_place(_camera: usize, to: &mut [f32; 3], _: bool) { *to = KNOWN.get().camera_place; }
    0x1_4124_a670 turns_freely(_camera: usize) -> bool { KNOWN.get().turns_freely }
    0x1_4082_e7c0 camera_node(_camera: usize, to: &mut usize) -> bool {
        *to = KNOWN.get().camera;
        true
    }
    0x1_40e0_44d0 raised(_actor: usize, _index: u32, to: &mut [f32; 3]) -> bool {
        write_place(to, KNOWN.get().raised)
    }
    0x1_40df_f2b0 fights(_actor: usize) -> bool { KNOWN.get().fights }
    0x1_40d9_7220 flees(_actor: usize) -> bool { KNOWN.get().flees }
    0x1_408a_0240 enemy(_fight: usize, _weapon: u32, to: &mut [f32; 3]) -> bool { write_place(to, KNOWN.get().enemy) }
    0x1_40e2_a230 target(_process: usize, to: &mut u32) -> *const u32 { to }
    0x1_4000_ac90 resolve(_handle: usize, to: &mut usize) -> bool {
        static TARGET: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| counted(0x100));
        // The game lets go of it each time.
        // SAFETY: as in `counted`.
        unsafe { ((*TARGET + 0x28) as *mut u32).write(0x200) };
        *to = if KNOWN.get().target.is_some() { *TARGET } else { 0 };
        *to != 0
    }
    0x1_410a_f210 lead(
        to: &mut [f32; 3], _from: usize, _target: usize, _speed: f32, _gravity: f32, _: u32, _: bool
    ) -> usize {
        *to = KNOWN.get().target.unwrap_or_default();
        std::ptr::from_mut(to) as usize
    }
    0x1_410a_ed90 middle(to: &mut [f32; 3], _target: usize, _: u32) -> usize {
        *to = KNOWN.get().target.unwrap_or_default();
        std::ptr::from_mut(to) as usize
    }
    0x1_40db_6ec0 aim_heading(_actor: usize) -> f32 { KNOWN.get().aim[0] }
    0x1_40db_7010 aim_pitch(_actor: usize) -> f32 { KNOWN.get().aim[1] }
}

extern "win64" fn is_seen_from_behind(_player: usize) -> bool {
    KNOWN.get().is_seen_from_behind
}

extern "win64" fn get_model(_actor: usize) -> usize {
    MODEL.get()
}

thread_local! {
    static MODEL: Cell<usize> = const { Cell::new(0) };
}

fn any_place(random: &mut Random) -> Vec3 {
    Vec3::from_array([0; 3].map(|_| random.between(-3000.0, 3000.0)))
}

fn any_node(near: Vec3, random: &mut Random) -> Node {
    let angles = Vec3::from_array([0; 3].map(|_| random.between(-3.0, 3.0)));
    Node { place: near + any_place(random) / 50.0, rotation: rotation::from_angles(AngleOrder::Zxy, angles) }
}

/// Puts a node into an object of the game.
fn put(node: &Node, object: &mut Object) -> usize {
    const ROTATION: usize = 0x70;
    const TRANSLATION: usize = 0xa0;
    const COUNT: usize = 8;
    object.set(COUNT, 1_000_000_u32);
    object.set(ROTATION, node.rotation.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]));
    object.set(TRANSLATION, node.place.to_array());
    object.address()
}

fn bits(start: &Start) -> [u32; 5] {
    let Start { origin, aim } = start;
    [origin.x, origin.y, origin.z, aim.x, aim.y].map(f32::to_bits)
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn shots_begin_in_the_same_place() {
    /// `Projectile::SetOriginAndDirection`.
    const START: usize = 0x1_40fc_ada0;
    const CAMERA: usize = 0x1_458c_eb28;
    const VATS: usize = 0x1_458e_2a30;
    /// How far the model for the player's own eyes is away.
    const OWN_VIEW: usize = 0x1_45c0_8e30;
    /// In an order for a shot: what is fired, by whom, with what, and where it goes.
    const SHOT: usize = 0x18;
    const SHOOTER: usize = 0x20;
    const WEAPON: usize = 0x30;
    const AIM: usize = 0x4c;
    /// What the crosshair is on.
    const CROSSHAIR: usize = 0x720;
    const ANGLES: usize = 0xc0;
    const FORM_KIND: usize = 0x1a;
    const IS_PERSON: u8 = 0x41;
    const SHOT_FLAGS: usize = 0xc0;
    const IS_MISSILE: u32 = 4 << 16;
    const IS_STREAM: u32 = 1 << 10;
    const HAS_NO_MODEL: u32 = 1 << 19;

    let mut game = game();
    let forms = loaded(&mut game);
    let game = &mut *game;
    let functions: *const Game = game;
    let mut random = Random::new(21);
    let mut nodes: [Object; 4] = std::array::from_fn(|_| Object::new(0x200));
    let model = scene::leaked(0x200);
    let mut counts = [0; 3];
    // SAFETY: as for drawing.
    unsafe {
        *game.global::<usize>(CAMERA) = scene::leaked(0x200);
        *game.global::<usize>(VATS) = scene::leaked(0x100);
        replaced(game, ANSWERS, || {
            let game = &*functions;
            for round in 0..super::rounds(20_000) {
                let mut person = Person::new(forms, game, 1, &mut random);
                let feet = any_place(&mut random);
                let angles = any_place(&mut random) / 1000.0;
                person.body.actor.set(offset::LOCATION, feet.to_array());
                person.body.actor.set(ANGLES, angles.to_array());
                person.body.functions[0x470 / 8] = is_seen_from_behind as *const _;
                person.body.functions[0x460 / 8] = get_model as *const _;
                let kind = random.below(3);
                counts[kind as usize] += 1;
                person.body.actor.set(FORM_KIND, if kind < 2 { IS_PERSON } else { 0x40 });
                if kind == 0 {
                    person.become_player(game);
                }
                MODEL.set(model);

                let [muzzle, outer, camera, bone] = [0; 4].map(|_| any_node(feet, &mut random));
                let has_muzzle = !chance(&mut random, 3);
                let has_outer = !chance(&mut random, 3);
                let target = feet + any_place(&mut random);
                let raised = (!chance(&mut random, 3)).then(|| any_place(&mut random));
                let known = Known {
                    muzzle: if has_muzzle { put(&muzzle, &mut nodes[0]) } else { 0 },
                    outer_muzzle: if has_outer { put(&outer, &mut nodes[1]) } else { 0 },
                    camera: put(&camera, &mut nodes[2]),
                    bone: put(&bone, &mut nodes[3]),
                    camera_place: camera.place.to_array(),
                    turns_freely: chance(&mut random, 4),
                    is_seen_from_behind: chance(&mut random, 2),
                    raised: raised.map(|place| place.to_array()),
                    fights: chance(&mut random, 2),
                    flees: chance(&mut random, 4),
                    enemy: (!chance(&mut random, 6)).then(|| target.to_array()),
                    target: chance(&mut random, 2).then(|| target.to_array()),
                    aim: [random.between(-3.0, 3.0), random.between(-1.5, 1.5)],
                };
                KNOWN.set(known);
                let own_view = any_place(&mut random) / 30.0;
                *game.global::<[f32; 3]>(OWN_VIEW) = own_view.to_array();
                person.body.actor.set(CROSSHAIR, target.to_array());

                let is_missile = chance(&mut random, 4);
                let is_stream = chance(&mut random, 4);
                let has_record = !chance(&mut random, 8);
                let mut record = Object::new(0x200);
                let flags = if is_missile { IS_MISSILE } else { 1 << 16 } | if is_stream { IS_STREAM } else { 0 };
                record.set(SHOT_FLAGS, flags);
                let mut order = Object::new(0x100);
                order.set(SHOT, if has_record { record.address() } else { 0 });
                order.set(SHOOTER, person.body.address());
                let mut weapon = Object::new(0x400);
                let has_no_model = chance(&mut random, 4);
                weapon.set(0x2a8, if has_no_model { HAS_NO_MODEL } else { 0 });
                weapon.set(0x2cf, 9_u8);
                order.set(WEAPON, weapon.address());
                let can = game.function::<unsafe extern "win64" fn(usize) -> bool>(START)(order.address());
                let [x, y, z]: [f32; 3] = at(order.address());
                let theirs = Start { origin: Vec3::new(x, y, z), aim: Vec2::from_array(at(order.address() + AIM)) };

                let ours = match kind {
                    0 => Some(
                        PlayersAim {
                            muzzle: has_muzzle.then_some(muzzle),
                            outer_muzzle: has_outer.then_some(outer),
                            own_view: (!known.is_seen_from_behind).then_some(own_view),
                            camera,
                            target,
                            feet,
                            follows_muzzle: has_no_model || known.turns_freely,
                            is_missile: is_missile && has_record,
                        }
                        .start(),
                    ),
                    1 => {
                        let goal = match known {
                            Known { fights: true, flees: false, enemy, .. } => Goal::Enemy(enemy.map(Vec3::from_array)),
                            Known { fights: true, .. } => Goal::Anywhere,
                            Known { target: Some(target), .. } => Goal::Target(Vec3::from_array(target)),
                            Known { aim, .. } => Goal::Ahead(Vec2::from_array(aim)),
                        };
                        let place = raised.unwrap_or(feet);
                        start(has_muzzle.then_some(muzzle), place, goal, is_stream && has_record)
                    }
                    _ => Some(start_of_thing(has_outer.then_some(outer), feet, angles)),
                };
                assert_eq!(ours.is_some(), can, "round {round}");
                let Some(ours) = ours else { continue };
                let context = format!("round {round}: {kind} {ours:?} {theirs:?} {known:?}");
                let is_along_muzzle = match kind {
                    0 => false,
                    1 => known.fights && (known.flees || is_stream && has_record),
                    _ => has_outer,
                };
                if is_along_muzzle {
                    // The game takes the angles of a rotation with a fast way that is a little off.
                    assert_eq!(bits(&ours)[..3], bits(&theirs)[..3], "{context}");
                    let away = (ours.aim - theirs.aim + PI).rem_euclid(Vec2::splat(TAU)) - PI;
                    assert!(away.abs().max_element() < 1e-4 || ours.aim.y.abs() > 1.5, "{context}");
                } else {
                    assert_eq!(bits(&ours), bits(&theirs), "{context}");
                }
            }
        });
    }
    assert!(counts.iter().all(|&count| count > 1000));
}

#[test]
fn a_muzzle_is_seen_from_its_bone() {
    // The bone is turned by a quarter to the left about the vertical axis: what is west of it is before it.
    let rotation = Mat3::from_cols(Vec3::Y, -Vec3::X, Vec3::Z);
    let bone = Transform { rotation, translation: Vec3::new(10.0, 20.0, 30.0), scale: 2.0 };
    assert_eq!(from_bone(&bone, Vec3::new(5.0, 20.0, 31.0)), Vec3::new(0.0, 5.0, 1.0));
}
