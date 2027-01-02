//! Grenades and mines against the game's. Physics moves them on both sides, so the test itself does.

use f4_core::{
    maths::{AngleOrder, rotation},
    random::Random,
};
use f4_forms::projectile::Projectile as Record;
use f4_gameplay::projectile::{Contact, Event, Projectile, Rules, Shot, State};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    FRAME_TIME, MINE_NOTICES, Precision, UPDATE, assert_same_state, launch_data,
    ours::{Around, seen_by_ours},
    pair, place, seconds_of_frame,
    stage::{self, Owner, at, bit, get, put},
    traits, walls,
};

/// What perks are asked about: how fast somebody throws.
const THROWS_FASTER: u32 = 0x67;

/// Calls a function of the game that only gets the projectile.
fn step(game: &Game, address: usize, projectile: usize) {
    // SAFETY: all addresses here are those of such functions.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(address)(projectile) };
}

/// Lets the game's grenade touch something, as `ReportCollision` does.
fn touch(game: &Game, projectile: usize, contact: &Contact, wall: usize) {
    const ADD_IMPACT: usize = 0x140fb9e50;
    let (owner, piece) = stage::STAGE.with_borrow(|stage| {
        let owner = match stage.walls[wall].owner {
            Owner::World => 0,
            Owner::Object(index) | Owner::Person(index) => stage.references[index],
        };
        (owner, stage.walls[wall].piece)
    });
    let creation = stage::zeros(0x40);
    put(creation, 0x0, contact.point.to_array());
    put(creation, 0x10, contact.normal.to_array());
    put(creation, 0x20, owner);
    put(creation, 0x28, contact.layer | 1 << 16);
    put(creation, 0x2c, wall as u32);
    put(creation, 0x30, piece);
    // SAFETY: the signature of `GrenadeProjectile::AddImpact`.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(ADD_IMPACT)(projectile, creation) };
}

#[test]
#[ignore = "needs the game's executable and files"]
fn grenades_and_mines_do_the_same() {
    const THROWN: u32 = if cfg!(debug_assertions) { 3_000 } else { 15_000 };
    const FRAMES: usize = 200;
    const CONSTRUCT: usize = 0x140fb8880;
    const PREPARE: usize = 0x140fba040;
    const INIT_PHYSICS: usize = 0x140fb8d80;
    const THROW: usize = 0x140fb9b10;
    const TURN_OFF: usize = 0x140fb98b0;
    const SET_OFF: usize = 0x140fb9d90;
    const LOADED: usize = 0xf0;
    /// Where the game counts the groups of collision, and a table for its fast square roots with the function that
    /// fills it.
    const GROUPS: usize = 0x1458e0ad8;
    const MAKE_TABLE: usize = 0x141bc5530;

    let mut game = game();
    stage::prepare(&mut game);
    stage::prepare_thrown(&mut game);
    put(GROUPS, 0, stage::zeros(0x100));
    // SAFETY: a function without arguments.
    unsafe { game.function::<unsafe extern "win64" fn()>(MAKE_TABLE)() };
    let known = [false, true].map(|is_person| [(); 4].map(|()| stage::reference(&game, is_person)));
    let mut random = Random::new(4);
    let mut kinds = std::collections::BTreeMap::<&str, usize>::new();
    for number in 0..THROWN {
        let pair = pair(&game, &mut random, &[Record::GRENADE]);
        let mut rules = Rules::default();
        // The original's setting stays as it is, but the age that is the limit would take too long.
        let lifetime = [0.0, 0.0, random.between(0.5, 3.0)][random.below(3) as usize];
        put(pair.form.address, 0x128, lifetime);
        let record = Record { lifetime, ..pair.record.clone() };
        let origin = place(&mut random, 5_000.0);
        let angles = [random.angle(), random.between(-1.4, 1.4)];
        let is_person = [random.below(3) > 0, random.below(2) == 0, random.below(2) == 0, true];
        let references: Vec<_> = (0..4).map(|index| known[usize::from(is_person[index])][index]).collect();
        for &reference in &references {
            put(reference, at::PLACE, (origin + place(&mut random, 400.0)).to_array());
        }
        let shooter = [None, Some(0), Some(0)][random.below(3) as usize];
        let is_planted = random.below(5) == 0;
        let target = is_planted.then_some(1);
        let address = |index: Option<usize>| index.map_or(0, |index| references[index]);

        let theirs = stage::zeros(0x280);
        let data = launch_data(&pair, origin, angles, address(shooter), address(target));
        // SAFETY: the signature of the constructor.
        unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(CONSTRUCT)(theirs, data) };
        let mut around = Around::new(&game, &is_person, references.clone());
        around.has_heights = true;
        around.walls = walls(&mut random, origin, place(&mut Random::new(number), 500.0), &is_person);
        around.traits = is_person.iter().map(|_| traits(&mut random)).collect();
        around.has_person_as_shooter = shooter.is_some_and(|index| is_person[index]);
        around.player_chance = [0.0, 50.0, 100.0][random.below(3) as usize];
        let body = stage::set(&game, around.walls.clone(), references.clone(), false);
        let speed_factor = random.between(0.5, 2.0);
        stage::STAGE.with_borrow_mut(|stage| {
            stage.traits.clone_from(&around.traits);
            stage.perks = vec![(MINE_NOTICES, 1, around.player_chance), (THROWS_FASTER, 0, speed_factor)];
            stage.shooter = stage::handle(&game, address(shooter));
            stage.with_model = theirs;
            stage.flying = theirs;
            stage.has_grenade = true;
        });
        let people: Vec<_> = (0..3).filter(|&index| is_person[index]).map(|index| references[index]).collect();
        stage::meet(&game, &people, references[3]);
        stage::place_body(body, origin);
        stage::turn_model(&rotation::from_angles(AngleOrder::Zxy, Vec3::new(angles[1], 0.0, angles[0])));
        let has_explosion = random.below(3) > 0;
        let damage = [0.0, 10.0][random.below(2) as usize];
        put(theirs, at::CELL, stage::cell());
        put(theirs, at::BODY, body);
        put(theirs, at::DAMAGE, damage);
        put(theirs, at::TARGET, target.map_or(0, |index| stage::handle(&game, references[index])));
        put(theirs, at::EXPLOSION, if has_explosion { around.explosion } else { 0 });
        put(theirs, LOADED, stage::zeros(0x40));
        let mut state = State::empty();
        if is_planted {
            state |= State::PLANTED;
            put(theirs, at::FLAGS, bit::PLANTED);
        }
        step(&game, PREPARE, theirs);
        put(theirs, at::FLAGS, get::<u64>(theirs, at::FLAGS) | bit::IS_LOADED);
        if record.flags & Record::HAS_OTHER_TRIGGER == 0 || record.explosion_distance <= 0.0 {
            put(theirs, at::TIMER, record.explosion_time);
        }
        let mut own_random = game.random(number);
        if is_planted {
            // `SpawnProjectileInInventory` sets this after everything else.
            put(theirs, at::TIMER, rules.mines.pocket_time);
        } else {
            step(&game, INIT_PHYSICS, theirs);
            step(&game, THROW, theirs);
        }
        step(&game, crate::RESET_VELOCITY, theirs);

        let design = around.design(&record, has_explosion);
        let is_faster = around.has_person_as_shooter && !design.is_mine() && !is_planted;
        let shot = Shot {
            speed_factor: if is_faster { speed_factor } else { 1.0 },
            ..around.shot(origin, angles, shooter, target, damage, state)
        };
        let mut events = Vec::<Event>::new();
        let seconds = seconds_of_frame(&mut random);
        // SAFETY: a number of the game.
        unsafe { *game.global(FRAME_TIME) = seconds };
        // In the game it is 90 seconds.
        rules.grenades.longest_age = 2.5;
        put(stage::GRENADE_AGE, 0, rules.grenades.longest_age);
        let mut ours = Projectile::launch(design, &shot, &mut around.moment(0.0, &rules, &mut own_random, &mut events))
            .expect("a grenade");
        let touches_at = [0, 0, random.below(60) as usize, usize::MAX][random.below(4) as usize];
        for frame in 0..FRAMES {
            let case = format!(
                "grenade {number}, frame {frame}, flags {:x}, {shooter:?} of {is_person:?}, {state:?}, {design:?}",
                record.flags
            );
            // Physics moves it.
            if !is_planted {
                let moved = get::<[f32; 3]>(theirs, at::PLACE).map(|place| place + random.between(-5.0, 5.0));
                put(theirs, at::PLACE, moved);
                ours.position = Vec3::from_array(moved);
            }
            if frame == touches_at && !around.walls.is_empty() {
                let wall = random.below(around.walls.len() as u32) as usize;
                let contact = around.contact(wall, ours.position);
                touch(&game, theirs, &contact, wall);
                ours.touch(&contact, &mut around.moment(seconds, &rules, &mut own_random, &mut events));
            }
            match random.below(150) {
                0 => {
                    // SAFETY: the signature of `TurnOff`.
                    let is_off = unsafe {
                        let turn_off: unsafe extern "win64" fn(usize, usize, bool) -> bool = game.function(TURN_OFF);
                        turn_off(theirs, 0, true)
                    };
                    assert_eq!(ours.disarm(), is_off, "{case}");
                }
                1 => {
                    step(&game, SET_OFF, theirs);
                    ours.set_off();
                }
                _ => {}
            }
            // SAFETY: the signature of `Update`.
            unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(theirs, stage::cell()) };
            ours.update(&mut around.moment(seconds, &rules, &mut own_random, &mut events));
            let ours_seen = seen_by_ours(&around, &events);
            events.clear();
            let theirs_seen = stage::seen();
            // For a bounce, the original takes square roots from a table that is off by up to 0.5 %, for the way and
            // twice for the surface. The model is turned with sines of ours, in another order.
            let precision = Precision::Near(if frame == touches_at { 0.02 } else { 1e-5 });
            precision.assert_same_events(&ours_seen, &theirs_seen, &case);
            assert_same_state(&ours, theirs, Precision::Exact, &case);
            for seen in &ours_seen {
                *kinds.entry(seen.kind().0).or_default() += 1;
            }
            if ours.is_finished() {
                break;
            }
        }
    }
    println!("{kinds:?}");
    for kind in ["Ended", "Exploded", "Blinked", "Thrown", "Spun", "Damped", "Parted", "Noticed", "Hurt", "Shown"] {
        assert!(kinds.get(kind).is_some_and(|&count| count > 20), "{kind} is not tested: {kinds:?}");
    }
}
