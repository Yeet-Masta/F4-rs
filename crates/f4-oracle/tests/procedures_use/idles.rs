//! To play an idle out of a list.

use std::ffi::c_void;

use f4_ai::packages::tree::{
    Outcome,
    use_object::{
        attention::Facing,
        idles::{CannotAct, Performance, Player},
    },
};
use f4_core::{
    maths::rotation::{AngleOrder, from_angles},
    random::Random,
};
use f4_forms::{
    Link,
    idle::Idle,
    keyword::Action,
    package::{PackageTarget, TargetChoice},
};
use glam::{Mat3, Vec3};

use super::stage::{
    Choose, LAST, ME, Ours, Stage, Theirs, Thing, frame_room, game_with_stage, key, link, number, object,
    package_target, read, room, same_bytes, take_theirs, theirs, write,
};
use f4_oracle::game::Game;

const PROCESS: usize = 0x1_4001_2ac0;
const LOAD: usize = 0x1_4001_3370;
const SAVE: usize = 0x1_4001_32d0;
const CLEAN_UP: usize = 0x1_4001_3220;

/// The form types of an action and of a list of forms.
const ACTION: u8 = 6;
const LIST: u8 = 0x5e;
/// Where an action gets the idle that was chosen for it.
const CHOSEN_IDLE: usize = 0x48;

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_40e4_5df0, reason_to_look as _),
        (0x1_40e4_5d60, watched as _),
        (0x1_40e7_8520, head as _),
        (0x1_40e4_6030, is_playing as _),
        (0x1_40e3_58c0, stop_idle as _),
        (0x1_40f9_2190, act as _),
    ]
}

unsafe extern "win64" fn reason_to_look(_: usize) -> u32 {
    theirs(|stage| stage.watched).map_or(0, |(_, reason)| reason)
}

unsafe extern "win64" fn watched(_: usize, found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *found = theirs(|stage| stage.watched).map_or(0, |(who, _)| who) };
    found
}

/// Gives a node with the head's place in the world.
unsafe extern "win64" fn head(_: usize) -> usize {
    let Some((position, rotation, _)) = theirs(|stage| stage.head) else { return 0 };
    let node = frame_room(0x100);
    // SAFETY: a node has both there.
    unsafe {
        write(node, 0x70, rows(rotation));
        write(node, 0xa0, position.to_array());
    }
    node
}

/// The rows of a matrix, as the game has them.
fn rows(rotation: Mat3) -> [[f32; 4]; 3] {
    rotation.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0])
}

/// The heading that the game makes out of a rotation. Ours can differ in the last bits.
fn heading_of(game: &Game, rotation: Mat3) -> f32 {
    const TO_ANGLES: usize = 0x1_41b9_26f0;
    type ToAngles = unsafe extern "win64" fn(*const [[f32; 4]; 3], *mut f32, *mut f32, *mut f32) -> bool;
    let [mut z, mut x, mut y] = [0.0; 3];
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<ToAngles>(TO_ANGLES)(&rows(rotation), &raw mut z, &raw mut x, &raw mut y) };
    z
}

unsafe extern "win64" fn is_playing(_: usize) -> usize {
    usize::from(theirs(|stage| stage.idle))
}

unsafe extern "win64" fn stop_idle(_: usize, _: usize, is_instant: bool, other: bool) -> bool {
    assert_eq!((is_instant, other), (false, true));
    theirs(Stage::stop_idle);
    true
}

unsafe extern "win64" fn act(_: usize, action: usize, _: bool) -> bool {
    // SAFETY: the game passes an action, which has its form there, and room for an idle.
    unsafe {
        let form: usize = read(action, 0x18);
        let idle = theirs(|stage| stage.play(read(form, 0x14)));
        write(action, CHOSEN_IDLE, idle.unwrap_or(0) as usize);
        idle.is_some()
    }
}

impl Player for Ours {
    fn is_paralyzed(&self) -> bool {
        self.stage.things[&ME].is_paralyzed
    }
    fn turns_to(&self) -> Option<Vec3> {
        const SCRIPT: u32 = 4;
        let (who, reason) = self.stage.watched?;
        let target = self.stage.things.get(&who)?;
        (reason == SCRIPT && self.stage.follows_head).then_some(target.position)
    }
    fn head(&self) -> Option<(Vec3, f32)> {
        self.stage.head.map(|(position, _, heading)| (position, heading))
    }
    fn is_playing(&self) -> bool {
        self.stage.idle
    }
    fn act(&mut self, action: Link<Action>) -> Result<Option<Link<Idle>>, CannotAct> {
        self.stage.play(action.id.0).map(link).ok_or(CannotAct)
    }
    fn stop_idle(&mut self) {
        self.stage.stop_idle();
    }
}

#[test]
#[ignore = "needs private/kit"]
fn idles_are_played_alike() {
    let game = game_with_stage();
    let [mut played, mut waited, mut finished] = [0; 3];
    for seed in 1..3000 {
        let facing: Facing = game.settings(seed);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        // The list has actions, other forms, and links to nothing.
        let actions: Vec<Option<Link<Action>>> =
            (0..random.below(6)).map(|place| random.maybe(|_| Link::new(f4_forms::FormId(0x100 + place)))).collect();
        let (list, items) = (room(0x40), room(8 * 8));
        // SAFETY: there is so much room, and a list has its items there.
        unsafe {
            write(list, 0x1a, LIST);
            write(list, 0x20, items);
            write(list, 0x30, actions.len() as u32);
            for (place, action) in actions.iter().enumerate() {
                let form = room(0x20);
                write(form, 0x1a, if action.is_some() { ACTION } else { 7 });
                write(form, 0x14, action.map_or(0, |action| action.id.0));
                write(items, place * 8, if action.is_none() && place % 2 == 0 { 0 } else { form });
            }
        }
        let state = room(0x30);
        let mut performance = Performance::default();
        let theirs = Theirs::new(state, &[]);
        let target = package_target(&PackageTarget { who: TargetChoice::Object(None), value: 0 });
        // SAFETY: the target has its object there.
        unsafe { write(target, 8, list) };
        theirs.set_package_target(0, target);
        for frame in 0..12 {
            let stage = &mut ours.stage;
            stage.things = [(ME, Thing { is_paralyzed: random.one_in(20), ..Thing::default() })].into();
            for number in 2..=LAST {
                if !random.one_in(6) {
                    stage.things.insert(number, Thing { position: random.position(100.0), ..Thing::default() });
                }
            }
            stage.level = if random.one_in(6) { random.below(4) as u8 } else { 0 };
            stage.idle = random.one_in(3);
            stage.follows_head = !random.one_in(4);
            stage.watched = random.maybe(|random| {
                (random.index_between(2, LAST + 1), if random.one_in(3) { random.below(6) } else { 4 })
            });
            let mut head = random.maybe(|random| (random.position(100.0), random.signed_angle()));
            if let (Some((who, _)), Some((head, heading)), false) = (stage.watched, &mut head, random.one_in(3))
                && let Some(thing) = stage.things.get(&who)
            {
                // So that they look there nearly.
                let wanted = f4_core::maths::heading(thing.position - *head).unwrap_or(0.0);
                *heading = wanted + random.between(-0.004, 0.004);
            }
            stage.head = head.map(|(position, heading)| {
                let rotation = from_angles(AngleOrder::Zxy, Vec3::Z * heading);
                (position, rotation, heading_of(&game, rotation))
            });
            stage.possible.clear();
            for action in actions.iter().flatten() {
                if random.one_in(3) {
                    stage.possible.insert(action.id.0, 0x200 * random.below(3));
                }
            }

            let their_outcome = theirs.go_on(&game, PROCESS, &ours.stage, 0.1);
            let outcome = performance.go_on(&actions, &facing, &mut ours);
            let did = std::mem::take(&mut ours.stage.did);
            assert_eq!(did, take_theirs(), "seed {seed}, frame {frame}");
            assert_eq!(outcome, their_outcome, "seed {seed}, frame {frame}");
            // SAFETY: the state has all of this there.
            let remembered: (u32, usize, u32) = unsafe { (read(state, 0x10), read(state, 0x18), read(state, 0x20)) };
            let idle = performance.idle.map_or(0, |idle| idle.id.0 as usize);
            assert_eq!((performance.person.map_or(0, number), idle, performance.count), remembered, "seed {seed}");
            played += u32::from(performance.idle.is_some() && !did.is_empty());
            waited += u32::from(did.is_empty() && outcome == Outcome::Continues);
            finished += u32::from(outcome == Outcome::Succeeded);

            if random.one_in(5) {
                // An idle ends, maybe that of somebody else.
                const PICK_NEW_IDLE: usize = 0x1_4001_3260;
                let who = random.one_of(&[ME, ME, 3]);
                let event = room(0x10);
                // SAFETY: the signature is that of the original. The listener is that part of the state, and the event
                // begins with who it is about.
                unsafe {
                    write(event, 0, object(who));
                    let notify = game.function::<unsafe extern "win64" fn(usize, usize, usize) -> u32>(PICK_NEW_IDLE);
                    notify(state + 8, event, 0);
                }
                performance.end_idle(key(who));
            }
        }
        // SAFETY: the signature is that of the original, and the context begins with the actor.
        unsafe {
            let context = room(0x10);
            write(context, 0, object(ME));
            game.function::<unsafe extern "win64" fn(usize, usize)>(CLEAN_UP)(state, context);
        }
        ours.stage.level = 3;
        performance.stop(&mut ours);
        assert_eq!(ours.stage.did, take_theirs());
    }
    assert!(played > 1000 && waited > 1000 && finished > 1000, "{played} {waited} {finished}");
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_performance() {
    let mut game = game_with_stage();
    for (person, idle, count) in [(0, 0, 0), (ME, 0, 1), (3, 0, 70_000), (ME, 0, 0x3f_ffff)] {
        let performance = Performance { person: (person != 0).then(|| key(person)), idle: link(idle), count };
        let state = same_bytes(
            &mut game,
            0.0,
            (LOAD, SAVE),
            |writer, world| performance.save(world, writer),
            |reader, world| Performance::load(world, reader),
            |loaded| assert_eq!(*loaded, performance),
        );
        // SAFETY: the state has all of this there.
        unsafe { assert_eq!((read::<u32>(state, 0x10), read::<u32>(state, 0x20)), (person, count)) };
    }
}
