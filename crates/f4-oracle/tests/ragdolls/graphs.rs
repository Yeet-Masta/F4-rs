//! Whole graphs of somebody with a ragdoll: what they say about it, how it is driven by that, and how they get up again.
//!
//! Both graphs get the same random events, variables and steps of time. After each step both ragdolls are driven by what
//! their own graph says, physics makes a step, and both take the pose over. The next step begins for both with the bodies
//! of the game.

use std::collections::BTreeMap;

use f4_animation::{
    Placement, Pose,
    graph::{Around, Bodies, Graph, PlaceMode, RagdollControls, Shares},
    ragdoll::Scene,
};
use f4_core::random::Random;
use f4_oracle::{
    game::game,
    havok::{Bone, Controls, Track},
};
use f4_physics::Physics;
use glam::Vec3;

use crate::{
    around, files,
    people::{Person, bone, obey, placement},
    twins::SECONDS,
};

/// What the controls of ours are as tracks of the original.
fn bones_of<T: Copy>(
    shares: Option<&Shares<T>>,
    numbers: impl Fn(T) -> Vec<f32>,
) -> Option<(f32, Vec<Option<Vec<f32>>>)> {
    shares.map(|shares| (shares.part, shares.bones.iter().map(|bone| bone.map(&numbers)).collect()))
}

/// What each bone does by a track, and how much all that counts. There is nothing if it is off.
fn bones_in(track: &Controls, size: usize, used: usize) -> Option<(f32, Vec<Option<Vec<f32>>>)> {
    let item = |bone: &i8| Some(track.numbers.chunks(size).nth(usize::try_from(*bone).ok()?).unwrap()[..used].to_vec());
    (track.part > 0.0).then(|| (track.part, track.bones.iter().map(item).collect()))
}

/// How far two things are apart that bones do. There is nothing if one of them does something and the other does not.
fn between(ours: Option<(f32, Vec<Option<Vec<f32>>>)>, theirs: Option<(f32, Vec<Option<Vec<f32>>>)>) -> Option<f32> {
    let (ours, theirs) = match (ours, theirs) {
        (None, None) => return Some(0.0),
        (Some(ours), Some(theirs)) => (ours, theirs),
        _ => return None,
    };
    let mut apart = (ours.0 - theirs.0).abs();
    for (bone, one) in ours.1.iter().enumerate() {
        match (one, theirs.1.get(bone).cloned().flatten()) {
            (None, None) => {}
            (Some(one), Some(other)) => {
                let numbers = one.iter().zip(&other).map(|(one, other)| (one - other).abs() / one.abs().max(1.0));
                apart = numbers.fold(apart, f32::max);
            }
            _ => return None,
        }
    }
    Some(apart)
}

/// Checks what the two graphs say about a ragdoll.
fn check(ours: &RagdollControls, person: &Person) -> Result<(), String> {
    let track = |track| person.character.controls(track);
    let number = |of| Some(track(of)).filter(|track| track.part > 0.0).map(|track| track.numbers[0]);
    let near = |one: Option<f32>, other: Option<f32>| match (one, other) {
        (None, None) => true,
        (Some(one), Some(other)) => (one - other).abs() < 1e-4,
        _ => false,
    };
    let powered = bones_of(ours.powered.as_ref(), |power| {
        vec![power.torque, power.stiffness, power.damping, power.speed_by_distance, power.least_speed]
    });
    let apart = between(powered, bones_in(&track(Track::Powered), 8, 5));
    if apart.is_none_or(|apart| apart > 1e-3) {
        let short = |track: Controls| (track.part, track.numbers, track.bones.len());
        return Err(format!(
            "powered: {apart:?} {:?} {:?}\n followed {:?} {:?}",
            ours.powered.as_ref().map(|shares| (shares.part, shares.bones[0])),
            short(track(Track::Powered)),
            ours.followed.as_ref().map(|shares| (shares.part, shares.bones[0])),
            short(track(Track::Followed))
        ));
    }
    let followed = bones_of(ours.followed.as_ref(), |follow| vec![follow.by_parent, follow.damping]);
    let apart = between(followed, bones_in(&track(Track::Followed), 16, 2));
    if apart.is_none_or(|apart| apart > 1e-3) {
        return Err(format!("followed: {apart:?} {:?} {:?}", ours.followed, track(Track::Followed)));
    }
    if !near(ours.begin, number(Track::Begin)) {
        return Err(format!("begin: {:?} {:?}", ours.begin, number(Track::Begin)));
    }
    if !near(ours.animation, number(Track::Blend)) {
        return Err(format!("animation: {:?} {:?}", ours.animation, number(Track::Blend)));
    }
    let held = track(Track::Held);
    let count = person.ragdoll.skeleton().bones().len();
    let is_held = |bone: usize| held.part >= 1.0 && held.numbers.get(bone).is_some_and(|weight| *weight >= 1.0);
    if (0..count).any(|bone| ours.holds(bone) != is_held(bone)) {
        return Err(format!("held: {:?} {held:?}", ours.held));
    }
    let mode = Some(track(Track::Place)).filter(|track| track.part > 0.0).map(|track| {
        let [[a, b, c, d], [e, f, mode, _]] = [track.numbers[0], track.numbers[1]].map(f32::to_le_bytes);
        let marks = [[a, b], [c, d], [e, f]].map(i16::from_le_bytes).map(|mark| usize::try_from(mark).ok());
        match (mode, marks) {
            (2, [Some(a), Some(b), Some(c)]) => PlaceMode::Matched(Some([a, b, c])),
            (2, _) => PlaceMode::Matched(None),
            (4, _) => PlaceMode::Root,
            _ => PlaceMode::Kept,
        }
    });
    if ours.place != mode {
        return Err(format!("place: {:?} {mode:?}", ours.place));
    }
    Ok(())
}

/// The bone that is farthest from where the other has it, in units of the game and in parts of a turn.
fn off(ours: &Pose, theirs: &[Bone]) -> (f32, String) {
    let bones = ours.bones.iter().zip(theirs).map(|(one, other)| {
        let other_place = placement(other);
        let way = one.translation.distance(other_place.translation);
        (way.max(100.0 * (1.0 - one.rotation.dot(other_place.rotation).abs())), other.name.clone())
    });
    bones.max_by(|one, other| one.0.total_cmp(&other.0)).unwrap()
}

/// How far somebody falls before they are put back.
const FARTHEST: f32 = 300.0;

/// How often something happened, by what it is.
type Seen = BTreeMap<String, usize>;

fn run(person: &mut Person, dice: u32, seed: u32, steps: usize, seen: &mut Seen) -> Result<(), String> {
    let mut random = Random::new(seed);
    let mut graph = Graph::new(&person.project, dice);
    let events: Vec<String> = graph.events().map(str::to_owned).collect();
    let named = |parts: &[&str]| {
        let is_one = |event: &&String| parts.iter().any(|part| event.to_ascii_lowercase().contains(part));
        events.iter().filter(is_one).cloned().collect::<Vec<_>>()
    };
    let falling = named(&["ragdoll", "getup", "reanimat"]);
    let about = named(&["death", "knock", "stagger", "recoil", "start"]);
    let from =
        [&falling, &falling, &about, &events].into_iter().filter(|events| !events.is_empty()).collect::<Vec<_>>();
    let variables: Vec<(String, bool)> = graph
        .variables()
        .map(|(name, real)| (name.to_owned(), real))
        .filter(|(name, _)| {
            let name = name.to_ascii_lowercase();
            ["ragdoll", "getup", "force", "blendfraction", "powered"].iter().any(|part| name.contains(part))
        })
        .collect();
    let mut place = Placement::IDENTITY;
    let rest = person.project.skeleton().rest_pose();
    person.put(&rest, place);
    person.follow();
    let mut log = Vec::new();
    let mut actor = rest.clone();
    person.character.set_last_pose(&actor.bones.iter().map(bone).collect::<Vec<_>>());
    for step in 0..steps {
        if random.below(12) == 0 {
            let from = from[random.below(from.len() as u32) as usize];
            let event = &from[random.below(from.len() as u32) as usize];
            let both = [graph.send(event), person.character.send(event)];
            log.push(format!("{step}: {event} {both:?}"));
        }
        if random.below(40) == 0 && !variables.is_empty() {
            let (name, is_real) = &variables[random.below(variables.len() as u32) as usize];
            if *is_real {
                let value = random.unit();
                graph.set_real(name, value);
                person.character.set_real(name, value);
                log.push(format!("{step}: {name} {value}"));
            }
        }
        // Nothing holds them, and far from the middle of the world places are less exact.
        if place.translation.length() > FARTHEST {
            let mut bodies = person.bodies();
            bodies.bones.iter_mut().for_each(|bone| bone.translation -= place.translation);
            place.translation = Vec3::ZERO;
            person.put_bones(&bodies);
            person.follow();
        }
        let around = Around { place, ..Around::default() };
        graph.set_around(around);
        around::show(around);
        let twins = &person.twins;
        let velocities: Vec<Vec3> = twins
            .ours
            .bodies(twins.system)
            .iter()
            .map(|body| twins.ours.body(*body).unwrap().velocity.linear)
            .collect();
        graph.set_bodies(Some(Bodies {
            ragdoll: person.ragdoll.clone(),
            pose: person.bodies(),
            velocities,
            actor: actor.clone(),
        }));
        let (_, there) = person.character.play_at(place.translation, place.rotation, SECONDS);
        let played = graph.play(SECONDS);
        let problem = |what: String| {
            format!(
                "{}, seed {seed}, step {step}: {what}\n{}\n{:?}",
                person.path,
                log[log.len().saturating_sub(8)..].join("\n"),
                person.character.nodes().iter().map(|node| format!("{} {}", node.class, node.name)).collect::<Vec<_>>()
            )
        };
        for node in person.character.nodes() {
            if ["Ragdoll", "GetUp", "PoseMatching", "KeyframeBones"].iter().any(|part| node.class.contains(part)) {
                *seen.entry(node.class.to_owned()).or_default() += 1;
            }
        }
        let none = RagdollControls::default();
        let controls = played.ragdoll().unwrap_or(&none).clone();
        check(&controls, person).map_err(&problem)?;
        let now = place * played.motion;
        let (way, name) = off(&played.pose, &person.character.played_pose());
        if way > 0.1 {
            let theirs = person.character.played_pose();
            let far: Vec<_> = played
                .pose
                .bones
                .iter()
                .zip(&theirs)
                .filter(|(a, b)| {
                    a.translation.distance(b.translation) > 50.05 || a.rotation.dot(b.rotation).abs() < 0.1
                })
                .map(|(a, b)| {
                    format!(
                        "{} {:.2} {:.3}",
                        b.name,
                        a.translation.distance(b.translation),
                        a.rotation.dot(b.rotation).abs()
                    )
                })
                .collect();
            return Err(problem(format!(
                "{name} is {way} away {} {far:?}\nours {:?} theirs {:?} {}",
                theirs.len(),
                graph.clips(),
                person.character.clips(),
                played
                    .pose
                    .bones
                    .iter()
                    .zip(&theirs)
                    .take(3)
                    .map(|(a, b)| format!("{:?} {:?}; ", a.translation, b.translation))
                    .collect::<String>()
            )));
        }
        let way = now.translation.distance(there.translation);
        // Who gets up is turned by three bones, and the original makes their directions as long as 1 by way of an estimate.
        // Those of a mirelurk king are almost in a line.
        if way > 0.3 || now.rotation.dot(there.rotation).abs() < 0.999 {
            return Err(problem(format!("the place is {way} away: {now:?} {there:?}")));
        }
        place = placement(&there);
        place.scale = Vec3::ONE;
        place.rotation = place.rotation.normalize();

        let pose = Pose { bones: person.character.played_pose().iter().map(placement).collect() };
        person.character.drive(&person.game_ragdoll, &there, SECONDS);
        let scene = Scene { ragdoll: &person.ragdoll, controls: &controls, pose: &pose, place };
        let orders = person.driver.drive(&scene, SECONDS);
        match &orders {
            Some(orders) => obey(&mut person.twins, &person.ragdoll, orders, SECONDS),
            None => person.twins.ours.pull(person.twins.system, &vec![None; person.ragdoll.skeleton().bones().len()]),
        }
        person.twins.step();
        *seen.entry(format!("{} steps", if person.apart() < 0.2 { "same" } else { "other" })).or_default() += 1;
        person.follow();
        let both = person.take_over(&controls, &pose, place);
        actor = Pose { bones: both[1].0.clone() };
        person.character.set_last_pose(&actor.bones.iter().map(bone).collect::<Vec<_>>());
        place = both[1].1;
        place.rotation = place.rotation.normalize();
        place.scale = Vec3::ONE;
    }
    Ok(())
}

#[test]
#[ignore = "needs the game's files"]
fn graphs_drive_ragdolls_as_in_the_game() {
    let mut game = game();
    around::stand_in(&mut game);
    let (mut seen, mut problems) = (Seen::new(), Vec::new());
    let seeds = if std::env::var_os("F4_ALL_RAGDOLLS").is_some() { 1..=5 } else { 1..=1 };
    for (found, seed) in files::all().iter().flat_map(|found| seeds.clone().map(move |seed| (found, seed))) {
        let dice = game.random(77).number();
        let Some(mut person) = Person::load(&mut game, found) else { continue };
        if let Err(problem) = run(&mut person, dice, seed, 400, &mut seen) {
            problems.push(problem);
        }
    }
    println!("{seen:?}");
    assert!(problems.is_empty(), "{}:\n{}", problems.len(), problems.join("\n\n"));
    for class in [
        "hkbGetUpModifier",
        "hkbKeyframeBonesModifier",
        "hkbPoseMatchingGenerator",
        "hkbPoweredRagdollControlsModifier",
        "hkbRigidBodyRagdollControlsModifier",
    ] {
        assert!(seen.get(class).is_some_and(|count| *count > 500), "{class} hardly ran");
    }
    assert!(seen.get("other steps").is_none_or(|others| others * 100 < seen["same steps"]), "{seen:?}");
}
