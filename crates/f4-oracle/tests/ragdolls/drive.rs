//! What the bodies of a ragdoll do for an animation, and what the animation takes over from them.

use f4_animation::{
    Placement, Pose,
    graph::{Follow, PlaceMode, Power, RagdollControls, Shares},
};
use f4_core::random::Random;
use f4_oracle::game::game;
use glam::{Quat, Vec3};

use crate::{
    files,
    people::{Both, Person},
};

pub fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_turn(random: &mut Random, most: f32) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * most)
}

/// The pose at rest, with each bone turned a little.
pub fn any_pose(person: &Person, random: &mut Random, most: f32) -> Pose {
    let mut pose = person.project.skeleton().rest_pose();
    for bone in &mut pose.bones {
        bone.rotation = (bone.rotation * any_turn(random, most)).normalize();
    }
    pose
}

pub fn any_place(random: &mut Random) -> Placement {
    let scale = if random.below(3) == 0 { random.between(0.8, 1.2) } else { 1.0 };
    Placement { translation: any_vector(random) * 100.0, rotation: any_turn(random, 3.0), scale: Vec3::splat(scale) }
}

/// One of two things for some of the bones, or for all.
fn any_shares<T: Copy>(random: &mut Random, count: usize, items: [T; 2]) -> Shares<T> {
    let takes_all = random.below(2) == 0;
    let part = [0.4, 1.0, 1.0, 1.5][random.below(4) as usize];
    let bones = (0..count).map(|_| {
        let choice = random.below(if takes_all { 2 } else { 3 }) as usize;
        items.get(choice).copied()
    });
    Shares { part, bones: bones.collect() }
}

fn any_power(random: &mut Random) -> Power {
    Power {
        torque: if random.below(4) == 0 { 0.0 } else { random.between(5.0, 800.0) },
        stiffness: random.between(0.2, 0.9),
        damping: random.between(0.5, 1.0),
        speed_by_distance: random.between(1.0, 5.0),
        least_speed: random.between(0.1, 1.0),
    }
}

fn any_follow(random: &mut Random) -> Follow {
    let mut pair = |one, two| [random.between(0.1, one), random.between(0.1, two)];
    let (position_speed, snap_speed, snap_distance) = (pair(3.0, 4.0), pair(1.0, 1.0), pair(0.2, 0.3));
    Follow {
        by_parent: random.unit(),
        damping: random.unit() * 0.5,
        acceleration: random.unit(),
        velocity: random.unit(),
        position: random.unit(),
        position_speed,
        snap: if random.below(3) == 0 { 0.0 } else { random.unit() },
        snap_speed,
        snap_distance,
    }
}

/// Three bones that are far from being in one line, by their numbers in a graph.
fn marks_of(person: &Person) -> [usize; 3] {
    let ragdoll = &person.ragdoll;
    let rest = ragdoll.skeleton().rest_pose().in_model(ragdoll.skeleton());
    let count = rest.bones.len();
    let place = |bone: usize| rest.bones[ragdoll.bone(bone)].translation;
    let size = |[a, b, c]: [usize; 3]| (place(b) - place(a)).cross(place(c) - place(a)).length();
    let all = (1..count).flat_map(|b| (b + 1..count).map(move |c| [0, b, c]));
    all.max_by(|one, other| size(*one).total_cmp(&size(*other))).unwrap()
}

/// What a graph can ask for.
fn any_controls(random: &mut Random, person: &Person) -> RagdollControls {
    let count = person.ragdoll.skeleton().bones().len();
    let marks = marks_of(person);
    let places = [None, Some(PlaceMode::Root), Some(PlaceMode::Matched(Some(marks))), Some(PlaceMode::Kept)];
    // All joints of a file share one motor in the original, where the numbers of the last bone count for all.
    let power = any_power(random);
    let powers = [power, Power { torque: 0.0, ..power }];
    let follows = [any_follow(random), any_follow(random)];
    let mut followed = (random.below(3) > 0).then(|| any_shares(random, count, follows));
    // Then bones share, and for the same reason all have to.
    if let Some(Shares { bones, .. }) = followed.as_mut().filter(|followed| followed.part > 1.0) {
        bones.iter_mut().filter(|bone| bone.is_none()).for_each(|bone| *bone = Some(follows[0]));
    }
    RagdollControls {
        powered: (random.below(3) > 0).then(|| any_shares(random, count, powers)),
        followed,
        begin: (random.below(3) == 0).then(|| random.between(0.01, 0.1)),
        place: places[random.below(4) as usize],
        held: (random.below(3) == 0).then(|| (1.0, (0..count).map(|_| random.below(2) as f32).collect())),
        animation: (random.below(2) == 0).then(|| random.unit()),
    }
}

/// How often a test tries something with each creature: a few times, or with `F4_ALL_RAGDOLLS` many.
pub fn tries(few: usize) -> usize {
    if std::env::var_os("F4_ALL_RAGDOLLS").is_some() { few * 10 } else { few }
}

/// Lets both begin from the same state, with the bodies about where a pose has them, and moving.
pub fn begin(person: &mut Person, random: &mut Random, place: Placement) {
    let near = any_pose(person, random, 0.1);
    person.put(&near, place);
    for body in person.twins.bodies() {
        person.twins.set_speed(body, any_vector(random) * 0.5, any_vector(random) * 0.5);
    }
    person.follow();
}

/// How far apart two poses are: the places of bones, their rotations, where the actor is, and how it is turned.
fn between([ours, theirs]: &Both) -> [f32; 4] {
    let apart = |one: &Placement, other: &Placement| {
        [one.translation.distance(other.translation), 1.0 - one.rotation.dot(other.rotation).abs()]
    };
    let bones = ours.0.iter().zip(&theirs.0).map(|(one, other)| apart(one, other));
    let [far, turned] = bones.fold([0.0_f32; 2], |[a, b], [c, d]| [a.max(c), b.max(d)]);
    let [moved, heading] = apart(&ours.1, &theirs.1);
    [far, turned, moved, heading]
}

/// What a test found: how far apart the speeds of bodies are as they are driven and after a step, and the worst of each
/// number of [`between`] for somebody.
#[derive(Default)]
pub struct Found {
    driven: Vec<f32>,
    steps: Vec<f32>,
    poses: [f32; 4],
}

impl Found {
    /// Lets both make a step, after they were driven.
    pub fn step(&mut self, person: &mut Person) {
        self.driven.push(person.apart());
        person.twins.step();
        self.steps.push(person.apart());
    }

    fn add(&mut self, both: &Both) {
        self.poses = std::array::from_fn(|place| self.poses[place].max(between(both)[place]));
    }

    /// Checks the poses of one, and forgets them. What rounding does grows with the size of somebody: a vertibird is
    /// 843 units long, and its parts are up to 0.15 units apart.
    fn check_poses(&mut self, person: &Person, farthest: f32) {
        let [far, turned, moved, heading] = std::mem::take(&mut self.poses);
        let skeleton = person.ragdoll.skeleton();
        let rest = skeleton.rest_pose().in_model(skeleton);
        let size = rest.bones.iter().map(|bone| bone.translation.length()).fold(0.0, f32::max);
        assert!(
            far < (size * 3e-4).max(0.04) && turned < 1e-3 && moved < farthest && heading < 1e-3,
            "{}: {far} {turned} {moved} {heading}",
            person.path
        );
    }

    /// `half` is for half of the steps, and `most` for 95 of 100. One of 50 may be apart altogether: where everything
    /// turns as fast as it can, the smallest thing counts.
    pub fn check_steps(mut self, half: f32, most: f32) {
        self.driven.sort_by(f32::total_cmp);
        self.steps.sort_by(f32::total_cmp);
        let part = |of: &[f32], part: f32| of[(of.len() as f32 * part) as usize];
        let [half_apart, apart, rarely] = [0.5, 0.95, 0.98].map(|number| part(&self.steps, number));
        let driven = part(&self.driven, 0.998);
        println!("{} steps: {driven:.4} as they begin, {half_apart:.5}, {apart:.5}, {rarely:.5}", self.steps.len());
        assert!(driven < 0.1 && half_apart < half && apart < most && rarely < 2.0);
    }
}

/// Somebody of each kind that has a ragdoll, one after the other.
pub fn for_all(with: impl FnMut(&mut Person, &mut Random)) {
    for_all_in(|_| 1.0, with);
}

/// The same for some that are smaller or larger.
fn for_all_in(size: impl Fn(&mut Random) -> f32, mut with: impl FnMut(&mut Person, &mut Random)) {
    let mut game = game();
    let mut count = 0;
    for (seed, found) in files::all().iter().enumerate() {
        let mut random = Random::new(seed as u32);
        let size = size(&mut random);
        let Some(mut person) = Person::load_in(&mut game, found, size) else { continue };
        with(&mut person, &mut random);
        count += 1;
    }
    assert_eq!(count, 26, "ragdolls of creatures");
}

#[test]
#[ignore = "needs the game's files"]
fn poses_become_bodies_and_come_back() {
    let mut found = Found::default();
    for_all(|person, random| {
        let count = person.ragdoll.skeleton().bones().len();
        for _ in 0..tries(5) {
            // The animation moves everything.
            let place = any_place(random);
            begin(person, random, place);
            let all = Shares { part: 1.0, bones: vec![Some(Power::default()); count] };
            let held = Some((1.0, vec![1.0; count]));
            let controls = RagdollControls { powered: Some(all.clone()), held, ..RagdollControls::default() };
            let pose = any_pose(person, random, 0.3);
            // Nothing turns as fast as it would have to for getting there at once.
            for _ in 0..30 {
                person.drive(&controls, &pose, place);
                found.step(person);
            }
            let bodies = person.bodies();
            let there = person.in_world(&pose, place);
            let told: Vec<_> = (0..count).map(|bone| person.ragdoll.bone(bone)).collect();
            for (body, (place, bone)) in bodies.bones.iter().zip(&there.bones).enumerate() {
                // In the mesh of the cat, two bones are tied to one body, and nothing tells another where to go.
                if !told.contains(&body) {
                    continue;
                }
                let apart = place.translation.distance(bone.translation);
                assert!(apart < 0.1, "{}: {apart}", person.path);
            }

            // And the actor takes the same pose over from bodies at it.
            let controls = RagdollControls { powered: Some(all), ..RagdollControls::default() };
            person.drive(&controls, &pose, place);
            person.follow();
            let both = person.take_over(&controls, &pose, place);
            found.add(&both);
        }
        found.check_poses(person, 0.005);
    });
    // The original moves a body a little that is where it should be, as it takes an arc cosine of almost 1.
    found.check_steps(0.05, 0.1);
}

#[test]
#[ignore = "needs the game's files"]
fn a_driven_ragdoll_moves_as_in_the_game() {
    let mut found = Found::default();
    for_all(|person, random| {
        let count = person.ragdoll.skeleton().bones().len();
        for number in 0..tries(8) {
            let (pose, place) = (any_pose(person, random, 0.3), any_place(random));
            begin(person, random, place);
            let mut controls = RagdollControls::default();
            if number % 2 == 0 {
                controls.powered = Some(Shares { part: 1.0, bones: vec![Some(any_power(random)); count] });
            } else {
                controls.followed = Some(Shares { part: 1.0, bones: vec![Some(any_follow(random)); count] });
            }
            person.drive(&controls, &pose, place);
            found.step(person);
            person.follow();
            found.add(&person.take_over(&controls, &pose, place));
        }
        found.check_poses(person, 0.005);
    });
    found.check_steps(0.01, 0.1);
}

#[test]
#[ignore = "needs the game's files"]
fn ragdolls_of_other_sizes_move_as_in_the_game() {
    let mut found = Found::default();
    let size = std::cell::Cell::new(1.0);
    let choose = |random: &mut Random| {
        size.set(random.between(0.6, 1.6));
        size.get()
    };
    for_all_in(choose, |person, random| {
        for _ in 0..tries(6) {
            let (pose, place) = (any_pose(person, random, 0.1), any_place(random));
            let place = Placement { scale: Vec3::splat(size.get()), ..place };
            begin(person, random, place);
            let controls = any_controls(random, person);
            person.drive(&controls, &pose, place);
            found.step(person);
            person.follow();
            found.add(&person.take_over(&controls, &pose, place));
        }
        found.check_poses(person, 0.05);
    });
    found.check_steps(0.01, 0.2);
}

#[test]
#[ignore = "needs the game's files"]
fn each_bone_is_driven_as_the_graph_says() {
    let mut found = Found::default();
    for_all(|person, random| {
        for _ in 0..tries(3) {
            let place = any_place(random);
            begin(person, random, place);
            // What was asked for stays for some frames, as it does in a graph.
            for _ in 0..3 {
                let controls = any_controls(random, person);
                for _ in 0..1 + random.below(3) {
                    let pose = any_pose(person, random, 0.1);
                    person.drive(&controls, &pose, place);
                    found.step(person);
                    person.follow();
                    let both = person.take_over(&controls, &pose, place);
                    found.add(&both);
                }
            }
        }
        found.check_poses(person, 0.05);
    });
    found.check_steps(0.01, 0.1);
}
