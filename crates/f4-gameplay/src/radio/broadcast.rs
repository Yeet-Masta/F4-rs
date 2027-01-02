//! What a scene does on the radio: music and voices, one after another.
//!
//! A station's program is a scene that repeats, or several that start each other. Which action comes next, and under
//! which conditions, is decided there. Here is how long one of them goes on.
//!
//! **While nobody listens**, a new action ends in the same frame, and its scripts run as if it had been heard. So a
//! program rushes through its conditions until somebody turns on a radio. But music that somebody once heard goes on
//! by the clock: who comes back hears the moment that it would have reached.

use f4_forms::{
    Link,
    answer::Answer,
    dialogue::Topic,
    keyword::Keyword,
    scene::{self, Scene},
    sound::{Sound, SoundOutput},
};
use f4_world::ReferenceKey;

use super::{Radio, SoundKey, Sounds};

/// What a reference is saying, or playing for a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speech {
    /// What it is about, if it is said.
    pub topic: Option<Link<Topic>>,
    /// The music that was [noted](Voices::note_music).
    pub music: Option<Link<Sound>>,
}

/// A part of what is said on the radio.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// Music that begins with it.
    pub music: Option<Link<Sound>>,
    /// The file with the voice.
    pub voice: Option<String>,
}

/// Says what is spoken on the radio, and plays holotapes, which are radio actions of the player.
pub trait Voices {
    /// Chooses what is said on an occasion, or without one what fits a scene, by the conditions of the answers.
    fn choose(
        &mut self,
        speaker: Option<ReferenceKey>,
        occasion: Option<Link<Keyword>>,
    ) -> Option<(Link<Topic>, Link<Answer>)>;

    /// Lets a transmitter begin to say something, and gives its first part, or nothing if there is nothing to say.
    fn say(&mut self, speaker: ReferenceKey, topic: Link<Topic>, output: Option<Link<SoundOutput>>) -> Option<Part>;

    /// Notes the voice that plays for the part that was given last, if anybody hears one.
    fn note_voice(&mut self, speaker: ReferenceKey, voice: Option<SoundKey>);

    /// Does what scripts and scenes do before and after something is said, without saying it. Without an answer, one
    /// is chosen.
    fn skip(&mut self, speaker: ReferenceKey, topic: Link<Topic>, answer: Option<Link<Answer>>);

    /// Whether a topic has any answers at all.
    fn has_answers(&self, topic: Link<Topic>) -> bool;

    /// Whether a reference can send: it is not dead, disabled or deleted.
    fn can_send(&self, speaker: ReferenceKey) -> bool;

    /// Ends whatever a reference is saying.
    fn interrupt(&mut self, speaker: ReferenceKey);

    /// What a reference is saying, or playing since [`note_music`](Self::note_music).
    fn speech(&self, speaker: ReferenceKey) -> Option<Speech>;

    /// Notes that a reference plays music, or that it plays none.
    fn note_music(&mut self, speaker: ReferenceKey, music: Option<Link<Sound>>);

    /// Marks the current part of what a reference says as over.
    fn finish_part(&mut self, speaker: ReferenceKey);

    /// Lets an actor who has nothing else to say forget that they talk about a topic.
    fn forget_topic(&mut self, speaker: ReferenceKey, topic: Option<Link<Topic>>);

    /// Lets a reference go on with what it says, and gives the next part if the one before is over. After the last
    /// one, its speech and the action in the scene end.
    fn go_on(&mut self, speaker: ReferenceKey) -> Option<Part>;

    /// Lets the player's Pip-Boy say something from a holotape. Without an output, it sounds as holotapes do.
    fn say_from_tape(&mut self, topic: Link<Topic>, output: Option<Link<SoundOutput>>) -> bool;

    /// Plays music from a holotape.
    fn play_tape(&mut self, music: Link<Sound>, output: Option<Link<SoundOutput>>);

    /// Whether a holotape is heard.
    fn is_tape_there(&self) -> bool;
}

/// Who and what takes part in an action on the radio.
pub struct Studio<'a, V, S> {
    /// The scene.
    pub scene: Link<Scene>,
    /// Who the actor of the action is: a transmitter, the player, or nobody.
    pub speaker: Option<ReferenceKey>,
    /// The bits of the action.
    pub flags: u32,
    /// What the action does.
    pub content: &'a scene::Radio,
    /// Whether somebody listened to the scene when it was last looked at. All of its actions share this.
    pub was_heard: &'a mut bool,
    /// The radio.
    pub radio: &'a mut Radio,
    /// What is said.
    pub voices: &'a mut V,
    /// What is played.
    pub sounds: &'a mut S,
}

/// Whether an action on the radio has more to do.
#[must_use = "the scene goes on once it is over"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// It goes on.
    GoesOn,
    /// It is over.
    IsOver,
}

/// An action on the radio while it goes on. A save keeps all but the last two fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Broadcast {
    /// What is said.
    pub topic: Option<Link<Topic>>,
    /// Music that belongs to what is said.
    pub line_music: Option<Link<Sound>>,
    /// The music that began, if somebody heard it.
    pub playing: Option<Link<Sound>>,
    /// How many seconds of music are left, once that is known.
    pub left: Option<f32>,
    /// Whether there is no music, or it is over.
    pub is_music_over: bool,
    /// How many seconds it waited for music to begin.
    pub waited: f32,
    /// Whether it speaks from a holotape.
    pub is_from_tape: bool,
}

impl Broadcast {
    /// The flag of an action whose topic is chosen by the occasion.
    const BY_OCCASION: u32 = 1 << 10;

    /// Begins an action.
    pub fn start<V: Voices, S: Sounds>(&mut self, studio: &mut Studio<'_, V, S>) -> Progress {
        self.is_from_tape = false;
        self.waited = 0.0;
        *studio.was_heard = studio.is_heard();
        let content = *studio.content;
        let (topic, answer) = if studio.flags & Self::BY_OCCASION != 0 {
            self.is_music_over = true;
            studio.voices.choose(studio.speaker, content.line.occasion).unzip()
        } else {
            (content.line.topic, None)
        };
        self.topic = topic;
        let speaker = studio.speaker.filter(|&speaker| *studio.was_heard && studio.voices.can_send(speaker));
        let Some(speaker) = speaker else {
            if let (Some(speaker), Some(topic)) = (studio.speaker, topic) {
                studio.voices.skip(speaker, topic, answer);
            }
            self.end(studio);
            return Progress::IsOver;
        };

        let mut progress = Progress::GoesOn;
        studio.voices.interrupt(speaker);
        if let Some(topic) = topic {
            self.is_music_over = true;
            let speaks = if studio.is_tape() {
                self.is_from_tape = studio.voices.say_from_tape(topic, content.output);
                self.is_from_tape
            } else if let Some(part) = studio.voices.say(speaker, topic, content.output) {
                self.play_part(&part, speaker, progress, studio);
                true
            } else {
                false
            };
            if !speaks {
                self.end(studio);
                progress = Progress::IsOver;
            }
        }
        if let Some(music) = content.sound {
            self.is_music_over = false;
            if studio.is_tape() {
                studio.voices.play_tape(music, content.output);
            } else {
                let is_heard = studio.radio.play_music(studio.scene, speaker, music, 0.0, studio.sounds);
                self.playing = is_heard.then_some(music);
            }
            studio.voices.note_music(speaker, self.playing);
        } else if content.line.topic.is_none() {
            self.end(studio);
            progress = Progress::IsOver;
        }
        progress
    }

    /// Plays the music and the voice of a part of what is said. An action that is over does not wait for its music.
    fn play_part<V: Voices, S: Sounds>(
        &mut self,
        part: &Part,
        speaker: ReferenceKey,
        progress: Progress,
        studio: &mut Studio<'_, V, S>,
    ) {
        if let Some(music) = part.music {
            let is_heard = studio.radio.play_music(studio.scene, speaker, music, 0.0, studio.sounds);
            if progress == Progress::GoesOn {
                self.line_music = Some(music);
                self.playing = is_heard.then_some(music);
            }
        }
        if let Some(voice) = &part.voice {
            let voice = studio.radio.play_voice(studio.scene, speaker, voice, studio.sounds);
            studio.voices.note_voice(speaker, voice);
        }
    }

    /// Goes on with an action, in each frame that takes so many seconds.
    pub fn update<V: Voices, S: Sounds>(&mut self, seconds: f32, studio: &mut Studio<'_, V, S>) -> Progress {
        if studio.is_heard() {
            if !*studio.was_heard && !self.return_to_music(studio) {
                self.end(studio);
                return Progress::IsOver;
            }
            *studio.was_heard = true;
        } else {
            *studio.was_heard = false;
        }

        let has_music = !self.is_music_over && studio.content.sound.or(self.line_music).is_some();
        let has_answers = || studio.content.line.topic.is_some_and(|topic| studio.voices.has_answers(topic));
        let is_over = if studio.is_tape() || has_music {
            self.count_down(seconds, studio)
        } else {
            studio.flags & Self::BY_OCCASION == 0 && !has_answers()
        };
        let mut progress = Progress::GoesOn;
        if is_over {
            self.end(studio);
            progress = Progress::IsOver;
        }

        if let Some(speaker) = studio.speaker
            && !studio.voices.is_tape_there()
            && (self.playing.is_none() || self.is_music_over)
        {
            if studio.voices.speech(speaker).is_some() {
                if let Some(part) = studio.voices.go_on(speaker) {
                    self.play_part(&part, speaker, progress, studio);
                }
            } else {
                self.end(studio);
                progress = Progress::IsOver;
            }
        }
        progress
    }

    /// Lets somebody who turned on a radio hear the music at the moment that it has reached. Gives false if there is
    /// no music to return to.
    fn return_to_music<V: Voices, S: Sounds>(&mut self, studio: &mut Studio<'_, V, S>) -> bool {
        let music = studio.content.sound.or(self.line_music).filter(|_| !self.is_music_over);
        let (Some(speaker), Some(music)) = (studio.speaker, music) else { return false };
        let Studio { scene, ref mut radio, ref mut sounds, .. } = *studio;
        if radio.has_music(scene, speaker, *sounds) && radio.music(scene, speaker, *sounds) == self.playing {
            return false;
        }
        radio.play_music(scene, speaker, music, self.left.unwrap_or(-1.0), *sounds);
        true
    }

    /// Lets the time of music go by, and tells whether the action is over with it.
    fn count_down<V: Voices, S: Sounds>(&mut self, seconds: f32, studio: &mut Studio<'_, V, S>) -> bool {
        /// How many seconds music can take to begin.
        const PATIENCE: f32 = 1.0;

        let Studio { scene, speaker: Some(speaker), ref radio, ref sounds, .. } = *studio else { return true };
        match self.left {
            None if radio.has_music(scene, speaker, *sounds) => {
                self.left = Some(radio.music_length(scene, speaker, *sounds) as f32 * 0.001);
            }
            None if self.waited > PATIENCE && !studio.voices.is_tape_there() => self.left = Some(0.0),
            None => self.waited += seconds,
            Some(left) if left > 0.0 => {
                let music = radio.music_state(scene, speaker, *sounds);
                let left = if music.is_paused { left } else { left - seconds };
                // Somebody listens, but the music has ended before its time.
                self.left = Some(if *studio.was_heard && !music.is_there { 0.0 } else { left });
            }
            Some(_) => {
                self.is_music_over = true;
                // What a holotape says ends by itself.
                return !(self.is_from_tape && studio.content.line.topic.is_some());
            }
        }
        false
    }

    /// Ends an action, and all that it sends.
    pub fn end<V: Voices, S: Sounds>(&mut self, studio: &mut Studio<'_, V, S>) {
        if let Some(speaker) = studio.speaker {
            match studio.voices.speech(speaker) {
                Some(speech) if speech == (Speech { topic: self.topic, music: self.playing }) => {
                    studio.voices.finish_part(speaker);
                    studio.radio.stop_scene(studio.scene, studio.sounds);
                }
                Some(_) => {}
                None => studio.voices.forget_topic(speaker, self.topic),
            }
        }
        *self = Self::default();
    }
}

impl<V, S> Studio<'_, V, S> {
    fn is_tape(&self) -> bool {
        self.speaker == Some(self.radio.player)
    }

    /// Whether somebody hears what the speaker sends. The player always hears a holotape.
    fn is_heard(&self) -> bool {
        self.is_tape() || self.speaker.is_some_and(|speaker| self.radio.is_heard(speaker))
    }
}
