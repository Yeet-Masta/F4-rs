//! Bows. The game has none, but mods add some.

use super::{between, limit};
use crate::settings::settings;

settings! {
    /// How drawing a bow makes its arrows strong and fast.
    pub struct Bow {
        /// Seconds that the bow has to be drawn before the power of the shot starts to grow.
        min_draw_time: f32 = Game("fArrowBowMinTime", 0.8),
        /// Seconds until the shot has full power, for a weapon of speed 1.
        full_draw_time: f32 = Game("fBowDrawTime", 1.6667),
        /// Power of a shot that was hardly drawn. Full power is 1.
        min_power: f32 = Game("fArrowMinPower", 0.35),
        /// Speed of an arrow shot with the least power, as part of its full speed.
        min_speed: f32 = Game("fArrowMinVelocity", 0.2),
        /// Weapon speed at and below which the arrow has its full speed.
        slow_bow: f32 = Game("fArrowBowSlowMult", 0.5),
        /// Weapon speed at and above which the arrow is slowest.
        fast_bow: f32 = Game("fArrowBowFastMult", 1.0),
        /// Speed of an arrow from the fastest bows, as part of its full speed.
        fast_bow_arrow_speed: f32 = Game("fArrowMinBowVelocity", 0.7),
    }
}

impl Bow {
    /// Power of a shot after `drawn_for` seconds, from the least power to 1.
    pub fn power(&self, drawn_for: f32, weapon_speed: f32) -> f32 {
        let effective = drawn_for - self.min_draw_time;
        if effective > 0.0 {
            let weapon_speed = if weapon_speed > 0.0 { weapon_speed } else { 1.0 };
            let needed = (self.full_draw_time - self.min_draw_time) / weapon_speed;
            if needed <= effective { 1.0 } else { between(self.min_power, 1.0, effective / needed) }
        } else {
            self.min_power
        }
    }

    /// Speed of an arrow shot with `power`, as part of its full speed.
    pub fn speed_from_power(&self, power: f32) -> f32 {
        between(self.min_speed, 1.0, (power - self.min_power) / (1.0 - self.min_power))
    }

    /// Speed of an arrow from a bow of `weapon_speed`, as part of its full speed: faster bows shoot
    /// slower arrows.
    pub fn speed_from_bow(&self, weapon_speed: f32) -> f32 {
        let loss = (1.0 - self.fast_bow_arrow_speed) / (self.fast_bow - self.slow_bow);
        1.0 + (self.slow_bow - limit(weapon_speed, self.slow_bow, self.fast_bow)) * loss
    }
}

#[cfg(test)]
mod tests {
    use super::Bow;

    #[test]
    fn power_grows_while_drawing() {
        let bow = Bow::default();
        assert_eq!(bow.power(0.0, 1.0), bow.min_power);
        assert_eq!(bow.power(bow.full_draw_time, 1.0), 1.0);
        assert!(bow.power(1.0, 1.0) < bow.power(1.0, 1.2));
        assert_eq!(bow.speed_from_power(1.0), 1.0);
    }
}
