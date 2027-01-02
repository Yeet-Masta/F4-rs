//! What can be worked out by hand, without the game.

use f4_forms::{Forms, Link, answer::Answer, sound::SoundOutput};

use super::{
    Around, Body, Cue, Gesture, Lips, Performer, Playing, Reason, Speaker, Stage, TalkSettings, Waiting, What,
};
use crate::dialogue::{
    Date, Effect, Memory, Moment, Occasion,
    tests::{flags, forms, link, numbers, record, response, topic},
};

/// Somebody without lips, whose sounds are there at once and last for some milliseconds.
#[derive(Debug, Default)]
struct Plain {
    milliseconds: u32,
    plays: bool,
    cues: Vec<Cue>,
}

impl Performer for Plain {
    fn cue(&mut self, cue: Cue) {
        match cue {
            Cue::PlayVoice { .. } => self.plays = true,
            Cue::StopSound | Cue::LeaveSound => self.plays = false,
            _ => {}
        }
        self.cues.push(cue);
    }

    fn choose(&mut self, _: &Waiting) -> Option<Link<Answer>> {
        Some(link(0x811))
    }

    fn gesture(&mut self, _: Gesture) -> bool {
        false
    }

    fn lips(&self) -> Lips {
        Lips::None
    }

    fn sound(&self) -> Option<Playing> {
        let milliseconds = self.milliseconds;
        let is_there = Playing { is_there: true, is_ready: true, is_playing: true, is_paused: false, milliseconds };
        self.plays.then_some(is_there)
    }

    fn chooses_idle(&self) -> bool {
        false
    }

    fn is_in_earshot(&self, _: Option<Link<SoundOutput>>) -> bool {
        true
    }
}

const SOMEBODY: Body = Body {
    is_player: false,
    gives_command: false,
    is_near: true,
    has_model: true,
    has_head: true,
    has_voice: true,
    is_simple: true,
    is_eating: false,
    is_in_power_armor: false,
    has_persuaded: false,
    is_busy: true,
    has_recorded_gestures: false,
    is_in_flavor: false,
    scene: None,
};

/// A speaker, and what is around them.
struct Scenery {
    forms: Forms,
    memory: Memory,
    performer: Plain,
    speaker: Speaker,
}

impl Scenery {
    fn new(answers: &[Vec<u8>], milliseconds: u32) -> Self {
        Self {
            forms: forms(topic(0), answers),
            memory: Memory::default(),
            performer: Plain { milliseconds, ..Plain::default() },
            speaker: Speaker::default(),
        }
    }

    /// Does something in a frame of some seconds, and gives what should happen besides moving.
    fn act(&mut self, seconds: f32, action: impl FnOnce(&mut Speaker, &mut Stage<'_, Plain>)) -> Vec<Cue> {
        let now = Date::default();
        let around = Around { seconds, now, is_silent: false, is_menu_open: false, is_loading: false };
        let mut stage = Stage {
            forms: &self.forms,
            memory: &mut self.memory,
            settings: &TalkSettings::default(),
            around,
            body: SOMEBODY,
            performer: &mut self.performer,
        };
        action(&mut self.speaker, &mut stage);
        let mut cues = std::mem::take(&mut self.performer.cues);
        let matters = |cue: &Cue| {
            matches!(cue, Cue::Effect(_) | Cue::ShowSubtitle { .. } | Cue::PlayVoice { .. } | Cue::FinishInScene)
        };
        cues.retain(matters);
        cues
    }

    fn update(&mut self, seconds: f32) -> Vec<Cue> {
        self.act(seconds, |speaker, stage| speaker.update(stage))
    }

    fn say(&mut self, answer: u32) -> Vec<Cue> {
        self.act(0.0, |speaker, stage| {
            assert!(speaker.say(stage, Some(link(answer)), None, Reason::Topic));
        })
    }
}

fn result(answer: u32, moment: Moment, stage: Option<u16>) -> Cue {
    Cue::Effect(Effect::Result { answer: link(answer), moment, stage })
}

const SUBTITLE: Cue = Cue::ShowSubtitle { is_important: false };

#[test]
fn a_line_tells_what_happens_when() {
    let scene = (b"TSCE", numbers(&[0x830]));
    let stages = (b"TIQS", [10_u16.to_le_bytes(), 20_u16.to_le_bytes()].concat());
    // It starts its scene when it ends.
    let fields = [flags(0x1, 0), response(1, 0), response(2, 50), scene, (b"INTV", numbers(&[3])), stages];
    let mut scenery = Scenery::new(&[record(*b"INFO", 0, 0x810, &fields)], 4_000);
    assert!(matches!(scenery.say(0x810)[..], [Cue::PlayVoice { .. }]));
    assert!(scenery.speaker.is_talking());

    // The sound is there, and says how long it lasts. What an animation would do is left out.
    assert_eq!(scenery.update(0.1), [result(0x810, Moment::Begin, Some(10)), SUBTITLE]);
    assert_eq!(scenery.speaker.times(), (4.0, 4.0));
    let is_interruptible = |scenery: &mut Scenery| {
        let mut answer = false;
        scenery.act(0.0, |speaker, stage| answer = speaker.is_interruptible(stage));
        answer
    };
    assert_eq!(scenery.update(2.5), []);
    // Only the last response can be interrupted without a percentage of its own.
    assert!(!is_interruptible(&mut scenery));
    assert!(matches!(scenery.update(1.5)[..], [Cue::PlayVoice { .. }]));

    // Scripts are told again that it begins. This is how the original treats each response.
    assert_eq!(scenery.update(0.1), [result(0x810, Moment::Begin, Some(10)), SUBTITLE]);
    assert_eq!(scenery.update(1.9), []);
    assert!(!is_interruptible(&mut scenery));
    assert_eq!(scenery.update(0.2), []);
    assert!(is_interruptible(&mut scenery));
    let starts = Cue::Effect(Effect::StartScene { scene: link(0x830), phase: 3, alias: None });
    assert_eq!(scenery.update(1.5), [starts]);
    assert_eq!(scenery.update(0.2), [result(0x810, Moment::End, Some(20)), Cue::FinishInScene]);
    assert_eq!(scenery.update(0.3), []);
    assert!(!scenery.speaker.is_talking() && scenery.speaker.line().is_none());
    assert!(scenery.memory.is_said(link(0x810)) && scenery.memory.is_heard(link(0x810)));
}

#[test]
fn text_says_how_long_lines_without_sound_last() {
    let text = (b"NAM1", [&[b'x'; 50][..], &[0]].concat());
    let answers = [
        record(*b"INFO", 0, 0x810, &[flags(0, 0), response(1, 0), text]),
        record(*b"INFO", 0, 0x811, &[flags(0, 0), response(1, 0), (b"NAM1", b"Yes\0".to_vec())]),
    ];
    for (answer, seconds) in [(0x810, 2.5), (0x811, 1.0)] {
        let mut scenery = Scenery::new(&answers, 0);
        scenery.say(answer);
        scenery.update(0.1);
        assert_eq!(scenery.speaker.times(), (seconds, seconds), "{answer:x}");
    }
}

#[test]
fn an_interrupted_line_still_counts() {
    let mut scenery = Scenery::new(&[record(*b"INFO", 0, 0x810, &[flags(0, 0), response(1, 0)])], 4_000);
    scenery.say(0x810);
    let end = [result(0x810, Moment::End, None), Cue::FinishInScene];
    assert_eq!(scenery.act(0.0, |speaker, stage| speaker.stop(stage, false)), end);
    assert_eq!(scenery.act(0.0, |speaker, stage| speaker.stop(stage, false)), []);
    assert!(scenery.memory.is_said(link(0x810)));
}

#[test]
fn what_waits_is_said_afterwards() {
    let answers = [0x810, 0x811].map(|id| record(*b"INFO", 0, id, &[flags(0, 0), response(1, 0)]));
    let mut scenery = Scenery::new(&answers, 1_000);
    scenery.say(0x810);
    scenery.update(0.1);
    let waiting = Waiting { what: What::On(Occasion::HELLO), speaker: None, listener: None };
    assert_eq!(scenery.act(0.0, |speaker, stage| speaker.say_soon(stage, waiting)), []);
    assert_eq!(scenery.speaker.waiting().len(), 1);
    scenery.update(1.0);
    assert_eq!(scenery.speaker.line().map(|line| line.answer), Some(link(0x811)));
}
