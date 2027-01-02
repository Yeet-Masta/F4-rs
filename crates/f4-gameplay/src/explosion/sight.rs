//! Whom walls protect from an explosion.

use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Explosion, Moment};

impl Explosion {
    /// Whether nothing is between it and somebody or something, seen from a little away from the surface that it is at.
    pub(super) fn is_in_sight(&self, who: ReferenceKey, moment: &Moment<'_>) -> bool {
        /// A surface that points down as much as this is a ceiling.
        const CEILING: f32 = -0.98;

        let Some(middle) = moment.surroundings.middle(who) else { return false };
        let rules = &moment.rules.explosions;
        let [_, normal] = self.surface;
        let start = normal * rules.sight_distance + self.place;
        let Some((part, first)) = moment.surroundings.first_on_way(self, [start, middle], who) else { return true };
        let is_far_enough = normal.z >= CEILING || ((middle - start) * part).length() >= rules.sight_tolerance;
        !is_far_enough || first == Some(who)
    }
}
