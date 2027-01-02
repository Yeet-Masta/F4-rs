//! Whole graphs of somebody with a ragdoll: what they say about it, how it is driven by that, and how they get up again.
//!
//! Both graphs get the same random events, variables and steps of time. After each step both ragdolls are driven by what
//! their own graph says, physics makes a step, and both take the pose over. The next step begins for both with the bodies
//! of the game.

use std::collections::BTreeMap;

use f4_animation::{
    Placement, Pose,
    graph::{Around, Bodies, Graph, PlaceMode, RagdollControls, Shares},
};
use f4_core::random::Random;
use f4_oracle::{
    game::game,
    havok::{Bone, Controls, Track},
};
use f4_physics::{BodyKey, Physics};
use glam::Vec3;

use crate::{
    around, files,
    people::{Person, bone, placement},
    twins::{SECONDS, Twins},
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

const SAME: &str = "same steps";
const OTHER: &str = "other steps";
/// Bones that are followed and pulled at once.
const TWICE: &str = "steps with a bone that is wanted twice";
/// How far somebody falls before they are put back.
const FARTHEST: f32 = 300.0;

/// How often each class of nodes ran, and how often both ragdolls moved in the same way or not.
type Seen = BTreeMap<String, usize>;

/// Somebody whose graph runs in both.
struct Run<'p, 'g> {
    person: &'p mut Person<'g>,
    graph: Graph,
    random: Random,
    /// Groups of events, of which each is as likely.
    events: Vec<Vec<String>>,
    /// Variables with a fraction that are about ragdolls.
    variables: Vec<String>,
    place: Placement,
    /// How somebody lay last, with what was taken over from the ragdoll.
    actor: Pose,
    log: Vec<String>,
}

impl<'p, 'g> Run<'p, 'g> {
    fn new(person: &'p mut Person<'g>, dice: u32, seed: u32) -> Self {
        let graph = Graph::new(&person.project, dice);
        let named = |parts: &[&str]| {
            let is_one = |event: &&str| parts.iter().any(|part| event.to_ascii_lowercase().contains(part));
            graph.events().filter(is_one).map(str::to_owned).collect::<Vec<_>>()
        };
        let falling = named(&["ragdoll", "getup", "reanimat"]);
        let about = named(&["death", "knock", "stagger", "recoil", "start"]);
        let mut events = vec![falling.clone(), falling, about, named(&[""])];
        events.retain(|events| !events.is_empty());
        let is_about = |name: &str| {
            let name = name.to_ascii_lowercase();
            ["ragdoll", "getup", "force", "blendfraction", "powered"].iter().any(|part| name.contains(part))
        };
        let variables = graph.variables().filter(|(name, is_real)| *is_real && is_about(name));
        let variables = variables.map(|(name, _)| name.to_owned()).collect();
        let (place, actor) = (Placement::IDENTITY, person.project.skeleton().rest_pose());
        person.put(&actor, place);
        person.follow();
        let mut run =
            Self { person, graph, random: Random::new(seed), events, variables, place, actor, log: Vec::new() };
        run.lie();
        run
    }

    /// Tells the game how the actor lay last.
    fn lie(&mut self) {
        let pose: Vec<_> = self.actor.bones.iter().map(bone).collect();
        self.person.character.set_last_pose(&pose);
    }

    /// Sends an event to both now and then, or sets a variable.
    fn tell(&mut self, step: usize) {
        let Self { person, graph, random, log, .. } = self;
        let mut one_of = |all: usize| random.below(all as u32) as usize;
        if one_of(12) == 0 {
            let events = &self.events[one_of(self.events.len())];
            let event = &events[one_of(events.len())];
            let both = [graph.send(event), person.character.send(event)];
            log.push(format!("{step}: {event} {both:?}"));
        }
        if one_of(40) == 0 && !self.variables.is_empty() {
            let name = &self.variables[one_of(self.variables.len())];
            let value = random.unit();
            graph.set_real(name, value);
            person.character.set_real(name, value);
            log.push(format!("{step}: {name} {value}"));
        }
    }

    /// Says to both where the character and its bodies are.
    fn show(&mut self) {
        // Nothing holds them, and far from the middle of the world places are less exact.
        if self.place.translation.length() > FARTHEST {
            let mut bodies = self.person.bodies();
            bodies.bones.iter_mut().for_each(|bone| bone.translation -= self.place.translation);
            self.place.translation = Vec3::ZERO;
            self.person.put_bones(&bodies);
            self.person.follow();
        }
        let around = Around { place: self.place, ..Around::default() };
        self.graph.set_around(around);
        around::show(around);
        let Twins { ours, system, .. } = &self.person.twins;
        let velocity = |body: &BodyKey| ours.body(*body).unwrap().velocity.linear;
        self.graph.set_bodies(Some(Bodies {
            ragdoll: self.person.ragdoll.clone(),
            pose: self.person.bodies(),
            velocities: ours.bodies(*system).iter().map(velocity).collect(),
            actor: self.actor.clone(),
        }));
    }

    /// Lets both graphs play, and then both ragdolls go along with that for a step.
    fn step(&mut self, seen: &mut Seen) -> Result<(), String> {
        self.show();
        let Placement { translation, rotation, .. } = self.place;
        let (_, there) = self.person.character.play_at(translation, rotation, SECONDS);
        let played = self.graph.play(SECONDS);
        for node in self.person.character.nodes() {
            *seen.entry(node.class.to_owned()).or_default() += 1;
        }

        let controls = played.ragdoll().cloned().unwrap_or_default();
        check(&controls, self.person)?;
        let is_wanted_twice = |bone| {
            controls.followed.as_ref().is_some_and(|all| all.get(bone).is_some())
                && controls.powered.as_ref().is_some_and(|all| all.get(bone).is_some())
        };
        if (0..self.person.ragdoll.skeleton().bones().len()).any(is_wanted_twice) {
            *seen.entry(TWICE.to_owned()).or_default() += 1;
        }
        let theirs = self.person.character.played_pose();
        let (way, name) = off(&played.pose, &theirs);
        if way > 0.1 {
            return Err(format!(
                "{name} is {way} away, and ours plays {:?}, theirs {:?}",
                self.graph.clips(),
                self.person.character.clips()
            ));
        }
        let now = self.place * played.motion;
        let way = now.translation.distance(there.translation);
        // Who gets up is turned by three bones, and the original makes their directions as long as 1 by way of an estimate.
        // Those of a mirelurk king are almost in a line.
        if way > 0.3 || now.rotation.dot(there.rotation).abs() < 0.999 {
            return Err(format!("the place is {way} away: {now:?} {there:?}"));
        }

        self.place = upright(placement(&there));
        let pose = Pose { bones: theirs.iter().map(placement).collect() };
        self.person.drive_played(&controls, &pose, self.place);
        self.person.twins.step();
        let steps = if self.person.apart() < 0.2 { SAME } else { OTHER };
        *seen.entry(steps.to_owned()).or_default() += 1;
        self.person.follow();
        let [_, (pose, place)] = self.person.take_over(&controls, &pose, self.place);
        (self.actor, self.place) = (Pose { bones: pose }, upright(place));
        self.lie();
        Ok(())
    }

    fn run(mut self, steps: usize, seen: &mut Seen) -> Result<(), String> {
        const SHOWN: usize = 8;
        for step in 0..steps {
            self.tell(step);
            if let Err(problem) = self.step(seen) {
                let log = self.log[self.log.len().saturating_sub(SHOWN)..].join("\n");
                return Err(format!("{}, step {step}: {problem}\n{log}", self.person.path));
            }
        }
        Ok(())
    }
}

/// The same place for somebody of the usual size, without what rounding adds.
fn upright(place: Placement) -> Placement {
    Placement { rotation: place.rotation.normalize(), scale: Vec3::ONE, ..place }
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
        problems.extend(Run::new(&mut person, dice, seed).run(400, &mut seen).err());
    }
    for what in [SAME, OTHER, TWICE] {
        println!("{} {what}", seen.get(what).copied().unwrap_or_default());
    }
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
    assert!(seen.get(OTHER).is_none_or(|others| others * 100 < seen[SAME]), "{seen:?}");
}
