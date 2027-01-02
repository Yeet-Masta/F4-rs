//! Which animations fighters choose, and how far these move them.

use std::{
    f32::consts::{PI, TAU},
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::aim::motion::{Act, Clip, Motion, Playing, Turns, Wanted, choose, eighth, time_until};
use f4_core::{
    maths::{AngleOrder, rotation},
    random::Random,
};
use f4_oracle::game::{Game, game};
use glam::{Mat3, Vec3};
use proptest::prelude::*;

use super::{
    buffers::cases,
    stage::{Actor, Object, replaced},
    world::is_close,
};

/// An animation that is made up.
#[derive(Clone, Copy, Debug, Default)]
struct Made {
    /// Whether the game finds it at all.
    is_there: bool,
    way: Option<Vec3>,
    seconds: f32,
    time_of: Option<f32>,
    /// When something happens in it.
    event: Option<f32>,
}

impl Made {
    fn any(random: &mut Random) -> Self {
        let mut number = |size: f32| random.between(-size, size);
        let way = Vec3::new(number(200.0), number(200.0), number(20.0));
        let [seconds, time_of, event] = [number(2.0).abs(), number(2.0).abs(), number(2.0).abs()];
        // Some only go up.
        let way = if random.below(6) == 0 { way * Vec3::Z } else { way };
        Self {
            is_there: random.below(8) > 0,
            way: (random.below(6) > 0).then_some(way),
            seconds,
            time_of: (random.below(4) > 0).then_some(time_of),
            event: (random.below(4) > 0).then_some(event),
        }
    }
}

/// The half of the way after so many seconds, or any other place.
fn way_until(made: &Made, seconds: f32) -> Vec3 {
    made.way.unwrap_or_default() * seconds * 0.5 + Vec3::new(1.0, 2.0, 3.0)
}

impl Clip for Made {
    fn way(&self) -> Option<Vec3> {
        self.way
    }
    fn way_until(&self, seconds: f32) -> Vec3 {
        way_until(self, seconds)
    }
    fn time_of(&self, _: f32) -> Option<f32> {
        self.time_of
    }
    fn seconds(&self) -> f32 {
        self.seconds
    }
}

/// What the game finds.
#[derive(Debug, Default)]
struct Found {
    clips: Vec<Made>,
    current: usize,
    scale: f32,
    rotation: [[f32; 4]; 3],
    /// The idles that fit an action.
    idles: Vec<usize>,
    /// The same for the game to put into another order.
    shuffled: Vec<usize>,
    /// How somebody is turned.
    turning: Option<[f32; 2]>,
    /// The memory in which the game has what somebody plays, and how many of these there are.
    playing: (usize, usize),
    manager: usize,
}

static FOUND: Mutex<Option<Found>> = Mutex::new(None);

fn found<R>(action: impl FnOnce(&mut Found) -> R) -> R {
    action(FOUND.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// The animation that is looked at.
fn current() -> Made {
    found(|found| found.clips[found.current])
}

/// Where the game has the name of the event that starts an animation. Here it is the number of a clip.
const EVENT: usize = 0x28;
const PLAYED: usize = 0x30;

mod theirs {
    use super::{EVENT, Found, current, found, way_until};

    pub unsafe extern "win64" fn load(animation: usize) -> bool {
        // SAFETY: the animation that the test made, or the game for it.
        let clip = unsafe { *std::ptr::with_exposed_provenance::<usize>(animation + EVENT) };
        found(|found| found.current = clip);
        current().is_there
    }
    pub unsafe extern "win64" fn way(_clips: usize, out: *mut [f32; 3]) -> bool {
        // SAFETY: the caller gives a place.
        current().way.is_some_and(|way| unsafe {
            out.write_unaligned(way.to_array());
            true
        })
    }
    pub unsafe extern "win64" fn way_at(_clips: usize, seconds: f32, out: *mut [f32; 3]) {
        // SAFETY: the caller gives a place.
        unsafe { out.write_unaligned(way_until(&current(), seconds).to_array()) };
    }
    pub unsafe extern "win64" fn time_of(_clips: usize, _distance: f32, out: *mut f32) -> bool {
        // SAFETY: the caller gives a place.
        current().time_of.is_some_and(|seconds| unsafe {
            out.write(seconds);
            true
        })
    }
    pub extern "win64" fn seconds() -> f32 {
        current().seconds
    }
    pub extern "win64" fn scale() -> f32 {
        found(|found| found.scale)
    }
    pub unsafe extern "win64" fn rotation(_reference: usize, out: *mut [[f32; 4]; 3]) -> *mut [[f32; 4]; 3] {
        // SAFETY: the caller gives a place.
        unsafe { out.write_unaligned(found(|found| found.rotation)) };
        out
    }
    /// Gives a name to something else. Here it is only a number.
    pub unsafe extern "win64" fn rename(name: *mut usize, other: *const usize) -> *mut usize {
        // SAFETY: the caller gives both.
        unsafe { *name = *other };
        name
    }
    /// Fills a list: where its memory is, and its length behind that.
    pub unsafe extern "win64" fn idles(_manager: usize, _action: usize, list: *mut usize) -> bool {
        found(|Found { idles, shuffled, .. }| {
            shuffled.clone_from(idles);
            // SAFETY: the caller gives a list with nothing in it.
            unsafe {
                list.add(1).write(shuffled.as_mut_ptr() as usize);
                list.add(3).cast::<u32>().write(idles.len() as u32);
            }
            !idles.is_empty()
        })
    }
    pub unsafe extern "win64" fn turn(_correction: usize, data: usize, _way: usize, turn: *const [f32; 3]) {
        const DURATION: usize = 0xa8;
        // SAFETY: the caller gives both.
        let turning = unsafe { [(*turn)[2], *std::ptr::with_exposed_provenance::<f32>(data + DURATION)] };
        found(|found| found.turning = Some(turning));
    }
    /// Where the game has who moves somebody: here one that cannot do it.
    pub extern "win64" fn mover() -> usize {
        found(|found| found.manager)
    }
    pub extern "win64" fn none() -> usize {
        0
    }
    pub unsafe extern "win64" fn manager(_actor: usize, out: *mut usize) -> bool {
        // SAFETY: the caller gives a place.
        unsafe { out.write(found(|found| found.manager)) };
        true
    }
    /// Gives what somebody plays as the game has it: a list in parts, of which there is one here.
    pub unsafe extern "win64" fn playing(_manager: usize, _seconds: f32, list: *mut usize) -> bool {
        let (memory, count) = found(|found| found.playing);
        // SAFETY: the caller gives a list with nothing in it.
        unsafe {
            for (place, value) in [(1, memory), (3, memory), (5, memory + count * super::PLAYED), (6, memory)] {
                list.add(place).write(value);
            }
        }
        true
    }
    pub unsafe extern "win64" fn clip(_all: usize, _graph: usize, name: *const usize, _out: usize) -> bool {
        // SAFETY: the caller gives a name, which is a number here.
        found(|found| found.current = unsafe { *name });
        current().is_there
    }
    pub unsafe extern "win64" fn event(_clip: usize, _name: usize, out: *mut f32) -> bool {
        // SAFETY: the caller gives a place.
        current().event.is_some_and(|seconds| unsafe {
            out.write(seconds);
            true
        })
    }
    pub extern "win64" fn body_heading() -> f32 {
        found(|found| found.scale)
    }
    pub extern "win64" fn nothing() {}
}

fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_40ff_a6b0, theirs::load as *const c_void),
        (0x1_4080_0520, theirs::way as *const c_void),
        (0x1_4080_0dc0, theirs::way_at as *const c_void),
        (0x1_4080_1450, theirs::time_of as *const c_void),
        (0x1_4080_0140, theirs::seconds as *const c_void),
        (0x1_403f_8540, theirs::scale as *const c_void),
        (0x1_4040_8790, theirs::rotation as *const c_void),
        (0x1_41b4_1ed0, theirs::rename as *const c_void),
        (0x1_405a_b4d0, theirs::idles as *const c_void),
        (0x1_4253_6f60, theirs::turn as *const c_void),
        (0x1_40da_dbf0, theirs::mover as *const c_void),
        (0x1_4160_94a0, theirs::playing as *const c_void),
        (0x1_4160_e970, theirs::clip as *const c_void),
        (0x1_4160_e890, theirs::event as *const c_void),
        // Free the memory of lists, which is ours here.
        (0x1_4080_5660, theirs::nothing as *const c_void),
        (0x1_41b1_14b0, theirs::nothing as *const c_void),
    ]
}

fn any_wanted(random: &mut Random) -> Wanted {
    Wanted {
        min_distance: random.between(0.0, 150.0),
        max_distance: random.between(50.0, 500.0),
        direction: random.between(0.0, TAU),
        tolerance: [random.between(0.0, 2.0), PI, 6.0][random.below(3) as usize],
    }
}

/// A function of `CombatAnimation` that is asked for what [`Wanted`] says.
type Ask = unsafe extern "win64" fn(usize, f32, f32, f32, f32) -> bool;

/// What both sides say about one clip.
fn compare_clip(
    game: &Game,
    address: usize,
    first: &Motion<'_, Made>,
    is_there: bool,
    wanted: &Wanted,
    turned: Mat3,
    place: Vec3,
) -> Result<(), TestCaseError> {
    // SAFETY: functions of `CombatAnimation` with their signatures.
    unsafe {
        let number = |function| game.function::<unsafe extern "win64" fn(usize) -> f32>(function)(address);
        let or_zero = |value: f32| if is_there { value } else { 0.0 };
        prop_assert_eq!(or_zero(first.distance()), number(0x1_40ff_9f50));
        prop_assert_eq!(or_zero(first.direction()), number(0x1_40ff_9fd0));
        prop_assert_eq!(or_zero(first.clip.seconds), number(0x1_40ff_9f20));
        let mut way = [0.0_f32; 3];
        let moves =
            game.function::<unsafe extern "win64" fn(usize, &mut [f32; 3]) -> bool>(0x1_40ff_9c50)(address, &mut way);
        prop_assert_eq!(first.way().filter(|_| is_there).map(<[f32; 3]>::from), moves.then_some(way));
        let &Wanted { min_distance, max_distance, direction: wanted_direction, tolerance } = wanted;
        let fits =
            game.function::<Ask>(0x1_40ff_a780)(address, min_distance, max_distance, wanted_direction, tolerance);
        prop_assert_eq!(is_there && first.fits(wanted), fits, "{:?} {:?}", first.clip, wanted);

        type Place = unsafe extern "win64" fn(usize, f32, &mut f32, &mut [f32; 3]) -> bool;
        let (mut seconds, mut at) = (0.0, [0.0; 3]);
        let is_reached = game.function::<Place>(0x1_40ff_9d80)(address, 50.0, &mut seconds, &mut at);
        let ours = first.place_after(50.0, turned, place).filter(|_| is_there);
        prop_assert_eq!(ours.is_some(), is_reached);
        if let Some((our_seconds, our_place)) = ours {
            prop_assert_eq!(our_seconds, seconds);
            let are_close = our_place.to_array().iter().zip(at).all(|(&a, b)| is_close(a, b));
            prop_assert!(are_close, "{our_place} {at:?}");
        }
    }
    Ok(())
}

/// Which clip both sides choose, with the same random numbers: one that fits, and any.
fn compare_choice(
    game: &Game,
    animation: &Object,
    clips: &[Made],
    wanted: &Wanted,
    scale: f32,
    chance: u32,
) -> Result<(), TestCaseError> {
    let address = animation.address();
    let &Wanted { min_distance, max_distance, direction: wanted_direction, tolerance } = wanted;
    // SAFETY: as above.
    unsafe {
        game.random(chance);
        let mut same_chance = Random::new(chance);
        let has_any =
            game.function::<Ask>(0x1_40ff_a080)(address, min_distance, max_distance, wanted_direction, tolerance);
        let chosen = choose((0..clips.len()).collect(), &mut same_chance, |&clip| {
            clips[clip].is_there && Motion { clip: &clips[clip], scale }.fits(wanted)
        });
        prop_assert_eq!(chosen.is_some(), has_any);
        if let Some(chosen) = chosen {
            prop_assert_eq!(chosen, animation.get::<usize>(EVENT));
        }
        game.random(chance);
        let has_any = game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_40ff_a070)(address);
        let chosen = choose((0..clips.len()).collect(), &mut Random::new(chance), |&clip| clips[clip].is_there);
        prop_assert_eq!(chosen.is_some(), has_any);
        if let Some(chosen) = chosen {
            prop_assert_eq!(chosen, animation.get::<usize>(EVENT));
        }
    }
    Ok(())
}

fn run(seed: u32) -> Result<(), TestCaseError> {
    let mut game = game();
    let mut random = Random::new(seed);
    let settings: Turns = game.settings(if seed % 2 == 0 { 0 } else { seed });
    let clips: Vec<_> = (0..random.below(8) + 1).map(|_| Made::any(&mut random)).collect();
    let scale = random.between(0.5, 2.0);
    let place = Vec3::new(random.between(-900.0, 900.0), random.between(-900.0, 900.0), 10.0);
    let angles = Vec3::new(random.between(-0.5, 0.5), random.between(-0.5, 0.5), random.between(0.0, 6.0));
    let turned = rotation::from_angles(AngleOrder::Zxy, angles);

    let mut actor = Actor::new(&game, 1);
    actor.place(place);
    actor.functions[0x638 / 8] = theirs::body_heading as *const c_void;
    let functions = Box::new([theirs::none as *const c_void; 0x20]);
    let graph = Box::new([theirs::manager as *const c_void; 0x20]);
    actor.actor.set(0x48, graph.as_ptr());
    // Both a manager of graphs and something that holds on to one who moves people, which is at its start.
    let mut mover = Object::new(0x40);
    mover.set(0, functions.as_ptr());
    mover.set(8, 1000_u32);
    let mut holder = Object::new(0x10);
    holder.set(0, mover.address());
    holder.set(8, 1000_u32);
    let mut animation = Object::new(0xb0);
    animation.set(8, actor.address());
    // The idles of the game name a clip by number here.
    let idles: Vec<Object> = (0..clips.len())
        .map(|clip| {
            let mut idle = Object::new(0x60);
            idle.set(0x50, clip);
            idle
        })
        .collect();
    let mut played = Object::new(0x608);
    let count = random.below(10) as usize;
    let mut playing = Vec::new();
    for index in 0..count {
        let (clip, speed) = (random.below(clips.len() as u32) as usize, random.between(0.1, 2.0));
        let position = random.between(0.0, 1.5);
        played.set(index * PLAYED + 8, clip);
        played.set(index * PLAYED + 0x18, speed);
        played.set(index * PLAYED + 0x24, position);
        if let Made { is_there: true, event: Some(event), .. } = clips[clip] {
            playing.push(Playing { event, position, speed });
        }
    }
    let [x, y, z] = turned.to_cols_array_2d();
    found(|found| {
        *found = Found {
            clips: clips.clone(),
            current: 0,
            scale,
            rotation: [x, y, z].map(|[a, b, c]| [a, b, c, 0.0]),
            idles: idles.iter().map(Object::address).collect(),
            shuffled: Vec::new(),
            turning: None,
            playing: (played.address(), count),
            manager: holder.address(),
        };
    });
    let wanted = any_wanted(&mut random);
    let direction = random.between(0.0, TAU);
    let chance = random.number();
    let first = Motion { clip: &clips[0], scale };
    let is_there = clips[0].is_there;
    let address = animation.address();
    let pointer = std::ptr::from_ref(&*game);
    // SAFETY: functions of `CombatAnimation` with their signatures, and stand-ins with those of what they replace.
    unsafe {
        replaced(&mut game, &stand_ins(), || {
            let game = &*pointer;
            let close = |ours: f32, theirs: f32| (ours - theirs).abs() < 1e-5 * ours.abs().max(1.0);
            compare_clip(game, address, &first, is_there, &wanted, turned, place)?;

            // Nobody can move the actor here, so they never really begin.
            let heading = scale;
            game.function::<unsafe extern "win64" fn(usize, f32) -> bool>(0x1_40ff_9960)(address, direction);
            let [angle, seconds] = found(|found| found.turning.take()).unwrap();
            if is_there {
                let turning = first.turning(heading, direction, &settings);
                prop_assert!(
                    close(turning.angle, angle) && close(turning.seconds, seconds),
                    "{turning:?} {angle} {seconds}"
                );
            }

            compare_choice(game, &animation, &clips, &wanted, scale, chance)?;

            // With a way of its own, it also says where that leads.
            let way = Vec3::new(random.between(-1.0, 1.0), random.between(-1.0, 1.0), 0.0);
            animation.set(0x88, way.to_array());
            game.random(chance);
            let Wanted { min_distance, max_distance, direction: wanted_direction, tolerance } = wanted;
            let has_any =
                game.function::<Ask>(0x1_40ff_a940)(address, min_distance, max_distance, wanted_direction, tolerance);
            if has_any {
                let clip = &clips[animation.get::<usize>(EVENT)];
                let goal = Motion { clip, scale }.goal(way, place);
                prop_assert_eq!(goal.to_array(), animation.get::<[f32; 3]>(0x94));
            }

            let until =
                game.function::<unsafe extern "win64" fn(usize, &usize) -> f32>(0x1_40ff_a4a0)(actor.address(), &0);
            prop_assert_eq!(time_until(playing), (until < f32::MAX).then_some(until));
            Ok(())
        })
    }
}

/// All acts in the order of the original.
const ACTS: [Act; 41] = [
    Act::Strike,
    Act::Bash,
    Act::SpecialLeft,
    Act::SpecialRight,
    Act::StopStrike,
    Act::InterruptStrike,
    Act::Block,
    Act::StopBlock,
    Act::Parry,
    Act::DrawBow,
    Act::ReleaseBow,
    Act::LowerBow,
    Act::Sneak,
    Act::Activate,
    Act::Fire,
    Act::StartFiring,
    Act::StopFiring,
    Act::Charge,
    Act::HoldCharge,
    Act::ReleaseCharge,
    Act::Throw,
    Act::Sight,
    Act::StopSight,
    Act::LeaveCoverRunning,
    Act::LeaveCover,
    Act::Intimidate,
    Act::Reload,
    Act::FlipThrow,
    Act::Mantle,
    Act::Shuffle,
    Act::Evade,
    Act::Dodge,
    Act::StrikeAround,
    Act::Panic,
    Act::Cower,
    Act::RemoveTurret,
    Act::Tunnel,
    Act::RelaxGun,
    Act::ReadyGun,
    Act::Hide,
    Act::StopIdle,
];

#[test]
#[ignore = "needs the game's executable"]
fn acts_need_the_same_actions() {
    /// For each act, the place of its action in the list of default objects.
    const ACTIONS: usize = 0x1_437b_45b0;
    /// What each place of that list is for.
    const KEYS: usize = 0x1_436e_bc50;

    let game: &Game = &game();
    for (index, act) in ACTS.into_iter().enumerate() {
        // SAFETY: both lists are in the image, and each entry of the second one has four letters.
        let key = unsafe {
            let place = *game.global::<u32>(ACTIONS + index * 4) as usize;
            *game.global::<[u8; 4]>(KEYS + place * 0x20 + 0xc)
        };
        assert_eq!(act.action(), key, "{act:?}");
    }
}

proptest! {
    #![proptest_config(cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn animations_move_people_the_same_way(seed: u32) {
        run(seed)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn directions_have_the_same_numbers(turn in -7.0_f32..7.0) {
        let game = game();
        // SAFETY: the signature of `GetCombatDirection`.
        let theirs = unsafe { game.function::<unsafe extern "win64" fn(f32) -> i32>(0x1_410b_8920)(turn) };
        prop_assert_eq!(eighth(turn), theirs);
    }
}
