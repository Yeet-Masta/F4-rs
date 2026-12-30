//! Explosions, which have full power within an inner radius and none beyond an outer one.

use crate::settings::settings;

/// The distances from an explosion between which its power falls off.
#[derive(Clone, Copy, Debug)]
pub struct Falloff {
    /// Everything this close gets the full power.
    pub inner_radius: f32,
    /// Everything further away gets nothing.
    pub outer_radius: f32,
}

impl Falloff {
    /// Power at `distance`, from 1 to 0. It falls slowly at first and faster further out.
    pub fn power(&self, distance: f32) -> f32 {
        if self.inner_radius >= distance {
            1.0
        } else if self.outer_radius >= distance {
            let part = (distance - self.inner_radius) / (self.outer_radius - self.inner_radius);
            1.0 - part * part
        } else {
            0.0
        }
    }

    /// The distance at which an explosion has `power`, or 0 if it never has that much.
    pub fn distance_of_power(&self, power: f32) -> f32 {
        let lost = 1.0 - power;
        if lost >= 0.0 { lost.sqrt() * (self.outer_radius - self.inner_radius) + self.inner_radius } else { 0.0 }
    }

    /// The distance at which an explosion of `full_damage` does `damage`, or 0 if it never does that
    /// much.
    pub fn distance_of_damage(&self, full_damage: f32, damage: f32) -> f32 {
        let power = damage / full_damage;
        if power <= 1.0 { self.distance_of_power(power) } else { 0.0 }
    }
}

settings! {
    /// When a thrown grenade explodes.
    pub struct GrenadeFuse {
        /// Shortest time in seconds.
        min_time: f32 = Game("fCombatGrenadeBounceTimeMin", 0.5),
        /// Longest time in seconds.
        max_time: f32 = Game("fCombatGrenadeBounceTimeMax", 5.0),
    }
}

impl GrenadeFuse {
    /// Seconds that are left at most once a grenade that somebody threw hits something: always the
    /// middle between the two settings.
    pub fn time_after_impact(&self) -> f32 {
        super::between(self.min_time, self.max_time, 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::Falloff;

    #[test]
    fn power_falls_with_distance() {
        let falloff = Falloff { inner_radius: 100.0, outer_radius: 300.0 };
        assert_eq!(
            [50.0, 100.0, 200.0, 300.0, 301.0].map(|distance| falloff.power(distance)),
            [1.0, 1.0, 0.75, 0.0, 0.0]
        );
        assert_eq!(falloff.distance_of_power(0.75), 200.0);
        assert_eq!(falloff.distance_of_damage(80.0, 60.0), 200.0);
        assert_eq!(falloff.distance_of_damage(80.0, 90.0), 0.0);
    }
}
