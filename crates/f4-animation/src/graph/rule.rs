//! Rules of modifiers that work on the character, and not on variables.

use f4_formats::{
    Result,
    hkx::{Object, Value},
};
use glam::{Quat, Vec3, Vec4Swizzles};

use super::variables::limit;
use crate::{members::Members, pose::Placement};

/// Carries the whole character to another place in some time. Vertibirds take off and land with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    /// Where the character goes, or nothing if it stays where it is moved otherwise.
    pub translation: Option<Vec3>,
    /// How the character turns, in the same way.
    pub rotation: Option<Quat>,
    /// How many seconds it takes, or nothing if it takes as long as what the character does meanwhile.
    pub duration: Option<f32>,
}

/// A [`Tween`] that is going on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tweening {
    start: Placement,
    passed: f32,
    duration: f32,
}

impl Tween {
    /// Reads a `BSTweenerModifier`. Variables that are bound to its members can change them.
    ///
    /// # Errors
    ///
    /// If the object is something else.
    pub fn read(object: Object) -> Result<Self> {
        let members = Members(object);
        let translation = members.vector("targetPosition")?.xyz();
        let Some(Value::Quaternion(rotation)) = object.get("targetRotation") else {
            return Err(members.invalid("no usable targetRotation"));
        };
        let duration = members.real("tweenDuration")?;
        Ok(Self {
            translation: members.flag("tweenPosition")?.then_some(translation),
            rotation: members.flag("tweenRotation")?.then_some(rotation),
            duration: members.flag("useTweenDuration")?.then_some(duration),
        })
    }
}

impl Tweening {
    /// Begins where the character is.
    pub fn new(start: Placement) -> Self {
        Self { start, passed: 0.0, duration: 0.0 }
    }

    /// Lets time pass. `played` is how long that what the character does takes, which can change, and is 0 if that is not
    /// known.
    pub fn step(&mut self, tween: &Tween, seconds: f32, played: f32) {
        self.passed += seconds;
        if let Some(duration) = tween.duration {
            self.duration = duration;
        } else if played != 0.0 {
            self.duration = played;
        }
    }

    /// Where the character is now, if it would be at `place` without this.
    #[must_use]
    pub fn place(&self, tween: &Tween, place: Placement) -> Placement {
        let part = if self.duration == 0.0 { 0.0 } else { limit(self.passed / self.duration, 0.0, 1.0) };
        let goal = Placement {
            translation: tween.translation.unwrap_or(place.translation),
            rotation: tween.rotation.unwrap_or(place.rotation),
            ..place
        };
        let between = self.start.blend(&goal, part);
        Placement {
            translation: if tween.translation.is_some() { between.translation } else { place.translation },
            rotation: if tween.rotation.is_some() { between.rotation } else { place.rotation },
            ..place
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    const TOLERANCE: f32 = 1e-6;

    fn at(x: f32) -> Placement {
        Placement { translation: Vec3::new(x, 0.0, 0.0), ..Placement::IDENTITY }
    }

    #[test]
    fn a_character_arrives_in_time() {
        let tween = Tween { translation: Some(Vec3::new(10.0, 0.0, 0.0)), rotation: None, duration: Some(2.0) };
        let mut tweening = Tweening::new(at(2.0));
        let places = [0.0, 0.5, 1.0, 5.0].map(|seconds| {
            tweening.step(&tween, seconds, 77.0);
            tweening.place(&tween, at(-3.0)).translation.x
        });
        assert_eq!(places, [2.0, 4.0, 8.0, 10.0]);
    }

    /// Until the time is known, the character stays at the start.
    #[test]
    fn what_the_character_does_gives_the_time() {
        let quarter = Quat::from_rotation_z(FRAC_PI_2);
        let tween = Tween { translation: None, rotation: Some(quarter), duration: None };
        let mut tweening = Tweening::new(at(2.0));
        tweening.step(&tween, 1.0, 0.0);
        assert_eq!(tweening.place(&tween, at(-3.0)), at(-3.0));
        tweening.step(&tween, 1.0, 4.0);
        let Placement { translation, rotation, .. } = tweening.place(&tween, at(-3.0));
        assert_eq!(translation.x, -3.0);
        assert!(rotation.abs_diff_eq(Quat::from_rotation_z(FRAC_PI_2 / 2.0), TOLERANCE));
        // It remembers the time if what plays does not know it any more.
        tweening.step(&tween, 2.0, 0.0);
        assert!(tweening.place(&tween, at(-3.0)).rotation.abs_diff_eq(quarter, TOLERANCE));
    }
}
