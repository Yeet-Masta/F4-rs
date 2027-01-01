//! How the eyes of somebody get to where they look, and how they dart around it.

use std::iter;

use f4_core::{maths::direction, random::Random, settings::settings};
use glam::{Mat3, Vec2, Vec3};

settings! {
    /// How far and how fast eyes move. Eyes turn by moving their texture: lengths are parts of it.
    pub struct EyeSettings {
        /// How far eyes turn up, in degrees.
        up_angle: f32 = Game("fEyeUpMaximumAngleDegrees", 20.0),
        /// How far eyes turn down, in degrees, as a negative number.
        down_angle: f32 = Game("fEyeDownMaximumAngleDegrees", -24.0),
        /// How far eyes turn to each side, in degrees.
        side_angle: f32 = Game("fEyeLeftRightMaximumAngleDegrees", 45.0),
        /// How far the texture moves for the sine of an angle.
        projection: f32 = Game("fEyeProjectionMult", 0.25),
        /// How far up the texture is moved when the eyes look straight ahead.
        neutral_height: f32 = Game("fEyeUpDownOffsetAtNeutralTexCoords", 0.0),
        /// Farthest move to the side in a second.
        side_speed: f32 = Game("fMaxLeftRightEyeMovementPerSecondTexCoords", 2.0),
        /// Farthest move up or down in a second.
        height_speed: f32 = Game("fMaxUpDownEyeMovementPerSecondTexCoords", 2.0),
        /// Least number of seconds on the target before the eyes dart away.
        least_time_on_target: f32 = Game("fEyeMinTimeOnTargetBeforeSaccade", 1.2),
        /// Greatest number of seconds on the target before the eyes dart away.
        greatest_time_on_target: f32 = Game("fEyeMaxTimeOnTargetBeforeSaccade", 2.0),
        /// Least number of seconds that the eyes stay where they darted to.
        least_time_beside: f32 = Game("fEyeMinTimeOnSaccadeBeforeTransition", 0.6),
        /// Greatest number of seconds that the eyes stay where they darted to.
        greatest_time_beside: f32 = Game("fEyeMaxTimeOnSaccadeBeforeTransition", 0.9),
        /// How far the eyes dart up.
        dart_up: f32 = Game("fEyeUpMaximumSaccadeCoordOffset", 0.0),
        /// How far the eyes dart down, as a negative number.
        dart_down: f32 = Game("fEyeDownMaximumSaccadeCoordOffset", -0.03),
        /// How far the eyes dart to a side.
        dart_aside: f32 = Game("fEyeLeftRightMaximumSaccadeCoordOffset", 0.07),
        /// How far away the place is to which the eyes dart, in game units.
        dart_distance: f32 = Game("fEyeProjectionDistance", 300.0),
        /// From here upward, eyes that may let go of a target do so.
        let_go_up: f32 = Game("fEyeUpReleaseOnExtents", 0.07),
        /// From here downward, eyes that may let go of a target do so.
        let_go_down: f32 = Game("fEyeDownReleaseOnExtents", -0.08),
        /// From here to either side, eyes that may let go of a target do so.
        let_go_aside: f32 = Game("fEyeLeftRightReleaseOnExtents", 0.16),
        /// Where looking up begins to strain the eyes, if they are exactly there.
        strain_up: f32 = Game("fEyeUpMaximumTexCoordOffset", 0.08),
        /// Where looking down begins to strain the eyes, if they are exactly there.
        strain_down: f32 = Game("fEyeDownMaximumTexCoordOffset", -0.1),
        /// Where looking to a side begins to strain the eyes, if they are exactly there.
        strain_aside: f32 = Game("fEyeLeftRightMaximumTexCoordOffset", 0.2),
        /// Seconds until strained eyes look straight ahead.
        time_to_strain: f32 = Game("fEyeTrackTimeToDiscomfort", 0.25),
        /// Seconds that strained eyes look straight ahead.
        time_to_rest: f32 = Game("fEyeTrackTimeToRestAfterDiscomfort", 0.5),
        /// Eyes that have to move at least this far on either axis blink on the way.
        blink_distance: f32 = Game("fEyeForceBlinkMinTexCoordOffset", 0.04),
    }
}

/// Where the eyes are, and what they look at.
#[derive(Clone, Copy, Debug)]
pub struct EyeView {
    /// The middle between the eyes.
    pub middle: Vec3,
    /// The origin of the eyes' model, from which the places to dart to are measured.
    pub origin: Vec3,
    /// Turns the directions of the head into those of the world. In the game's heads, x points up and y to the front.
    pub head: Mat3,
    /// What they look at. Without it they look straight ahead.
    pub target: Option<Vec3>,
}

/// What the lids have to do after the eyes moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeStep {
    /// How far up the eyes look now, for [`Face::follow_eyes`](crate::faces::Face::follow_eyes).
    pub height: f32,
    /// Whether the eyes still have far to go, and should blink: see
    /// [`Face::hurry_blink`](crate::faces::Face::hurry_blink).
    pub blinks: bool,
}

/// What the eyes do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glance {
    /// They go to the target, or are on it.
    OnTarget,
    /// They stay where they are until they dart away.
    Resting,
    /// They dart to a place beside the target.
    Darting,
    /// They stay where they are until they go back to the target.
    Returning,
}

/// The eyes of somebody who is near.
#[derive(Clone, Debug)]
pub struct Eyes {
    /// How far the texture of the eyes is moved.
    offset: Vec2,
    glance: Glance,
    /// Seconds until the next glance. Negative if it is not decided yet.
    left: f32,
    /// Becomes 2, 4 and 8 as the eyes dart from place to place, before they have to go back.
    darts: u32,
    /// The place to which they darted.
    beside: Option<Vec3>,
    /// Whether they look straight ahead when the target is too far to a side.
    lets_go: bool,
    is_strained: bool,
    /// Seconds of strain, or of rest from it.
    strain: f32,
}

impl Eyes {
    const NOT_DECIDED: f32 = -1.0;

    /// Eyes whose texture is moved by `offset`, which is zero if they look straight ahead.
    pub fn new(offset: Vec2) -> Self {
        Self {
            offset,
            glance: Glance::OnTarget,
            left: Self::NOT_DECIDED,
            darts: 0,
            beside: None,
            lets_go: false,
            is_strained: false,
            strain: 0.0,
        }
    }

    /// How far the texture of the eyes is moved, to the right and up.
    pub fn offset(&self) -> Vec2 {
        self.offset
    }

    /// Goes straight to the target, as there is a new one.
    pub fn look_at_new_target(&mut self) {
        self.look_for(Self::NOT_DECIDED);
    }

    /// Goes straight to the target, and stays there for at least some seconds.
    pub fn look_for(&mut self, seconds: f32) {
        self.glance = Glance::OnTarget;
        self.left = seconds;
        self.darts = 0;
        self.lets_go = false;
        self.is_strained = false;
    }

    /// Whether the eyes may look straight ahead when the target is too far to a side.
    pub fn let_go_at_sides(&mut self, lets_go: bool) {
        self.lets_go = lets_go;
    }

    /// Moves the eyes on by `seconds`. Gives `None` if no time has passed.
    pub fn update(
        &mut self,
        view: EyeView,
        seconds: f32,
        settings: &EyeSettings,
        random: &mut Random,
    ) -> Option<EyeStep> {
        if seconds <= 0.0 {
            return None;
        }
        let wanted = self.wanted(view, settings);
        let arrived = self.turn(wanted, seconds, settings);
        self.feel_strain(wanted, arrived, seconds, settings);

        let height = self.offset.y;
        let distance = self.place(wanted, settings) - self.offset;
        let blinks = self.glance == Glance::OnTarget && distance.abs().max_element() >= settings.blink_distance;
        self.glance(view, wanted, arrived, seconds, settings, random);
        Some(EyeStep { height, blinks })
    }

    /// Where the eyes should be, relative to looking straight ahead.
    fn wanted(&self, view: EyeView, settings: &EyeSettings) -> Vec2 {
        let beside = self.beside.filter(|_| self.glance != Glance::OnTarget);
        let place = beside.or(view.target);
        let ahead = place.map_or(Vec3::ZERO, |place| direction(place - view.middle));
        let wanted = settings.project(ahead, view.head);
        let is_far = wanted.x.abs() >= settings.let_go_aside
            || wanted.y >= settings.let_go_up
            || wanted.y <= settings.let_go_down;
        if self.is_strained || self.lets_go && is_far { Vec2::new(0.0, settings.neutral_height) } else { wanted }
    }

    /// Where the texture is for eyes that are `wanted` there.
    fn place(&self, wanted: Vec2, settings: &EyeSettings) -> Vec2 {
        Vec2::new(wanted.x, settings.neutral_height + wanted.y)
    }

    /// Turns the eyes as far as they can in `seconds`, and says whether they arrived.
    fn turn(&mut self, wanted: Vec2, seconds: f32, settings: &EyeSettings) -> bool {
        let farthest = Vec2::new(settings.side_speed, settings.height_speed) * seconds;
        let place = self.place(wanted, settings);
        let way = place - self.offset;
        let distance = way.abs();
        if distance.cmple(farthest).all() {
            self.offset = place;
            return true;
        }
        let part = farthest / distance;
        let part = if part.x < part.y { part.x } else { part.y };
        self.offset += part * way;
        false
    }

    /// Eyes that stay at the end of their way get tired, and look straight ahead for a while.
    fn feel_strain(&mut self, wanted: Vec2, arrived: bool, seconds: f32, settings: &EyeSettings) {
        // Strained eyes always want to look straight ahead.
        let is_at_end = wanted.x.abs() == settings.strain_aside
            || wanted.y == settings.strain_down
            || wanted.y == settings.strain_up;
        if !arrived || !self.is_strained && !is_at_end {
            self.strain = 0.0;
            return;
        }
        let limit = if self.is_strained { settings.time_to_rest } else { settings.time_to_strain };
        self.strain += seconds;
        if self.strain >= limit {
            self.strain = 0.0;
            self.is_strained = !self.is_strained;
        }
    }

    /// Decides whether the eyes stay, dart away or go back.
    fn glance(
        &mut self,
        view: EyeView,
        wanted: Vec2,
        arrived: bool,
        seconds: f32,
        settings: &EyeSettings,
        random: &mut Random,
    ) {
        match self.glance {
            Glance::OnTarget => {
                self.beside = None;
                if arrived && self.left < 0.0 {
                    self.glance = Glance::Resting;
                    self.darts = 0;
                    self.left = settings.time_on_target(random);
                } else if arrived {
                    self.left -= seconds;
                }
            }
            Glance::Resting if self.left < seconds => {
                self.glance = Glance::Darting;
                self.darts = self.darts.max(2);
                let dart = settings.dart(wanted, random);
                // The head's x axis points up, so that the eyes dart up by what was meant to go aside. The original
                // has it like this.
                let place = Vec3::new(dart.x, 1.0, dart.y) * settings.dart_distance;
                self.beside = Some(view.head * place + view.origin);
            }
            Glance::Darting => {
                if arrived {
                    self.left = settings.time_beside(random);
                    let darts_again = self.darts <= 4 && random.number() & (self.darts - 1) == 1;
                    self.glance = if darts_again { Glance::Resting } else { Glance::Returning };
                    self.darts = if self.darts <= 4 { 2 * self.darts } else { 0 };
                }
            }
            Glance::Returning if self.left < seconds => {
                self.glance = Glance::OnTarget;
                self.darts = 0;
                self.left = Self::NOT_DECIDED;
            }
            Glance::Resting | Glance::Returning => self.left -= seconds,
        }
    }
}

impl EyeSettings {
    /// How far the texture moves for eyes that look `ahead`, a direction in the world.
    ///
    /// For an upright head, this is the part of the direction that points up and aside. For one that is tilted it is
    /// not quite, as the original takes directions of the head for some of the world.
    fn project(&self, ahead: Vec3, head: Mat3) -> Vec2 {
        let in_head = Vec3::new(head.x_axis.dot(ahead), head.y_axis.dot(ahead), head.z_axis.dot(ahead));
        let without = |axis: Vec3| in_head - axis * in_head.dot(axis);
        let [up, down, side] =
            [self.up_angle, self.down_angle, self.side_angle].map(|angle| (angle.to_radians()).sin());

        let aside = -without(head.z_axis).z;
        let aside = if aside >= side { side } else { aside };
        let aside = if -side > aside { -side } else { aside };
        let height = without(head.x_axis).x;
        let height = if height >= up { up } else { height };
        let height = if down > height { down } else { height };
        Vec2::new(aside, height) * self.projection
    }

    fn time_on_target(&self, random: &mut Random) -> f32 {
        one_of(32, self.least_time_on_target, self.greatest_time_on_target, random)
    }

    fn time_beside(&self, random: &mut Random) -> f32 {
        one_of(32, self.least_time_beside, self.greatest_time_beside, random)
    }

    /// Chooses a place near `from` to dart to. Eyes that already look far to one side go back towards the middle.
    ///
    /// To a side, they go at least a fifteenth of the way.
    fn dart(&self, from: Vec2, random: &mut Random) -> Vec2 {
        let aside = one_of(16, self.dart_aside * (1.0 / 15.0), self.dart_aside, random);
        let height = one_of(16, self.dart_down, self.dart_up, random);
        let x = if from.x.abs() > self.dart_aside {
            if from.x > 0.0 { from.x - aside } else { from.x + aside }
        } else if random.number() >= u32::MAX / 2 {
            from.x - aside
        } else {
            from.x + aside
        };
        let goes_back = if from.y < self.dart_down { height <= 0.0 } else { from.y > self.dart_up && height > 0.0 };
        let y = if goes_back { from.y - height } else { from.y + height };
        Vec2::new(x, y)
    }
}

/// One of `count` numbers that are evenly spread from `first` to `last`. `count` is a power of two.
fn one_of(count: u32, first: f32, last: f32, random: &mut Random) -> f32 {
    let step = (last - first) * (1.0 / (count - 1) as f32);
    let index = random.number() % count;
    // Adding up gives the same last digits as the original's list.
    iter::successors(Some(first), |value| Some(value + step)).take(index as usize + 1).last().unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somebody upright who looks north, at a target.
    fn view(target: Vec3) -> EyeView {
        let head = Mat3::from_cols(Vec3::Z, Vec3::Y, Vec3::NEG_X);
        EyeView { middle: Vec3::ZERO, origin: Vec3::ZERO, head, target: Some(target) }
    }

    #[test]
    fn eyes_go_to_the_target() {
        let (settings, mut random) = (EyeSettings::default(), Random::new(1));
        let mut eyes = Eyes::new(Vec2::ZERO);
        // The sine of the angle to the east is 0.6, and a quarter of it is how far the texture moves.
        let step = eyes.update(view(Vec3::new(3.0, 4.0, 0.0)), 0.05, &settings, &mut random).unwrap();
        assert!((eyes.offset().x - 0.1).abs() < 1e-6, "no farther than 2 in a second");
        assert!(step.blinks);
        let step = eyes.update(view(Vec3::new(3.0, 4.0, 0.0)), 0.05, &settings, &mut random).unwrap();
        assert!((eyes.offset().x - 0.15).abs() < 1e-6);
        assert!(!step.blinks);
    }

    #[test]
    fn eyes_dart_away_and_come_back() {
        let (settings, mut random) = (EyeSettings::default(), Random::new(1));
        let mut eyes = Eyes::new(Vec2::ZERO);
        let glances: Vec<_> = (0..200)
            .map(|_| {
                eyes.update(view(Vec3::Y * 100.0), 0.1, &settings, &mut random);
                eyes.glance
            })
            .collect();
        for glance in [Glance::OnTarget, Glance::Resting, Glance::Darting, Glance::Returning] {
            assert!(glances.contains(&glance), "{glance:?}");
        }
    }

    #[test]
    fn eyes_let_go_of_what_is_far_aside() {
        let (settings, mut random) = (EyeSettings::default(), Random::new(1));
        let mut eyes = Eyes::new(Vec2::ZERO);
        eyes.let_go_at_sides(true);
        eyes.update(view(Vec3::X), 1.0, &settings, &mut random);
        assert_eq!(eyes.offset(), Vec2::ZERO);
        eyes.let_go_at_sides(false);
        eyes.update(view(Vec3::X), 1.0, &settings, &mut random);
        // No farther than 45 degrees.
        assert!((eyes.offset().x - 0.25 * 0.5f32.sqrt()).abs() < 1e-6);
    }
}
