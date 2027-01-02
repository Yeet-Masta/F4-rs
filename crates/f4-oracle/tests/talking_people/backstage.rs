//! What is made up around a speaker: sounds that take some time, lips that are loaded, and a body.
//!
//! Each side has one of its own. Both begin with the same chance, so that they stay the same as long as both sides do
//! the same.

use std::collections::HashMap;

use f4_forms::{Link, answer::Answer, sound::SoundOutput};
use f4_gameplay::talking::{Body, Cue, Gesture, Lips, Performer, Playing, Waiting};

use crate::stage::chance;

/// A sound that was begun.
#[derive(Clone, Copy, Debug)]
struct Sound {
    /// The frame in which it is loaded.
    ready_at: u32,
    is_missing: bool,
    milliseconds: u32,
    /// How much of it was heard, in seconds.
    heard: f32,
    is_paused: bool,
}

/// Something that a speaker wanted.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Cue(Cue),
    Gesture(Gesture),
}

/// The world of a speaker.
#[derive(Clone, Debug, Default)]
pub struct Backstage {
    pub seed: u32,
    pub frame: u32,
    /// How often chance was asked, which is part of the question.
    asked: u32,
    /// What was told since the last look.
    pub done: Vec<Done>,
    sound: Option<Sound>,
    /// The file for the lips, by its name.
    lips: Option<String>,
    /// From which frame on each file is there.
    loaded: HashMap<String, u32>,
    chooses_idle: bool,
    pub is_in_earshot: bool,
    /// What is said if something has waited.
    pub chosen: Option<Link<Answer>>,
}

impl Backstage {
    pub fn new(seed: u32) -> Self {
        Self { seed, ..Self::default() }
    }

    fn dice(&mut self, sides: u32) -> u32 {
        self.asked += 1;
        chance(self.seed, self.frame << 12 | self.asked) % sides
    }

    /// Lets a frame begin that lasts for some seconds.
    pub fn begin_frame(&mut self, frame: u32, seconds: f32) {
        (self.frame, self.asked) = (frame, 0);
        let (pauses, resets_idle) = (self.dice(12) == 0, self.dice(3) == 0);
        if let Some(sound) = &mut self.sound {
            sound.is_paused = pauses;
            if sound.ready_at <= frame && !pauses {
                sound.heard += seconds;
            }
        }
        self.chooses_idle &= !resets_idle;
    }

    /// Something for which `dice` is not at hand: whether a file is broken.
    fn is_broken(name: &str) -> bool {
        name.bytes().map(u32::from).sum::<u32>() % 5 == 0
    }

    fn begin_sound(&mut self) {
        let wait = self.dice(3);
        let milliseconds = [0, 300, 900, 2500, 6000][self.dice(5) as usize];
        let is_missing = self.dice(8) == 0;
        self.sound =
            Some(Sound { ready_at: self.frame + wait, is_missing, milliseconds, heard: 0.0, is_paused: false });
    }
}

impl Performer for Backstage {
    fn cue(&mut self, cue: Cue) {
        match &cue {
            Cue::LoadLips { file, is_later } => {
                let wait = if *is_later { self.dice(3) } else { 0 };
                let frame = self.frame + wait;
                let there = self.loaded.entry(file.name.clone()).or_insert(frame);
                if !is_later {
                    *there = (*there).min(frame);
                }
                self.lips = Some(file.name.clone());
            }
            Cue::ForgetLips => self.lips = None,
            Cue::PlayVoice { .. } | Cue::PlaySound(_) => self.begin_sound(),
            Cue::StopSound | Cue::LeaveSound => self.sound = None,
            Cue::ChooseIdle => self.chooses_idle = true,
            _ => {}
        }
        self.done.push(Done::Cue(cue));
    }

    fn choose(&mut self, _: &Waiting) -> Option<Link<Answer>> {
        self.chosen
    }

    fn gesture(&mut self, gesture: Gesture) -> bool {
        let can = self.dice(3) != 0;
        self.done.push(Done::Gesture(gesture));
        can
    }

    fn lips(&self) -> Lips {
        let Some(name) = &self.lips else { return Lips::None };
        if self.loaded[name] > self.frame {
            Lips::Loading
        } else if Self::is_broken(name) {
            Lips::Failed
        } else {
            Lips::Ready
        }
    }

    fn sound(&self) -> Option<Playing> {
        let sound = self.sound?;
        let is_over = sound.heard * 1000.0 >= sound.milliseconds as f32 && sound.milliseconds != 0;
        let is_ready = sound.ready_at <= self.frame && !sound.is_missing;
        Some(Playing {
            is_there: !sound.is_missing && !is_over,
            is_ready,
            is_playing: is_ready && !is_over && !sound.is_paused,
            is_paused: sound.is_paused,
            milliseconds: if sound.is_missing { 0 } else { sound.milliseconds },
        })
    }

    fn chooses_idle(&self) -> bool {
        self.chooses_idle
    }

    fn is_in_earshot(&self, _: Option<Link<SoundOutput>>) -> bool {
        self.is_in_earshot
    }
}

/// Somebody who can do all.
pub fn ordinary_body() -> Body {
    Body {
        is_player: false,
        has_persuaded: false,
        gives_command: false,
        is_near: true,
        has_model: true,
        has_head: true,
        has_voice: true,
        is_simple: false,
        is_eating: false,
        is_in_power_armor: false,
        is_busy: false,
        has_recorded_gestures: false,
        is_in_flavor: false,
        scene: None,
    }
}
