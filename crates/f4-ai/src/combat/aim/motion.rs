//! Animations that a fighter plays: which action each needs, and how far and where to an animation moves them.
//!
//! Some actions have several idles of which any will do, such as jumping aside to the left or to the right. The fighter
//! takes them in an order that chance decides, and plays the first one whose [`Motion`] fits.

use f4_core::{
    maths::{self, Transform},
    random::Random,
    settings::settings,
};
use glam::{Mat3, Vec3};

use crate::detection::cones;

/// Something that a fighter does with an animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Strikes with the weapon.
    Strike,
    /// Strikes with the shield or the gun.
    Bash,
    /// Strikes specially with the left hand.
    SpecialLeft,
    /// Strikes specially with the right hand.
    SpecialRight,
    /// Ends a strike.
    StopStrike,
    /// Breaks a strike off.
    InterruptStrike,
    /// Begins to block.
    Block,
    /// Ends blocking.
    StopBlock,
    /// Blocks at the right moment.
    Parry,
    /// Draws a bow.
    DrawBow,
    /// Lets the arrow go.
    ReleaseBow,
    /// Lowers the bow without a shot.
    LowerBow,
    /// Crouches, or stands up.
    Sneak,
    /// Uses something.
    Activate,
    /// Shoots once.
    Fire,
    /// Begins to shoot all the time.
    StartFiring,
    /// Ends that.
    StopFiring,
    /// Begins to charge a gun.
    Charge,
    /// Holds a charged gun.
    HoldCharge,
    /// Shoots with a charged gun.
    ReleaseCharge,
    /// Throws something.
    Throw,
    /// Looks through the sights.
    Sight,
    /// Ends that.
    StopSight,
    /// Begins to run from cover to cover.
    LeaveCoverRunning,
    /// Leaves cover.
    LeaveCover,
    /// Threatens the target.
    Intimidate,
    /// Loads a gun.
    Reload,
    /// Flips or throws something on the way.
    FlipThrow,
    /// Climbs over something.
    Mantle,
    /// Steps to the side.
    Shuffle,
    /// Gets out of the line of fire.
    Evade,
    /// Gets out of the way of a blow.
    Dodge,
    /// Strikes at everybody around.
    StrikeAround,
    /// Panics.
    Panic,
    /// Cowers.
    Cower,
    /// Takes a gun from its mount.
    RemoveTurret,
    /// Digs a tunnel.
    Tunnel,
    /// Lowers the gun.
    RelaxGun,
    /// Raises the gun.
    ReadyGun,
    /// Hides.
    Hide,
    /// Ends an idle.
    StopIdle,
}

impl Act {
    /// The action that it needs, by what the [default objects](f4_forms::list::DefaultObjects) call it.
    pub fn action(self) -> [u8; 4] {
        *match self {
            Self::Strike | Self::DrawBow => b"AARA",
            Self::Bash | Self::StopStrike | Self::ReleaseBow | Self::StopFiring | Self::ReleaseCharge => b"AARR",
            Self::SpecialLeft => b"AALS",
            Self::SpecialRight => b"AARS",
            Self::InterruptStrike | Self::LowerBow => b"AARI",
            Self::Block | Self::Parry => b"AALA",
            Self::StopBlock => b"AALR",
            Self::Sneak => b"AASN",
            Self::Activate => b"AAAC",
            Self::Fire => b"AFIS",
            Self::StartFiring => b"AFIA",
            Self::Charge => b"AFCH",
            Self::HoldCharge => b"AFCO",
            Self::Throw => b"ATHR",
            Self::Sight => b"ASIT",
            Self::StopSight => b"ASIR",
            Self::LeaveCoverRunning => b"ACSS",
            Self::LeaveCover => b"AEXC",
            Self::Intimidate => b"AINT",
            Self::Reload => b"AREL",
            Self::FlipThrow => b"AFLT",
            Self::Mantle => b"AAMT",
            Self::Shuffle => b"ASFL",
            Self::Evade => b"AEVD",
            Self::Dodge => b"ADGE",
            Self::StrikeAround => b"AAOE",
            Self::Panic => b"APNC",
            Self::Cower => b"ACWR",
            Self::RemoveTurret => b"AIXA",
            Self::Tunnel => b"ACTN",
            Self::RelaxGun => b"AGRX",
            Self::ReadyGun => b"AGRY",
            Self::Hide => b"ACHI",
            Self::StopIdle => b"AAIS",
        }
    }
}

settings! {
    /// How those turn who begin an animation that moves them.
    pub struct Turns {
        /// Degrees in each second.
        speed: f32 = Game("fCombatAnimationDirectionTweenSpeed", 180.0),
    }
}

/// An animation, as far as it moves who plays it. Its units are those of somebody of ordinary size.
pub trait Clip {
    /// The way from its start to its end. Nothing if it does not move anybody.
    fn way(&self) -> Option<Vec3>;
    /// The way from its start until so many seconds later.
    fn way_until(&self, seconds: f32) -> Vec3;
    /// After how many seconds the way is so long. Negative distances count from the end. Nothing if it never is.
    fn time_of(&self, distance: f32) -> Option<f32>;
    /// How many seconds it takes.
    fn seconds(&self) -> f32;
}

/// An animation that somebody could play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion<'a, C> {
    /// The animation.
    pub clip: &'a C,
    /// How large who plays it is. 1 is ordinary.
    pub scale: f32,
}

/// How somebody turns while an animation begins, so that it moves them to where they want.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    /// How far, in radians. To the left it is negative.
    pub angle: f32,
    /// In how many seconds.
    pub seconds: f32,
}

/// What the way of an animation has to be like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// The least length.
    pub min_distance: f32,
    /// The greatest length.
    pub max_distance: f32,
    /// Where to, as seen from who plays it, in radians.
    pub direction: f32,
    /// How far it may be from that to either side. From half a turn on, the direction does not matter.
    pub tolerance: f32,
}

impl<C: Clip> Motion<'_, C> {
    /// The way from its start to its end, if it moves who plays it.
    pub fn way(&self) -> Option<Vec3> {
        self.clip.way().map(|way| way * self.scale)
    }

    /// How long that is.
    pub fn distance(&self) -> f32 {
        self.way().map_or(0.0, Vec3::length)
    }

    /// Where to it is, as seen from who plays it. 0 is to the front.
    pub fn direction(&self) -> f32 {
        self.way().and_then(maths::heading).unwrap_or(0.0)
    }

    /// Whether the way is as somebody wants it.
    pub fn fits(&self, wanted: &Wanted) -> bool {
        let Some(way) = self.way() else { return false };
        let [min, max] = [wanted.min_distance, wanted.max_distance].map(|distance| distance * distance);
        if !(min..=max).contains(&way.length_squared()) {
            return false;
        }
        let is_any_direction = wanted.tolerance >= std::f32::consts::PI;
        let heading = maths::heading(way).filter(|_| !is_any_direction);
        wanted.tolerance >= heading.map_or(0.0, |heading| cones::turn(heading, wanted.direction).abs())
    }

    /// After how many seconds who plays it has come so far, and where they are then. `rotation` and `place` are how
    /// they stand now.
    pub fn place_after(&self, distance: f32, rotation: Mat3, place: Vec3) -> Option<(f32, Vec3)> {
        let seconds = self.clip.time_of(distance)?;
        Some((
            seconds,
            Transform { rotation, translation: place, scale: self.scale }.point(self.clip.way_until(seconds)),
        ))
    }

    /// Where it moves somebody who [turned](Self::turning) to where `direction` points and stands at `place`.
    pub fn goal(&self, direction: Vec3, place: Vec3) -> Vec3 {
        place + direction * self.distance()
    }

    /// How somebody has to turn who faces `heading` and wants it to move them in a direction, both as on a compass.
    pub fn turning(&self, heading: f32, direction: f32, settings: &Turns) -> Turning {
        let angle = cones::turn(heading + self.direction(), direction);
        let seconds = angle.abs() / settings.speed.to_radians();
        Turning { angle, seconds: seconds.min(self.clip.seconds()) }
    }
}

/// Takes the first of several idles that fits, in an order that chance decides.
pub fn choose<T>(mut idles: Vec<T>, random: &mut Random, fits: impl FnMut(&T) -> bool) -> Option<T> {
    for last in (1..idles.len()).rev() {
        // There are never so many that the number does not fit.
        let other = random.below(u32::try_from(last + 1).unwrap_or(u32::MAX));
        idles.swap(last, other as usize);
    }
    idles.into_iter().find(fits)
}

/// An animation that somebody plays at this moment, and something that happens in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playing {
    /// After how many seconds of the animation it happens.
    pub event: f32,
    /// How many seconds of it are over.
    pub position: f32,
    /// How fast it is played.
    pub speed: f32,
}

/// How many seconds it takes until something happens in one of the animations that somebody plays. Nothing if that is
/// over in all of them.
pub fn time_until(playing: impl IntoIterator<Item = Playing>) -> Option<f32> {
    let left = playing.into_iter().filter(|it| it.event > it.position).map(|it| (it.event - it.position) / it.speed);
    left.filter(|seconds| seconds.is_finite()).min_by(f32::total_cmp)
}

/// Which of eight directions an angle is, clockwise from the front. Actions want it as a number.
pub fn eighth(turn: f32) -> i32 {
    use std::f32::consts::{FRAC_PI_4, TAU};

    ((turn + FRAC_PI_4 * 0.5).rem_euclid(TAU) / FRAC_PI_4).floor() as i32
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use f4_core::random::Random;
    use glam::{Mat3, Vec3};

    use super::{Clip, Motion, Playing, Turns, Wanted, choose, eighth, time_until};

    /// Goes so far to the right in a second.
    struct Sidestep(f32);

    impl Clip for Sidestep {
        fn way(&self) -> Option<Vec3> {
            Some(self.way_until(1.0))
        }
        fn way_until(&self, seconds: f32) -> Vec3 {
            Vec3::X * self.0 * seconds
        }
        fn time_of(&self, distance: f32) -> Option<f32> {
            (distance <= self.0).then_some(distance / self.0)
        }
        fn seconds(&self) -> f32 {
            1.0
        }
    }

    #[test]
    fn large_people_go_farther() {
        let clip = Sidestep(50.0);
        let motion = Motion { clip: &clip, scale: 2.0 };
        assert_eq!((motion.distance(), motion.direction()), (100.0, FRAC_PI_2));
        let wanted = Wanted { min_distance: 90.0, max_distance: 110.0, direction: FRAC_PI_2, tolerance: 0.1 };
        assert!(motion.fits(&wanted) && !Motion { clip: &clip, scale: 1.0 }.fits(&wanted));
        assert!(!motion.fits(&Wanted { direction: 0.0, ..wanted }));
        assert!(motion.fits(&Wanted { direction: 0.0, tolerance: 4.0, ..wanted }), "any direction will do");
        assert_eq!(motion.place_after(25.0, Mat3::IDENTITY, Vec3::Z), Some((0.5, Vec3::new(50.0, 0.0, 1.0))));
    }

    #[test]
    fn who_wants_to_go_north_turns_to_the_left_first() {
        let clip = Sidestep(50.0);
        let turning = Motion { clip: &clip, scale: 1.0 }.turning(0.0, 0.0, &Turns::default());
        assert_eq!(turning.angle, -FRAC_PI_2);
        // 180 degrees take a second.
        assert!((turning.seconds - 0.5).abs() < 1e-6);
    }

    #[test]
    fn only_what_fits_is_chosen() {
        let mut random = Random::new(3);
        let chosen: Vec<_> = (0..20).filter_map(|_| choose(vec![1, 2, 3, 4], &mut random, |it| it % 2 == 0)).collect();
        assert!(chosen.len() == 20 && chosen.contains(&2) && chosen.contains(&4) && !chosen.contains(&1));
        assert_eq!(choose(Vec::<i32>::new(), &mut random, |_| true), None);
    }

    #[test]
    fn the_next_event_counts() {
        let playing = |event, position, speed| Playing { event, position, speed };
        let all = [playing(1.0, 2.0, 1.0), playing(3.0, 1.0, 1.0), playing(3.0, 2.0, 2.0), playing(3.0, 2.0, 0.0)];
        assert_eq!(time_until(all), Some(0.5));
        assert_eq!(time_until([all[0], all[3]]), None);
    }

    #[test]
    fn directions_have_numbers_clockwise() {
        assert_eq!([0.0, 0.3, 0.5, 1.6, 3.1, -1.6, -0.5, -0.3].map(eighth), [0, 0, 1, 2, 4, 6, 7, 0]);
    }
}
