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

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_turn(random: &mut Random, most: f32) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * most)
}

/// The pose at rest, with each bone turned a little.
fn any_pose(person: &Person, random: &mut Random, most: f32) -> Pose {
    let mut pose = person.project.skeleton().rest_pose();
    for bone in &mut pose.bones {
        bone.rotation = (bone.rotation * any_turn(random, most)).normalize();
    }
    pose
}

fn any_place(random: &mut Random) -> Placement {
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
fn tries(few: usize) -> usize {
    if std::env::var_os("F4_ALL_RAGDOLLS").is_some() { few * 20 } else { few }
}

/// Lets both begin from the same state, with the bodies about where a pose has them, and moving.
fn begin(person: &mut Person, random: &mut Random, place: Placement) {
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

/// The worst numbers of a test: how far apart the speeds of bodies are as they are driven and after a step, and the four
/// of [`between`].
#[derive(Default)]
struct Worst([f32; 6]);

/// How far apart speeds were after each step, which is mostly far less than in the worst one.
#[derive(Default)]
struct Steps(Vec<f32>);

impl Steps {
    /// `most` is for half of them and for 95 of 100.
    fn check(mut self, most: [f32; 2]) {
        self.0.sort_by(f32::total_cmp);
        let part = |part: f32| self.0[(self.0.len() as f32 * part) as usize];
        let found = [part(0.5), part(0.95)];
        println!("{} steps, half below {:.5} and 95 of 100 below {:.5}", self.0.len(), found[0], found[1]);
        assert!(found[0] <= most[0] && found[1] <= most[1], "{found:?}");
    }
}

impl Worst {
    fn add(&mut self, place: usize, number: f32) {
        self.0[place] = self.0[place].max(number);
    }

    fn add_poses(&mut self, both: &Both) {
        for (place, number) in between(both).into_iter().enumerate() {
            self.add(place + 2, number);
        }
    }

    fn check(&self, who: &str, most: [f32; 6]) {
        println!("{:.5?} {who}", self.0);
        assert!(self.0.iter().zip(most).all(|(number, most)| *number <= most), "{who}: {:?}", self.0);
    }
}

/// Somebody of each kind that has a ragdoll, one after the other.
fn for_all(mut with: impl FnMut(&mut Person, &mut Random)) {
    let mut game = game();
    let mut count = 0;
    for (seed, found) in files::all().iter().enumerate() {
        let Some(mut person) = Person::load(&mut game, found) else { continue };
        with(&mut person, &mut Random::new(seed as u32));
        count += 1;
    }
    assert_eq!(count, 26, "ragdolls of creatures");
}

#[test]
#[ignore = "needs the game's files"]
fn poses_become_bodies_and_come_back() {
    for_all(|person, random| {
        let count = person.ragdoll.skeleton().bones().len();
        let mut worst = Worst::default();
        for _ in 0..tries(5) {
            // The animation moves everything.
            let place = any_place(random);
            begin(person, random, place);
            let all = Shares { part: 1.0, bones: vec![Some(Power::default()); count] };
            let held = Some((1.0, vec![1.0; count]));
            let controls = RagdollControls { powered: Some(all.clone()), held, ..RagdollControls::default() };
            let pose = any_pose(person, random, 0.3);
            // Nothing turns as fast as it would have to for getting there at once.
            for _ in 0..12 {
                person.drive(&controls, &pose, place);
                worst.add(0, person.apart());
                person.twins.step();
                worst.add(1, person.apart());
            }
            let bodies = person.bodies();
            let there = person.in_world(&pose, place);
            for (body, bone) in bodies.bones.iter().zip(&there.bones) {
                worst.add(4, body.translation.distance(bone.translation));
            }

            // And the actor takes the same pose over from bodies at it.
            let controls = RagdollControls { powered: Some(all), ..RagdollControls::default() };
            person.drive(&controls, &pose, place);
            person.follow();
            let both = person.take_over(&controls, &pose, place);
            worst.add_poses(&both);
        }
        worst.check(person.path, [0.1, 0.1, 0.01, 0.0001, 0.001, 0.001]);
    });
}

#[test]
#[ignore = "needs the game's files"]
fn a_driven_ragdoll_moves_as_in_the_game() {
    let mut steps = Steps::default();
    for_all(|person, random| {
        let count = person.ragdoll.skeleton().bones().len();
        let mut worst = Worst::default();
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
            worst.add(0, person.apart());
            person.twins.step();
            worst.add(1, person.apart());
            steps.0.push(person.apart());
            person.follow();
            worst.add_poses(&person.take_over(&controls, &pose, place));
        }
        worst.check(person.path, [0.1, 6.0, 0.02, 0.0001, 0.005, 0.0001]);
    });
    steps.check([0.01, 0.1]);
}

#[test]
#[ignore = "needs the game's files"]
fn each_bone_is_driven_as_the_graph_says() {
    let mut steps = Steps::default();
    for_all(|person, random| {
        let mut worst = Worst::default();
        for _ in 0..tries(3) {
            let place = any_place(random);
            begin(person, random, place);
            // What was asked for stays for some frames, as it does in a graph.
            for _ in 0..3 {
                let controls = any_controls(random, person);
                for _ in 0..1 + random.below(3) {
                    let pose = any_pose(person, random, 0.1);
                    person.drive(&controls, &pose, place);
                    worst.add(0, person.apart());
                    person.twins.step();
                    worst.add(1, person.apart());
                    steps.0.push(person.apart());
                    person.follow();
                    worst.add_poses(&person.take_over(&controls, &pose, place));
                }
            }
        }
        worst.check(person.path, [0.1, 6.0, 0.02, 0.0001, 0.05, 0.0001]);
    });
    steps.check([0.01, 0.1]);
}
