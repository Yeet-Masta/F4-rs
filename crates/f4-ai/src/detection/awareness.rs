//! What an observer remembers of a target.

use f4_core::settings;
use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::time::{Clock, TimeStamp};
use glam::Vec3;

use super::Levels;

settings! {
    /// How long knowledge lasts.
    pub struct Memory {
        /// Seconds after the last look at which everything about a target is forgotten.
        forget_after: f32 = Game("fDetectionStateExpireTime", 30.0),
        /// Seconds for which somebody who was made to notice a target does so, if nothing else was said.
        forced: f32 = Game("fDetectionForceDetectTime", 1.0),
    }
}

impl Memory {
    /// Seconds for which somebody who was made to notice a target does so, if nothing else was said.
    pub fn forced(&self) -> f32 {
        self.forced
    }
}

/// What drew the observer's attention.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
    /// The target themselves.
    #[default]
    Target,
    /// Something that the target shot or threw.
    Projectile,
    /// A noise that the target made somewhere.
    Noise,
}

/// The part of a body that one looks at, or from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyPart {
    /// The eyes.
    Eyes,
    /// The head.
    Head,
    /// The middle of the body.
    Torso,
    /// Just above the ground.
    Feet,
}

impl BodyPart {
    /// The number that saves have for it. They have 0 for none.
    const fn number(self) -> u8 {
        match self {
            Self::Eyes => 1,
            Self::Head => 2,
            Self::Torso => 3,
            Self::Feet => 4,
        }
    }
}

/// What came out of looking at a target once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// How much the observer noticed.
    pub levels: Levels,
    /// What they noticed.
    pub cause: Cause,
    /// Whether the target is in front of the observer with nothing between them.
    pub in_sight: bool,
    /// Whether nothing is between them, wherever the observer looks.
    pub unobstructed: bool,
    /// The part of the target that is not hidden.
    pub visible_part: Option<BodyPart>,
    /// Where the target is.
    pub target: Vec3,
    /// Where the visible part is.
    pub visible_place: Vec3,
    /// Where the observer noticed something. This is where the target is, or where the noise was.
    pub noticed_place: Vec3,
}

impl Look {
    /// The result of not looking at all.
    pub const NOTHING: Self = Self {
        levels: Levels::NOTHING,
        cause: Cause::Target,
        in_sight: false,
        unobstructed: false,
        visible_part: None,
        target: Vec3::ZERO,
        visible_place: Vec3::ZERO,
        noticed_place: Vec3::ZERO,
    };
}

/// What an observer knows of a target.
///
/// The first five fields are from the last look. Each place stays as it was until a later look finds a new one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Awareness {
    /// How much they noticed.
    pub levels: Levels,
    /// What they noticed.
    pub cause: Cause,
    /// Whether they had the target before their eyes.
    pub in_sight: bool,
    /// Whether nothing was between them, wherever the observer looked.
    pub unobstructed: bool,
    /// The part of the target that was not hidden.
    pub visible_part: Option<BodyPart>,
    /// Where the target was when nothing was between them last.
    pub unobstructed_place: Vec3,
    /// Where the visible part was at that time.
    pub visible_place: Vec3,
    /// Where the target was when the observer last knew it.
    pub noticed_place: Vec3,
    /// Where something was that the observer noticed without finding the target. Only the last look counts here.
    pub suspicious_place: Vec3,
    /// When nothing was between them last.
    pub unobstructed_at: TimeStamp,
    /// When the observer last knew where the target was.
    pub noticed_at: TimeStamp,
    /// When the observer last looked. This is in the future if they were [made to notice](Self::force).
    pub looked_at: TimeStamp,
}

impl Awareness {
    /// What is known after another look.
    #[must_use]
    pub fn after(self, look: &Look, clock: Clock) -> Self {
        let mut after = Self { suspicious_place: Vec3::ZERO, ..self };
        after.learn(look, clock);
        after
    }

    /// Makes the observer know where the target is: they get high levels that no look replaces for some seconds.
    ///
    /// `head` is where the head of the target is. With `in_sight` the target also counts as seen.
    pub fn force(&mut self, target: Vec3, head: Vec3, in_sight: bool, seconds: f32, clock: Clock) {
        const LEVEL: i16 = 100;

        let look = Look {
            levels: Levels { sight: LEVEL, sound: LEVEL },
            cause: Cause::Target,
            in_sight: self.in_sight || in_sight,
            unobstructed: self.unobstructed || in_sight,
            visible_part: Some(BodyPart::Head),
            target,
            visible_place: head,
            noticed_place: target,
        };
        self.learn(&look, clock);
        self.looked_at = TimeStamp::from_now(seconds, clock);
    }

    /// Makes the observer notice something at `place`, unless they notice more already. Gives whether it did.
    pub fn force_hint(&mut self, cause: Cause, place: Vec3, clock: Clock) -> bool {
        if self.levels.highest() >= 0 {
            return false;
        }
        let look = Look {
            levels: Levels { sight: 0, sound: 0 },
            cause,
            in_sight: self.in_sight,
            unobstructed: self.unobstructed,
            visible_part: self.visible_part,
            target: self.unobstructed_place,
            visible_place: self.visible_place,
            noticed_place: place,
        };
        self.learn(&look, clock);
        true
    }

    fn learn(&mut self, look: &Look, clock: Clock) {
        let now = TimeStamp::now(clock);
        self.levels = look.levels;
        self.cause = look.cause;
        self.in_sight = look.in_sight;
        self.unobstructed = look.unobstructed;
        self.visible_part = look.visible_part;
        if look.unobstructed {
            self.unobstructed_at = now;
            self.unobstructed_place = look.target;
            self.visible_place = look.visible_place;
        }
        match look.levels.highest() {
            1.. => {
                self.noticed_at = now;
                self.noticed_place = look.noticed_place;
            }
            0 => self.suspicious_place = look.noticed_place,
            _ => {}
        }
        self.looked_at = now;
    }

    /// Writes it in the order that the original's files have.
    pub fn save(&self, writer: &mut Writer<'_>, clock: Clock) {
        self.levels.save(writer);
        writer.bytes([
            u8::from(self.in_sight),
            u8::from(self.unobstructed),
            self.visible_part.map_or(0, BodyPart::number),
            self.cause as u8,
        ]);
        for place in [self.unobstructed_place, self.visible_place, self.noticed_place, self.suspicious_place] {
            place.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
        }
        for time in [self.unobstructed_at, self.noticed_at, self.looked_at] {
            writer.bytes(time.saved(clock).to_le_bytes());
        }
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// Numbers for parts and causes that the game never writes count as none, and as the target themselves.
    ///
    /// # Errors
    ///
    /// If there is not enough data left.
    pub fn load(reader: &mut Reader<'_>, clock: Clock) -> Result<Self> {
        let levels = Levels::load(reader)?;
        let [in_sight, unobstructed, part, cause] = reader.read::<[u8; 4]>()?;
        let visible_part = match part {
            1 => Some(BodyPart::Eyes),
            2 => Some(BodyPart::Head),
            3 => Some(BodyPart::Torso),
            4 => Some(BodyPart::Feet),
            _ => None,
        };
        let cause = match cause {
            1 => Cause::Projectile,
            2 => Cause::Noise,
            _ => Cause::Target,
        };
        let mut place = || reader.read::<[f32; 3]>().map(Vec3::from_array);
        let places = [place()?, place()?, place()?, place()?];
        let [unobstructed_place, visible_place, noticed_place, suspicious_place] = places;
        let mut time = || reader.read().map(|seconds| TimeStamp::from_saved(seconds, clock));
        Ok(Self {
            levels,
            cause,
            in_sight: in_sight != 0,
            unobstructed: unobstructed != 0,
            visible_part,
            unobstructed_place,
            visible_place,
            noticed_place,
            suspicious_place,
            unobstructed_at: time()?,
            noticed_at: time()?,
            looked_at: time()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use f4_world::time::{Clock, TimeStamp};
    use glam::Vec3;

    use super::{Awareness, Cause, Levels, Look};

    fn at(seconds: f32) -> Clock {
        let mut clock = Clock::default();
        clock.advance(seconds);
        clock
    }

    #[test]
    fn places_are_kept_until_there_are_new_ones() {
        let seen = Look {
            levels: Levels { sight: 20, sound: -5 },
            unobstructed: true,
            target: Vec3::X,
            noticed_place: Vec3::X,
            ..Look::NOTHING
        };
        let heard = Look {
            levels: Levels { sight: Levels::NONE, sound: 0 },
            cause: Cause::Noise,
            noticed_place: Vec3::Y,
            ..seen
        };
        let lost = Look { unobstructed: false, target: Vec3::Z, ..Look::NOTHING };

        let first = Awareness::default().after(&seen, at(1.0));
        let second = first.after(&heard, at(2.0));
        assert_eq!((second.noticed_place, second.noticed_at), (Vec3::X, TimeStamp::now(at(1.0))));
        assert_eq!((second.suspicious_place, second.cause), (Vec3::Y, Cause::Noise));

        let third = second.after(&lost, at(3.0));
        assert_eq!((third.levels, third.suspicious_place), (Levels::NOTHING, Vec3::ZERO));
        assert_eq!((third.unobstructed_place, third.unobstructed_at), (Vec3::X, TimeStamp::now(at(2.0))));
        assert_eq!(third.looked_at, TimeStamp::now(at(3.0)));
    }

    #[test]
    fn a_hint_does_not_replace_more() {
        let mut awareness = Awareness::default();
        assert!(awareness.force_hint(Cause::Noise, Vec3::X, at(1.0)));
        assert_eq!((awareness.levels.highest(), awareness.suspicious_place), (0, Vec3::X));
        awareness.force(Vec3::Y, Vec3::Z, false, 5.0, at(1.0));
        assert!(!awareness.force_hint(Cause::Noise, Vec3::Y, at(2.0)));
        assert_eq!((awareness.levels.highest(), awareness.suspicious_place), (100, Vec3::X));
        assert!(!awareness.unobstructed);
        assert_eq!(awareness.looked_at, TimeStamp::from_now(5.0, at(1.0)));
    }
}
