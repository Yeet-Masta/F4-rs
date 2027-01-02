//! People follow others in sight: over many frames they do the same in the same order, and remember the same.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::{
    life::Movement,
    packages::{
        old::{
            deeds::Deed,
            going::{Move, Tempo},
            in_sight::{Companion, Errand, Leader, Manner, Memory, Reminder, Target},
            trail::{Step, Trail},
        },
        rules::kind::Kind,
        tree::walk::order::Where,
    },
};
use f4_core::{formulas::following::Following, random::Random};
use f4_forms::FormId;
use glam::Vec3;

use super::{
    going::{
        self, Did, Mind, POSITION, Scene, act, apply_bodies, footing, go, place_of, space, theirs, who, with_minds,
    },
    stage::{
        ME, Object, PEOPLE, PLAYER, World, apply, call, chance, key, lock, one_of, read, room, seeds, stage, things,
        write,
    },
    stubs::{answer, fake, reset, stub, stubs, with_stubs},
};

const TARGET: usize = 0xbc;
const IS_AT_GOAL: usize = 0x1_5000_0250;

/// What only following asks.
#[derive(Clone, Copy, Debug)]
struct More {
    me: Companion,
    /// Where the target is, if they find it.
    target: Option<usize>,
    /// What they follow now, and whether the game has noted that for their speed.
    tempo: Option<Tempo>,
    /// The speed before and after it was made that of the leader.
    speeds: [f32; 2],
    is_made: bool,
}

static MORE: Mutex<Option<More>> = Mutex::new(None);
/// The object in which the game remembers the trail.
static TRAIL: Mutex<Object> = Mutex::new(0);
static ME_ON_MESH: Mutex<[u32; 2]> = Mutex::new([0; 2]);

mod instead {
    use super::*;

    fn more<R>(question: impl FnOnce(&mut More) -> R) -> R {
        question(lock(&MORE).as_mut().unwrap())
    }

    pub extern "win64" fn distance(_: Object, person: Object, _: bool) -> f32 {
        assert_eq!(who(person), ME);
        more(|more| more.me.package.distance)
    }
    pub extern "win64" fn behind_others(_: Object, _: Object) -> f32 {
        more(|more| more.me.behind_others)
    }
    pub extern "win64" fn join(_: Object, leader: &u32, follower: &u32, distance: f32) {
        assert_eq!(things().key_of_handle(*follower), Some(key(ME)));
        go(Move::Join { leader: things().key_of_handle(*leader).unwrap(), distance });
    }
    pub extern "win64" fn find_target(process: Object, _: Object) -> bool {
        act(Deed::FindTarget);
        let target = more(|more| more.target);
        write(process, TARGET, target.map_or(0, |target| things().handles[target]));
        target.is_some()
    }
    pub extern "win64" fn target(_: Object, handle: &mut u32) -> Object {
        *handle = more(|more| more.target).map_or(0, |target| things().handles[target]);
        std::ptr::from_mut(handle).expose_provenance()
    }
    pub extern "win64" fn carrier(list: Object, handle: &mut u32) -> Object {
        // Somebody carries who the scene says, in the last of its people.
        let place = things().objects.iter().position(|&it| read::<Object>(it, 0x100) == list).unwrap();
        *handle = if lock(&CARRIED)[place] { things().handles[PLAYER] } else { 0 };
        std::ptr::from_mut(handle).expose_provenance()
    }
    pub extern "win64" fn restart(_: Object, step: i32) {
        assert_eq!(step, 0);
        go(Move::Restart);
    }
    pub extern "win64" fn trail(_: Object) -> Object {
        *lock(&TRAIL)
    }
    pub extern "win64" fn location(_: Object, location: Object, person: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        write(location, 0, read::<[f32; 3]>(person, POSITION));
        write(location, 0x20, who(person));
        location
    }
    /// Somebody stands right on a navigation mesh.
    pub extern "win64" fn stands(location: Object, _: Object) -> bool {
        on_mesh(location, true)
    }
    /// Somebody is close to one.
    pub extern "win64" fn is_close(location: Object, _: Object) -> bool {
        on_mesh(location, false)
    }
    fn on_mesh(location: Object, right_there: bool) -> bool {
        let place: usize = read(location, 0x20);
        let Some((place, is_there)) = theirs(|scene| scene.bodies[place].on_mesh) else { return false };
        write(location, 0, place.position.to_array());
        is_there || !right_there
    }
    pub extern "win64" fn best_mesh(location: Object) -> Object {
        let place: usize = read(location, 0x20);
        let mesh = theirs(|scene| scene.bodies[place].on_mesh).and_then(|(place, _)| place.mesh);
        mesh.map_or(0, |mesh| {
            let info = room(1);
            write(info, 0, mesh.0);
            info
        })
    }
    pub extern "win64" fn body(person: Object) -> Object {
        person
    }
    pub extern "win64" fn body_state(context: Object) -> i32 {
        theirs(|scene| i32::from(!scene.bodies[who(context - 0x2a0)].is_on_ground))
    }
    pub extern "win64" fn change_state(_: Object, state: i32) {
        assert!([0, 2].contains(&state));
        go(Move::Change(footing(state == 2)));
    }
    pub extern "win64" fn mesh(_: Object, id: u32) -> Object {
        let room_there = theirs(|scene| scene.meshes.iter().find(|mesh| mesh.id.0 == id).map(|mesh| mesh.room));
        let Some(room_there) = room_there else { return 0 };
        let info = room(0x10);
        if let Some(place) = room_there {
            let mesh = room(0x10);
            write(mesh, 0x30, 0x1000_u32);
            write(mesh, 0x38, place);
            write(info, 0x40, mesh + 0x28);
        }
        info
    }
    pub extern "win64" fn room_of_mesh(mesh: Object) -> Object {
        instead_room(read(mesh, 0x38))
    }
    pub extern "win64" fn match_gait(_: Object, leader: Object, movement: u32, radius: f32, distance: f32) -> u32 {
        let tempo = Tempo { leader: Some(key(who(leader))), radius, distance_squared: distance };
        more(|more| more.tempo = Some(tempo));
        movement
    }
    pub extern "win64" fn speed(_: Object) -> f32 {
        more(|more| more.speeds[0])
    }
    pub extern "win64" fn keep_up(_: Object, leader: Object, speed: &mut f32, stop: f32, most: f32, distance: f32) {
        more(|more| {
            let tempo = more.tempo.unwrap();
            let zones = Following::default();
            assert_eq!(tempo.leader, Some(key(who(leader))));
            assert_eq!((stop, most), (zones.stop(tempo.radius), zones.match_speed(tempo.radius)));
            assert_eq!(distance, tempo.distance_squared.sqrt());
            assert_eq!(*speed, more.speeds[0]);
            *speed = more.speeds[1];
        });
    }
    pub extern "win64" fn no_way(_: Object, _: &mut Object) -> bool {
        false
    }
    pub extern "win64" fn normal_speed(_: Object, speed: f32) -> f32 {
        let (tempo, speeds) = more(|more| (more.tempo, more.speeds));
        assert_eq!(speed, if tempo.is_some() { speeds[1] } else { speeds[0] });
        go(Move::KeepPace(tempo.unwrap_or(ALONE)));
        speed
    }
    pub extern "win64" fn is_turning(_: Object) -> bool {
        more(|more| more.me.is_turning)
    }
    pub extern "win64" fn reminder(_: Object, kind: i32, subject: i32) -> Object {
        assert_eq!((kind, subject), (7, 0x56));
        go(Move::AddressPlayer);
        // Words come from here or from a flag in the mind.
        if more(|more| more.me.reminder.is_some_and(|reminder| reminder.has_words)) { room(8) } else { 0 }
    }
    pub extern "win64" fn greet() {
        go(Move::Remind);
    }
}

/// What the game says about who keeps pace with nobody.
const ALONE: Tempo = Tempo { leader: None, radius: 0.0, distance_squared: 0.0 };

static CARRIED: Mutex<[bool; PEOPLE]> = Mutex::new([false; PEOPLE]);
static ROOMS: Mutex<[Object; 2]> = Mutex::new([0; 2]);

fn instead_room(place: usize) -> Object {
    lock(&ROOMS)[place]
}

fn follow_stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    let simple = stubs! {
        0x1_40e2_a710 0x1_40ea_2270 0x1_4071_7cf0 0x1_4072_9520 0x1_40d7_19e0 0x1_40d7_2600 0x1_40d7_19a0 0x1_403a_f7b0
        0x1_40d7_9b00 0x1_4072_6610 0x1_40e7_2bb0 0x1_40d7_1b70 0x1_4248_c5c0 0x1_4248_91c0 0x1_40d7_1a40 0x1_400f_de70
        0x1_40e2_2fe0 0x1_40d9_a110 0x1_40e2_a310
    };
    let special = [
        (0x1_4071_e7e0, it::distance as *const c_void),
        (0x1_4065_d050, it::behind_others as *const c_void),
        (0x1_40d5_ea30, it::join as *const c_void),
        (0x1_40e6_fe70, it::find_target as *const c_void),
        (0x1_40d7_f750, it::target as *const c_void),
        (0x1_4008_b660, it::carrier as *const c_void),
        (0x1_40e2_a770, it::restart as *const c_void),
        (0x1_4009_43f0, it::trail as *const c_void),
        (0x1_4076_8570, it::location as *const c_void),
        (0x1_4248_9ab0, it::stands as *const c_void),
        (0x1_4248_9fb0, it::is_close as *const c_void),
        (0x1_4248_9760, it::best_mesh as *const c_void),
        (0x1_40d7_3a00, it::body as *const c_void),
        (0x1_416a_60d0, it::body_state as *const c_void),
        (0x1_40e7_2d50, it::body as *const c_void),
        (0x1_41d9_8f60, it::change_state as *const c_void),
        (0x1_4073_dab0, it::room_of_mesh as *const c_void),
        (0x1_4073_daf0, it::room_of_mesh as *const c_void),
        (0x1_40d9_7f00, it::match_gait as *const c_void),
        (0x1_40d9_7ad0, it::speed as *const c_void),
        (0x1_40d9_7b30, it::speed as *const c_void),
        (0x1_40d9_7c90, it::keep_up as *const c_void),
        (0x1_40da_e8e0, it::no_way as *const c_void),
        (0x1_424c_bbc0, it::normal_speed as *const c_void),
        (0x1_40db_8730, it::is_turning as *const c_void),
        (0x1_407f_a8e0, it::reminder as *const c_void),
        (0x1_40e2_aaa0, it::greet as *const c_void),
    ];
    going::stubs().into_iter().chain(simple.iter().copied()).chain(special).collect()
}

/// The trail that the game remembers.
fn trail_there(trail: Object) -> f4_save::extra::SwimTrail {
    const STATE: usize = 0x18;
    const LEADER: usize = 0x1c;
    const STEPS: usize = 0x30;
    let mut steps = Vec::new();
    let mut node = trail + STEPS;
    while node != 0 {
        let step: Object = read(node, 0);
        if step != 0 {
            steps.push(f4_save::extra::SwimStep {
                start: read(step, 0),
                start_mesh: FormId(read(step, 0xc)),
                end: read(step, 0x10),
                end_mesh: FormId(read(step, 0x1c)),
                enters_water: read(step, 0x20),
            });
        }
        node = read(node, 8);
    }
    f4_save::extra::SwimTrail {
        leader: read(trail, LEADER),
        leader_mesh: FormId(read(trail, LEADER + 0xc)),
        leader_state: read(trail, STATE),
        steps,
    }
}

fn any_companion(random: &mut Random, scene: &Scene, world: &World) -> Companion {
    let body = &scene.bodies[ME];
    let thing = &world.things[ME];
    Companion {
        key: key(ME),
        place: Where { position: thing.position, space: Some(space(thing.room)) },
        package: Errand {
            is_made: chance(random, 3),
            is_alarm: false,
            finds_others: chance(random, 2),
            is_at_goal: false,
            stays_home: false,
            has_target: !chance(random, 4),
            distance: one_of(random, &[0.5, 64.0, 200.0, 400.0]),
        },
        is_waiting: chance(random, 40),
        is_with_player: chance(random, 3),
        can_swim: !chance(random, 5),
        may_swim: !chance(random, 5),
        only_swims: chance(random, 12),
        swims: body.swims,
        is_in_water: false,
        is_on_ground: body.is_on_ground,
        flies: chance(random, 8),
        is_drawn: body.is_drawn,
        is_on_furniture: chance(random, 4),
        is_turning: chance(random, 3),
        fights: chance(random, 3),
        behind_others: one_of(random, &[0.0, 0.0, 140.0]),
        mesh: body.on_mesh.map(|(place, _)| place),
        reminder: (body.level == 0 && chance(random, 2)).then(|| Reminder { has_words: chance(random, 2) }),
    }
}

/// Gives the game all that is so now.
fn say(random: &mut Random, mind: Mind, me: &mut Companion, package: Object, in_water: &[bool; PEOPLE]) {
    const IN_WATER: u32 = 1 << 18;
    let kind = one_of(random, &[Kind::Follow, Kind::Follow, Kind::Alarm, Kind::Accompany]);
    let place_kind = one_of(random, &[0_usize, 1, 2, 3, 6, 7]);
    let (has_place, is_there) = (chance(random, 2), chance(random, 3));
    me.package.is_alarm = kind == Kind::Alarm;
    me.package.is_at_goal = kind == Kind::Follow && has_place && is_there && [0, 1, 6].contains(&place_kind);
    let (greets, comes_closer, is_home) = (!chance(random, 3), !chance(random, 3), !chance(random, 3));
    me.package.stays_home = me.package.is_made && greets && comes_closer && is_home;
    write(package, 0x20, if me.is_waiting { 1_u32 << 16 } else { 0 });
    write(package, 0x24, kind.number());
    write(package, 0x38, if has_place { room(4) } else { 0 });
    write(package, 0x40, if me.package.has_target { room(4) } else { 0 });
    write(mind.process, 0x20, package);
    write(mind.process, 0x3c, u32::from(comes_closer) << 9 | u32::from(greets));
    write(mind.high, 0x570, false);
    for (&person, &is_in_water) in things().objects.iter().zip(in_water) {
        write(person, 0x2d0, if is_in_water { IN_WATER } else { 0 });
    }
    me.is_in_water = in_water[ME];
    write(mind.object, 0x300, mind.process);
    write(mind.object, 0x328, if me.fights { room(1) } else { 0 });
    answer(0x1_40e2_a710, package);
    answer(0x1_40ea_2270, me.is_with_player.into());
    answer(0x1_4071_7cf0, me.package.is_made.into());
    answer(0x1_4072_9520, if me.package.finds_others { one_of(random, &[1, 2, 4]) } else { one_of(random, &[0, 3]) });
    answer(0x1_40d7_19e0, me.can_swim.into());
    answer(0x1_40d7_2600, me.may_swim.into());
    answer(0x1_40d7_19a0, me.only_swims.into());
    answer(0x1_403a_f7b0, is_home.into());
    answer(0x1_40d7_9b00, me.is_on_furniture.into());
    answer(0x1_4072_6610, place_kind);
    answer(IS_AT_GOAL, is_there.into());
    answer(0x1_40e7_2bb0, usize::from(chance(random, 2)));
    answer(0x1_40d7_1a40, me.flies.into());
    answer(0x1_40d9_a110, me.reminder.is_some().into());
    if me.reminder == Some(Reminder { has_words: true }) && chance(random, 2) {
        // The mind says that there is something to say, and no topic does.
        write(mind.high, 0x570, true);
    }
    // Where the navigation meshes are found.
    let all = room(8);
    let map = fake(1, &[(0x10, instead::mesh as *const c_void)]);
    write(all, 0x20, read::<Object>(map, 0));
    answer(0x1_400f_de70, all);
}

/// Whom they follow, as ours knows it.
fn target_of(place: usize, scene: &Scene, world: &World, in_water: &[bool; PEOPLE]) -> Target {
    let (thing, body) = (&world.things[place], &scene.bodies[place]);
    Target {
        reference: key(place),
        place: Where { position: thing.position, space: Some(space(thing.room)) },
        heading: read(things().objects[place], 0xc8),
        is_deleted: thing.is_deleted,
        is_disabled: thing.is_disabled,
        is_carried: lock(&CARRIED)[place],
        is_dead: body.is_dead,
        person: Some(Leader {
            swims: body.swims,
            is_in_water: in_water[place],
            is_on_ground: body.is_on_ground,
            is_far_away: body.level == 3,
            is_down: body.is_down,
            is_drawn: body.is_drawn,
            is_moving: body.is_moving,
            movement: Movement::from_bits_retain(body.movement),
            height: body.height,
            water: body.water,
            on_mesh: body.on_mesh.map(|(place, _)| place),
        }),
    }
}

/// How often each thing happened, by its name.
fn count(counts: &mut std::collections::BTreeMap<String, usize>, did: &[Did]) {
    for deed in did {
        let text = format!("{deed:?}");
        let name: String = text.chars().take_while(|letter| letter.is_alphabetic() || *letter == '(').collect();
        *counts.entry(name).or_default() += 1;
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_follow_the_same_in_sight() {
    const FOLLOW: usize = 0x1_40e4_ea40;
    const NEW_TRAIL: usize = 0x1_400b_eae0;
    const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
    const LAST_SEEN: usize = 0xe8;
    const UNSEEN: usize = 0x414;

    let mut counts = std::collections::BTreeMap::new();
    let mut steps = 0;
    let mut game = stage();
    with_stubs(&mut game, &follow_stubs(), |game| {
        with_minds(game, |game, mind| {
            let package = fake(0x20, &[(0x250, stub::<IS_AT_GOAL> as *const c_void)]);
            for seed in seeds(1200) {
                let mut random = Random::new(seed);
                let random = &mut random;
                let mut world = World::new(random);
                let trail = room(8);
                call!(game, NEW_TRAIL, fn(Object) -> Object, trail);
                *lock(&TRAIL) = trail;
                let mut memory = Memory::default();
                write(mind.middle, LAST_SEEN, [0.0_f32; 3]);
                write(mind.middle, UNSEEN, 0.0_f32);
                let mut place = one_of(random, &[PLAYER, PLAYER, 2, 3, ME]);
                for step in 0..30 {
                    world.change(random);
                    for thing in &mut world.things {
                        thing.is_gone = false;
                        (thing.is_deleted, thing.is_disabled) = (chance(random, 25), chance(random, 25));
                    }
                    (world.things[ME].is_deleted, world.things[ME].is_disabled) = (false, false);
                    if chance(random, 2) {
                        // Close to each other, and to where the trail begins.
                        let near = memory.trail.next().map_or(world.things[place].position, |step| step.start.position);
                        world.things[ME].position = near + Vec3::new(random.between(-90.0, 90.0), 9.0, -40.0);
                    }
                    if chance(random, 12) {
                        place = random.below(PEOPLE as u32) as usize;
                    }
                    apply(&world);
                    let rooms = [0, 1].map(|wanted| {
                        let cell = things().objects.iter().zip(&world.things).find(|(_, thing)| thing.room == wanted);
                        cell.map_or(0, |(&object, _)| read(object, going::CELL))
                    });
                    if rooms.contains(&0) {
                        continue;
                    }
                    *lock(&ROOMS) = rooms;
                    reset();
                    for &person in &things().objects[..PEOPLE] {
                        write(person, 0xc8, random.between(-3.0, 3.0));
                    }
                    *lock(&CARRIED) = std::array::from_fn(|_| chance(random, 2));
                    let positions = std::array::from_fn(|place| world.things[place].position);
                    let mut scene = Scene::new(random, positions);
                    let in_water: [bool; PEOPLE] = std::array::from_fn(|_| chance(random, 6));
                    let mut me = any_companion(random, &scene, &world);
                    say(random, mind, &mut me, package, &in_water);
                    apply_bodies(&scene);
                    let found = (!chance(random, 12)).then_some(place);
                    let knows = found.is_some() && !chance(random, 6);
                    write(mind.process, TARGET, if knows { things().handles[place] } else { 0 });
                    let speeds = [random.between(50.0, 300.0), random.between(50.0, 300.0)];
                    let is_made = me.package.is_made;
                    *lock(&MORE) = Some(More { me, target: found, tempo: None, speeds, is_made });
                    *lock(&going::THEIRS) = Some(scene.clone());
                    let seconds = one_of(random, &[0.016, 0.5, 16.0]);
                    write(FRAME_SECONDS, 0, seconds);
                    let manner = Manner {
                        ends: chance(random, 2),
                        movement: chance(random, 3).then(|| Movement::from_bits_retain(one_of(random, &[0x41, 0x81]))),
                        pursues: chance(random, 3),
                    };
                    let movement = manner.movement.map_or(-1, |movement| i32::from(movement.bits()));
                    call!(
                        game,
                        FOLLOW,
                        fn(Object, Object, bool, i32, bool),
                        mind.process,
                        mind.object,
                        manner.ends,
                        movement,
                        manner.pursues
                    );
                    let their_deeds = theirs(|scene| std::mem::take(&mut scene.did));

                    let looked = std::cell::Cell::new(knows);
                    let target = || {
                        let is_known = looked.replace(true);
                        found.filter(|_| is_known).map(|place| target_of(place, &scene.clone(), &world, &in_water))
                    };
                    let mut ours = scene.clone();
                    me.follow(target, key(PLAYER), manner, seconds, &mut memory, &mut ours);
                    let our_deeds: Vec<Did> = ours.did.into_iter().map(without_loner).collect();
                    assert_eq!(our_deeds, their_deeds, "seed {seed}, {step}: {me:?} {manner:?}\n{scene:?}");
                    let (last, unseen): ([f32; 3], f32) = (read(mind.middle, LAST_SEEN), read(mind.middle, UNSEEN));
                    assert_eq!((memory.last_seen.to_array(), memory.unseen), (last, unseen), "seed {seed}, {step}");
                    assert_eq!(memory.trail.save(), trail_there(trail), "seed {seed}, {step}");
                    steps += memory.trail.save().steps.len();
                    count(&mut counts, &our_deeds);
                    scene.did.clear();
                }
            }
        });
    });
    println!("{counts:#?} {steps} steps");
    assert!(counts.len() >= 19 && counts.values().all(|&count| count > 30), "{counts:?}");
    assert!(steps > 1000, "{steps}");
}

/// The game does not say how far away who walks alone wants to be.
fn without_loner(did: Did) -> Did {
    match did {
        Did::Go(Move::KeepPace(Tempo { leader: None, .. })) => Did::Go(Move::KeepPace(ALONE)),
        other => other,
    }
}

#[test]
fn trails_turn_around_in_saves() {
    use f4_ai::packages::old::trail::{Footing, OnMesh};
    let at = |x, mesh| OnMesh { position: Vec3::X * x, mesh };
    let mut trail = Trail::default();
    trail.note(None, at(1.0, None));
    trail.note(Some(Footing::Ground), at(2.0, Some(FormId(7))));
    trail.note(Some(Footing::Water), at(3.0, None));
    trail.note(Some(Footing::Water), at(4.0, None));
    trail.note(Some(Footing::Ground), at(5.0, Some(FormId(8))));
    let first = Step { start: at(2.0, Some(FormId(7))), end: at(3.0, None), to: Footing::Water };
    let second = Step { start: at(4.0, None), end: at(5.0, Some(FormId(8))), to: Footing::Ground };
    assert_eq!(trail.next(), Some(&first));
    let mut loaded = Trail::load(&trail.save());
    assert_eq!(loaded.next(), Some(&second));
    loaded.advance();
    assert_eq!(loaded.next(), Some(&first));
    let _ = place_of;
}
