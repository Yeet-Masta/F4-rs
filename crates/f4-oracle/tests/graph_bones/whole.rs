//! A whole person with a weapon who looks, aims, stands on uneven ground and holds the weapon with both hands, all at once.
//!
//! `graph_poses.rs` compares whole graphs much more closely, but there nobody sees anything.

use std::collections::BTreeSet;

use f4_animation::graph::{Around, Behavior, Feet, Graph, Hands, Played, Project};
use f4_core::random::Random;
use f4_oracle::{
    game::game,
    havok::{Bone, Character},
};

use super::{Input, Inputs, Nudge, Ours, Tolerance, around, distance, ground, nudges, read, runs};

const PROJECT: &str = r"Actors\Character\RaiderProject.hkx";
const ADDED: [(&str, &[&str]); 2] = [
    (
        r"Actors\Character\Behaviors\MTBehavior.hkx",
        &[
            r"Actors\Character\Animations\MT\Confident",
            r"Actors\Character\Animations\MT\Neutral",
            r"Actors\Character\Animations",
        ],
    ),
    (
        r"Actors\Character\Behaviors\WeaponBehavior.hkx",
        &[
            r"Actors\Character\Animations\Weapon\MachineGun",
            r"Actors\Character\Animations\Paired",
            r"Actors\Character\Animations",
        ],
    ),
];
const ENTRANCE: &str = "g_weapForceEquipInstant";
const EVENTS: [&str; 15] = [
    "moveStart",
    "moveStop",
    "sneakStart",
    "sneakStop",
    "attackStart",
    "attackRelease",
    "reloadStart",
    "reloadEnd",
    "sightedStateEnter",
    "sightedStateExit",
    "sprintStart",
    "sprintStop",
    "TurnLeft",
    "TurnStop",
    "weapEquip",
];
/// What turns the modifiers on, which the game sets for an actor.
const SWITCHES: [&str; 10] = [
    "bAimActive",
    "bAimEnabled",
    "bAimCaptureEnabled",
    "bAllowHeadTracking",
    "bHeadTrackingOn",
    "bGraphWantsFootIK",
    "LeftHandIKControlsModifierActive",
    "HandIKControlsDataActive",
    "HandIKControlsDataActive_Mirrored",
    "bUseRifleReadyDirectAt",
];
const NUMBERS: [(&str, [f32; 2]); 8] = [
    ("fLeftHandIKTransformOnFraction", [0.0, 1.5]),
    ("AimHeadingMaxCW", [0.0, 120.0]),
    ("AimHeadingMaxCCW", [0.0, 120.0]),
    ("AimPitchMaxUp", [0.0, 90.0]),
    ("AimPitchMaxDown", [0.0, 90.0]),
    ("m_worldFromModelFeedbackGain", [0.0, 0.6]),
    ("Speed", [0.0, 300.0]),
    ("Direction", [0.0, 1.0]),
];

/// Those of looking, aiming and standing, and what they add up to where one hangs from another.
const TOLERANCE: Tolerance = Tolerance { turn: 4e-2, place: 3e-2, angle: 0.05 };

fn load(ours: &mut Graph, project: &Project, theirs: &mut Character, files: &dyn Fn(&str) -> Option<Vec<u8>>) -> Ours {
    for (graph, folders) in ADDED {
        assert!(theirs.add_graph(graph, folders).is_some(), "the game cannot add {graph}");
        let behavior = Behavior::load(graph, folders, &mut |path: &str| Ok(files(path))).unwrap();
        assert!(ours.add(&behavior), "we cannot add {graph}");
    }
    Ours { graph: ours.clone(), feet: Feet::new(project), hands: Hands::new(project) }
}

/// What both get before a step.
fn inputs(random: &mut Random, step: usize) -> Vec<Input> {
    let mut inputs = Vec::new();
    if step == 1 {
        inputs.push(Input::Event(ENTRANCE.into()));
    }
    for (index, name) in SWITCHES.into_iter().enumerate() {
        if step == 0 || random.below(150) == index as u32 {
            inputs.push(Input::Integer(name.into(), i32::from(random.below(5) > 0)));
        }
    }
    for (name, [low, high]) in NUMBERS {
        if step == 0 || random.below(100) == 0 {
            inputs.push(Input::Real(name.into(), random.between(low, high)));
        }
    }
    if random.below(15) == 0 {
        inputs.push(Input::Event(EVENTS[random.below(EVENTS.len() as u32) as usize].into()));
    }
    inputs
}

fn apply(input: &Input, theirs: &mut Character) -> bool {
    match input {
        Input::Event(event) => theirs.send(event),
        Input::Real(name, value) => theirs.set_real(name, *value),
        Input::Integer(name, value) => theirs.set_integer(name, *value),
    }
}

/// The first bone that is somewhere else, and how far.
fn first_off(played: &Played, theirs: &[Bone]) -> Option<(String, f32)> {
    let bones = played.pose.bones.iter().zip(theirs);
    let mut off = bones.map(|(ours, theirs)| (&theirs.name, distance(ours, theirs, TOLERANCE)));
    off.find(|(_, off)| *off > 1.0).map(|(name, off)| (name.clone(), off))
}

/// A step of ours with what comes before it, to be done again.
struct Before {
    ours: Ours,
    given: Vec<Input>,
    around: Around,
    seconds: f32,
}

impl Before {
    fn step(&self, nudge: Nudge) -> (Ours, Played) {
        let mut ours = self.ours.clone();
        self.given.iter().for_each(|input| _ = input.apply(&mut ours.graph));
        ours.graph.set_around(nudge.apply(self.around));
        let played = ours.graph.play(self.seconds);
        (ours, played)
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_look_aim_stand_and_hold_at_once_as_in_the_game() {
    const STEPS: usize = 500;
    const STILL: Nudge = Nudge(0.0, 0.0);
    /// Steps in which an error of rounding may decide something in the original, out of all.
    const MOST_NUDGED: usize = 10;
    let game = &mut *game();
    game.behaviors();
    game.leave_bones_alone();
    around::stand_in(game);
    let (mut stood, mut held, mut nudged, mut all) = (0, 0, 0, 0);
    let mut classes = BTreeSet::new();
    for seed in 1..=runs() {
        let dice = game.random(77).number();
        let behaviors = game.behaviors();
        let files = |path: &str| read(behaviors, path);
        let mut theirs = behaviors.character(PROJECT).unwrap();
        let project = Project::load(PROJECT, &mut |path: &str| Ok(files(path))).unwrap();
        let mut ours = load(&mut Graph::new(&project, dice), &project, &mut theirs, &files);
        let mut random = Inputs { random: Random::new(seed), events: Vec::new(), variables: Vec::new() };
        let mut around = Around::default();
        let mut last: Option<Before> = None;
        for step in 0..STEPS {
            let given = inputs(&mut random.random, step);
            given.iter().for_each(|input| _ = apply(input, &mut theirs));
            if step % 25 == 0 {
                random.look_around(&mut around, 500.0);
            }
            around::show(around);
            let seconds = if random.random.below(8) == 0 { random.seconds() } else { 1.0 / 30.0 };
            let before = Before { ours: ours.clone(), given, around, seconds };
            theirs.play(seconds);
            let pose = theirs.pose();
            let (now, played) = before.step(STILL);
            let (now, mut played) = if let Some((bone, off)) = first_off(&played, &pose) {
                // The same a little elsewhere, in this step or in the last one.
                nudged += 1;
                let this = nudges().map(|nudge| before.step(nudge));
                let earlier = last.iter().flat_map(|last| {
                    nudges().map(|nudge| {
                        let (ours, _) = last.step(nudge);
                        Before { ours, given: before.given.clone(), ..before }.step(STILL)
                    })
                });
                let right = this.chain(earlier).find(|(_, played)| first_off(played, &pose).is_none());
                right.unwrap_or_else(|| panic!("seed {seed}, step {step}: {bone} is off by {off}"))
            } else {
                (now, played)
            };
            last = Some(before);
            ours = now;
            classes.extend(theirs.nodes().iter().map(|node| node.class));

            let place = ground::somewhere(around.place);
            let stood_now = ground::stand(&mut ours, &mut theirs, &mut played, &place, seconds, TOLERANCE)
                .unwrap_or_else(|problem| panic!("seed {seed}, step {step}: {problem}"));
            let (pose, stand) = stood_now.expect("people have feet");
            let off = first_off(&played, &pose);
            assert!(off.is_none(), "seed {seed}, step {step}, feet: {off:?}");
            let plain = played.clone();
            let pose = theirs.hold(seconds).expect("people have hands");
            ours.hands.as_mut().expect("people have hands").hold(&mut played, seconds);
            let off = first_off(&played, &pose);
            assert!(off.is_none(), "seed {seed}, step {step}, hands: {off:?}");
            stood += usize::from(stand.is_grounded);
            held += usize::from(plain.pose != played.pose);
            all += 1;
        }
    }
    println!("{all} steps, {nudged} nudged, feet stood in {stood}, hands held in {held}, {classes:?}");
    for class in ["BSLookAtModifier", "BSDirectAtModifier", "BSOffsetAnimationGenerator", "hkbHandIkControlsModifier"] {
        assert!(classes.contains(class), "no {class} ran");
    }
    assert!(stood > all / 4 && held > all / 10 && nudged * MOST_NUDGED < all);
}
