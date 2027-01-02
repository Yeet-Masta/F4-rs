//! The area of somebody who fights as they like: around them, and large enough for their target.

use std::f32::consts::PI;

use f4_core::{maths::Sphere, settings::settings};
use f4_world::time::Clock;

use super::Bounds;
use crate::combat::{formulas::stretch, group::Target, shapes::Solid, state::Place};

settings! {
    /// How large the usual area of a fighter is, and when it moves.
    pub struct StandardSettings {
        /// Seconds between two updates.
        interval: f32 = Game("fCombatAreaStandardUpdateTime", 0.5),
        /// It is never smaller than this.
        least_radius: f32 = Game("fCombatAreaStandardMinimumRadius", 4096.0),
        /// How far it reaches beyond the target.
        buffer: f32 = Game("fCombatAreaStandardBufferDistance", 512.0),
        /// How far it does if the target attacked not long ago.
        attacked_buffer: f32 = Game("fCombatAreaStandardAttackedBufferDistance", 2048.0),
        /// For so many seconds after an attack that is the case.
        attacked_time: f32 = Game("fCombatAreaStandardAttackedTime", 30.0),
        /// For so many seconds after an attack it follows the fighter.
        attacked_update_time: f32 = Game("fCombatAreaStandardAttackedUpdateTime", 1.0),
        /// How many times as large it is for somebody who flies.
        flying_mult: f32 = Game("fCombatAreaStandardFlyingRadiusMult", 2.0),
        /// It follows a fighter who is so near to a target that does not quite look at them.
        min_view_distance: f32 = Game("fCombatAreaStandardCheckViewConeDistanceMin", 1024.0),
        /// It follows a fighter who is so near to a target that looks right at them.
        max_view_distance: f32 = Game("fCombatAreaStandardCheckViewConeDistanceMax", 4096.0),
    }
}

/// How the usual area of a fighter changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Standard {
    /// How far the target was away when the area last followed the fighter.
    pub base_radius: f32,
}

/// What matters for the usual area of a fighter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandardFacts {
    /// Whether the fighter is so near the player that everything about them is worked out.
    pub is_near: bool,
    /// Whether the fighter flies, and does not sit somewhere or stand on the ground.
    pub is_flying: bool,
    /// Where the fighter is.
    pub fighter: Place,
    /// The target.
    pub target: Option<TargetFacts>,
}

/// What matters about the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetFacts {
    /// Where they are.
    pub place: Place,
    /// The angle in radians between where they look and where the fighter is.
    pub view_angle: f32,
    /// How much room both of them take up together between their middles.
    pub extents: f32,
}

impl Standard {
    /// Brings the area up to date, and says whether it changed.
    pub(super) fn update(
        &mut self,
        bounds: &mut Bounds,
        facts: &StandardFacts,
        known: Option<&Target>,
        was_active: bool,
        settings: &StandardSettings,
        clock: Clock,
    ) -> bool {
        let seconds_since_attack = known.map_or(f32::MAX, |known| known.attacked.at.elapsed(clock));
        let follows = seconds_since_attack < settings.attacked_update_time
            || !was_active
            || self.base_radius <= 0.0
            || facts.target.is_some_and(|target| settings.is_watched(&facts.fighter, &target));
        let mut center = bounds.place().position;
        if follows {
            center = facts.fighter.position;
            bounds.space = facts.fighter.space;
            if let Some(target) = facts.target.filter(|target| target.place.space == bounds.space) {
                if facts.is_flying {
                    center.z = target.place.position.z;
                }
                self.base_radius = (center - target.place.position).length();
            }
        }

        let was_attacked = seconds_since_attack < settings.attacked_time;
        let buffer = if was_attacked { settings.attacked_buffer } else { settings.buffer };
        let radius = (buffer + self.base_radius).max(settings.least_radius);
        let ball = Sphere { center, radius: radius * if facts.is_flying { settings.flying_mult } else { 1.0 } };
        let shape = Some(Solid::Ball(ball).into());
        let is_changed = bounds.shape != shape;
        if is_changed {
            bounds.shape = shape;
        }
        is_changed
    }
}

impl StandardSettings {
    /// Whether a target looks at a fighter who is not too far away for that.
    fn is_watched(&self, fighter: &Place, target: &TargetFacts) -> bool {
        const VIEW: f32 = 30.0 * (PI / 180.0);

        if target.view_angle >= VIEW {
            return false;
        }
        let distance = stretch(target.view_angle, [0.0, VIEW], [self.max_view_distance, self.min_view_distance]);
        let reach = target.extents + distance;
        fighter.distance_squared(&target.place).is_some_and(|distance| distance < reach * reach)
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Clock, Place, Standard, StandardFacts, StandardSettings, TargetFacts};
    use glam::Vec3;

    #[test]
    fn it_reaches_beyond_the_target() {
        let settings = StandardSettings::default();
        let at = |x: f32| Place { position: Vec3::X * x, space: None };
        let mut bounds = Bounds::around(at(0.0), settings.least_radius);
        let mut standard = Standard::default();
        let target = TargetFacts { place: at(6000.0), view_angle: 3.0, extents: 0.0 };
        let mut facts = StandardFacts { is_near: true, is_flying: false, fighter: at(0.0), target: Some(target) };
        let mut update = |facts: &StandardFacts| {
            let is_changed = standard.update(&mut bounds, facts, None, true, &settings, Clock::default());
            (is_changed, bounds)
        };
        assert_eq!(update(&facts), (true, Bounds::around(at(0.0), 6512.0)));
        // Nobody looks at the fighter, so it stays where it is.
        facts.fighter = at(1000.0);
        assert_eq!(update(&facts), (false, Bounds::around(at(0.0), 6512.0)));
        // The target does, from a distance at which that counts.
        facts.target = Some(TargetFacts { place: at(4000.0), view_angle: 0.0, extents: 0.0 });
        assert_eq!(update(&facts), (true, Bounds::around(at(1000.0), 4096.0)));
    }
}
