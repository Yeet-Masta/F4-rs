//! What somebody can shoot at instead of their target: a thing beside it that explodes, or one that draws others near.

use f4_core::{formulas::explosions::Falloff, settings::settings};

/// A distance at least and one at most, in which somebody can hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// The least one.
    pub nearest: f32,
    /// The greatest one.
    pub farthest: f32,
}

impl Reach {
    fn includes(&self, distance_squared: f32) -> bool {
        distance_squared >= self.nearest * self.nearest && distance_squared <= self.farthest * self.farthest
    }
}

/// Somebody who shoots, and whom they want to hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shooter {
    /// How far they can shoot.
    pub reach: Reach,
    /// How much damage they do in each second to something without armor.
    pub damage: f32,
    /// How much they do to their target.
    pub damage_to_target: f32,
    /// How many are in their group, if they fight.
    pub group_size: Option<usize>,
    /// Whether anything can draw the attention of somebody like them.
    pub is_attractive: bool,
}

/// An explosion, as far as it counts here.
#[derive(Clone, Copy, Debug)]
pub struct Blast {
    /// How far it reaches.
    pub falloff: Falloff,
    /// How much damage it does in the middle.
    pub damage: f32,
    /// After how many seconds of shooting it happens.
    pub seconds: f32,
}

/// A thing that somebody could shoot at.
pub trait Alternative {
    /// Whether it is a person or creature, which never count.
    fn is_actor(&self) -> bool;
    /// Whether it is there and whole.
    fn is_there(&self) -> bool;
    /// The square of its distance from the shooter.
    fn distance_squared(&self) -> f32;
    /// The square of its distance from the target.
    fn distance_squared_to_target(&self) -> f32;
    /// The square of the distance between the target and the nearest part of it.
    fn gap_squared_to_target(&self) -> f32;
    /// Whether the editor says that people can shoot at it on purpose.
    fn is_marked(&self) -> bool;
    /// Whether the shooter can aim at it if they turn by less than half of an angle in radians.
    fn can_be_aimed_at(&self, angle: f32) -> bool;
    /// The explosions that it makes if it takes so much damage in each second for so long, and only if they are large.
    fn blasts(&self, damage: f32, seconds: f32) -> Vec<Blast>;
    /// The part of an amount of damage that gets through the armor of the target.
    fn part_let_through(&self, damage: f32) -> f32;
    /// Whether anything about it can draw attention.
    fn is_attractive(&self) -> bool;
    /// Whether what draws the attention of the shooter to it is a reason to shoot at it, such as traps and turrets have,
    /// and it belongs to the target.
    fn is_provocation(&self) -> bool;
}

settings! {
    /// When other things are better than the target.
    pub struct AlternativeSettings {
        /// How near to the target the thing has to be.
        distance: f32 = Game("fCombatAlternateTargetSearchDistance", 512.0),
        /// How near its surface has to be.
        gap: f32 = Game("fCombatAlternateTargetSearchBoundDistance", 256.0),
        /// The factor for what the shots would do to the target in the same time.
        target_factor: f32 = Game("fCombatAlternateTargetDPSMult", 1.0),
        /// It has to explode after so many seconds.
        seconds: f32 = Game("fCombatAlternateTargetAttackTime", 3.0),
        /// How near things are that draw attention.
        attraction_distance: f32 = Game("fCombatAlternateTargetAttractionMaximumRange", 2048.0),
        /// The smallest group that has time for those.
        least_group: i32 = Game("iCombatAlternateTargetAttractionMinGroupCount", 4),
    }
}

impl AlternativeSettings {
    /// How much better something is than the target. Only more than 0 is better, and nothing means that it is not worth
    /// a thought.
    ///
    /// For something that explodes, this is the damage in each second that the target gets in addition. For something that
    /// draws attention, it is between 0 and 1.
    pub fn score(&self, shooter: &Shooter, thing: &impl Alternative) -> Option<f32> {
        if thing.is_actor() || !thing.is_there() {
            return None;
        }
        let gain = self.gain_by_explosions(shooter, thing);
        gain.filter(|gain| *gain > 0.0).or_else(|| self.attraction(shooter, thing)).or(gain)
    }

    /// The best of several things, if one of them is better than the target.
    pub fn best<'a, T: Alternative>(
        &self,
        shooter: &Shooter,
        things: impl IntoIterator<Item = &'a T>,
    ) -> Option<&'a T> {
        let mut best = (0.0, None);
        for thing in things {
            if let Some(score) = self.score(shooter, thing).filter(|score| *score > best.0) {
                best = (score, Some(thing));
            }
        }
        best.1
    }

    /// How much damage its explosions do to the target in each second, but for that of the shots at the target.
    fn gain_by_explosions(&self, shooter: &Shooter, thing: &impl Alternative) -> Option<f32> {
        let square = |number: f32| number * number;
        let distance_squared = thing.distance_squared_to_target();
        let is_useful = shooter.reach.includes(thing.distance_squared())
            && thing.is_marked()
            && distance_squared < square(self.distance)
            && thing.can_be_aimed_at(std::f32::consts::FRAC_PI_4)
            && thing.gap_squared_to_target() < square(self.gap);
        if !is_useful {
            return None;
        }
        let distance = distance_squared.sqrt();
        let mut done = 0.0;
        let gains = thing.blasts(shooter.damage, self.seconds).into_iter().map(|Blast { falloff, damage, seconds }| {
            let damage = falloff.power(distance) * damage;
            done += if damage > 0.0 { thing.part_let_through(damage) * damage } else { 0.0 };
            done / seconds - self.target_factor * shooter.damage_to_target
        });
        gains.reduce(f32::max)
    }

    /// How near something is that draws attention, as a part.
    fn attraction(&self, shooter: &Shooter, thing: &impl Alternative) -> Option<f32> {
        let farthest = self.attraction_distance * self.attraction_distance;
        let distance_squared = thing.distance_squared();
        let is_group_large = shooter
            .group_size
            .is_some_and(|size| u32::try_from(size).unwrap_or(u32::MAX) >= self.least_group.cast_unsigned());
        let counts = shooter.is_attractive
            && thing.is_attractive()
            && distance_squared < farthest
            && is_group_large
            && shooter.reach.includes(distance_squared)
            && thing.can_be_aimed_at(std::f32::consts::FRAC_PI_4)
            && thing.is_provocation();
        counts.then_some(1.0 - distance_squared / farthest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thing that explodes after a second, 100 units from the target.
    struct Barrel {
        damage: f32,
        attracts: bool,
    }

    impl Alternative for Barrel {
        fn is_actor(&self) -> bool {
            false
        }
        fn is_there(&self) -> bool {
            true
        }
        fn distance_squared(&self) -> f32 {
            1024.0 * 1024.0
        }
        fn distance_squared_to_target(&self) -> f32 {
            100.0 * 100.0
        }
        fn gap_squared_to_target(&self) -> f32 {
            50.0 * 50.0
        }
        fn is_marked(&self) -> bool {
            true
        }
        fn can_be_aimed_at(&self, _: f32) -> bool {
            true
        }
        fn blasts(&self, _: f32, _: f32) -> Vec<Blast> {
            let falloff = Falloff { inner_radius: 100.0, outer_radius: 200.0 };
            vec![Blast { falloff, damage: self.damage, seconds: 1.0 }]
        }
        fn part_let_through(&self, _: f32) -> f32 {
            0.5
        }
        fn is_attractive(&self) -> bool {
            self.attracts
        }
        fn is_provocation(&self) -> bool {
            true
        }
    }

    #[test]
    fn barrels_that_hurt_more_are_better() {
        let shooter = Shooter {
            reach: Reach { nearest: 0.0, farthest: 2000.0 },
            damage: 50.0,
            damage_to_target: 30.0,
            group_size: Some(4),
            is_attractive: true,
        };
        let score = |damage, attracts| AlternativeSettings::default().score(&shooter, &Barrel { damage, attracts });
        assert_eq!(score(100.0, false), Some(20.0));
        assert_eq!(score(40.0, false), Some(-10.0));
        // Half-way to the greatest distance.
        assert_eq!(score(40.0, true), Some(0.75));
        let barrels = [40.0, 80.0, 70.0].map(|damage| Barrel { damage, attracts: false });
        let best = AlternativeSettings::default().best(&shooter, &barrels);
        assert_eq!(best.map(|barrel| barrel.damage), Some(80.0));
    }
}
