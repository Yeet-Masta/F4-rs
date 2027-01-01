//! Faces: what somebody feels, what they say and when they blink, and how strong each expression is for it.
//!
//! [`Face::shown`] is what drawing needs. Where the eyes look is in [`looking`](crate::looking).

mod blinking;
mod emotions;
mod variables;

use f4_core::{name::Name, random::Random, settings::settings};

pub use blinking::{Blink, BlinkSettings};
pub use emotions::{BadEmotions, Emotions, Feeling};
pub use variables::VariableFace;

/// How many expressions a face has.
pub const EXPRESSIONS: usize = 54;

/// How strong each expression of a face is, mostly from 0 to 1.
pub type Expressions = [f32; EXPRESSIONS];

settings! {
    /// How fast faces change.
    pub struct FaceSettings {
        /// Seconds for another emotion, if the table of emotions has nothing else.
        change_time: f32 = Game("fDefaultEmotionTransitionTime", 0.1),
        /// The same in V.A.T.S.
        vats_change_time: f32 = Game("fVATSEmotionTransitionTime", 0.05),
        /// Seconds in which the face gets ready to speak.
        speech_change_time: f32 = Game("fDefaultDialogueEmotionTransitionTime", 0.5),
        /// How much weaker each expression of speech gets in a second when a line was broken off.
        fading: f32 = Game("fAllowedBlendLipMorphOutSpeedPerSecond", 5.0),
    }
}

/// What people do to their faces while they aim and shoot in V.A.T.S.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VatsMoment {
    /// They take aim.
    Aiming,
    /// They do anything else.
    Attacking,
}

/// How a recorded line moves the face now.
#[derive(Clone, Copy, Debug)]
pub enum Speech<'a> {
    /// Nothing is said.
    Silence,
    /// The line goes on.
    Line(&'a Expressions),
    /// The movement of the face has come to its end, but the line has not been [finished](Face::finish_line) yet.
    Ended(&'a Expressions),
}

/// What [`Face::update`] needs to know about the rest of the game.
#[derive(Clone, Copy, Debug)]
pub struct FaceFrame<'a> {
    /// Seconds since the last time.
    pub seconds: f32,
    /// Whether the eyes blink by themselves.
    pub blinks: bool,
    /// What the face does to speak.
    pub speech: Speech<'a>,
    /// All emotions.
    pub emotions: &'a Emotions,
    /// How fast faces change.
    pub settings: &'a FaceSettings,
    /// How people blink.
    pub blinking: &'a BlinkSettings,
}

/// The face of somebody who is near.
#[derive(Clone, Debug)]
pub struct Face {
    /// How strong each expression is, all together.
    shown: Expressions,
    /// The part of it that comes from what somebody says.
    spoken: Expressions,
    /// The part of it that comes from what somebody feels.
    felt: Expressions,
    feeling: Feeling,
    /// The emotion to which the face returns after a line.
    emotion: Option<Name>,
    blink: Blink,
    /// How far open lids are closed, as they follow the eyes.
    lids_at_rest: f32,
    /// Whether the last line still fades.
    fades: bool,
    eyes_closed: bool,
    /// Seconds until the emotion of the moment is over, if it will be.
    return_in: f32,
}

impl Face {
    /// The emotion of faces that have no other. The original has its name in the setting `sDefaultEmotionalState`.
    const NEUTRAL: &str = "AnimFaceArchetypeNeutral";

    /// A face that begins to look neutral.
    pub fn new(emotions: &Emotions, settings: &FaceSettings, blinking: &BlinkSettings, random: &mut Random) -> Self {
        let blink = Blink::Waiting(blinking.delay(random));
        let mut feeling = Feeling::default();
        let neutral = Name::new(Self::NEUTRAL);
        let emotion = feeling.change_to(neutral, settings.change_time, emotions, random).map(|()| neutral);
        Self {
            shown: [0.0; EXPRESSIONS],
            spoken: [0.0; EXPRESSIONS],
            felt: [0.0; EXPRESSIONS],
            feeling,
            emotion,
            blink,
            lids_at_rest: 0.0,
            fades: false,
            eyes_closed: false,
            return_in: 0.0,
        }
    }

    /// How strong each expression is now.
    pub fn shown(&self) -> &Expressions {
        &self.shown
    }

    /// What the lids are doing.
    pub fn blink(&self) -> Blink {
        self.blink
    }

    /// The emotion to which the face returns after a line.
    pub fn emotion(&self) -> Option<Name> {
        self.emotion
    }

    /// Changes the emotion. Gives `None`, and changes nothing, if the game has no such emotion.
    pub fn feel(
        &mut self,
        emotion: Name,
        in_vats: bool,
        emotions: &Emotions,
        settings: &FaceSettings,
        random: &mut Random,
    ) -> Option<()> {
        let seconds = if in_vats { settings.vats_change_time } else { settings.change_time };
        self.feeling.change_to(emotion, seconds, emotions, random)?;
        self.emotion = Some(emotion);
        Some(())
    }

    /// Takes the first of these emotions that the game has.
    ///
    /// [`archetype_emotions`] and [`vats_emotions`] say which ones to try.
    pub fn feel_first(
        &mut self,
        wanted: impl IntoIterator<Item = Name>,
        in_vats: bool,
        emotions: &Emotions,
        settings: &FaceSettings,
        random: &mut Random,
    ) -> Option<Name> {
        wanted.into_iter().find(|&emotion| self.feel(emotion, in_vats, emotions, settings, random).is_some())
    }

    /// Says that the emotion of now lasts only for some seconds.
    pub fn return_in(&mut self, seconds: f32) {
        self.return_in = seconds;
    }

    /// Lets time pass for [`return_in`](Self::return_in). It is true once, when the face has to get back to the
    /// emotion that fits the actor: see [`archetype_emotions`].
    pub fn returns_now(&mut self, seconds: f32) -> bool {
        if self.return_in <= 0.0 {
            return false;
        }
        self.return_in = (self.return_in - seconds).max(0.0);
        self.return_in == 0.0
    }

    /// Prepares the face for a line that moves it.
    pub fn begin_line(&mut self, emotions: &Emotions, settings: &FaceSettings, random: &mut Random) {
        self.fades = false;
        if let Some(emotion) = self.emotion {
            // Without an emotion for speaking, the face stays as it is.
            let _ = self.feeling.prepare_to_speak(emotion, settings.speech_change_time, emotions, random);
        }
    }

    /// Lets the movements of a line fade, as it is over or broken off.
    pub fn finish_line(&mut self, emotions: &Emotions, settings: &FaceSettings, random: &mut Random) {
        self.fades = true;
        self.return_to_emotion(emotions, settings, random);
    }

    /// Forgets at once how the last line moved the face.
    pub fn forget_line(&mut self) {
        self.spoken = [0.0; EXPRESSIONS];
    }

    /// Lets open lids follow the eyes, which look up by this much of their texture.
    pub fn follow_eyes(&mut self, up: f32, blinking: &BlinkSettings) {
        // As in the original, the height is compared with where the lids are, and not with the last height.
        if up != self.lids_at_rest {
            self.lids_at_rest = blinking.follow_eyes * up;
        }
    }

    /// Blinks now, if the next blink is not [too far](BlinkSettings::early) away.
    pub fn hurry_blink(&mut self, blinking: &BlinkSettings) {
        self.blink.hurry(blinking);
    }

    /// Closes the eyes of somebody who sleeps or died, with the next update.
    pub fn close_eyes(&mut self, at_once: bool) {
        if !self.eyes_closed {
            self.eyes_closed = true;
            self.blink = Blink::Failing(if at_once { 0.0 } else { 1.0 });
            if at_once {
                self.forget_line();
            }
        }
    }

    /// Opens closed eyes again.
    pub fn open_eyes(&mut self) {
        if self.eyes_closed {
            self.eyes_closed = false;
            let (Blink::Waiting(left)
            | Blink::Closing(left)
            | Blink::Opening(left)
            | Blink::Failing(left)
            | Blink::Closed(left)) = self.blink;
            self.blink = Blink::Waiting(left);
        }
    }

    /// Moves the face on, and says whether it looks different now.
    pub fn update(&mut self, frame: FaceFrame, random: &mut Random) -> bool {
        let FaceFrame { seconds, blinks, speech, emotions, settings, blinking } = frame;
        let mut changed = false;
        if blinks {
            let speaks = !matches!(speech, Speech::Silence);
            if let Some(closed) = self.blink.update(seconds, self.eyes_closed, speaks, blinking, random) {
                blinking.set_lids(&mut self.shown, [blinking.strength(self.lids_at_rest, closed); 2]);
            }
        }
        let still_open = blinking.lids(&self.shown).into_iter().any(|lid| lid < blinking.closed);
        if self.eyes_closed && still_open && !matches!(self.blink, Blink::Closed(_)) {
            self.forget_line();
            blinking.set_lids(&mut self.shown, [blinking.strength(self.lids_at_rest, 1.0); 2]);
            self.blink = Blink::Closed(0.0);
            changed = true;
        }
        if seconds > 0.0 {
            let lids = blinking.lids(&self.shown);
            self.feeling.update(&mut self.felt, seconds, emotions, random);
            if !self.eyes_closed {
                changed |= self.speak(speech, seconds, emotions, settings, random);
                let felt = blinking.lids(&self.felt);
                let sum = |side: usize| (lids[side] + felt[side]).min(blinking.closed);
                blinking.set_lids(&mut self.shown, [sum(0), sum(1)]);
                changed |= !matches!(self.blink, Blink::Waiting(_));
            }
        }
        changed
    }

    /// Puts together what the face says and feels, and says whether that is different from what is shown.
    fn speak(
        &mut self,
        speech: Speech,
        seconds: f32,
        emotions: &Emotions,
        settings: &FaceSettings,
        random: &mut Random,
    ) -> bool {
        let speaks = match speech {
            Speech::Line(shape) => {
                self.spoken = *shape;
                true
            }
            Speech::Ended(shape) => {
                self.spoken = *shape;
                false
            }
            Speech::Silence if self.fades => self.fade(seconds, emotions, settings, random),
            Speech::Silence => self.shown != self.spoken,
        };
        if speaks {
            for ((shown, &spoken), &felt) in self.shown.iter_mut().zip(&self.spoken).zip(&self.felt) {
                *shown = spoken.max(felt).clamp(0.0, 1.0);
            }
            true
        } else {
            let changed = self.shown != self.felt;
            self.shown = self.felt;
            changed
        }
    }

    /// Weakens what is left of the last line. It is false when nothing was left.
    fn fade(&mut self, seconds: f32, emotions: &Emotions, settings: &FaceSettings, random: &mut Random) -> bool {
        let weaker = settings.fading * seconds;
        let was_there = self.spoken.iter().any(|&strength| strength != 0.0);
        for strength in &mut self.spoken {
            *strength = if strength.abs() < weaker {
                0.0
            } else if *strength > 0.0 {
                *strength - weaker
            } else {
                *strength + weaker
            };
        }
        if !was_there {
            self.fades = false;
            self.return_to_emotion(emotions, settings, random);
        }
        was_there
    }

    fn return_to_emotion(&mut self, emotions: &Emotions, settings: &FaceSettings, random: &mut Random) {
        if let Some(emotion) = self.emotion {
            // The emotion is one that `emotions` had when it was set.
            let _ = self.feeling.change_to(emotion, settings.change_time, emotions, random);
        }
    }
}

/// The emotions to try for somebody with a face `archetype`, the keyword that says how they look on the whole.
///
/// Women have emotions of their own where the name begins with `Female`. Without an archetype, or if there is no
/// emotion for it, the neutral one is used.
pub fn archetype_emotions(archetype: Option<&str>, is_female: bool) -> impl Iterator<Item = Name> {
    archetype.into_iter().chain([Face::NEUTRAL]).flat_map(move |name| by_sex(name, is_female))
}

/// The emotions to try for somebody who attacks in V.A.T.S.
pub fn vats_emotions(moment: VatsMoment, is_female: bool) -> impl Iterator<Item = Name> {
    let name = match moment {
        VatsMoment::Aiming => "CombatSighting",
        VatsMoment::Attacking => "CombatShooting",
    };
    by_sex(name, is_female)
}

/// The emotion for women first, if it is for one, and then the one for everybody.
fn by_sex(name: &str, is_female: bool) -> impl Iterator<Item = Name> {
    let own = is_female.then(|| Name::new(&format!("Female{name}")));
    own.into_iter().chain([Name::new(name)])
}

#[cfg(test)]
mod tests {
    use f4_formats::face::Emotion;

    use super::*;

    const LEFT_LID: usize = 18;

    fn neutral() -> Emotions {
        let neutral = Emotion { name: Face::NEUTRAL.into(), expressions: [0.0; EXPRESSIONS], next: Vec::new() };
        Emotions::new(&[neutral]).unwrap()
    }

    fn live(face: &mut Face, seconds: f32, speech: Speech, emotions: &Emotions, random: &mut Random) -> bool {
        let (settings, blinking) = Default::default();
        face.update(
            FaceFrame { seconds, blinks: true, speech, emotions, settings: &settings, blinking: &blinking },
            random,
        )
    }

    #[test]
    fn eyes_blink_after_some_seconds() {
        let (emotions, mut random) = (neutral(), Random::new(1));
        let mut face = Face::new(&emotions, &FaceSettings::default(), &BlinkSettings::default(), &mut random);
        let Blink::Waiting(delay) = face.blink() else { panic!("the face has just begun") };
        assert!((4.0..10.0).contains(&delay));
        live(&mut face, delay, Speech::Silence, &emotions, &mut random);
        assert_eq!(face.blink(), Blink::Closing(0.2));
        assert!(live(&mut face, 0.1, Speech::Silence, &emotions, &mut random));
        assert!((face.shown()[LEFT_LID] - 0.5).abs() < 1e-6);
        live(&mut face, 0.2, Speech::Silence, &emotions, &mut random);
        assert_eq!(face.shown()[LEFT_LID], 1.0);
        live(&mut face, 0.2, Speech::Silence, &emotions, &mut random);
        assert_eq!(face.shown()[LEFT_LID], 0.0);
        assert!(matches!(face.blink(), Blink::Waiting(_)));
    }

    #[test]
    fn closed_eyes_stay_closed_until_they_are_opened() {
        let (emotions, mut random) = (neutral(), Random::new(1));
        let mut face = Face::new(&emotions, &FaceSettings::default(), &BlinkSettings::default(), &mut random);
        face.close_eyes(true);
        for _ in 0..100 {
            live(&mut face, 0.5, Speech::Silence, &emotions, &mut random);
            assert_eq!(face.shown()[LEFT_LID], 1.0);
        }
        face.open_eyes();
        live(&mut face, 0.1, Speech::Silence, &emotions, &mut random);
        assert_eq!(face.shown()[LEFT_LID], 0.0);
    }

    #[test]
    fn what_was_said_fades() {
        let (emotions, mut random) = (neutral(), Random::new(1));
        let settings = FaceSettings::default();
        let mut face = Face::new(&emotions, &settings, &BlinkSettings::default(), &mut random);
        face.begin_line(&emotions, &settings, &mut random);
        live(&mut face, 0.1, Speech::Line(&[0.75; EXPRESSIONS]), &emotions, &mut random);
        assert_eq!(face.shown()[0], 0.75);
        face.finish_line(&emotions, &settings, &mut random);
        // By 5 in a second.
        live(&mut face, 0.1, Speech::Silence, &emotions, &mut random);
        assert_eq!(face.shown()[0], 0.25);
        live(&mut face, 0.1, Speech::Silence, &emotions, &mut random);
        assert_eq!(face.shown()[0], 0.0);
    }

    #[test]
    fn an_emotion_of_the_moment_ends_once() {
        let (emotions, mut random) = (neutral(), Random::new(1));
        let mut face = Face::new(&emotions, &FaceSettings::default(), &BlinkSettings::default(), &mut random);
        face.return_in(1.0);
        assert_eq!([0.5, 0.5, 0.5].map(|seconds| face.returns_now(seconds)), [false, true, false]);
    }

    #[test]
    fn women_have_emotions_of_their_own() {
        let tried: Vec<_> =
            archetype_emotions(Some("AnimFaceArchetypeAngry"), true).map(|name| name.to_string()).collect();
        let angry = ["FemaleAnimFaceArchetypeAngry", "AnimFaceArchetypeAngry"];
        assert_eq!(tried, [angry[0], angry[1], "FemaleAnimFaceArchetypeNeutral", "AnimFaceArchetypeNeutral"]);
    }
}
