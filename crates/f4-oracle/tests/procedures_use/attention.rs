//! To look at somebody.

use std::ffi::c_void;

use f4_ai::packages::{
    inputs::Value,
    targets::found::Access,
    tree::{
        Outcome,
        use_object::{
            aiming::Step,
            attention::{Facing, Gaze, Onlooker, Order},
        },
    },
};
use f4_core::random::Random;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::stage::{
    Choose, Did, LAST, ME, Ours, TestTarget, Theirs, Thing, game_with_stage, given, inputs, number, object, part,
    position_at, read, room, same_bytes, take_theirs, theirs, write,
};

const PROCESS: usize = 0x1_4000_f4c0;
const STOP: usize = 0x1_4000_f9f0;
const LOAD: usize = 0x1_4000_fa90;
const SAVE: usize = 0x1_4000_fa30;

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![(0x1_40da_e940, turn_to as _)]
}

unsafe extern "win64" fn turn_to(_: usize, position: usize, tolerance: f32) -> bool {
    theirs(|stage| stage.did.push(Did::TurnTo(position_at(position), tolerance)));
    true
}

impl Onlooker for Ours {
    fn now(&self) -> f32 {
        self.stage.now
    }
    fn position(&self) -> Vec3 {
        self.stage.things[&ME].position
    }
    fn position_of(&self, reference: ReferenceKey) -> Vec3 {
        self.stage.things[&number(reference)].position
    }
    fn look_at(&mut self, reference: ReferenceKey) {
        self.did(Did::Prepare(Step::Watch(Some(reference))));
    }
    fn follow_head(&mut self) {
        self.did(Did::FollowHead);
    }
    fn look_away(&mut self) {
        self.did(Did::LookAway);
    }
    fn turn_to(&mut self, position: Vec3, tolerance: f32) {
        self.did(Did::TurnTo(position, tolerance));
    }
}

#[test]
#[ignore = "needs private/kit"]
fn people_look_at_the_same() {
    const FOLLOWS_HEAD: u32 = 1 << 22;
    let game = game_with_stage();
    let [mut finished, mut turned, mut followed] = [0; 3];
    for seed in 1..3000 {
        let facing: Facing = game.settings(seed);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        let stage = &mut ours.stage;
        for number in 1..=LAST {
            // Some are exactly where the person is.
            let position = if random.one_in(5) { Vec3::ZERO } else { random.position(500.0) };
            stage.things.insert(number, Thing { position, ..Thing::default() });
        }
        stage.is_list = random.one_in(2);
        let count = if stage.is_list { random.below(6) } else { 1 };
        stage.targets = (0..count)
            .map(|_| TestTarget {
                number: random.index_between(2, LAST + 1),
                object: 0,
                count: 1,
                access: Access::Free,
            })
            .collect();
        stage.now = random.between(0.0, 1000.0);

        let state = room(0x20);
        let mut gaze = Gaze::default();
        // SAFETY: there is so much room, and these are the places of the original.
        unsafe { write(state, 8, gaze.next_at) };
        let theirs = Theirs::new(state, &[0]);
        let values = inputs([
            (1, random.maybe(|random| Value::Bool(random.one_in(2)))),
            (2, random.maybe(|random| Value::Float(random.between(-1.0, 2.0)))),
            (3, random.maybe(|random| Value::Float(random.between(-1.0, 4.0)))),
            (4, random.maybe(|random| Value::Bool(random.one_in(2)))),
        ]);
        theirs.set_inputs(&values);
        let order = Order::from(given(&values));
        for frame in 0..20 {
            let stage = &mut ours.stage;
            stage.now += random.between(0.0, 1.0);
            stage.level = if random.one_in(8) { random.below(5) as u8 } else { 0 };
            stage.is_walking = random.one_in(4);
            stage.heading = random.between(-1.0, 7.0);
            let target = stage.target().map(|target| target.number);
            if let Some(target) = target.filter(|target| random.one_in(3) && stage.things.contains_key(target)) {
                // So that they look there nearly.
                let way = stage.things[&target].position - stage.things[&ME].position;
                let heading = f4_core::maths::heading(way).unwrap_or(0.0);
                stage.heading = heading + random.between(-0.2, 0.2);
            }
            if random.one_in(6) {
                stage.things.remove(&random.index_between(2, LAST + 1));
            }
            // SAFETY: an actor has its switches there.
            unsafe { write(object(ME), part::SWITCHES, 0_u32) };

            let their_outcome = theirs.go_on(&game, PROCESS, &ours.stage, 0.1);
            let outcome = gaze.go_on(&order, &facing, &mut ours);
            let mut did = std::mem::take(&mut ours.stage.did);
            // The original only sets a switch for this.
            let follows = did.contains(&Did::FollowHead);
            did.retain(|&did| did != Did::FollowHead);
            // SAFETY: as above, and the state has its time and whether it has begun there.
            let (switches, next_at, has_begun): (u32, f32, bool) =
                unsafe { (read(object(ME), part::SWITCHES), read(state, 8), read(state, 0xc)) };
            assert_eq!(did, take_theirs(), "seed {seed}, frame {frame}, {order:?}");
            assert_eq!(follows, switches & FOLLOWS_HEAD != 0, "seed {seed}, frame {frame}");
            assert_eq!(outcome, their_outcome, "seed {seed}, frame {frame}, {order:?}");
            assert_eq!((gaze.next_at.to_bits(), gaze.has_begun), (next_at.to_bits(), has_begun), "seed {seed}");
            finished += u32::from(outcome == Outcome::Succeeded);
            turned += did.iter().filter(|did| matches!(did, Did::TurnTo(..))).count() as u32;
            followed += u32::from(follows);
        }
        // SAFETY: the signature is that of the original, which takes what packages share, and the switches are there.
        let switches: u32 = unsafe {
            write(object(ME), part::SWITCHES, FOLLOWS_HEAD);
            game.function::<unsafe extern "win64" fn(usize, usize)>(STOP)(state, theirs.shared);
            read(object(ME), part::SWITCHES)
        };
        gaze.stop(&mut ours);
        assert_eq!((std::mem::take(&mut ours.stage.did), switches), (take_theirs(), 0), "seed {seed}");
    }
    assert!(finished > 1000 && turned > 1000 && followed > 1000, "{finished} {turned} {followed}");
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_gaze() {
    let mut game = game_with_stage();
    let random = &mut Random::new(7);
    for case in 0..200 {
        let now = random.between(0.0, 5000.0);
        let next_at = [f32::MIN, f32::MAX, now + 3.5, random.between(0.0, 5000.0)][case % 4];
        let gaze = Gaze { next_at, has_begun: random.one_in(2) };
        let state = same_bytes(
            &mut game,
            now,
            (LOAD, SAVE),
            |writer, _| gaze.save(now, writer),
            |reader, _| Gaze::load(now, reader),
            |loaded| {
                assert_eq!(loaded.has_begun, gaze.has_begun);
                assert!(loaded.next_at == gaze.next_at || (loaded.next_at - gaze.next_at).abs() < 0.001);
            },
        );
        // SAFETY: the state has its time and whether it has begun there.
        let theirs: (f32, bool) = unsafe { (read(state, 8), read(state, 0xc)) };
        assert!(theirs.0 == next_at || (theirs.0 - next_at).abs() < 0.001);
        assert_eq!(theirs.1, gaze.has_begun);
    }
}
