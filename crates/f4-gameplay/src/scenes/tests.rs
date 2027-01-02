//! Scenes that are made up, without the game.

use f4_core::random::Random;
use f4_forms::{FormId, Forms, Link, condition::Condition, load_order::Slot, quest::Quest, scene::Scene};
use f4_world::ReferenceKey;

use super::{Cast, Director, Disturbance, Doing, Event, Part, Performance, Persuading, Plan, Presence, SceneSettings};
use crate::dialogue::{
    Circumstances, Date, Talk,
    tests::{forms_in, numbers, record},
};

/// Actors who are always there. What they say takes two frames.
#[derive(Default)]
struct Actors {
    started: u32,
    left: u32,
}

impl Circumstances for Actors {
    fn is_true(&mut self, _: &Condition, _: Talk, _: Option<Link<Quest>>) -> bool {
        true
    }

    fn is_running(&self, _: Link<Quest>) -> bool {
        true
    }

    fn player(&self) -> Option<ReferenceKey> {
        None
    }

    fn is_activated(&self, _: ReferenceKey) -> bool {
        true
    }
}

impl Cast for Actors {
    fn presence(&self, _: &Plan, _: u32) -> Presence {
        Presence::Actor { is_unavailable: false, is_elsewhere: false }
    }

    fn reference(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn is_out_of_reach(&self, _: Link<Quest>, _: u32) -> bool {
        false
    }

    fn is_optional(&self, plan: &Plan, actor: u32) -> bool {
        plan.is_optional(actor)
    }

    fn can_begin(&mut self, _: &mut Performance, _: &mut Random) -> bool {
        true
    }

    fn gather(&mut self, _: &mut Performance) {}

    fn note_begin(&mut self, _: &Performance) {}

    fn dismiss(&mut self, _: &mut Performance) {}

    fn start(&mut self, _: &mut Performance, _: usize, _: &mut Random) -> Doing {
        self.started += 1;
        self.left = 2;
        Doing::GoesOn
    }

    fn update(&mut self, _: &mut Performance, _: usize, _: &mut Random) -> Doing {
        self.left -= 1;
        if self.left == 0 { Doing::IsOver } else { Doing::GoesOn }
    }

    fn end(&mut self, _: &mut Performance, _: usize, _: &mut Random) -> bool {
        true
    }

    fn forget(&mut self, _: &mut Performance, _: usize) {}

    fn is_talking(&self, _: &Performance, _: usize) -> bool {
        self.left > 0
    }

    fn leave(&mut self, _: &mut Performance, _: usize) {}

    fn heed_player(&mut self, _: &Performance) {}

    fn lose_player(&mut self, _: &Performance) {}

    fn is_disturbed(&self, _: &Plan, _: Disturbance) -> bool {
        false
    }

    fn player_is_elsewhere(&self, _: &Plan) -> bool {
        false
    }

    fn distance(&self, _: Link<Scene>) -> f32 {
        0.0
    }

    fn greet(&mut self, _: Link<Quest>, _: u32) {}

    fn ends_at_once(&self, _: Option<Link<Quest>>) -> bool {
        false
    }
}

const QUEST: u32 = 0x800;
const SCENE: u32 = 0x801;

/// A field without contents.
fn mark(tag: &'static [u8; 4]) -> (&'static [u8; 4], Vec<u8>) {
    (tag, Vec::new())
}

/// A phase with these flags.
fn phase(flags: u16) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    vec![mark(b"HNAM"), (b"FNAM", flags.to_le_bytes().to_vec()), mark(b"NEXT"), mark(b"NEXT"), mark(b"HNAM")]
}

/// An action of a kind in some phases. The last fields are those of its kind.
fn action(
    kind: u16,
    flags: u32,
    phases: [u32; 2],
    fields: &[(&'static [u8; 4], Vec<u8>)],
) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let mut all = vec![
        (b"ANAM", kind.to_le_bytes().to_vec()),
        (b"ALID", numbers(&[0])),
        (b"INAM", numbers(&[1])),
        (b"FNAM", numbers(&[flags])),
        (b"SNAM", numbers(&[phases[0]])),
        (b"ENAM", numbers(&[phases[1]])),
    ];
    all.extend(fields.iter().cloned());
    all.push(mark(b"ANAM"));
    all
}

fn scene(id: u32, parts: &[Vec<(&'static [u8; 4], Vec<u8>)>]) -> Vec<u8> {
    record(*b"SCEN", 0, id, &parts.concat())
}

fn forms(scenes: &[Vec<u8>]) -> Forms {
    let quest = record(*b"QUST", 0, QUEST, &[(b"DNAM", vec![0; 12])]);
    forms_in(Slot::Normal(0), &[&[quest], scenes].concat())
}

fn link(id: u32) -> Link<Scene> {
    Link::new(FormId(id))
}

/// Runs a scene for some frames, whose scripts take none, and gives what happened in each.
fn run(forms: &Forms, actors: &mut Actors, frames: usize, seconds: f32) -> Vec<Vec<Event>> {
    let mut performance = Performance::new(Plan::new(forms, link(SCENE)).unwrap());
    performance.start();
    let mut dice = Random::new(1);
    let frame = |_| {
        let mut events = Vec::new();
        let settings = &SceneSettings::default();
        let mut director = Director { forms, dice: &mut dice, cast: actors, settings, events: &mut events };
        performance.prepare(&mut director);
        performance.play(&mut director, seconds);
        for event in &events {
            if let Event::Begins { part, .. } | Event::Ends { part, .. } = event {
                performance.scripts_are_over(*part);
            }
        }
        events
    };
    (0..frames).map(frame).collect()
}

/// The seconds of a timer, at most and at least.
fn seconds(tag: &'static [u8; 4], seconds: f32) -> (&'static [u8; 4], Vec<u8>) {
    (tag, seconds.to_le_bytes().to_vec())
}

#[test]
fn a_timer_ends_its_phase() {
    let quest = vec![(b"PNAM", numbers(&[QUEST]))];
    let timer = action(2, 0, [0, 0], &[seconds(b"SNAM", 3.0), (b"SCQS", 40_u16.to_le_bytes().to_vec())]);
    let forms = forms(&[scene(SCENE, &[phase(0), timer, quest])]);
    let events: Vec<_> = run(&forms, &mut Actors::default(), 15, 1.0).into_iter().flatten().collect();
    let begins = |part| Event::Begins { part, stage: None };
    let ends = |part, stage| Event::Ends { part, stage };
    let expected = [
        begins(Part::Scene),
        begins(Part::Phase(0)),
        ends(Part::Action(1), Some(40)),
        ends(Part::Phase(0), None),
        ends(Part::Scene, None),
    ];
    assert_eq!(events, expected);
}

#[test]
fn something_is_said_again_after_a_pause() {
    const IS_LOOPING: u32 = 0x1_0000;

    let speech = action(0, IS_LOOPING, [0, 1], &[seconds(b"DMIN", 4.0), seconds(b"DMAX", 4.0)]);
    let quest = vec![(b"PNAM", numbers(&[QUEST]))];
    // Another action keeps the phase from ending.
    let timer = action(2, 0, [0, 0], &[seconds(b"SNAM", 1000.0)]);
    let forms = forms(&[scene(SCENE, &[phase(0), phase(0), speech, timer, quest])]);
    let mut actors = Actors::default();
    run(&forms, &mut actors, 4, 1.0);
    assert_eq!(actors.started, 1);
    // It is over in the fifth frame, which takes one of the four seconds, and begins again in the ninth.
    let mut actors = Actors::default();
    run(&forms, &mut actors, 8, 1.0);
    assert_eq!(actors.started, 1);
    let mut actors = Actors::default();
    run(&forms, &mut actors, 9, 1.0);
    assert_eq!(actors.started, 2);
}

#[test]
fn templates_give_phases_for_walking_away() {
    const WALK_AWAY: u16 = 1;
    const INHERITED: u16 = 4;

    let speech = || action(0, 0, [0, 1], &[]);
    let template = |id| vec![(b"TNAM", numbers(&[id]))];
    let forms = forms(&[
        scene(SCENE, &[phase(0), speech(), template(0x802)]),
        scene(0x802, &[phase(WALK_AWAY), phase(WALK_AWAY | INHERITED), speech(), template(SCENE)]),
    ]);
    // The two lead back to each other, and the original would look for ever.
    let plan = Plan::new(&forms, link(SCENE)).unwrap();
    assert_eq!(plan.phases.iter().map(|phase| phase.flags).collect::<Vec<_>>(), [0, 5]);
    let actions: Vec<_> = plan.actions.iter().map(|action| [action.first_phase, action.last_phase]).collect();
    assert_eq!(actions, [[0, 1], [1, 1]]);
    assert_eq!(Plan::new(&forms, link(0x999)), None);
}

#[test]
fn a_chance_of_nothing_never_works_and_a_full_one_always_does() {
    let flags = (b"ENAM", vec![0; 4]);
    let forms = forms_in(Slot::Normal(0), &[record(*b"INFO", 0, 0x810, &[flags, (b"INCC", numbers(&[3]))])]);
    let answer = Link::new(FormId(0x810));
    let mut dice = Random::new(1);
    let mut results = |chance: f32| {
        // So many that each of the hundred numbers comes up.
        let all = (0..2_000).map(|_| {
            let mut persuading = Persuading::default();
            persuading.attempt(&forms, answer, || chance, Date::default(), &mut dice);
            persuading.result(answer).unwrap()
        });
        all.filter(|&has_worked| has_worked).count()
    };
    assert_eq!([0.0, 100.0].map(&mut results), [0, 2_000]);
    assert!((950..1_050).contains(&results(50.0)));
}
