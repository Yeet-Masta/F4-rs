//! Where people aim, and from where they shoot and look.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::combat::actor::facing::{ArmLimits, Facing, MuzzleGrid, MuzzlePlaces, Spot, StancePlaces, eyes, in_world};
use f4_core::random::Random;
use f4_oracle::game::Game;
use glam::{Vec2, Vec3};

use super::{
    crowd::{Crowd, place, process},
    enmity::cases,
    entries::{Functions, with_stand_ins},
    town::{Object, call, read, write, zeroed},
};

/// What the stand-ins answer.
#[derive(Clone, Copy, Default)]
struct Stage {
    facing: Facing,
    limits: ArmLimits,
    own_height: f32,
    eye_height: f32,
}

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
}

fn stage() -> Stage {
    STAGE.with_borrow(|stage| *stage)
}

extern "win64" fn rotation(_: Object, to: &mut Vec3) -> &mut Vec3 {
    *to = stage().facing.body;
    to
}

extern "win64" fn looking(_: Object) -> f32 {
    stage().facing.look.y
}

extern "win64" fn heading(_: Object) -> f32 {
    stage().facing.look.x
}

extern "win64" fn is_third_person(_: Object) -> bool {
    !stage().facing.is_first_person
}

extern "win64" fn own_height(_: Object) -> f32 {
    stage().own_height
}

extern "win64" fn eye_height(_: Object) -> f32 {
    stage().eye_height
}

fn answer(value: Option<f32>, to: &mut f32) -> bool {
    *to = value.unwrap_or(*to);
    value.is_some()
}

extern "win64" fn graph_float(_: Object, variable: u32, to: &mut f32) -> bool {
    let Stage { facing, limits, .. } = stage();
    let value = match variable {
        0x16 => facing.arms[0],
        0x17 => facing.arms[1],
        0x1d => limits.sides[0],
        0x1e => limits.sides[1],
        _ => unreachable!("a variable that nobody knows: {variable:#x}"),
    };
    answer(value, to)
}

extern "win64" fn graph_bool(_: Object, variable: u32, to: &mut bool) -> bool {
    let limits = stage().limits;
    let value = match variable {
        0x1f => Some(limits.can_aim),
        0x20 => limits.aims_now,
        _ => unreachable!("a variable that nobody knows: {variable:#x}"),
    };
    *to = value.unwrap_or(*to);
    value.is_some()
}

extern "win64" fn graph_named(_: Object, name: Object, to: &mut f32) -> bool {
    /// Where the game has the name of how far the arms reach down. That for up is the only other one.
    const DOWN: usize = 0x1_458d_5288;
    let [down, up] = stage().limits.heights;
    answer(if name == DOWN { down } else { up }, to)
}

fn functions(crowd: &Crowd) -> Functions {
    /// Where an actor has their movements and their stance, and where the tables have these functions.
    const GRAPH: usize = 0x48;
    const STATE: usize = 0x128;
    let mut all: Functions =
        vec![(0x1_40d7_0650, rotation as *const c_void), (0x1_40d9_8240, looking as *const c_void)];
    for who in [0, 1] {
        let table = |place: usize| read::<Object>(crowd.address(who), place);
        let own = [
            (table(0), 0x638, heading as *const c_void),
            (table(0), 0x470, is_third_person as *const c_void),
            (table(0), 0x6e8, own_height as *const c_void),
            (table(STATE), 0x80, eye_height as *const c_void),
            (table(GRAPH), 0x80, graph_float as *const c_void),
            (table(GRAPH), 0x88, graph_bool as *const c_void),
            (table(GRAPH), 0x98, graph_named as *const c_void),
        ];
        for (table, place, function) in own {
            let address = read(table, place);
            if all.iter().all(|&(other, _)| other != address) {
                all.push((address, function));
            }
        }
    }
    all
}

fn vector(random: &mut Random, most: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-most, most)))
}

fn make_up(is_player: bool, random: &mut Random) -> (Facing, ArmLimits) {
    let tilt = if random.below(2) == 0 { Vec3::ZERO } else { vector(random, 1.5) };
    let body = Vec3 { z: random.between(-3.2, 6.4), ..tilt };
    let mut known = |most: f32| (random.below(8) != 0).then(|| random.between(-most, most));
    let arms = [known(1.5), known(1.5)];
    let limits = ArmLimits {
        sides: [known(90.0), known(90.0)],
        heights: [known(90.0), known(90.0)],
        can_aim: random.below(4) != 0,
        aims_now: [None, Some(true), Some(true), Some(false)][random.below(4) as usize],
    };
    let facing = Facing {
        body,
        look: Vec2::new(body.z, random.between(-1.5, 1.5)),
        arms,
        is_immobile: random.below(4) == 0,
        is_first_person: is_player && random.below(2) == 0,
    };
    (facing, limits)
}

/// Whether two numbers are the same but for the order in which a matrix was multiplied.
fn is_same(ours: f32, theirs: f32) -> bool {
    (ours - theirs).abs() <= 2e-5 * ours.abs().max(1.0)
}

fn assert_same(ours: Vec3, theirs: Vec3, about: &str) {
    let is_near = (ours - theirs).abs().max_element() <= 1e-5 * ours.abs().max_element().max(1.0);
    assert!(is_near, "{ours} and {theirs}: {about}");
}

/// Whether two headings are the same, of which one may be a full turn more.
fn assert_heading(ours: f32, theirs: f32, about: &str) {
    let turn = (ours - theirs).rem_euclid(std::f32::consts::TAU);
    assert!(turn.min(std::f32::consts::TAU - turn) < 2e-3, "{ours} and {theirs}: {about}");
}

/// Lets the game have these places for the stance in which everybody stands, and gives ours.
fn make_places(who: Object, random: &mut Random) -> (Option<MuzzlePlaces>, Option<StancePlaces>) {
    /// What the game has for somebody who stands as usual, and for somebody who sneaks.
    const KEYS: [u32; 2] = [1, 0];
    let muzzle = (random.below(8) != 0).then(|| {
        let [columns, rows] = [(); 2].map(|()| random.below(5) as usize);
        let grid = MuzzleGrid {
            first: Vec2::new(random.between(-60.0, 0.0), random.between(-60.0, 0.0)),
            step: Vec2::new(random.between(10.0, 40.0), random.between(10.0, 40.0)),
            rows,
            places: (0..columns * rows).map(|_| vector(random, 100.0)).collect(),
        };
        MuzzlePlaces { ahead: vector(random, 100.0), around: (columns * rows > 0).then_some(grid) }
    });
    let spots = (random.below(8) != 0)
        .then(|| StancePlaces([(); 3].map(|()| if random.below(5) == 0 { Vec3::ZERO } else { vector(random, 120.0) })));

    let middle: Object = read(read(who, place::PROCESS), process::MIDDLE);
    let form = zeroed(0x400);
    write(form, 0x1a, 0x2b_u8);
    let data = zeroed(0x60);
    write(data, 8, 0x1000_u32);
    let list = zeroed(0x60);
    for (place, key) in KEYS.into_iter().enumerate() {
        write(list, place * 0x30, key);
    }
    if let Some(MuzzlePlaces { ahead, around }) = &muzzle {
        let own = list + 0x38;
        write(own, 0, *ahead);
        if let Some(MuzzleGrid { first, step, rows, places }) = around {
            write(own, 0xc, [(places.len() / rows) as u8, *rows as u8]);
            write(own, 0x10, [*first, *step]);
            write(own, 0x20, places.clone().leak().as_ptr().expose_provenance());
        }
    }
    write(data, 0x40, list);
    write(data, 0x50, if muzzle.is_some() { 2_u32 } else { 1 });
    let item = zeroed(0x30);
    write(item, 0, form);
    write(item, 0x18, 0_u32);
    write(item, 0x20, data);
    write(middle, 0x288, item);
    write(middle, 0x298, 1_u32);

    let list = zeroed(0x50);
    for (place, key) in KEYS.into_iter().enumerate() {
        write(list, place * 0x28, key);
    }
    write(list, 0x28 + 4, spots.unwrap_or_default().0);
    write(middle, 0x358, list);
    write(middle, 0x368, if spots.is_some() { 2_u32 } else { 1 });
    (muzzle, spots)
}

#[test]
#[ignore = "needs the game's files"]
fn people_aim_the_same_way() {
    let random = &mut Random::new(3);
    let mut crowd = Crowd::new(random);
    let functions = functions(&crowd);
    let addresses = [0, 1].map(|who| crowd.address(who));
    for who in addresses {
        const MORE_POSTURE: usize = 0x134;
        write(who, MORE_POSTURE, 0_u32);
    }
    let pointer: *mut Game = &mut *crowd.town.game;
    with_stand_ins(pointer, &functions, &mut || {
        // SAFETY: nobody else uses the game now.
        let game = unsafe { &*pointer };
        for _ in 0..cases(20_000) {
            let is_player = random.below(3) == 0;
            let who = addresses[usize::from(!is_player)];
            let (facing, limits) = make_up(is_player, random);
            let (own_height, eye_height) = (random.between(50.0, 120.0), random.between(50.0, 120.0));
            STAGE.set(Stage { facing, limits, own_height, eye_height });
            /// Where a reference has how it is turned, and where it is.
            const ROTATION: usize = 0xc0;
            const PLACE: usize = 0xd0;
            let feet = vector(random, 3_000.0);
            write(who, ROTATION, facing.body);
            write(who, PLACE, feet);
            const IS_IMMOBILE: u32 = 1 << 9;
            let flags = read::<u32>(who, place::FORM_FLAGS) & !IS_IMMOBILE;
            write(who, place::FORM_FLAGS, flags | if facing.is_immobile { IS_IMMOBILE } else { 0 });
            let about = format!("{facing:?}");

            let heading = call!(game, 0x1_40db_6ec0, fn(Object) -> f32, who);
            let is_upwards = facing.body.x != 0.0 && facing.aim().truncate().length() < 0.02;
            if !is_upwards {
                assert_heading(facing.heading(), heading, &about);
            }
            let rise = call!(game, 0x1_40db_7010, fn(Object) -> f32, who);
            assert!((facing.rise() - rise).abs() < 2e-3, "{} and {rise}: {about}", facing.rise());
            let mut aim = Vec3::ZERO;
            call!(game, 0x1_40db_71e0, fn(Object, &mut Vec3), who, &mut aim);
            assert_same(facing.aim(), aim, &about);
            let mut arms = Vec2::ZERO;
            let [x, y] = arms.as_mut();
            let is_known = call!(game, 0x1_40db_6de0, fn(Object, &mut f32, &mut f32) -> bool, who, x, y);
            assert_eq!(facing.arms(), is_known.then_some(arms), "{about}");

            let mut sides = [7.0_f32; 2];
            let [left, right] = &mut sides;
            let has = call!(game, 0x1_40db_76c0, fn(Object, &mut f32, &mut f32) -> bool, who, left, right);
            assert_eq!(limits.reach(), has.then_some(sides), "{limits:?}");
            assert!(has || sides == [0.0; 2]);
            let (mut all, mut others) = ([7.0_f32; 2], [7.0_f32; 2]);
            let ([left, right], [down, up]) = (&mut all, &mut others);
            let has = call!(
                game,
                0x1_40db_7880,
                fn(Object, &mut f32, &mut f32, &mut f32, &mut f32) -> bool,
                who,
                left,
                right,
                down,
                up
            );
            assert_eq!(limits.whole_reach(), has.then_some([all, others]), "{limits:?}");

            let (muzzle, spots) = make_places(who, random);
            check_places(game, who, &facing, muzzle.as_ref(), spots.as_ref(), random);
        }
    });
}

/// Compares from where somebody shoots and looks.
fn check_places(
    game: &Game,
    who: Object,
    facing: &Facing,
    muzzle: Option<&MuzzlePlaces>,
    spots: Option<&StancePlaces>,
    random: &mut Random,
) {
    let Stage { own_height, eye_height, .. } = stage();
    let is_mirrored = random.below(2) == 0;
    let stance = [0, 0, u8::from(is_mirrored)];
    let arms = Vec2::new(random.between(-1.5, 1.5), random.between(-1.5, 1.5));
    let eyes_at = spots.map_or(0.0, |spots| spots.height(Spot::Height));
    let ours = muzzle.map(|muzzle| {
        if facing.is_first_person {
            muzzle.place_before_eyes(arms, is_mirrored, eyes_at, own_height)
        } else {
            muzzle.place(arms, is_mirrored)
        }
    });
    let mut theirs = Vec3::ONE;
    let has = call!(
        game,
        0x1_40e0_45e0,
        fn(Object, u32, &[u8; 3], &Vec2, &mut Vec3) -> bool,
        who,
        0,
        &stance,
        &arms,
        &mut theirs
    );
    assert_eq!(ours.is_some(), has);
    let about = format!("{muzzle:?} {arms} {is_mirrored} {facing:?}");
    assert_same(ours.unwrap_or_default(), theirs, &about);
    for (place, address) in [(0, 0x1_40e0_4a80_usize), (2, 0x1_40e0_4b60)] {
        // SAFETY: the signature of both functions.
        let offset = unsafe {
            game.function::<unsafe extern "win64" fn(Object, u32, &[u8; 3]) -> f32>(address)(who, 0, &stance)
        };
        let ahead = muzzle.map_or(Vec3::ZERO, |muzzle| muzzle.ahead);
        let ahead = if is_mirrored { Vec3 { x: -ahead.x, ..ahead } } else { ahead };
        assert_eq!(ahead[place], offset);
    }

    let feet: Vec3 = read(who, 0xd0);
    for spot in [Spot::Height, Spot::Second, Spot::Eyes] {
        let ours = spots.and_then(|spots| spots.place(spot, is_mirrored)).map(|it| in_world(it, feet, facing.body));
        let mut theirs = Vec3::ZERO;
        let has = call!(
            game,
            0x1_40e0_4c40,
            fn(Object, u32, &[u8; 3], &Vec3, &Vec3, &mut Vec3) -> bool,
            who,
            spot as u32,
            &stance,
            &feet,
            &facing.body,
            &mut theirs
        );
        assert_eq!(ours.is_some(), has, "{spots:?}");
        assert_same(ours.unwrap_or_default(), theirs, "a spot");
        let height = call!(game, 0x1_40e0_4dd0, fn(Object, u32, &[u8; 3]) -> f32, who, spot as u32, &stance);
        assert!(is_same(spots.map_or(0.0, |spots| spots.height(spot)), height));
    }
    let mut theirs = Vec3::ZERO;
    call!(
        game,
        0x1_40e0_4e40,
        fn(Object, &[u8; 3], &Vec3, &Vec3, &mut Vec3),
        who,
        &stance,
        &feet,
        &facing.body,
        &mut theirs
    );
    assert_same(eyes(spots, is_mirrored, eye_height, feet, facing.body), theirs, "the eyes");
}
