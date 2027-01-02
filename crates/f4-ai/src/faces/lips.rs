//! Lines that somebody says: how strong each expression is at each moment of them.
//!
//! [`Line::speech`] is for a [`Face`](super::Face), and [`Line::variables`] for a [`VariableFace`](super::VariableFace).
//! Lines without a file for the face do not move it: nothing is made up from the text or the loudness of the sound.

mod pronunciation;
mod things;

use std::{iter, time::Duration};

use f4_core::settings::settings;
use f4_formats::voice::Lips;

use super::{EXPRESSIONS, Expressions, Speech};

pub use pronunciation::Pronunciation;
pub use things::{Swing, opening};

/// Seconds from one frame to the next.
const FRAME: f32 = 1.0 / 30.0;

settings! {
    /// How lines begin and end on a face.
    pub struct LipSettings {
        /// Seconds by which computed movement is ahead of the sound.
        ahead: f32 = Game("fSpeechDelay", 0.1),
        /// Seconds until a performed line has the whole face.
        begin: f32 = Game("fBlendInTimeAtStartOfLine", 0.5),
        /// Seconds until a computed line has the brows and the lids.
        begin_computed: f32 = Game("fBlendInTimeAtStartOfLineGenerated", 0.5),
        /// Seconds until a computed line has the rest of the face.
        begin_mouth: f32 = Game("fBlendInTimeAtStartOfLineGeneratedLips", 0.07),
        /// Seconds before the end of a line in which it lets go of the face.
        end: f32 = Game("fBlendOutTimeAtEndOfLine", 0.5),
        /// Whether performed lines push aside what somebody feels. See [`Line::weaken_emotion`].
        weakens_emotions: bool = Ini("bBlendPCapEmotions:Dialogue", false),
    }
}

/// Where the sound of a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    /// There is no sound, or it is over. The face goes on by itself.
    Missing,
    /// The sound is there, but it does not play. The face waits at the start of the line.
    Waiting,
    /// This much of it was heard.
    At(Duration),
}

/// Where the movement of a line comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// An actor's face was filmed. Each frame has the expressions themselves.
    Performed,
    /// A program worked it out from the sound. Frames have sounds of speech, or variables of a behavior graph.
    Computed,
}

impl Origin {
    /// The files say it with their version, which [`Lips`] does not keep. Only performed ones have more shapes than there
    /// are sounds of speech.
    fn of(lips: &Lips) -> Self {
        if lips.mouth_shapes > Pronunciation::SOUNDS && !lips.gestures { Self::Performed } else { Self::Computed }
    }
}

/// What a performed line does to the emotion of a face.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Emotion {
    /// Nothing.
    Stays,
    /// This part of it is left.
    Goes(f32),
    /// This part of it is there again.
    Returns(f32),
}

/// A line while somebody says it.
#[derive(Clone, Debug)]
pub struct Line {
    lips: Option<Lips>,
    origin: Origin,
    /// Seconds since the start.
    time: f32,
    shape: Expressions,
    moves: bool,
    emotion: Emotion,
}

impl Line {
    /// A line of which nothing was said yet.
    ///
    /// Many files have a sound and no movement. Then the face gets ready to speak all the same, and does not blink.
    pub fn new(lips: Option<Lips>) -> Self {
        Self {
            origin: lips.as_ref().map_or(Origin::Computed, Origin::of),
            lips,
            time: 0.0,
            shape: [0.0; EXPRESSIONS],
            moves: false,
            emotion: Emotion::Stays,
        }
    }

    /// How long the face moves, in seconds.
    pub fn length(&self) -> f32 {
        self.lips.as_ref().map_or(0.0, length)
    }

    /// What a [`Face`](super::Face) does now.
    pub fn speech(&self) -> Speech<'_> {
        if self.moves { Speech::Line(&self.shape) } else { Speech::Ended(&self.shape) }
    }

    /// What a [`VariableFace`](super::VariableFace) does now, or nothing if it rests.
    pub fn variables(&self) -> Option<&[f32]> {
        let count = self.lips.as_ref()?.mouth_shapes;
        self.moves.then(|| &self.shape[..count.min(EXPRESSIONS)])
    }

    /// Whether the line is over, so that the face can [finish](super::Face::finish_line) it.
    pub fn is_over(&self, playback: Playback) -> bool {
        playback == Playback::Missing && self.time > self.length()
    }

    /// Goes on by some seconds, or to where the sound is. The `pronunciation` is the one for the speaker's sex.
    ///
    /// Frames in which no time passes are to be left out.
    pub fn update(&mut self, seconds: f32, playback: Playback, pronunciation: &Pronunciation, settings: &LipSettings) {
        let (time, ahead) = self.time_at(seconds, playback, settings);
        self.emotion = Emotion::Stays;
        let length = self.length();
        self.moves = match &self.lips {
            Some(lips) if time < length - FRAME => {
                let changed = show(lips, self.origin, time, pronunciation, &mut self.shape);
                self.fade(time, ahead, length, settings) || changed
            }
            _ => {
                self.shape = [0.0; EXPRESSIONS];
                time - seconds <= length
            }
        };
        // The original does this only if the face moves. Without a sound, a line then never came to its end if the face
        // rested.
        if self.moves || playback == Playback::Missing {
            self.time = time;
        }
    }

    /// The new time, and how far it is ahead of the sound.
    fn time_at(&self, seconds: f32, playback: Playback, settings: &LipSettings) -> (f32, f32) {
        match playback {
            Playback::Missing => (self.time + seconds, 0.0),
            Playback::Waiting => (0.0, 0.0),
            Playback::At(position) => {
                let ahead = match self.origin {
                    Origin::Performed => 0.0,
                    Origin::Computed => settings.ahead,
                };
                let heard = in_seconds(position) + ahead;
                // The position of a sound moves in steps, and the face must not stop between them.
                (if self.time >= heard { self.time + seconds } else { heard }, ahead)
            }
        }
    }

    /// Weakens the movement at the start and the end of a line that is long enough. It is true at the end.
    fn fade(&mut self, time: f32, ahead: f32, length: f32, settings: &LipSettings) -> bool {
        let begin = match self.origin {
            Origin::Performed => settings.begin,
            Origin::Computed => settings.begin_computed,
        };
        let is_long = length > settings.end + begin;
        let ends_at = length - settings.end;
        if is_long && time > ends_at {
            let part = (time - ends_at) / settings.end;
            let left = if time - ends_at < settings.end { 1.0 - part } else { 0.0 };
            self.shape.iter_mut().for_each(|strength| *strength *= left);
            self.emotion = Emotion::Returns(part);
            return true;
        }
        self.emotion = if is_long && time < begin + ahead {
            let part = (time - ahead) / begin;
            let mouth = match self.origin {
                Origin::Performed => part,
                Origin::Computed => ((time - ahead) / settings.begin_mouth).clamp(0.0, 1.0),
            };
            for (index, strength) in self.shape.iter_mut().enumerate() {
                *strength *= if BROWS_AND_LIDS.contains(&index) { part } else { mouth };
            }
            Emotion::Goes(1.0 - part)
        } else {
            Emotion::Goes(0.0)
        };
        false
    }

    /// Lets a performed line push aside what the face `felt`, if the settings say so: from the whole emotion at the start
    /// of the line to none, and back at its end. `emotion` is what the emotion of the face looks like.
    ///
    /// This belongs between the change of the emotion and [`speech`](Self::speech), in each frame.
    pub fn weaken_emotion(&self, felt: &mut Expressions, emotion: Option<&Expressions>, settings: &LipSettings) {
        if self.origin != Origin::Performed || !settings.weakens_emotions {
            return;
        }
        let part = match self.emotion {
            Emotion::Stays => return,
            Emotion::Goes(part) => part,
            Emotion::Returns(part) => {
                if let Some(emotion) = emotion {
                    *felt = *emotion;
                }
                part
            }
        };
        felt.iter_mut().for_each(|strength| *strength *= part);
    }
}

/// The expressions that move slowly at the start of a computed line: squeezed, raised and lowered brows, and all four
/// lids.
const BROWS_AND_LIDS: [usize; 17] = [0, 3, 9, 10, 13, 14, 16, 18, 19, 26, 32, 33, 36, 37, 39, 41, 42];

/// How long a face moves, in seconds.
fn length(lips: &Lips) -> f32 {
    lips.frames().len() as f32 * FRAME
}

/// The time in a sound, which the original knows to the millisecond.
fn in_seconds(position: Duration) -> f32 {
    position.as_millis() as f32 * 0.001
}

/// Gives a face the shape that it has at a time of the sound, and says whether it moves.
///
/// For computed movement that is always true.
fn show(lips: &Lips, origin: Origin, time: f32, pronunciation: &Pronunciation, shape: &mut Expressions) -> bool {
    /// Frames in a second, as the original has it. That is not quite 30.
    const RATE: f32 = 29.999_998;

    // Frames with negative numbers come before the sound.
    let time = time + lips.start.min(0).unsigned_abs() as f32 * FRAME;
    if time > length(lips) {
        let moved = shape.iter().any(|&strength| strength != 0.0);
        *shape = [0.0; EXPRESSIONS];
        return moved;
    }
    let position = time * RATE;
    let last = lips.frames().len().saturating_sub(1);
    let (index, part) = if position as usize > last { (last, 1.0) } else { (position as usize, position.fract()) };
    let mut frames = lips.frames().skip(index);
    let Some((mouth, gestures)) = frames.next() else { return false };
    let (next_mouth, next_gestures) = frames.next().unwrap_or((mouth, gestures));
    let between = |now, next| iter::zip(now, next).map(move |(&now, &next): (&f32, &f32)| (next - now) * part + now);

    match origin {
        Origin::Performed => {
            // Some files have one expression less than there are. The original takes the next frame's first number for it.
            let strength = |index: usize| mouth.get(index).copied().unwrap_or(0.0);
            let moves = shape.iter().enumerate().any(|(index, &shown)| part * strength(index) != shown);
            *shape = [0.0; EXPRESSIONS];
            iter::zip(shape, between(mouth, next_mouth)).for_each(|(shown, strength)| *shown = strength);
            moves
        }
        Origin::Computed => {
            if mouth.len() >= Pronunciation::SOUNDS {
                *shape = [0.0; EXPRESSIONS];
                pronunciation.add_sounds(between(mouth, next_mouth), shape);
            } else {
                iter::zip(&mut *shape, between(mouth, next_mouth)).for_each(|(shown, strength)| *shown = strength);
            }
            pronunciation.add_gestures(between(gestures, next_gestures), shape);
            true
        }
    }
}

#[cfg(test)]
mod tests;
