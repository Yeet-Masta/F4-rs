//! Actions on the radio, which [`Broadcast`] does.

use f4_forms::{
    Link,
    scene::{ActionKind, Radio as Content, Scene},
};
use f4_world::ReferenceKey;

use super::{Company, Doing, People, Performance};
use crate::radio::{Broadcast, Progress, Radio, Sounds, Studio, Voices};

/// What an action on the radio does now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// It begins.
    Start,
    /// It goes on for so many seconds.
    GoOn(f32),
    /// It ends.
    End,
}

/// An action on the radio that has its turn.
#[derive(Debug)]
pub struct OnAir<'a> {
    /// What it does now.
    pub turn: Turn,
    /// How far it is.
    pub broadcast: &'a mut Broadcast,
    /// Whether the player could hear the scene before.
    pub was_heard: &'a mut bool,
    /// The scene.
    pub scene: Link<Scene>,
    /// Who sends it.
    pub speaker: Option<ReferenceKey>,
    /// The flags of the action.
    pub flags: u32,
    /// What is sent.
    pub content: &'a Content,
}

impl OnAir<'_> {
    /// Lets the action have its turn, with all radios, those who speak, and the sounds.
    pub fn play<V: Voices, S: Sounds>(self, radio: &mut Radio, voices: &mut V, sounds: &mut S) -> Progress {
        let Self { turn, broadcast, was_heard, scene, speaker, flags, content } = self;
        let mut studio = Studio { scene, speaker, flags, content, was_heard, radio, voices, sounds };
        match turn {
            Turn::Start => broadcast.start(&mut studio),
            Turn::GoOn(seconds) => broadcast.update(seconds, &mut studio),
            Turn::End => {
                broadcast.end(&mut studio);
                Progress::IsOver
            }
        }
    }
}

impl<W: People> Company<'_, W> {
    /// Gives an action on the radio its turn. One that is over has ended itself already.
    pub(super) fn send(&mut self, scene: &mut Performance, place: usize, turn: Turn) -> Doing {
        if turn == Turn::End && std::mem::take(&mut scene.deed(place).is_off_air) {
            return Doing::IsOver;
        }
        let speaker = self.actor(scene, place);
        let (plan, broadcast, was_heard) = scene.on_air(place);
        let action = &plan.actions[place];
        let ActionKind::Radio(content) = &action.kind else { return Doing::IsOver };
        let on_air = OnAir { turn, broadcast, was_heard, scene: plan.scene, speaker, flags: action.flags, content };
        match self.people.send(on_air) {
            Progress::GoesOn => Doing::GoesOn,
            Progress::IsOver => {
                scene.deed(place).is_off_air = turn != Turn::End;
                Doing::IsOver
            }
        }
    }
}
