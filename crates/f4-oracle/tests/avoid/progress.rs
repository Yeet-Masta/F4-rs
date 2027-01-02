//! People who do not get ahead, over many frames.

use std::ffi::c_void;

use f4_navigation::avoid::{
    Trouble, Verdict,
    progress::{Drive, Progress, ProgressSettings},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    follower::{self, Street},
    original::{Address, Choices, MANY_USERS, begin, bits, call, get, is_complete, memory, part, put, registry},
    others::{HazardBits, hazard_bits, parameters, take_hazards, verdict_number},
    people::{self, Person, StandIns, names},
    tape::{self, Value, World},
};

/// The game's `MovementPathManagerAgentStaticAvoider`.
struct Original<'a> {
    game: &'a Game,
    helper: Address,
}

/// The bases of the class: for who looks after paths, for who asks it something, and for who changes it.
const KEEPER: usize = 0x18;
const ANSWERER: usize = 0x20;
const CHANGER: usize = 0x28;
const SAVE: usize = 0x1_4252_ece0;
const LOAD: usize = 0x1_4252_ed60;

/// A `BSPathingRequest` for somebody with a radius.
fn request(radius: f32, drive: Option<Drive>) -> Address {
    let request = memory(0x180);
    put(request, 8, MANY_USERS);
    put(request, 0xc0, radius);
    if let Some(Drive { pace, acceleration, deceleration }) = drive {
        put(request, 0x100, parameters([pace, acceleration, deceleration]));
    }
    request
}

impl<'a> Original<'a> {
    fn new(game: &'a Game) -> Self {
        let helper = memory(0xd0);
        call!(game, 0x1_4252_e1a0, (Address) -> Address, helper);
        put(helper, 0x10, people::state());
        put(helper, 0x38, registry(&[(names::MOVEMENT, follower::movement())]));
        Self { game, helper }
    }

    fn set_path(&self, radius: f32, drive: Option<Drive>) {
        let (request, path) = (request(radius, drive), 0_usize);
        let keeper = part(self.helper, KEEPER);
        call!(self.game, 0x1_4252_e520, (Address, *const Address, *const usize), keeper, &request, &path);
    }

    fn next(&self, seconds: f32) -> (u32, Option<([u32; 3], u32)>) {
        let (frame, result) = (memory(8), memory(0x40));
        put(frame, 0, seconds);
        call!(self.game, 0x1_4252_e6e0, (Address, Address, Address), part(self.helper, KEEPER), frame, result);
        let verdict = get::<u32>(result, 0);
        (verdict, (verdict == 4).then(|| (bits(get::<[f32; 3]>(result, 8)), get(result, 0x38))))
    }

    /// What it saves. Hazards have a second point, which the game does not set if they have none: it saves whatever was
    /// there before. Here that is 0.
    fn save(&self) -> Vec<Value> {
        let mut values = tape::save(self.game, SAVE, self.helper);
        let Value::Whole(marks) = values[1] else { panic!("{values:?}") };
        let hazards = 2 + marks as usize * 13 + 5;
        let Value::Whole(count) = values[hazards] else { panic!("{values:?}") };
        for hazard in 0..count as usize {
            values[hazards + 1 + hazard * 9 + 3..][..3].fill(Value::Number(0));
        }
        values
    }

    fn hazards(&self) -> Vec<HazardBits> {
        let request = request(0.0, None);
        call!(self.game, 0x1_4252_ea00, (Address, *const Address), part(self.helper, KEEPER), &request);
        take_hazards(request)
    }
}

/// A verdict, with the place and the radius of what is in the way.
pub fn verdict_bits(verdict: Verdict) -> (u32, Option<([u32; 3], u32)>) {
    let trouble = match verdict {
        Verdict::Fail(Some(Trouble { position, radius })) => Some((bits(position), radius.to_bits())),
        _ => None,
    };
    (verdict_number(verdict), trouble)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_give_up_in_the_same_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&[(0x1_4248_9110, people::location as *const c_void)]]);
    let walks = if std::env::var_os("F4_ALL_WALKS").is_some() { 10_000 } else { 250 };
    let (mut verdicts, mut hazards, mut timely) = ([0; 5], 0, 0);
    for seed in 0..walks {
        begin();
        let choices = &mut Choices::new(seed);
        let settings: ProgressSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let original = Original::new(&game);
        let mut ours = Progress::default();
        let mut person = Person::any(choices);
        let mut street = Street::default();
        let (mut speed, mut part_of_way) = (100.0, 1.0);
        let any_path = |choices: &mut Choices| {
            let drive = (!choices.one_in(6)).then(|| Drive {
                pace: choices.between(0.0, 3.0),
                acceleration: choices.one_of(&[0.0, 0.5, 1.0, 2.0]),
                deceleration: choices.one_of(&[0.0, 1.0, 1.5]),
            });
            (choices.between(8.0, 60.0), drive)
        };
        for frame in 0..250 {
            if frame == 0 || choices.one_in(150) {
                let (radius, drive) = any_path(choices);
                person.show();
                original.set_path(radius, drive);
                ours.set_path(radius, drive, &person.mover(0.0), &settings);
            }
            if choices.one_in(60) {
                speed = choices.one_of(&[0.0, 4.0, 60.0, 250.0]);
                // Some stand before a wall, and some walk back and forth there.
                part_of_way = choices.one_of(&[0.0, 0.02, 0.5, 1.0]);
                person.direction = Person::any(choices).direction;
            }
            let seconds = choices.seconds();
            street.current_speed = speed;
            street.wanted = person.body.position + person.direction * speed * seconds;
            let jitter = if choices.one_in(4) { choices.vector(4.0) } else { Vec3::ZERO };
            person.body.position += person.direction * speed * seconds * part_of_way + jitter;
            person.show();
            follower::show(&street);
            let mover = person.mover(seconds);
            let verdict = ours.next(&mover, (speed > 5.0).then_some(street.wanted), &settings);
            assert_eq!(verdict_bits(verdict), original.next(seconds), "{seed} {frame}");
            verdicts[verdict_number(verdict) as usize] += 1;
            let answerer = part(original.helper, ANSWERER);
            let is_blocked = call!(game, 0x1_4252_ec00, (Address) -> bool, answerer);
            assert_eq!(ours.is_blocked(&settings), is_blocked, "{seed} {frame}");
            assert_eq!(ours.had_time(), call!(game, 0x1_4252_ec30, (Address) -> bool, answerer), "{seed} {frame}");
            timely += u32::from(ours.had_time());
            match choices.0.below(50) {
                0..3 => {
                    let found: Vec<_> = ours.take_hazards().iter().map(hazard_bits).collect();
                    assert_eq!(found, original.hazards(), "{seed} {frame}");
                    hazards += found.len();
                }
                3 => {
                    let is_ignored = choices.one_in(3);
                    call!(game, 0x1_4252_ec90, (Address, bool), part(original.helper, CHANGER), !is_ignored);
                    ours.set_ignored(is_ignored, &mover, &settings);
                }
                4 if choices.one_in(4) => {
                    call!(game, 0x1_4252_ec40, (Address), part(original.helper, CHANGER));
                    ours.restart(&mover, &settings);
                }
                5 if choices.one_in(4) => {
                    call!(game, 0x1_4252_ebb0, (Address), part(original.helper, KEEPER));
                    ours.clear_path();
                    let (radius, drive) = any_path(choices);
                    original.set_path(radius, drive);
                    ours.set_path(radius, drive, &mover, &settings);
                }
                _ => {}
            }
            if choices.one_in(20) {
                let values = tape::saved(|tape| ours.visit(tape));
                tape::compare(&values, &original.save(), &format!("{seed} {frame}"));
                if choices.one_in(3) {
                    let radius = choices.between(8.0, 60.0);
                    let world =
                        World { request: request(radius, None) as usize, radius: Some(radius), ..World::default() };
                    assert!(tape::load(&game, LOAD, original.helper, &values, &world), "{seed} {frame}");
                    ours = Progress::default();
                    tape::loaded(&values, &world, |tape| ours.visit(tape));
                    let again = tape::saved(|tape| ours.visit(tape));
                    tape::compare(&again, &original.save(), &format!("{seed} {frame}"));
                }
            }
        }
        assert!(is_complete(), "{seed}");
    }
    println!("{verdicts:?}, {hazards} hazards, {timely} with time");
    assert!(verdicts[0] > 10_000 && verdicts[1] > 30 && verdicts[4] > 300 && hazards > 300 && timely > 1000);
}
