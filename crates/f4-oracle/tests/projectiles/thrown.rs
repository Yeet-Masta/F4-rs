//! Grenades and mines against the game's. Physics moves them on both sides, so the test itself does.

use std::collections::BTreeMap;

use f4_core::{
    maths::{AngleOrder, rotation},
    random::Random,
};
use f4_forms::projectile::Projectile as Record;
use f4_gameplay::projectile::{Contact, Event, Projectile, Rules, Shot, State};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    FRAME_TIME, MINE_NOTICES, Precision, assert_same_state, call, construct, launch_data,
    ours::{Around, seen_by_ours},
    pair, place, seconds_of_frame,
    stage::{self, Owner, Seen, at, bit, get, put},
    traits, update, walls,
};

/// What perks are asked about: how fast somebody throws.
const THROWS_FASTER: u32 = 0x67;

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

/// A grenade or a mine of the original and of ours. Physics moves them on both sides, so the test does.
struct Thrown {
    flags: u32,
    around: Around,
    theirs: usize,
    ours: Projectile,
    /// The random numbers that the original gets, too.
    random: Random,
    rules: Rules,
    /// Whether somebody put it into a pocket.
    is_planted: bool,
}

impl Thrown {
    /// Throws one. `known` are four objects and four people.
    fn begin(game: &Game, number: u32, known: &[[usize; 4]; 2], random: &mut Random) -> Self {
        const CONSTRUCT: usize = 0x140fb8880;
        const LIFETIME: usize = 0x128;

        let pair = pair(game, random, &[Record::GRENADE]);
        // The original's setting stays as it is, but the age that is the limit would take too long.
        let lifetime = [0.0, 0.0, random.between(0.5, 3.0)][random.below(3) as usize];
        put(pair.form.address, LIFETIME, lifetime);
        let record = Record { lifetime, ..pair.record.clone() };
        let origin = place(random, 5_000.0);
        let angles = [random.angle(), random.between(-1.4, 1.4)];
        let is_person = [random.below(3) > 0, random.below(2) == 0, random.below(2) == 0, true];
        let references: Vec<_> = (0..4).map(|index| known[usize::from(is_person[index])][index]).collect();
        for &reference in &references {
            put(reference, at::PLACE, (origin + place(random, 400.0)).to_array());
        }
        let shooter = [None, Some(0), Some(0)][random.below(3) as usize];
        let is_planted = random.below(5) == 0;
        let target = is_planted.then_some(1);
        let address = |index: Option<usize>| index.map_or(0, |index| references[index]);
        let theirs = construct(game, CONSTRUCT, launch_data(&pair, origin, angles, address(shooter), address(target)));

        let around = Around {
            has_heights: true,
            walls: walls(random, origin, place(&mut Random::new(number), 500.0), &is_person),
            traits: is_person.iter().map(|_| traits(random)).collect(),
            has_person_as_shooter: shooter.is_some_and(|index| is_person[index]),
            player_chance: [0.0, 50.0, 100.0][random.below(3) as usize],
            ..Around::new(game, &is_person, references.clone())
        };
        let speed_factor = random.between(0.5, 2.0);
        set_stage(game, &around, theirs, address(shooter), speed_factor);
        stage::turn_model(&rotation::from_angles(AngleOrder::Zxy, Vec3::new(angles[1], 0.0, angles[0])));
        let has_explosion = random.below(3) > 0;
        let damage = [0.0, 10.0][random.below(2) as usize];
        put(theirs, at::DAMAGE, damage);
        put(theirs, at::TARGET, target.map_or(0, |index| stage::handle(game, references[index])));
        put(theirs, at::EXPLOSION, if has_explosion { around.explosion } else { 0 });
        let mut rules = Rules::default();
        // In the game it is 90 seconds.
        rules.grenades.longest_age = 2.5;
        let mut own_random = game.random(number);
        throw(game, theirs, &record, is_planted.then_some(rules.mines.pocket_time));

        let design = around.design(&record, has_explosion);
        let is_faster = around.has_person_as_shooter && !design.is_mine() && !is_planted;
        let state = if is_planted { State::PLANTED } else { State::empty() };
        let shot = Shot {
            speed_factor: if is_faster { speed_factor } else { 1.0 },
            ..around.shot(origin, angles, shooter, target, damage, state)
        };
        let mut events = Vec::new();
        let ours = Projectile::launch(design, &shot, &mut around.moment(0.0, &rules, &mut own_random, &mut events))
            .expect("a grenade");
        let mut kept = Self { flags: record.flags, around, theirs, ours, random: own_random, rules, is_planted };
        let seen = kept.compare(&events, Precision::Near(1e-5), &format!("grenade {number} when thrown"));
        assert!(is_planted || seen.iter().any(|seen| matches!(seen, Seen::Thrown { .. })), "{seen:?}");
        kept
    }

    /// Lets a frame pass on both sides, and compares them. Gives back what happened.
    fn advance(&mut self, game: &Game, seconds: f32, touches: bool, random: &mut Random, case: &str) -> Vec<Seen> {
        let mut events = Vec::new();
        if !self.is_planted {
            // Physics moves it.
            let moved = get::<[f32; 3]>(self.theirs, at::PLACE).map(|place| place + random.between(-5.0, 5.0));
            put(self.theirs, at::PLACE, moved);
            self.ours.position = Vec3::from_array(moved);
        }
        if touches && !self.around.walls.is_empty() {
            let wall = random.below(self.around.walls.len() as u32) as usize;
            let contact = self.around.contact(wall, self.ours.position);
            touch(game, self.theirs, &contact, wall);
            self.ours.touch(&contact, &mut self.around.moment(seconds, &self.rules, &mut self.random, &mut events));
        }
        self.meddle(game, random, case);
        update(game, self.theirs);
        self.ours.update(&mut self.around.moment(seconds, &self.rules, &mut self.random, &mut events));
        // For a bounce, the original takes square roots from a table that is off by up to 0.5 %, for the way and
        // twice for the surface. The model is turned with sines of ours, in another order.
        self.compare(&events, Precision::Near(if touches { 0.02 } else { 1e-5 }), case)
    }

    /// Now and then somebody disarms it or sets it off.
    fn meddle(&mut self, game: &Game, random: &mut Random, case: &str) {
        const TURN_OFF: usize = 0x140fb98b0;
        const SET_OFF: usize = 0x140fb9d90;
        match random.below(150) {
            0 => {
                // SAFETY: the signature of `TurnOff`.
                let is_off = unsafe {
                    let turn_off: unsafe extern "win64" fn(usize, usize, bool) -> bool = game.function(TURN_OFF);
                    turn_off(self.theirs, 0, true)
                };
                assert_eq!(self.ours.disarm(), is_off, "{case}");
            }
            1 => {
                call(game, SET_OFF, self.theirs);
                self.ours.set_off();
            }
            _ => {}
        }
    }

    fn compare(&mut self, events: &[Event], precision: Precision, case: &str) -> Vec<Seen> {
        let seen = seen_by_ours(&self.around, events);
        precision.assert_same_events(&seen, &stage::seen(), case);
        assert_same_state(&self.ours, self.theirs, Precision::Exact, case);
        seen
    }
}

/// Gives the original the same table as ours.
fn set_stage(game: &Game, around: &Around, theirs: usize, shooter: usize, speed_factor: f32) {
    let references = &around.references;
    let body = stage::set(game, around.walls.clone(), references.clone(), false);
    stage::STAGE.with_borrow_mut(|stage| {
        stage.traits.clone_from(&around.traits);
        stage.perks = vec![(MINE_NOTICES, 1, around.player_chance), (THROWS_FASTER, 0, speed_factor)];
        stage.shooter = stage::handle(game, shooter);
        stage.with_model = theirs;
        stage.flying = theirs;
        stage.has_grenade = true;
    });
    let people: Vec<_> = (0..3).filter(|&index| around.is_person[index]).map(|index| references[index]).collect();
    stage::meet(game, &people, references[3]);
    stage::place_body(body, Vec3::from_array(get(theirs, at::PLACE)));
    put(theirs, at::CELL, stage::cell());
    put(theirs, at::BODY, body);
}

/// Lets the original's fly, or lie in a pocket for that many seconds.
fn throw(game: &Game, theirs: usize, record: &Record, pocket_time: Option<f32>) {
    const PREPARE: usize = 0x140fba040;
    const INIT_PHYSICS: usize = 0x140fb8d80;
    const THROW: usize = 0x140fb9b10;
    const LOADED: usize = 0xf0;

    put(theirs, LOADED, stage::zeros(0x40));
    if pocket_time.is_some() {
        put(theirs, at::FLAGS, bit::PLANTED);
    }
    call(game, PREPARE, theirs);
    put(theirs, at::FLAGS, get::<u64>(theirs, at::FLAGS) | bit::IS_LOADED);
    if record.flags & Record::HAS_OTHER_TRIGGER == 0 || record.explosion_distance <= 0.0 {
        put(theirs, at::TIMER, record.explosion_time);
    }
    if let Some(seconds) = pocket_time {
        // `SpawnProjectileInInventory` sets this after everything else.
        put(theirs, at::TIMER, seconds);
    } else {
        call(game, INIT_PHYSICS, theirs);
        call(game, THROW, theirs);
    }
    call(game, crate::RESET_VELOCITY, theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn grenades_and_mines_do_the_same() {
    const THROWN: u32 = if cfg!(debug_assertions) { 3_000 } else { 15_000 };
    const FRAMES: usize = 200;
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
    let mut kinds = BTreeMap::<&str, usize>::new();
    for number in 0..THROWN {
        let mut thrown = Thrown::begin(&game, number, &known, &mut random);
        put(stage::GRENADE_AGE, 0, thrown.rules.grenades.longest_age);
        let seconds = seconds_of_frame(&mut random);
        // SAFETY: a number of the game.
        unsafe { *game.global(FRAME_TIME) = seconds };
        let touches_at = [0, 0, random.below(60) as usize, usize::MAX][random.below(4) as usize];
        for frame in 0..FRAMES {
            let case = format!("grenade {number}, frame {frame}, flags {:x}, {:?}", thrown.flags, thrown.around);
            // Only the first touch counts.
            let touches = frame == touches_at || (frame > touches_at && random.below(20) == 0);
            for seen in thrown.advance(&game, seconds, touches, &mut random, &case) {
                *kinds.entry(seen.kind().0).or_default() += 1;
            }
            if thrown.ours.is_finished() {
                break;
            }
        }
    }
    println!("{kinds:?}");
    for kind in ["Ended", "Exploded", "Blinked", "Thrown", "Damped", "Parted", "Noticed", "Hurt", "Shown"] {
        assert!(kinds.get(kind).is_some_and(|&count| count > 20), "{kind} is not tested: {kinds:?}");
    }
}
