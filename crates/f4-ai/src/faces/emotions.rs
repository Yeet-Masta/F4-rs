//! What emotions look like, and how a face gets from one to the next by itself.

use std::array;

use f4_core::{name::Name, random::Random};
use f4_formats::face::{Emotion, EmotionChange};

use super::{EXPRESSIONS, Expressions};

/// How much of a change is done in a second if it is to happen at once.
const AT_ONCE: f32 = 60.0;

/// All emotions of `FaceEmotions.bin`, and which can follow which.
#[derive(Clone, Debug)]
pub struct Emotions(Vec<Known>);

#[derive(Clone, Debug)]
struct Known {
    name: Name,
    expressions: Expressions,
    next: Vec<Next>,
}

/// An emotion that can follow another.
#[derive(Clone, Copy, Debug)]
struct Next {
    /// It is taken if the random number is not greater than this.
    up_to: f32,
    to: usize,
    change: Change,
}

/// How one emotion becomes another.
#[derive(Clone, Copy, Debug)]
enum Change {
    /// Slowly at first and at the end.
    Blend { per_second: f32 },
    /// The emotion swells and fades, or the other way around.
    Pulse { seconds: f32, strength: f32 },
    /// The emotion is there at once, and stays. What follows is still chosen among those that can follow the old one.
    Hold { seconds: f32 },
    /// As `Blend`, before somebody speaks.
    Speak { per_second: f32 },
    /// The old emotion stays for a while, and then blends.
    Wait { seconds: f32, per_second: f32 },
    /// The first part of a curve that runs through several emotions.
    CurveStart { tension: f32, seconds: f32, after: Option<usize> },
    /// A further part of the curve.
    CurveOn { seconds: f32, before: Option<usize>, after: Option<usize> },
    /// The last part of the curve.
    CurveEnd { seconds: f32, before: Option<usize> },
}

/// A table of emotions that cannot be used.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum BadEmotions {
    /// A change leads to, or passes through, an emotion that is not in the table.
    #[error("{emotion} is followed by emotion {index}, which does not exist")]
    Missing {
        /// The emotion that has the change.
        emotion: Name,
        /// The index that is too large.
        index: u32,
    },
    /// A part of a curve takes no time. The original would never get to its end.
    #[error("{0} is followed by a curve that takes no time")]
    NoTime(Name),
    /// The change is none of the eight kinds that there are.
    #[error("{emotion} is followed by a change of the unknown kind {kind}")]
    Kind {
        /// The emotion that has the change.
        emotion: Name,
        /// The number of the kind.
        kind: u32,
    },
}

/// A face cannot take on an emotion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoEmotion {
    /// It is not in the table.
    #[error("there is no emotion {0}")]
    Unknown(Name),
    /// The table does not say what the face looks like before somebody with this emotion speaks.
    #[error("there is nothing for speaking with the emotion {0}")]
    NotForSpeaking(Name),
}

impl Emotions {
    /// Takes over what [`read_emotions`](f4_formats::face::read_emotions) has read.
    ///
    /// # Errors
    ///
    /// If something in the table does not fit together.
    pub fn new(emotions: &[Emotion]) -> Result<Self, BadEmotions> {
        let known = emotions.iter().map(|emotion| {
            let name = Name::new(&emotion.name);
            let next = emotion.next.iter().map(|change| Next::new(change, name, emotions.len()));
            Ok(Known { name, expressions: emotion.expressions, next: next.collect::<Result<_, _>>()? })
        });
        known.collect::<Result<_, _>>().map(Self)
    }

    /// How strong each expression of the face is in an emotion.
    pub fn expressions(&self, emotion: Name) -> Option<&Expressions> {
        self.find(emotion).ok().map(|index| &self.0[index].expressions)
    }

    /// The first emotion with this name.
    fn find(&self, emotion: Name) -> Result<usize, NoEmotion> {
        self.0.iter().position(|known| known.name == emotion).ok_or(NoEmotion::Unknown(emotion))
    }
}

impl Next {
    fn new(change: &EmotionChange, emotion: Name, count: usize) -> Result<Self, BadEmotions> {
        let index = |index: u32| {
            let found = usize::try_from(index).ok().filter(|&index| index < count);
            found.ok_or(BadEmotions::Missing { emotion, index })
        };
        let neighbor = |bits: u32| if bits == u32::MAX { Ok(None) } else { index(bits).map(Some) };
        let part = |bits: u32| {
            let seconds = f32::from_bits(bits);
            if seconds > 0.0 { Ok(seconds) } else { Err(BadEmotions::NoTime(emotion)) }
        };

        let [up_to, a, b, c] = change.values;
        let change_of_kind = match change.kind {
            0 => Change::Blend { per_second: f32::from_bits(a) },
            1 => Change::Pulse { seconds: f32::from_bits(a), strength: f32::from_bits(b) },
            2 => Change::Hold { seconds: f32::from_bits(a) },
            3 => Change::Speak { per_second: f32::from_bits(a) },
            4 => {
                let blend = f32::from_bits(b);
                let per_second = if blend >= 0.0 { 1.0 / blend } else { AT_ONCE };
                Change::Wait { seconds: f32::from_bits(a), per_second }
            }
            5 => Change::CurveStart { tension: f32::from_bits(a), seconds: part(b)?, after: neighbor(c)? },
            6 => Change::CurveOn { seconds: part(a)?, before: neighbor(b)?, after: neighbor(c)? },
            7 => Change::CurveEnd { seconds: part(a)?, before: neighbor(b)? },
            kind => return Err(BadEmotions::Kind { emotion, kind }),
        };
        Ok(Self { up_to: f32::from_bits(up_to), to: index(change.to)?, change: change_of_kind })
    }
}

/// What somebody feels, and what their face is about to feel next.
#[derive(Clone, Debug, Default)]
pub struct Feeling {
    /// The emotion that the face has, or on a curve the one that it goes to.
    now: Option<usize>,
    motion: Motion,
}

/// A change that is under way.
#[derive(Clone, Copy, Debug, Default)]
enum Motion {
    /// No emotion was ever chosen.
    #[default]
    Nothing,
    Blend {
        to: usize,
        elapsed: f32,
        per_second: f32,
    },
    Pulse {
        to: usize,
        elapsed: f32,
        seconds: f32,
        strength: f32,
    },
    Hold {
        of: usize,
        elapsed: f32,
        seconds: f32,
    },
    Wait {
        to: usize,
        elapsed: f32,
        seconds: f32,
        per_second: f32,
    },
    Curve(Curve),
}

/// A part of a curve through four emotions, from the second to the third of them.
#[derive(Clone, Copy, Debug)]
struct Curve {
    tension: f32,
    elapsed: f32,
    seconds: f32,
    before: Option<usize>,
    from: usize,
    to: usize,
    after: Option<usize>,
    part: Part,
}

/// Where in its curve a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    First,
    Middle,
    Last,
}

/// How far a change is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    UnderWay,
    Done,
}

impl Feeling {
    /// The emotion that the face has. During a change that is the old one, but on a curve the new one.
    pub fn emotion(&self, emotions: &Emotions) -> Option<Name> {
        self.now.map(|index| emotions.0[index].name)
    }

    /// Lets the face go over to `emotion`, in the way that the table has for it, or else within `seconds`.
    ///
    /// Nothing happens if the face has that emotion, even if it is just leaving it.
    ///
    /// # Errors
    ///
    /// If there is no such emotion. Then nothing changes.
    pub fn change_to(
        &mut self,
        emotion: Name,
        seconds: f32,
        emotions: &Emotions,
        random: &mut Random,
    ) -> Result<(), NoEmotion> {
        let to = emotions.find(emotion)?;
        if self.now == Some(to) {
            return Ok(());
        }
        let known = self.now.and_then(|now| emotions.0[now].next.iter().find(|next| next.to == to));
        let change = known.map_or(Change::Blend { per_second: rate(seconds) }, |next| next.change);
        self.begin(to, change, random);
        Ok(())
    }

    /// Lets the face go over, within `seconds`, to what it looks like before somebody with this `emotion` speaks.
    ///
    /// # Errors
    ///
    /// If there is no such emotion, or nothing for speaking with it. Then nothing changes.
    pub fn prepare_to_speak(
        &mut self,
        emotion: Name,
        seconds: f32,
        emotions: &Emotions,
        random: &mut Random,
    ) -> Result<(), NoEmotion> {
        let changes = &emotions.0[emotions.find(emotion)?].next;
        let speech = changes.iter().find(|next| matches!(next.change, Change::Speak { .. }));
        let speech = speech.ok_or(NoEmotion::NotForSpeaking(emotion))?;
        self.begin(speech.to, Change::Speak { per_second: rate(seconds) }, random);
        Ok(())
    }

    /// Moves `face` on by `seconds`. When a change is done, the next one is chosen.
    pub fn update(&mut self, face: &mut Expressions, seconds: f32, emotions: &Emotions, random: &mut Random) {
        if self.advance(face, seconds, emotions, random) == Progress::Done {
            self.choose_next(emotions, random);
        }
    }

    fn begin(&mut self, to: usize, change: Change, random: &mut Random) {
        let elapsed = 0.0;
        self.motion = match change {
            Change::Blend { per_second } | Change::Speak { per_second } => Motion::Blend { to, elapsed, per_second },
            Change::Pulse { seconds, strength } => {
                let strength = if random.number() & 1 == 1 { -strength } else { strength };
                Motion::Pulse { to, elapsed, seconds, strength }
            }
            Change::Hold { seconds } => Motion::Hold { of: to, elapsed, seconds },
            Change::Wait { seconds, per_second } => Motion::Wait { to, elapsed, seconds, per_second },
            Change::CurveStart { tension, seconds, after } => {
                self.curve(to, Curve { tension, seconds, after, ..Curve::to(to) })
            }
            Change::CurveOn { seconds, before, after } => {
                let middle =
                    Curve { tension: self.tension(), seconds, before, after, part: Part::Middle, ..Curve::to(to) };
                self.curve(to, middle)
            }
            Change::CurveEnd { seconds, before } => {
                let end = Curve { tension: self.tension(), seconds, before, part: Part::Last, ..Curve::to(to) };
                self.curve(to, end)
            }
        };
    }

    /// Starts a part of a curve where the face is now.
    fn curve(&mut self, to: usize, part: Curve) -> Motion {
        let from = self.now.replace(to).unwrap_or(to);
        Motion::Curve(Curve { from, ..part })
    }

    /// The tension of the curve that the face is on. The parts behind the first do not have their own.
    fn tension(&self) -> f32 {
        if let Motion::Curve(curve) = self.motion { curve.tension } else { 0.0 }
    }

    /// Chooses by chance what follows the emotion that the face has. Gives `None` if nothing does.
    fn choose_next(&mut self, emotions: &Emotions, random: &mut Random) -> Option<()> {
        let choice = random.unit();
        let next = &emotions.0[self.now?].next;
        let chosen = next.iter().find(|next| next.up_to >= choice).or(next.last())?;
        self.begin(chosen.to, chosen.change, random);
        Some(())
    }

    fn advance(&mut self, face: &mut Expressions, step: f32, emotions: &Emotions, random: &mut Random) -> Progress {
        match &mut self.motion {
            Motion::Nothing => Progress::UnderWay,
            Motion::Blend { to, elapsed, per_second } => {
                let before = *elapsed;
                *elapsed += step;
                let (to, per_second) = (*to, *per_second);
                self.blend(face, to, &emotions.0[to].expressions, [before * per_second, (before + step) * per_second])
            }
            Motion::Wait { to, elapsed, seconds, per_second } => {
                let before = *elapsed;
                *elapsed += step;
                if before > *seconds {
                    let (to, start, per_second) = (*to, before - *seconds, *per_second);
                    let parts = [start * per_second, (start + step) * per_second];
                    self.blend(face, to, &emotions.0[to].expressions, parts)
                } else {
                    Progress::UnderWay
                }
            }
            Motion::Pulse { to, elapsed, seconds, strength } => {
                *elapsed += step;
                let to = *to;
                let target = &emotions.0[to].expressions;
                if *elapsed > *seconds {
                    self.now = Some(to);
                    *face = *target;
                    Progress::Done
                } else {
                    let swell = (*elapsed / *seconds * std::f32::consts::TAU).sin() * *strength;
                    *face = target.map(|strength| (strength * swell + strength).clamp(0.0, 1.0));
                    Progress::UnderWay
                }
            }
            Motion::Hold { of, elapsed, seconds } => {
                *elapsed += step;
                *face = emotions.0[*of].expressions;
                if *elapsed > *seconds { Progress::Done } else { Progress::UnderWay }
            }
            Motion::Curve(_) => self.follow_curve(face, step, emotions, random),
        }
    }

    /// Moves `face` from what it is after the first of two `parts` of a blend to what it is after the second.
    ///
    /// The face from which the blend began is not kept. It is worked out from the one of the last step.
    fn blend(&mut self, face: &mut Expressions, to: usize, target: &Expressions, parts: [f32; 2]) -> Progress {
        let [before, now] = parts;
        if now >= 1.0 {
            self.now = Some(to);
            *face = *target;
            return Progress::Done;
        }
        let weight = eased(now);
        let rest = 1.0 - weight;
        if before > 0.0 {
            let old_weight = eased(before);
            let old_rest = 1.0 - old_weight;
            if old_rest > 0.0 {
                let restore = 1.0 / old_rest;
                *face = array::from_fn(|index| {
                    (face[index] - target[index] * old_weight) * restore * rest + target[index] * weight
                });
            } else {
                *face = *target;
            }
        } else {
            *face = array::from_fn(|index| target[index] * weight + face[index] * rest);
        }
        Progress::UnderWay
    }

    /// What is left of a step at the end of a part goes into the next one.
    fn follow_curve(
        &mut self,
        face: &mut Expressions,
        mut step: f32,
        emotions: &Emotions,
        random: &mut Random,
    ) -> Progress {
        while let Motion::Curve(curve) = &mut self.motion {
            let left = curve.seconds - (step + curve.elapsed);
            if left >= 0.0 {
                *face = curve.point(step, emotions);
                curve.elapsed += step;
                return Progress::UnderWay;
            }
            if curve.part == Part::Last || self.choose_next(emotions, random).is_none() {
                return Progress::Done;
            }
            if !matches!(self.motion, Motion::Curve(Curve { part: Part::Middle | Part::Last, .. })) {
                break;
            }
            step = -left;
        }
        // As in the original, what was just chosen is passed over: whoever gets this chooses again.
        Progress::Done
    }
}

impl Curve {
    fn to(to: usize) -> Self {
        Self { tension: 0.0, elapsed: 0.0, seconds: 0.0, before: None, from: to, to, after: None, part: Part::First }
    }

    /// A cardinal spline through the four emotions, `step` seconds from now.
    ///
    /// Where the curve has no emotion before or after, it takes the one at the other end of the part, and turns the
    /// sign of its weight around.
    fn point(&self, step: f32, emotions: &Emotions) -> Expressions {
        let tension = self.tension;
        let t = (self.elapsed + step) / self.seconds;
        let t2 = t * t;
        let t3 = t2 * t;
        let twice = 2.0 * tension;
        let start = tension * t;
        let mut before_weight = -tension * t3 + twice * t2 - start;
        let from_weight = (2.0 - tension) * t3 + (tension - 3.0) * t2 + 1.0;
        let to_weight = (tension - 2.0) * t3 + (3.0 - twice) * t2 + start;
        let mut after_weight = tension * t3 - tension * t2;
        if self.before.is_none() {
            before_weight = -before_weight;
        } else if self.after.is_none() {
            after_weight = -after_weight;
        }

        let of = |emotion: usize| &emotions.0[emotion].expressions;
        let before = of(self.before.unwrap_or(self.to));
        let after = of(self.after.unwrap_or(self.from));
        let (from, to) = (of(self.from), of(self.to));
        array::from_fn::<_, EXPRESSIONS, _>(|index| {
            before_weight * before[index]
                + from_weight * from[index]
                + to_weight * to[index]
                + after_weight * after[index]
        })
    }
}

/// How much of a change is done in a second if all of it takes `seconds`.
fn rate(seconds: f32) -> f32 {
    if seconds > 0.0 { 1.0 / seconds } else { AT_ONCE }
}

/// How far a blend is, slow at both ends, when `part` of its time is over.
fn eased(part: f32) -> f32 {
    let fifth_power = |value: f32| {
        let square = value * value;
        square * (square * value)
    };
    let done = fifth_power(part);
    done / (fifth_power(1.0 - part) + done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emotion(name: &str, strength: f32, next: &[(u32, u32, [f32; 3])]) -> Emotion {
        let changes = next.iter().map(|&(to, kind, [a, b, c])| EmotionChange {
            to,
            kind,
            values: [1.0, a, b, c].map(f32::to_bits),
        });
        Emotion { name: name.into(), expressions: [strength; EXPRESSIONS], next: changes.collect() }
    }

    fn feels(emotions: &[Emotion], name: &str) -> (Emotions, Feeling, Random) {
        let (emotions, mut feeling, mut random) =
            (Emotions::new(emotions).unwrap(), Feeling::default(), Random::new(1));
        feeling.change_to(Name::new(name), 0.0, &emotions, &mut random).unwrap();
        feeling.update(&mut [0.0; EXPRESSIONS], 1.0, &emotions, &mut random);
        assert_eq!(feeling.emotion(&emotions), Some(Name::new(name)));
        (emotions, feeling, random)
    }

    #[test]
    fn a_blend_is_half_done_after_half_of_its_time() {
        let (emotions, mut feeling, mut random) =
            feels(&[emotion("calm", 0.0, &[]), emotion("glad", 1.0, &[])], "calm");
        let mut face = [0.0; EXPRESSIONS];
        feeling.change_to(Name::new("Glad"), 2.0, &emotions, &mut random).unwrap();
        feeling.update(&mut face, 1.0, &emotions, &mut random);
        assert_eq!(face, [0.5; EXPRESSIONS]);
        assert_eq!(feeling.emotion(&emotions), Some(Name::new("calm")));
        feeling.update(&mut face, 1.0, &emotions, &mut random);
        assert_eq!(face, [1.0; EXPRESSIONS]);
        assert_eq!(feeling.emotion(&emotions), Some(Name::new("glad")));
    }

    #[test]
    fn a_face_changes_by_itself() {
        let hold = (1, 2, [0.5, 0.0, 0.0]);
        let (emotions, mut feeling, mut random) =
            feels(&[emotion("calm", 0.0, &[hold]), emotion("glad", 1.0, &[])], "calm");
        let mut face = [0.0; EXPRESSIONS];
        feeling.update(&mut face, 0.1, &emotions, &mut random);
        assert_eq!(face, [1.0; EXPRESSIONS]);
        // What the face shows for a while is not what somebody feels.
        assert_eq!(feeling.emotion(&emotions), Some(Name::new("calm")));
    }

    #[test]
    fn unknown_emotions_change_nothing() {
        let (emotions, mut feeling, mut random) = feels(&[emotion("calm", 0.0, &[])], "calm");
        let [calm, glad] = ["calm", "glad"].map(Name::new);
        assert_eq!(feeling.change_to(glad, 1.0, &emotions, &mut random), Err(NoEmotion::Unknown(glad)));
        let silence = feeling.prepare_to_speak(calm, 1.0, &emotions, &mut random);
        assert_eq!(silence, Err(NoEmotion::NotForSpeaking(calm)));
    }

    #[test]
    fn a_table_that_does_not_fit_is_refused() {
        let error = |change| Emotions::new(&[emotion("calm", 0.0, &[change])]).unwrap_err();
        let calm = Name::new("calm");
        assert_eq!(error((1, 0, [1.0, 0.0, 0.0])), BadEmotions::Missing { emotion: calm, index: 1 });
        assert_eq!(error((0, 7, [0.0, 0.0, 0.0])), BadEmotions::NoTime(calm));
        assert_eq!(error((0, 8, [0.0, 0.0, 0.0])), BadEmotions::Kind { emotion: calm, kind: 8 });
    }
}
