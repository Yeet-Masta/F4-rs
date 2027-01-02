//! Things that fall onto each other, come to rest together, and are woken again.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_physics::{BodyKey, Change, METER, Physics, Pose, engine::body::Activity};
use glam::{Quat, Vec3};

use crate::{
    both::{Both, Kind, Sample, any_turn, any_vector, number, samples},
    floors,
    original::{Body, Number},
    theirs, worlds,
};

thread_local! {
    /// Each body that came to rest or woke, and whether it woke.
    static TOLD: RefCell<Vec<(Number, bool)>> = const { RefCell::new(Vec::new()) };
}

/// The kind of a `hknpBodyActivationEvent`.
const ACTIVATION: i32 = 11;

/// Remembers one: the body, and whether it wakes.
unsafe extern "win64" fn listen(_: *const c_void, event: *const [u32; 4]) {
    // SAFETY: the event is as long.
    let [_, _, body, wakes] = unsafe { *event };
    TOLD.with_borrow_mut(|told| told.push((body, wakes & 0xff != 0)));
}

/// What is known of rest in one world.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Rest {
    /// For each body that can move how many steps it was looked at and how often it stood still.
    sights: BTreeMap<Number, [u8; 2]>,
    /// The bodies that rest together.
    groups: BTreeSet<BTreeSet<Number>>,
    /// The bodies that came to rest or woke in the last step, and whether they woke.
    told: Vec<(Number, bool)>,
}

impl Rest {
    /// Whether something does not rest here only because one of its group has not stood still for long enough, which it did in
    /// the other world.
    ///
    /// What hardly moves goes in some direction by a few micrometers in a step. That is only rounding, and decides all the
    /// same whether something seems to go on in one direction.
    fn waits_for(&self, other: &Self) -> bool {
        const ENOUGH: u8 = 16;
        let is_awake = |body: &Number| self.groups.iter().all(|group| !group.contains(body));
        let waits = |body: &Number| is_awake(body) && self.sights[body][1] <= ENOUGH;
        other.groups.difference(&self.groups).any(|group| group.iter().any(waits))
    }

    /// What was told, in its order, but for each group that rested before by itself. If one thing wakes several groups at
    /// once, we begin with the one that has the lowest number, and the game with what its tree of boxes finds first.
    fn told_by_group(&self, last: &BTreeSet<BTreeSet<Number>>) -> (Vec<Vec<Number>>, Vec<(Number, bool)>) {
        let (woke, others): (Vec<_>, Vec<_>) =
            self.told.iter().partition(|(body, wakes)| *wakes && last.iter().any(|group| group.contains(body)));
        let of =
            |group: &BTreeSet<Number>| woke.iter().map(|(body, _)| *body).filter(|body| group.contains(body)).collect();
        (last.iter().map(of).collect(), others)
    }
}

/// The same for both worlds, without the body that never moves.
fn rests(both: &Both, count: usize) -> [Rest; 2] {
    let [mut ours, mut theirs] = [(); 2].map(|()| Rest::default());
    let mut our_groups = BTreeMap::<_, BTreeSet<_>>::new();
    let mut their_groups = BTreeMap::<_, BTreeSet<_>>::new();
    for index in (1..count).filter(|&index| !both.is_hidden(index)) {
        let key = both.body(index);
        let number = number(key);
        let rest = both.ours.motion(key).unwrap().rest;
        ours.sights.insert(number, [rest.steps, rest.sights.unwrap_or(u8::MAX)]);
        if let Activity::Resting(island) = both.ours.details(key).unwrap().activity {
            our_groups.entry(island).or_default().insert(number);
        }
        let body = both.theirs.body(number);
        theirs.sights.insert(number, both.theirs.rest_of(body.motion));
        if body.flags & Body::ACTIVE == 0 {
            their_groups.entry(body.index).or_default().insert(number);
        }
    }
    ours.groups = our_groups.into_values().collect();
    theirs.groups = their_groups.into_values().collect();
    let told = |bodies: &[BodyKey], wakes: bool| bodies.iter().map(move |&body| (number(body), wakes)).collect();
    let all: [Vec<_>; 2] = [told(both.ours.roused(), true), told(both.ours.rested(), false)];
    ours.told = all.concat();
    theirs.told = TOLD.take();
    [ours, theirs]
}

/// The pairs of bodies that are near each other, in no order.
fn near(pairs: impl IntoIterator<Item = [Number; 2]>) -> BTreeSet<[Number; 2]> {
    pairs.into_iter().map(|[one, other]| [one.min(other), one.max(other)]).collect()
}

/// What can happen to something in a pile.
const CHANGES: u32 = 8;

/// Does something to one of the bodies in both worlds, or adds one.
fn change<'a>(both: &mut Both<'a>, movers: &'a [Sample], count: &mut usize, random: &mut Random) -> u32 {
    let index = 1 + random.below(*count as u32 - 1) as usize;
    let (key, change) = (both.body(index), random.below(CHANGES));
    let number = number(key);
    match change {
        0 => both.set_speed(index, any_vector(random) * 3.0, any_vector(random)),
        1 => both.hide_or_show(index),
        2 => {
            drop_one(both, movers, 1.0, random);
            *count += 1;
        }
        3 => {
            both.ours.change(key, Change::Wake);
            both.theirs.wake(number);
        }
        4 => {
            let pose =
                Pose { position: any_vector(random) * 0.5 * METER + Vec3::Z * METER, rotation: any_turn(random) };
            both.ours.change(key, Change::Pose(pose));
            both.theirs.put(number, pose, 1);
        }
        5 | 6 => {
            both.ours.allow_rest(key, change == 5);
            both.theirs.allow_rest(number, change == 5);
        }
        // One that is not there stays so.
        _ if both.is_hidden(index) => {}
        _ => {
            both.ours.change(key, Change::Sleep);
            both.theirs.let_rest(number);
        }
    }
    change
}

/// Adds something above the floor, and no more than a few pieces of the same kind.
fn drop_one<'a>(both: &mut Both<'a>, movers: &'a [Sample], height: f32, random: &mut Random) {
    let sample = &movers[random.below(movers.len() as u32) as usize];
    let place = any_vector(random) * Vec3::new(0.5, 0.5, 0.2) + Vec3::Z * height;
    floors::add(both, sample, place, any_turn(random));
}

/// Lets piles fall, and changes something now and then. After each step, our world is put to where that of the game is.
fn compare(game: &Game, movers: &[Sample], floors: &[Sample]) {
    const WORLDS: usize = 30;
    const STEPS: usize = 500;
    /// So many steps pass between two changes at least.
    const PAUSE: usize = 40;

    let mut random = Random::new(7);
    let (mut same, mut parted, mut changes) = (0, 0, [0; CHANGES as usize]);
    // For each body and step, how often one was seen to stand still, and where both worlds do not agree.
    let (mut sights, mut others) = (0, 0);
    // How often several groups woke at once and in another order.
    let mut reordered = 0;
    // How often a body came to rest or woke, and how large the largest group was.
    let (mut slept, mut woke, mut largest) = (0, 0, 0);
    for world in 0..WORLDS {
        let mut both = floors::on_floor(game, floors, 0.0);
        both.theirs.listen(ACTIVATION, listen);
        let mut count = 1;
        for index in 0..5 {
            drop_one(&mut both, movers, 0.5 + index as f32 * 0.4, &mut random);
            count += 1;
        }
        TOLD.take();
        let (mut pause, mut last) = (PAUSE * 2, BTreeSet::new());
        for step in 0..STEPS {
            pause = pause.saturating_sub(1);
            if pause == 0 && random.below(30) == 0 {
                changes[change(&mut both, movers, &mut count, &mut random) as usize] += 1;
                pause = PAUSE;
            }
            worlds::step(&mut both);
            let [ours, theirs] = rests(&both, count);
            sights += theirs.sights.len();
            others += ours.sights.iter().filter(|(body, sights)| theirs.sights[body] != **sights).count();
            if ours.groups != theirs.groups || ours.told_by_group(&last) != theirs.told_by_group(&last) {
                // What is at the border of a cell of the grid can be near something in one world only.
                let is_near_others = near(both.ours.contacts().pairs().map(|pair| pair.map(number)))
                    != near(theirs::pairs(&both.theirs));
                let is_explained = is_near_others || ours.waits_for(&theirs) || theirs.waits_for(&ours);
                assert!(is_explained, "world {world}, step {step}:\n  {ours:?}\n  {theirs:?}");
                parted += 1;
                break;
            }
            last.clone_from(&ours.groups);
            same += 1;
            reordered += usize::from(ours.told != theirs.told);
            slept += ours.told.iter().filter(|(_, wakes)| !wakes).count();
            woke += ours.told.iter().filter(|(_, wakes)| *wakes).count();
            largest = largest.max(ours.groups.iter().map(BTreeSet::len).max().unwrap_or(0));
            worlds::follow(&mut both);
        }
    }
    println!("{others} of {sights} counts differ");
    println!(
        "{same} steps are the same, and {parted} of {WORLDS} worlds part. Groups wake in another order {reordered} times"
    );
    println!("{slept} bodies came to rest, {woke} woke, {largest} were the most together, {changes:?} changes");
    assert!(others * 200 < sights && parted * 3 < WORLDS && reordered * 1000 < same);
    assert!(slept > 150 && woke > 100 && largest > 4 && changes.iter().all(|&count| count > 5));
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn piles_rest_and_wake_as_in_the_game() {
    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    compare(&game, &movers, &floors);
}

/// Neither world is put to where the other one is here, so that all of it has to fit: falling, touching, pushing, resting.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn towers_fall_asleep_at_about_the_same_time() {
    const STEPS: usize = 500;

    let game = game();
    let [floors, movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(&game, 29, kind));
    let (block, size) = floors::block(&movers);
    for count in 1..=6 {
        let mut both = floors::on_floor(&game, &floors, 0.0);
        for index in 0..count {
            let aside = Vec3::new((index % 3) as f32 * 0.02, (index % 2) as f32 * 0.03, 0.1);
            let place = aside + Vec3::Z * (size.z * 0.5 + index as f32 * (size.z + 0.02));
            floors::add(&mut both, block, place, Quat::from_rotation_z(index as f32 * 0.1));
        }
        let mut asleep = [None; 2];
        for step in 1..=STEPS {
            worlds::step(&mut both);
            let rests = rests(&both, count + 1).map(|rest| rest.groups);
            for (asleep, groups) in asleep.iter_mut().zip(rests) {
                // All rest at once, as all are near each other.
                let sizes: Vec<_> = groups.iter().map(BTreeSet::len).collect();
                assert!(sizes.is_empty() || sizes == [count], "{count} blocks, step {step}: {groups:?}");
                *asleep = asleep.or((!sizes.is_empty()).then_some(step));
            }
        }
        println!("{count} blocks are asleep after {asleep:?} steps");
        let [Some(ours), Some(theirs)] = asleep else { panic!("{count} blocks are still awake: {asleep:?}") };
        // What lies on many others trembles a little, and begins to count again and again.
        let most = if count <= 3 { 0 } else { 64 };
        assert!(ours.abs_diff(theirs) <= most, "{count} blocks: {asleep:?}");
    }
}
