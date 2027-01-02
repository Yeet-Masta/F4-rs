//! Where somebody turns, and how their shots fly.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::values::Action;
use f4_core::random::Random;
use f4_forms::{FormId, Link, camera::CameraShot, projectile::Projectile};
use f4_gameplay::{
    projectile::State as Flying,
    vats::{
        aiming::{
            AimSettings, Bullet, Firing, Goal, Gunner, Launch, Mark, PENETRATION, Spread, turn_to,
            uses_other_projectile,
        },
        command::{Aim, Command, Deed, State},
    },
};
use f4_oracle::shading::Memory;
use glam::Vec3;

use super::{
    functions, kept, layout,
    owned::owned,
    perks::{self, ASK_PERKS, Perks},
    prepared, set_player, with_all,
    world::key,
};

/// What physics knows, and what else the game asks about.
#[derive(Clone, Copy, Debug, Default)]
struct Facts {
    has_physics: bool,
    has_body: bool,
    is_moving: bool,
    center: [f32; 4],
    velocity: [f32; 4],
    corners: [[f32; 4]; 2],
    pose: Option<[[f32; 4]; 2]>,
    eyes: Vec3,
    look: [f32; 2],
    weapon: usize,
    target: usize,
    projectile: usize,
    /// How high the head and the weapon are. Some have no head.
    heights: [f32; 2],
    head: usize,
    turned: [f32; 2],
}

thread_local! {
    static FACTS: RefCell<Facts> = RefCell::default();
}

fn facts<R>(action: impl FnOnce(&mut Facts) -> R) -> R {
    FACTS.with_borrow_mut(action)
}

mod stand_ins {
    use super::*;

    /// Stands for the physics of a node, and for what is there of it.
    const PHYSICS: usize = 0x10;
    const POSE: usize = 0x20;

    pub extern "win64" fn physics(_: usize) -> usize {
        if facts(|facts| facts.has_physics) { PHYSICS } else { 0 }
    }
    pub extern "win64" fn body_id(_: usize, out: &mut u32) -> *const u32 {
        *out = if facts(|facts| facts.has_body) { 1 } else { 0x7fff_ffff };
        out
    }
    pub extern "win64" fn body(_: usize) -> usize {
        thread_local!(static BODY: RefCell<&'static mut Memory> = RefCell::new(kept()));
        BODY.with_borrow_mut(|body| {
            body.set(0x40, if facts(|facts| facts.is_moving) { 2u8 } else { 0 });
            body.address()
        })
    }
    pub extern "win64" fn center(_: usize, out: &mut [f32; 4]) {
        *out = facts(|facts| facts.center);
    }
    pub extern "win64" fn velocity(_: usize, out: &mut [f32; 4]) {
        *out = facts(|facts| facts.velocity);
    }
    pub extern "win64" fn corners(physics: usize, out: &mut [[f32; 4]; 2]) -> bool {
        *out = facts(|facts| if physics == POSE { facts.pose.unwrap() } else { facts.corners });
        true
    }
    pub extern "win64" fn pose(_: usize) -> usize {
        facts(|facts| facts.pose).map_or(0, |_| POSE)
    }
    pub extern "win64" fn eyes(_: usize, out: &mut Vec3) {
        *out = facts(|facts| facts.eyes);
    }
    pub extern "win64" fn heading(_: usize) -> f32 {
        facts(|facts| facts.look[0])
    }
    pub extern "win64" fn looking(_: usize) -> f32 {
        facts(|facts| facts.look[1])
    }
    pub extern "win64" fn weapon(_: usize, out: &mut [usize; 2], _: u32) -> *const [usize; 2] {
        *out = [facts(|facts| facts.weapon), 0];
        out
    }
    pub extern "win64" fn resolve(_: &u32, out: &mut usize) -> bool {
        *out = facts(|facts| facts.target);
        *out != 0
    }
    pub extern "win64" fn head(_: usize) -> usize {
        facts(|facts| facts.head)
    }
    pub extern "win64" fn equip_index(_: usize, out: &mut u32, _: usize) -> *const u32 {
        *out = 0;
        out
    }
    pub extern "win64" fn weapon_position(_: usize, out: &mut Vec3, _: u32) -> *const Vec3 {
        *out = Vec3::new(1e5, 1e5, facts(|facts| facts.heights[1]));
        out
    }
    pub extern "win64" fn projectile(_: usize, _: usize, _: usize) -> usize {
        facts(|facts| facts.projectile)
    }
    pub extern "win64" fn set_heading(_: usize, heading: f32) {
        facts(|facts| facts.turned[0] = heading);
    }
    pub extern "win64" fn set_looking(_: usize, pitch: f32) {
        facts(|facts| facts.turned[1] = pitch);
    }
}

const REPLACED: [(usize, *const c_void); 18] = [
    ASK_PERKS,
    (0x1_41d7_f370, stand_ins::physics as *const c_void),
    (0x1_41d7_f7c0, stand_ins::body_id as *const c_void),
    (0x1_41d7_f660, stand_ins::body as *const c_void),
    (0x1_41d8_07d0, stand_ins::center as *const c_void),
    (0x1_41d7_f8a0, stand_ins::velocity as *const c_void),
    (0x1_41d8_10c0, stand_ins::corners as *const c_void),
    (0x1_40e7_8eb0, stand_ins::pose as *const c_void),
    (0x1_4124_9f70, stand_ins::eyes as *const c_void),
    (0x1_40d9_8240, stand_ins::looking as *const c_void),
    (0x1_40df_fd00, stand_ins::weapon as *const c_void),
    (0x1_4000_ab60, stand_ins::resolve as *const c_void),
    (0x1_40e7_8520, stand_ins::head as *const c_void),
    (0x1_40df_fdd0, stand_ins::equip_index as *const c_void),
    (0x1_40df_fad0, stand_ins::weapon_position as *const c_void),
    (0x1_4034_c870, stand_ins::projectile as *const c_void),
    (0x1_40d7_20c0, stand_ins::set_heading as *const c_void),
    (0x1_40d9_82c0, stand_ins::set_looking as *const c_void),
];

/// Where the game has the factor from its physics to units, and how long a frame is.
const SCALE: usize = 0x1_45ad_7110;
const FRAME: usize = 0x1_45b5_b6d0;

/// How fast things fall in the game, in units and seconds, and where it has that.
const GRAVITY: f32 = 686.378_66;
const WORLD_GRAVITY: usize = 0x1_45ad_87c0;

/// Where nodes have their place and the sphere around them, and people theirs.
const PLACE_OF_NODE: usize = 0xa0;
const SPHERE: usize = 0xb0;
const POSITION: usize = 0xd0;

fn is_near(ours: f32, theirs: f32) -> bool {
    // The original works with four numbers at once and its own functions for angles.
    (ours - theirs).abs() < 2e-5
}

/// The projectiles of the plugins as objects of the game: their flags, how they fall, how fast they are, the other one
/// for V.A.T.S., and which of them leaves a trace.
fn show(projectile: &Projectile, other: usize) -> &'static mut Memory {
    let memory = kept();
    memory.set(0xc0, projectile.flags);
    memory.set(0xc4, [projectile.gravity, projectile.speed]);
    memory.set(0x140, other);
    memory.set(0x148, projectile.tracer_interval);
    memory
}

#[test]
#[ignore = "needs the game's executable and plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn shots_fly_the_same_way() {
    const LAUNCH: usize = 0x1_40fe_4140;
    const SHOTS: u32 = 20_000;

    let mut game = prepared();
    let forms = &owned().forms;
    let all: Vec<_> = forms.projectiles.iter().map(|form| &form.data).collect();
    let addresses: Vec<_> = forms
        .projectiles
        .iter()
        .map(|form| {
            let other = form.data.vats.and_then(|other| forms.projectiles.get(other.id));
            (form.data.clone(), other.map(|other| (&other.data, show(&other.data, 0).address())))
        })
        .map(|(record, other)| (show(&record, other.map_or(0, |(_, address)| address)).address(), other))
        .collect();
    let (mut kinds, mut penetrating) = ([0; 4], 0);
    // SAFETY: the signature of `SetProjectileLaunchData`, and the objects have all that it looks at.
    unsafe {
        with_all(&mut game, &REPLACED, |game| {
            let [vats, context, shot, command, node, muzzle, shooter, target, weapon, launch, shooting] =
                [(); 11].map(|()| kept());
            set_player(game, shooter);
            let scale: [f32; 4] = *game.global(SCALE);
            *game.global(WORLD_GRAVITY) = GRAVITY;
            let scaled = |vector: [f32; 4]| Vec3::new(vector[0] * scale[0], vector[1] * scale[1], vector[2] * scale[2]);
            shooter.set(0, functions(&[(0x638, stand_ins::heading as *const c_void)]));
            vats.set(layout::CONTEXT, context.address());
            vats.set(layout::ATTACKER, shooter.address());
            let commands = [command.address()];
            vats.set(layout::COMMANDS, commands.as_ptr());
            vats.set(layout::COMMAND_COUNT, 1u32);
            command.set(0, 1_000_000u32);
            command.set(layout::command::AIM, node.address());
            target.set(0x300, target.address());
            weapon.set(0x230, shooting.address());
            let mut random = Random::new(1);
            for number in 0..SHOTS {
                let settings: AimSettings = game.settings(if number % 2 == 0 { 0 } else { number });
                let mut vector = |size: f32| {
                    Vec3::new(random.unit() - 0.5, random.unit() - 0.5, (random.unit() - 0.5) * 0.3) * 2.0 * size
                };
                let position = vector(3000.0);
                let [offset, eyes] = [(); 2].map(|()| vector(80.0) + Vec3::Z * 60.0);
                let place = position + vector(2000.0);
                let box_at = |middle: Vec3, half: Vec3| {
                    [middle - half, middle + half].map(|corner| (corner / scale[0]).extend(0.0).to_array())
                };
                let half = vector(40.0).abs() + Vec3::new(5.0, 5.0, 30.0);
                let pose = box_at(place + vector(20.0), half);
                let corners = box_at(place + vector(5.0), Vec3::splat(8.0));
                let center = ((place + vector(5.0)) / scale[0]).extend(0.0).to_array();
                let velocity = (vector(300.0) / scale[0]).extend(0.0).to_array();
                let sphere = place + vector(5.0);
                let direction = (place - position + vector(600.0)).normalize();
                let mut one_in = |count: u32| random.below(count) == 0;
                let [has_physics, has_body, is_moving] = [!one_in(3), !one_in(4), one_in(2)];
                let [has_sphere, has_target, is_actor, has_pose] = [!one_in(3), !one_in(8), !one_in(8), !one_in(8)];
                let [hits, hides_tracer, has_shot, has_muzzle, has_weapon, is_player] =
                    [one_in(2), one_in(3), !one_in(6), !one_in(4), !one_in(6), !one_in(4)];
                let is_automatic = one_in(3);
                let pellets = if one_in(3) { 8u8 } else { 1 };
                let look = [random.unit() * 6.0 - 3.0, random.unit() - 0.5];
                let seconds = random.unit() * 0.1;
                let bonus = random.below(3) as f32 - 1.0;
                let place_of_record = random.below(all.len() as u32) as usize;

                let perks_for_penetration = Perks { factor: 1.0, bonus };
                perks::set(perks_for_penetration);
                FACTS.set(Facts {
                    has_physics,
                    has_body,
                    is_moving,
                    center,
                    velocity,
                    corners,
                    pose: has_pose.then_some(pose),
                    eyes,
                    look,
                    weapon: if has_weapon { weapon.address() } else { 0 },
                    target: if has_target { target.address() } else { 0 },
                    ..Facts::default()
                });
                *game.global::<f32>(FRAME) = seconds;
                *game.global::<usize>(super::PLAYER[1]) = if is_player { shooter.address() } else { 0 };
                shooter.set(POSITION, position);
                node.set(PLACE_OF_NODE, place);
                node.set(SPHERE, sphere.extend(if has_sphere { 10.0 } else { 0.0 }).to_array());
                muzzle.set(0x80, direction);
                // The stand-ins do not count who holds it, but the game gives it back.
                target.set(0x28, 1_000_000u32);
                target.set(0x1a, if is_actor { 0x41u8 } else { 0x2d });
                shooting.set(0x2c, pellets);
                weapon.set(0x2a8, if is_automatic { 1u32 << 15 } else { 0 });
                shot.set(0x6c, if hides_tracer { CameraShot::NO_TRACER } else { 0 });
                context.set(layout::SHOT, if has_shot { shot.address() } else { 0 });
                command.set(0xc, 6u32);
                command.set(layout::command::STATE, if hits { 1u16 << 7 } else { 0 });
                launch.0.fill(0);
                launch.set(0, position + offset);
                let (address, other) = &addresses[place_of_record];
                launch.set(0x18, *address);
                launch.set(0x9c, 1u8);
                game.function::<unsafe extern "win64" fn(usize, *mut Memory, usize)>(LAUNCH)(
                    vats.address(),
                    &mut *launch,
                    if has_muzzle { muzzle.address() } else { 0 },
                );

                let camera =
                    CameraShot { flags: if hides_tracer { CameraShot::NO_TRACER } else { 0 }, ..CameraShot::default() };
                let usual = all[place_of_record];
                let is_for_camera = uses_other_projectile(has_shot.then_some(&camera), usual);
                let record = other.filter(|_| is_for_camera).map_or(usual, |(other, _)| other);
                let who = key(2);
                let mut ours = Command::new(Deed::Act(Action::Shot), has_target.then_some(who));
                (ours.aim, ours.limb) = (Some(Aim { at: who, part: Some(6) }), Some(6));
                ours.state.set(State::HITS, hits);
                let gunner = Gunner {
                    origin: position + offset,
                    eyes: is_player.then_some(eyes + position),
                    muzzle: has_muzzle.then_some(direction),
                    weapon: has_weapon.then_some(Firing { pellets, is_automatic }),
                    look,
                    penetrates: perks_for_penetration.change(PENETRATION, 0.0) > 0.0,
                };
                let goal = match (has_physics && has_body, is_moving) {
                    (true, true) => Goal::Moving(scaled(center), scaled(velocity)),
                    (true, false) => Goal::Still(corners.map(scaled)),
                    (false, _) if has_sphere => Goal::Bounds(sphere),
                    (false, _) => Goal::Node,
                };
                let mark =
                    Mark { node: place, goal, body: (has_target && is_actor && has_pose).then(|| pose.map(scaled)) };
                let ours = settings.launch(&ours, Bullet { record, is_for_camera }, &gunner, &mark, seconds);

                let what = format!("shot {number}: {ours:?} {mark:?} {gunner:?} {record:?}");
                let Launch { origin, heading, pitch, state, tracer, is_visible, spread, target: goal, limb } = ours;
                let their_origin: Vec3 = launch.get(0);
                assert!(origin.abs_diff_eq(their_origin, 1e-3), "{origin} here, {their_origin} in the game: {what}");
                let [their_heading, their_pitch]: [f32; 2] = launch.get(0x4c);
                // The original leaves the heading undefined for a miss at something without a body that falls.
                let their_heading = if their_heading == f32::MAX { look[0] } else { their_heading };
                let angle =
                    |angle: f32, other: f32| is_near(angle, other) || is_near((angle - other).abs(), 6.283_185_5);
                assert!(angle(heading, their_heading), "{heading} here, {their_heading} in the game: {what}");
                assert!(is_near(pitch, their_pitch), "{pitch} here, {their_pitch} in the game: {what}");
                let has = |state: bool| u8::from(state);
                let of_game: [u8; 6] = launch.get(0x99);
                let shown = [
                    has(tracer == Some(true)),
                    has(spread.is_some_and(|spread| spread.is_forced)),
                    has(state.contains(Flying::MISSES_ON_PURPOSE)),
                    has(is_visible),
                    has(state.contains(Flying::PENETRATES)),
                    has(state.contains(Flying::IGNORES_NEAR)),
                ];
                assert_eq!(shown, of_game, "{what}");
                let factor = spread.map_or(0.0, |Spread { factor, .. }| factor);
                assert_eq!(factor.to_bits(), launch.get::<f32>(0x8c).to_bits(), "{what}");
                assert_eq!(goal.is_some(), launch.get::<usize>(0x58) != 0);
                assert_eq!(limb.map_or(0, u32::from), launch.get::<u32>(0x90));
                kinds[usize::from(hits) * 2 + usize::from(is_visible)] += 1;
                penetrating += u32::from(state.contains(Flying::PENETRATES));
            }
        });
    }
    println!("misses and hits, each unseen and seen: {kinds:?}");
    assert!(kinds.iter().all(|&count| count > 100), "{kinds:?}");
    assert!(penetrating > 100, "{penetrating}");
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn people_turn_the_same_way() {
    const TURN: usize = 0x1_40fe_0090;

    let mut game = prepared();
    let all: Vec<_> =
        owned().forms.projectiles.iter().map(|form| (&form.data, show(&form.data, 0).address())).collect();
    // SAFETY: the signature of `AimActorAtObject`, and the objects have all that it looks at.
    unsafe {
        with_all(&mut game, &REPLACED, |game| {
            let [shooter, node, head, weapon] = [(); 4].map(|()| kept());
            shooter.set(0x300, shooter.address());
            set_player(game, shooter);
            *game.global(WORLD_GRAVITY) = GRAVITY;
            let mut random = Random::new(1);
            for number in 0..10_000 {
                let mut vector = |size: f32| {
                    Vec3::new(random.unit() - 0.5, random.unit() - 0.5, (random.unit() - 0.5) * 0.3) * 2.0 * size
                };
                let (position, goal) = (vector(3000.0), vector(3000.0));
                let heights = [position.z + 110.0, position.z + 90.0];
                let (record, address) = all[random.below(all.len() as u32) as usize];
                let [strikes, has_head, is_player, has_weapon, has_projectile] =
                    [3, 2, 2, 2, 2].map(|one_of| random.below(one_of) == 0);
                head.set(PLACE_OF_NODE, Vec3::new(1e5, 1e5, heights[0]));
                node.set(PLACE_OF_NODE, goal);
                shooter.set(POSITION, position);
                *game.global::<usize>(super::PLAYER[1]) = if is_player { shooter.address() } else { 0 };
                FACTS.set(Facts {
                    heights,
                    head: if has_head { head.address() } else { 0 },
                    weapon: if has_weapon { weapon.address() } else { 0 },
                    projectile: if has_projectile { address } else { 0 },
                    ..Facts::default()
                });
                let pointer = node.address();
                game.function::<unsafe extern "win64" fn(usize, &usize, bool)>(TURN)(
                    shooter.address(),
                    &pointer,
                    strikes,
                );
                // Without a head, a blow goes straight ahead.
                let height = match (strikes, has_head) {
                    (true, true) => heights[0],
                    (true, false) => goal.z,
                    (false, _) => heights[1],
                };
                let record = (is_player && has_weapon && has_projectile).then_some(record);
                let ours = turn_to(position, height, goal, record);
                let theirs = facts(|facts| facts.turned);
                for (ours, theirs) in ours.into_iter().zip(theirs) {
                    assert!(is_near(ours, theirs), "turn {number}: {ours} here, {theirs} in the game for {record:?}");
                }
            }
        });
    }
}

/// The plugins have projectiles for all that matters here.
#[test]
#[ignore = "needs the game's plugins"]
fn all_kinds_of_projectiles_are_there() {
    let all = || owned().forms.projectiles.iter().map(|form| &form.data);
    for flag in [Projectile::BEAM, Projectile::GRENADE, Projectile::MISSILE, Projectile::PENETRATES] {
        assert!(all().any(|record| record.flags & flag != 0), "{flag:x}");
    }
    assert!(all().any(|record| record.vats.is_some_and(|other| other != Link::new(FormId(0)))));
    assert!(all().any(|record| record.tracer_interval > 0) && all().any(|record| record.gravity > 0.0));
}
