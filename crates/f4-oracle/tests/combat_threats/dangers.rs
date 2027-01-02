//! Threats: how they come, move and end, whom they reach, and what saves have of them.

use std::{collections::BTreeMap, f32::consts::TAU, ffi::c_void, sync::Mutex};

use f4_ai::combat::{
    shapes::{CapsuleSizes, Segment, Shape, Solid, Sweep},
    state::ThreatId,
    threat::{Blow, Mover, Shooter, Shot, Threat, ThreatSettings, Threats, Watcher, score},
};
use f4_core::{maths::Sphere, random::Random};
use f4_forms::{explosion::Explosion, projectile::Projectile};
use f4_navigation::HazardKind;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    saving::{Lists, Loading, NEWEST, NUMBERS, Saving, prepare},
    stage::{Object, Shared, replaced, set_player, set_time},
    world::{
        FLAMES, IS_CONE, Numbers, PEOPLE, STAND_INS, THINGS, World, actor_key, answer, at, cases, cause, key, vector,
    },
};

const CONSTRUCT: usize = 0x1_410a_7a60;
const UPDATE: usize = 0x1_410a_7ae0;
const REMOVE: usize = 0x1_410a_7d50;
const ADD_SHOT: usize = 0x1_410a_7e90;
const ADD_EXPLOSION: usize = 0x1_410a_82a0;
const ADD_BLOW: usize = 0x1_410a_84d0;
const GET: usize = 0x1_410a_8630;
const EXPECTED: usize = 0x1_410a_86e0;
const SCORE_AT: usize = 0x1_410a_8db0;
const SCORE_OF_SHAPE: usize = 0x1_410a_8ea0;
const SCORE_OF_BALL: usize = 0x1_410a_8f90;
const THREATEN_PLACE: usize = 0x1_410a_90d0;
const ADD_HAZARDS: usize = 0x1_410a_92f0;
/// `CombatState::UpdateMissedThreats`.
const MISSES: usize = 0x1_4108_dda0;
const SAVE: usize = 0x1_410a_93f0;
const LOAD: usize = 0x1_410a_9450;
const DIRECTION: usize = 0x1_410a_6580;
const COVERS: usize = 0x1_410a_6a90;
/// `BSTArray<BSPathingAvoidNode>::Add` of a request for a way, and the function that takes old ones out of it.
const ADD_HAZARD: usize = 0x1_411e_db70;
const REMOVE_HAZARDS: usize = 0x1_424c_2730;

/// The game's list of threats.
struct Theirs(Object);

/// A list on the game's heap for short-lived things.
#[repr(C)]
struct List {
    heap: usize,
    items: usize,
    capacity: [u32; 2],
    count: [u32; 2],
}

impl List {
    fn new() -> Self {
        Self { heap: 0, items: 0, capacity: [0; 2], count: [0; 2] }
    }

    /// The numbers of the threats in it.
    fn ids(&self) -> Vec<ThreatId> {
        // SAFETY: the game has put so many pointers to threats there, which have their numbers at 0x10.
        unsafe { (0..self.count[0] as usize).map(|place| ThreatId(at(at(self.items, place * 8), 0x10))).collect() }
    }
}

unsafe extern "win64" fn spell_damage(spell: usize, visitor: *mut f32) {
    // SAFETY: a spell is the projectile here, and the visitor has the sum at 8.
    unsafe { *visitor.byte_add(8) += at::<f32>(spell, answer::SPELL_DAMAGE) };
}

/// What the game does without while it runs these functions.
fn stand_ins(world: &World) -> Vec<(usize, *const c_void)> {
    let own = [(0x1_4007_93b0, spell_damage as *const c_void), (0x1_4065_f010, super::world::damage as *const c_void)];
    [&STAND_INS[..], &NUMBERS, &world.finders(), &own].concat()
}

impl Theirs {
    fn new(game: &Game) -> Self {
        let mut threats = Object::new(0x80);
        // SAFETY: room for the list, which the game makes the only one.
        unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(CONSTRUCT)(threats.address()) };
        threats.set(0x7c, 0_u32);
        Self(threats)
    }

    fn address(&self) -> usize {
        self.0.address()
    }

    fn save(&self, game: &Game) -> Vec<u8> {
        let _lists = Lists::new(game);
        prepare(game);
        let mut buffer = Saving::new();
        // SAFETY: the list of the game, and a buffer with room.
        unsafe { game.function::<unsafe extern "win64" fn(usize, *mut Saving)>(SAVE)(self.address(), &mut buffer) };
        buffer.written().to_vec()
    }

    /// Where the game has a threat.
    fn get(&self, game: &Game, id: ThreatId) -> usize {
        // SAFETY: gives back a pointer to a threat or nothing.
        unsafe { game.function::<unsafe extern "win64" fn(usize, u32) -> usize>(GET)(self.address(), id.0) }
    }
}

fn save(threats: &Threats, world: &World, clock: Clock) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    threats.save(&Numbers::of(world), clock, &mut writer);
    writer.finish()
}

/// The parts of a save that say the same in both programs: what it has of each threat, by its number, and the time at the
/// end. The order and the numbers among the things of the fight are free.
fn parts(data: &[u8]) -> (BTreeMap<Vec<u8>, Vec<u8>>, Vec<u8>) {
    /// What stands for a threat: its number, that among the things of a fight, its class, and all else.
    const SIZES: [usize; 3] = [3, 8, 4 + 84];
    let mut rest = &data[1..];
    assert_eq!(data[0] & 3, 0, "there are few threats");
    let mut threats = BTreeMap::new();
    for _ in 0..data[0] >> 2 {
        let [id, number, threat] = SIZES.map(|size| rest.split_off(..size).unwrap());
        assert_eq!(number[0] & 1, 1, "all of it is there");
        threats.insert(id.to_vec(), threat.to_vec());
    }
    assert_eq!(threats.len(), usize::from(data[0] >> 2));
    (threats, rest.to_vec())
}

/// The fields of a threat in a save, for messages that one can read.
fn numbers(mut threat: &[u8]) -> Vec<String> {
    let mut take = |size: usize| threat.split_off(..size).unwrap();
    let mut fields = vec![format!("{:?}", take(4)), format!("{:?} {:?}", take(3), take(3))];
    // The first three numbers stand by themselves, then the damage, two vectors, four numbers and the speed.
    fields.extend((0..4 + 6 + 4 + 3).map(|_| format!("{:?}", f32::from_le_bytes(take(4).try_into().unwrap()))));
    fields.push(format!("{:?} {:?} {:?}", take(3), take(3), take(4)));
    assert!(threat.is_empty());
    fields
}

/// The number of somebody.
fn cause_of(person: ActorKey) -> u32 {
    (1..=PEOPLE).find(|&index| actor_key(index) == person).map(|index| cause(index).id.0).unwrap()
}

/// Something that explodes, for both.
fn any_explosion(random: &mut Random) -> (Explosion, Object) {
    let inner_radius = random.between(0.0, 200.0);
    let explosion = Explosion {
        damage: [5.0, 20.0, 60.0, 300.0][random.below(4) as usize],
        inner_radius,
        outer_radius: inner_radius + random.between(0.0, 400.0),
        ..Explosion::default()
    };
    let mut theirs = Object::new(0x180);
    theirs.set(0x120, [explosion.damage, explosion.inner_radius, explosion.outer_radius]);
    (explosion, theirs)
}

fn any_record(random: &mut Random) -> Projectile {
    let mut number = |most: f32| if random.below(3) == 0 { 0.0 } else { random.between(0.0, most) };
    let (explosion_distance, explosion_time) = (number(300.0), number(5.0));
    let (radius, spread, range) = (number(40.0), number(90.0), number(6000.0));
    let bits = random.below(4);
    let flags = Projectile::MISSILE
        | if bits & 1 != 0 { Projectile::EXPLODES } else { 0 }
        | if bits & 2 != 0 { Projectile::HAS_OTHER_TRIGGER } else { 0 };
    let radius = if random.below(20) == 0 { -1.0 } else { radius };
    Projectile { flags, explosion_distance, explosion_time, radius, spread, range, ..Projectile::default() }
}

fn record_for_game(record: &Projectile, explosion: usize) -> Object {
    let mut theirs = Object::new(0x180);
    theirs.set(0xc0, record.flags);
    theirs.set(0xcc, record.range);
    theirs.set(0xe0, record.explosion_distance);
    theirs.set(0xe4, record.explosion_time);
    theirs.set(0xe8, explosion);
    theirs.set(0x120, [record.spread, record.radius]);
    theirs
}

/// Both programs with the same threats.
struct Both {
    world: World,
    ours: Threats,
    theirs: Theirs,
    settings: ThreatSettings,
    sizes: CapsuleSizes,
    clock: Clock,
}

/// The one that is the player.
const PLAYER: u32 = 1;

impl Both {
    fn new(game: &Game, random: &mut Random, seed: u32) -> Self {
        let mut shared = Shared::default();
        let settings = shared.vary(game, if seed.is_multiple_of(2) { seed } else { 0 });
        let sizes = shared.vary(game, 0);
        let world = World::new(game, random);
        set_player(game, world.thing(PLAYER).address());
        let clock = set_time(game, 50.0);
        Self { world, ours: Threats::default(), theirs: Theirs::new(game), settings, sizes, clock }
    }

    fn add_shot(&mut self, game: &Game, random: &mut Random) {
        type Add = unsafe extern "win64" fn(usize, usize);

        let index = PEOPLE + 1 + random.below(THINGS - PEOPLE);
        if !self.world.restore(index) {
            return;
        }
        let record = any_record(random);
        let (explosion, their_explosion) = any_explosion(random);
        let explosion = (random.below(4) > 0).then_some(explosion);
        let address = if explosion.is_some() { their_explosion.address() } else { 0 };
        let their_record = record_for_game(&record, address);
        // Somebody, a thing, or nobody.
        let owner = random.below(PEOPLE + 2);
        let shooter = (1..=PEOPLE).contains(&owner).then(|| Shooter {
            cause: cause(owner),
            aim_help_distance: (owner == PLAYER).then(|| self.world.get(PLAYER, answer::AIM_HELP)),
        });
        let speed =
            [Some(random.between(50.0, 2500.0)), Some(random.between(2500.0, 9000.0)), None][random.below(3) as usize];
        let (range, explodes_in) = (random.between(50.0, 6000.0), random.between(0.0, 4.0));
        let (is_flames, is_cone, has_spell) = (index == FLAMES, random.below(4) == 0, random.below(2) == 0);
        let flame_spread = random.between(0.0, 1.0);

        let object = &mut self.world.thing_mut(index).actor;
        object.set(0x1a, if is_cone { IS_CONE } else { 0x42_u8 });
        object.set(0x1a8, owner);
        object.set(0x1c8, if has_spell { object.address() } else { 0 });
        object.set(0x220, range);
        object.set(0x230, explodes_in);
        object.set(0x260, u32::from(speed.is_none()));
        object.set(0x274, flame_spread);
        object.set(answer::SPEED, speed.unwrap_or(1.0));
        object.set(answer::RECORD, their_record.address());
        // SAFETY: the list of the game, and a projectile with all that it looks at.
        unsafe { game.function::<Add>(ADD_SHOT)(self.theirs.address(), object.address()) };

        let shot = Shot {
            cause: cause(index),
            record: &record,
            explosion: explosion.as_ref(),
            owner: (owner > 0).then(|| key(owner)),
            shooter,
            speed,
            range,
            damage: self.world.get(index, answer::DAMAGE),
            spell_damage: if has_spell { self.world.get(index, answer::SPELL_DAMAGE) } else { 0.0 },
            gravity: self.world.get(index, answer::GRAVITY),
            explodes_in,
            flame_spread: is_flames.then_some(flame_spread),
            is_cone,
            is_indoors: self.world.is_indoors(index),
        };
        self.ours.add_shot(&shot, &self.world, &self.settings, self.clock);
    }

    fn add_explosion(&mut self, game: &Game, random: &mut Random) {
        type Add = unsafe extern "win64" fn(usize, usize, usize, f32);

        let index = PEOPLE + 1 + random.below(THINGS - PEOPLE);
        if !self.world.restore(index) {
            return;
        }
        let (explosion, theirs) = any_explosion(random);
        let seconds = random.between(0.0, 5.0);
        let source = self.world.thing(index).address();
        // SAFETY: the list of the game, a thing and how it explodes.
        unsafe { game.function::<Add>(ADD_EXPLOSION)(self.theirs.address(), source, theirs.address(), seconds) };
        self.ours.add_explosion(cause(index), &explosion, seconds, &self.world, &self.settings, self.clock);
    }

    fn add_blow(&mut self, game: &Game, random: &mut Random) {
        type Add = unsafe extern "win64" fn(usize, usize, *const [usize; 2], *const usize);

        let index = 1 + random.below(PEOPLE);
        let target = random.below(PEOPLE + 1);
        self.world.thing_mut(index).actor.set(0x380, target);
        let angle = random.between(0.0, 90.0);
        let mut attack = Object::new(0x40);
        attack.set(0x18, 1.0_f32);
        attack.set(0x30, angle);
        // The weapon has data of its own, so that the game asks nobody for it.
        let (weapon, data) = ([0, 1], attack.address());
        // SAFETY: the list of the game, somebody, their weapon and how they strike.
        unsafe {
            let fighter = self.world.thing(index).address();
            game.function::<Add>(ADD_BLOW)(self.theirs.address(), fighter, &weapon, &data);
        }
        let number = |offset| self.world.get::<f32>(index, offset);
        let blow = Blow {
            cause: cause(index),
            target: (index != PLAYER && target > 0).then(|| key(target)),
            damage: number(answer::DAMAGE),
            reach: number(answer::REACH) + number(answer::DEPTH),
            height: number(answer::HEIGHT),
            angle,
        };
        self.ours.add_blow(&blow, &self.world, &self.settings, self.clock);
    }

    fn wait(&mut self, game: &Game, random: &mut Random) {
        let now = -TimeStamp::from_now(0.0, self.clock).elapsed(Clock::default());
        self.clock = set_time(game, now + [0.0, 0.05, 0.3, 1.5][random.below(4) as usize]);
        // SAFETY: the list of the game.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(UPDATE)(self.theirs.address()) };
        self.ours.update(&self.world, &self.settings, self.clock);
    }

    fn remove(&mut self, game: &Game, random: &mut Random) {
        let index = 1 + random.below(THINGS);
        // SAFETY: the list of the game, and a form with its number.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize)>(REMOVE)(
                self.theirs.address(),
                self.world.thing(index).address(),
            );
        }
        self.ours.remove(cause(index).id);
    }

    fn watcher(&self, index: u32) -> Watcher {
        Watcher {
            person: actor_key(index),
            place: self.world.place_of(index),
            heading: self.world.get(index, answer::EYE_HEADING),
            health: self.world.get(index, answer::HEALTH),
            mover: Mover {
                body: self.world.body(index),
                // The game works it out as a difference, which can round it.
                path: self.world.place_of(index) + Vec3::from_array(self.world.get(index, answer::WAY))
                    - self.world.place_of(index),
            },
        }
    }

    /// Asks both who is in danger.
    fn compare_answers(&self, game: &Game, random: &mut Random) {
        let index = 1 + random.below(PEOPLE);
        let person = self.world.thing(index).address();
        let (threats, settings, clock) = (self.theirs.address(), &self.settings, self.clock);
        let from = random.between(0.0, 1.0);
        let seconds = [from, from + random.between(0.0, 2.0)];
        let watcher = self.watcher(index);

        type Expected = unsafe extern "win64" fn(usize, usize, f32, f32, *mut List, usize) -> f32;
        let mut list = List::new();
        // SAFETY: the list of the game, somebody, and room for the result.
        let their_score =
            unsafe { game.function::<Expected>(EXPECTED)(threats, person, 0.0, settings.look_ahead(), &mut list, 0) };
        let expected = self.ours.expected(&watcher, &self.sizes, settings, clock);
        // Which of two that are equally bad comes first is up to chance there.
        let damage =
            |ids: &[ThreatId]| -> Vec<f32> { ids.iter().map(|&id| self.ours.get(id).unwrap().damage).collect() };
        let ids: Vec<_> = expected.iter().map(|threat| threat.id).collect();
        assert_eq!(damage(&list.ids()), damage(&ids));
        assert_eq!(list.ids().len(), ids.iter().filter(|id| list.ids().contains(id)).count());
        assert_eq!(score(&expected, watcher.health), their_score);

        type At = unsafe extern "win64" fn(usize, usize, *const [f32; 3], f32, f32, usize) -> f32;
        type OfBall = unsafe extern "win64" fn(usize, *const u32, *const [f32; 3], f32, f32, f32, f32) -> f32;
        type Threaten = unsafe extern "win64" fn(usize, *const u32, *const [f32; 3], f32, f32) -> bool;
        let place = self.world.place_of(index) + vector(random, 60.0);
        let ignored = self.ours.iter().nth(random.below(4) as usize).map(|threat| threat.id);
        let ignored_by_game = ignored.map_or(0, |id| self.theirs.get(game, id));
        let without = |found: Vec<&Threat>| -> Vec<_> {
            found.into_iter().filter(|threat| Some(threat.id) != ignored).copied().collect()
        };
        let health = watcher.health;
        let ours = |shape: &Shape| {
            let found = without(self.ours.reaching(key(index), shape, seconds, settings, clock));
            score(&found.iter().collect::<Vec<_>>(), health)
        };
        let body = f4_ai::combat::shapes::Body { feet: place, ..self.world.body(index) };
        let capsule: Shape = Solid::Capsule(body.capsule(&self.sizes, 0.0)).into();
        // SAFETY: the list of the game, somebody, a place, and a threat or nothing.
        let theirs = unsafe {
            let score = game.function::<At>(SCORE_AT);
            score(threats, person, &place.to_array(), seconds[0], seconds[1], ignored_by_game)
        };
        assert_eq!(ours(&capsule), theirs);
        let radius = random.between(1.0, 80.0);
        let ball = Sphere { center: place, radius };
        let all = self.ours.reaching(key(index), &Solid::Ball(ball).into(), seconds, settings, clock);
        // SAFETY: as above, with the handle of somebody.
        let (theirs, is_threatened) = unsafe {
            (
                game.function::<OfBall>(SCORE_OF_BALL)(
                    threats,
                    &index,
                    &place.to_array(),
                    radius,
                    health,
                    seconds[0],
                    seconds[1],
                ),
                game.function::<Threaten>(THREATEN_PLACE)(threats, &index, &place.to_array(), radius, seconds[0]),
            )
        };
        assert_eq!(score(&all, health), theirs);
        assert_eq!(self.ours.threaten_place(key(index), ball, seconds[0], settings, clock), is_threatened);
        // A shape by itself goes to the same function.
        let their_ball = ball_for_game(game, &ball);
        // SAFETY: as above, with a shape.
        let theirs = unsafe {
            game.function::<At>(SCORE_OF_SHAPE)(
                threats,
                person,
                their_ball.address() as *const [f32; 3],
                seconds[0],
                seconds[1],
                0,
            )
        };
        assert_eq!(score(&all, health), theirs);
    }

    /// Compares what both write for each threat, number by number.
    fn compare_saves(&self, game: &Game) {
        let (ours, our_end) = parts(&save(&self.ours, &self.world, self.clock));
        let (theirs, their_end) = parts(&self.theirs.save(game));
        assert_eq!(ours.keys().collect::<Vec<_>>(), theirs.keys().collect::<Vec<_>>());
        for (id, ours) in &ours {
            assert_eq!(numbers(ours), numbers(&theirs[id]), "{id:?}");
        }
        assert_eq!(our_end, their_end);
    }

    /// Compares each threat by itself: its shape, where it goes, and who notices it.
    fn compare_each(&self, game: &Game, random: &mut Random) {
        type Cover = unsafe extern "win64" fn(usize, f32, f32, usize) -> bool;
        type Direction = unsafe extern "win64" fn(usize, *mut [f32; 3]);
        type Notice = unsafe extern "win64" fn(usize, *const [f32; 3], f32) -> bool;

        for threat in self.ours.iter() {
            let theirs = self.theirs.get(game, threat.id);
            let seconds = [random.between(-0.5, 2.0), random.between(0.0, 3.0)];
            let covered = Object::new(0xa0);
            // SAFETY: a threat of the game and room for a shape.
            assert!(unsafe { game.function::<Cover>(COVERS)(theirs, seconds[0], seconds[1], covered.address()) });
            let ours = threat.shape(seconds, &self.settings, self.clock);
            let (headers, numbers) = shape_for_game(game, &ours);
            let their_headers: Vec<[u8; 4]> = (0..headers.len()).map(|place| covered.get(place * 4)).collect();
            assert_eq!(headers, their_headers, "{threat:?}");
            // Where the front of something is, the game works out with a table of sines.
            let tolerance = if threat.length > 0.0 { 1e-3 } else { 0.0 };
            for (place, number) in (headers.len()..).zip(numbers) {
                let theirs: f32 = covered.get(place * 4);
                let most = tolerance * number.abs().max(1.0);
                assert!((number - theirs).abs() <= most, "{place}: {number} {theirs} {threat:?}");
            }
            let mut direction = [0.0; 3];
            // SAFETY: a threat of the game and room for the result.
            unsafe { game.function::<Direction>(DIRECTION)(theirs, &mut direction) };
            assert_eq!(threat.direction().to_array(), direction);

            let (place, heading) = (threat.place + vector(random, 500.0), random.between(0.0, TAU));
            // SAFETY: each kind of threat has the function there in its table.
            let is_noticed = unsafe {
                let notice: Notice = at(at(theirs, 0), 0x40);
                notice(theirs, &place.to_array(), heading)
            };
            assert_eq!(threat.is_noticed(place, heading, &self.settings, self.clock), is_noticed, "{threat:?}");
        }
    }

    /// Compares who counts as somebody who only just missed a fighter, and what a whole report has.
    fn compare_misses(&self, game: &mut Game, random: &mut Random) {
        static ATTACKERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        /// Everybody is an opponent but one.
        extern "win64" fn is_opponent(_fighter: usize, person: usize) -> bool {
            // SAFETY: somebody of the test, who has their number there.
            unsafe { at::<u32>(person, 0x14) != 0x100 + PEOPLE }
        }
        extern "win64" fn be_attacked(_fighter: usize, person: usize) {
            // SAFETY: as above.
            ATTACKERS.lock().unwrap().push(unsafe { at(person, 0x14) });
        }

        let index = 1 + random.below(PEOPLE);
        let (mut state, mut fighter) = (Object::new(0x40), Object::new(0x180));
        fighter.set(0x178, self.world.thing(index).address());
        state.set(0x18, fighter.address());
        ATTACKERS.lock().unwrap().clear();
        let mut functions = stand_ins(&self.world);
        functions.push((0x1_4089_df50, is_opponent as *const c_void));
        functions.push((0x1_4089_da50, be_attacked as *const c_void));
        // SAFETY: a state of a fight, of which the game only looks at who it is.
        unsafe {
            let look: unsafe extern "win64" fn(usize) = game.function(MISSES);
            replaced(game, &functions, || look(state.address()));
        }
        let watcher = self.watcher(index);
        let opponent = |person| (1..PEOPLE).find(|&index| key(index) == person).map(actor_key);
        let report = self.ours.report(&watcher, opponent, &self.sizes, &self.settings, self.clock);
        let mut ours: Vec<_> = report.near_misses.iter().map(|&person| cause_of(person)).collect();
        let mut theirs = ATTACKERS.lock().unwrap().clone();
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
        let expected = self.ours.expected(&watcher, &self.sizes, &self.settings, self.clock);
        assert_eq!(report.score, score(&expected, watcher.health));
        assert!(report.dangers.iter().map(|danger| danger.id).eq(expected.iter().map(|threat| threat.id)));
    }

    fn compare_hazards(&self, game: &mut Game, random: &mut Random) {
        static HAZARDS: Mutex<Vec<[u32; 9]>> = Mutex::new(Vec::new());
        unsafe extern "win64" fn add(_request: usize, hazard: *const [u32; 9]) {
            // SAFETY: the game gives a hazard of this size.
            HAZARDS.lock().unwrap().push(unsafe { *hazard });
        }
        extern "win64" fn nothing() {}

        let index = 1 + random.below(PEOPLE);
        let mut request = Object::new(0x200);
        request.set(0x140, index);
        HAZARDS.lock().unwrap().clear();
        let functions = [(ADD_HAZARD, add as *const c_void), (REMOVE_HAZARDS, nothing as *const c_void)];
        // SAFETY: the list of the game, and a request of which it only asks who wants to go.
        unsafe {
            let setup: unsafe extern "win64" fn(usize, usize) = game.function(ADD_HAZARDS);
            replaced(game, &functions, || setup(self.theirs.address(), request.address()));
        }
        let mut theirs: Vec<[u32; 5]> =
            HAZARDS.lock().unwrap().iter().map(|it| [it[0], it[1], it[2], it[6], it[7]]).collect();
        let hazards = self.ours.hazards(key(index), &self.settings, self.clock);
        assert!(hazards.iter().all(|hazard| hazard.kind == HazardKind::Sphere));
        let mut ours: Vec<_> = hazards
            .iter()
            .map(|hazard| {
                let [x, y, z] = hazard.position.to_array();
                [x, y, z, hazard.radius, hazard.cost].map(f32::to_bits)
            })
            .collect();
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
    }
}

/// Where the game keeps the numbers of its kinds of shapes: for balls, capsules and cones those that are not swept, and
/// those that are swept once and twice.
const KINDS: [[usize; 3]; 3] = [
    [0x1_45a5_cfb4, 0x1_45a5_cfbc, 0x1_45a5_cff0],
    [0x1_45a5_cfb8, 0x1_45a5_cfdc, 0x1_45a5_cff4],
    [0x1_45a5_cfc0, 0x1_45a5_cfc4, 0x1_45a5_cff8],
];

/// What the game has in memory for a shape: its kinds, from the outermost sweep to the solid, and then numbers.
fn shape_for_game(game: &Game, shape: &Shape) -> (Vec<[u8; 4]>, Vec<f32>) {
    const IS_MOVING: u8 = 2;
    let line = |segment: &Segment| {
        let (start, vector) = (segment.start(), segment.vector());
        [&start.to_array()[..], &vector.to_array(), &[vector.length_squared()]].concat()
    };
    let (kind, mut numbers) = match &shape.solid {
        Solid::Ball(ball) => (0, ball.center.extend(ball.radius).to_array().to_vec()),
        Solid::Capsule(capsule) => (1, [line(&capsule.segment), vec![capsule.radius]].concat()),
        Solid::Cone(cone) => (2, [line(&cone.segment), vec![cone.start_radius, cone.end_radius]].concat()),
        other => panic!("no threat is a {other:?}"),
    };
    let paths = match shape.sweep {
        Sweep::None => vec![],
        Sweep::Once(path) => vec![path],
        Sweep::Twice(first, second) => vec![first, second],
    };
    numbers.extend(paths.iter().flat_map(|path| path.to_array()));
    let headers = (0..=paths.len()).rev().map(|sweeps| {
        // SAFETY: a number in the image.
        let kind = unsafe { *game.global::<u8>(KINDS[kind][sweeps]) };
        [0, 0, kind, if shape.is_moving && sweeps > 0 && sweeps == paths.len() { IS_MOVING } else { 0 }]
    });
    (headers.collect(), numbers)
}

/// Lets the game build its tables of functions for each pair of shapes.
pub fn prepare_shapes(game: &Game) {
    const TABLES: usize = 0x1_45a5_cf50;
    // SAFETY: `CombatMathUtilities::Init`, which the game calls once. The pointer is its table.
    unsafe {
        if (*game.global::<usize>(TABLES)) == 0 {
            game.function::<unsafe extern "win64" fn()>(0x1_408c_a090)();
        }
    }
}

fn ball_for_game(game: &Game, ball: &Sphere) -> Object {
    let (headers, numbers) = shape_for_game(game, &Solid::Ball(*ball).into());
    let mut theirs = Object::new(0xa0);
    theirs.set(0, headers[0]);
    (1..).zip(numbers).for_each(|(place, number)| theirs.set(place * 4, number));
    theirs
}

proptest! {
    #![proptest_config(cases(1_500))]

    /// Shots, explosions and blows come, move and go. After each step, a save has the same, and so have all answers.
    #[test]
    #[ignore = "needs the game's executable"]
    fn threats_come_and_go(seed: u32, steps in 1_usize..25) {
        let mut game = game();
        prepare_shapes(&game);
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut both = Both::new(&game, random, seed);
        let functions = stand_ins(&both.world);
        for _ in 0..steps {
            let (step, other) = (random.below(8), 1 + random.below(THINGS));
            let stage = &mut *game;
            // The game may call itself while its functions are replaced, and nobody else has it.
            let inner = std::ptr::from_ref(&*stage);
            // SAFETY: the stand-ins have the signatures of the originals, and the game stays where it is.
            unsafe {
                replaced(stage, &functions, || {
                    let game = &*inner;
                    match step {
                        0..3 => both.add_shot(game, random),
                        3 => both.add_explosion(game, random),
                        4 => both.add_blow(game, random),
                        5 => both.world.shuffle(other, random),
                        6 if random.below(3) == 0 => both.remove(game, random),
                        6 if other > PEOPLE => both.world.remove(other, game, random),
                        _ => {}
                    }
                    both.wait(game, random);
                    both.compare_saves(game);
                    both.compare_each(game, random);
                    both.compare_answers(game, random);
                });
            }
            both.compare_hazards(&mut game, random);
            both.compare_misses(&mut game, random);
        }
    }

    /// What one program writes, the other reads.
    #[test]
    #[ignore = "needs the game's executable"]
    fn threats_in_saves(seed: u32, count in 0_usize..12) {
        let mut game = game();
        let mut random = Random::new(seed);
        let random = &mut random;
        let mut both = Both::new(&game, random, seed);
        let mut functions = stand_ins(&both.world);
        functions.extend(both.world.finders());
        let inner = std::ptr::from_ref(&*game);
        // SAFETY: as above.
        let (written, read_by_game) = unsafe {
            replaced(&mut game, &functions, || {
                let game = &*inner;
                for _ in 0..count {
                    both.add_shot(game, random);
                    both.add_blow(game, random);
                }
                let written = both.theirs.save(game);
                let ours = save(&both.ours, &both.world, both.clock);
                let loaded = Theirs::new(game);
                let _lists = Lists::new(game);
                let mut buffer = Loading::new(&ours);
                game.function::<unsafe extern "win64" fn(usize, *mut Loading<'_>)>(LOAD)(loaded.address(), &mut buffer);
                assert_eq!(buffer.position as usize, ours.len());
                (written, loaded.save(game))
            })
        };
        let forms = FormNumbers::default();
        let mut reader = Reader::new(&written, &forms, NEWEST);
        let read = Threats::load(&Numbers::of(&both.world), both.clock, &mut reader).unwrap();
        reader.finish().unwrap();
        prop_assert_eq!(parts(&save(&read, &both.world, both.clock)), parts(&written));
        prop_assert_eq!(parts(&read_by_game), parts(&written));
    }
}
