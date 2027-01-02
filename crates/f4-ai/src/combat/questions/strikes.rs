//! Whom a blow hits.

use f4_core::{maths, settings::settings};
use f4_forms::person::Attack;
use glam::Vec3;

use super::reach::is_in_range;

/// Somebody who strikes, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Striker<'a> {
    /// Where their eyes are while they stand as they do.
    pub eyes: Vec3,
    /// Their compass heading.
    pub heading: f32,
    /// How far the game turns the player to somebody near what they aim at, if it helps them to aim. Nobody gets help on
    /// a mount.
    pub aim_help: f32,
    /// Their attack, if it is a particular one.
    pub attack: Option<&'a Attack>,
}

/// Somebody who could be hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opponent<K> {
    /// Who it is.
    pub who: K,
    /// Where they stand.
    pub place: Vec3,
    /// The square of the distance for a blow, as [`HeightSettings::melee_distance_squared`] gives it.
    ///
    /// [`HeightSettings::melee_distance_squared`]: super::distances::HeightSettings::melee_distance_squared
    pub distance_squared: f32,
    /// The size of both bodies.
    pub extents: f32,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are an enemy of who strikes.
    pub is_hostile: bool,
}

settings! {
    /// Whom a blow hits.
    pub struct StrikeSettings {
        /// The angle to both sides in which a blow without an attack hits, in degrees.
        angle: f32 = Game("fCombatHitConeAngle", 35.0),
        /// Factor for the angle if the target is dead.
        dead_factor: f32 = Game("fCombatDeadActorHitConeMult", 2.0),
        /// Somebody dead counts as so many degrees farther away from the middle.
        dead_penalty: f32 = Game("fCombatMeleeStrikeAngleDeadPenalty", 30.0),
        /// And so does somebody who is no enemy.
        friend_penalty: f32 = Game("fCombatMeleeStrikeAngleNonHostilePenalty", 15.0),
        /// Factor for the reach of somebody on a mount.
        mounted_factor: f32 = Ini("fMountedAttackRangeMultiplier:Combat", 1.1),
        /// Factor for the angle when somebody expects a blow.
        expected_angle_factor: f32 = Game("fCombatAnticipateAttackStrikeAngleMult", 1.25),
        /// Factor for the reach then.
        expected_reach_factor: f32 = Game("fCombatAnticipateAttackReachMult", 1.5),
        /// How many seconds ahead they look.
        expected_time: f32 = Game("fCombatAnticipateTime", 0.5),
    }
}

/// The flag of an attack in which the body turns with the blow.
const ROTATES: u32 = 1 << 4;

impl Striker<'_> {
    /// How many degrees a place is away from the middle of the blow. While somebody `is_striking`, an attack in which
    /// the body turns has its middle straight ahead.
    pub fn offset(&self, place: Vec3, is_striking: bool) -> f32 {
        const HALF: f32 = 180.0;
        const FULL: f32 = 360.0;

        let side = self
            .attack
            .filter(|attack| !(is_striking && attack.flags & ROTATES != 0))
            .map_or(0.0, |attack| attack.attack_angle.to_radians());
        let middle = self.aim_help + side + self.heading;
        let to = maths::raw_heading(place - self.eyes).unwrap_or(middle);
        let offset = (middle - to).abs().to_degrees();
        if offset > HALF { (offset - FULL).abs() } else { offset }
    }
}

impl StrikeSettings {
    /// Whether a blow hits somebody who is so many degrees away from its middle. `factor` makes the angle wider.
    pub fn hits(&self, striker: &Striker<'_>, offset: f32, factor: f32, is_dead: bool) -> bool {
        let angle = striker.attack.map_or(self.angle, |attack| attack.strike_angle) * factor;
        offset <= angle || is_dead && offset <= self.dead_factor * angle
    }

    /// How far somebody reaches with a weapon, if they may be on a mount.
    pub fn reach(&self, reach: f32, is_mounted: bool) -> f32 {
        if is_mounted { reach * self.mounted_factor } else { reach }
    }

    /// Whom somebody hits who reaches so far.
    ///
    /// Who has a `target` hits that or nobody. Otherwise it is the one nearest to the middle of the blow among those who
    /// are near, of whom the last counts if two are equal. Their own mount is none of them, and the dead count for the
    /// player only. `player` is asked last, if somebody else strikes.
    pub fn facing<K: Copy>(
        &self,
        striker: &Striker<'_>,
        reach: f32,
        target: Option<Opponent<K>>,
        near: impl IntoIterator<Item = Opponent<K>>,
        player: Option<Opponent<K>>,
    ) -> Option<K> {
        let offset_if_hit = |opponent: &Opponent<K>| {
            let offset = striker.offset(opponent.place, true);
            let is_near = !is_out_of_range(opponent.distance_squared, reach, opponent.extents);
            (is_near && self.hits(striker, offset, 1.0, opponent.is_dead)).then_some(offset)
        };
        if let Some(target) = target {
            return offset_if_hit(&target).map(|_| target.who);
        }
        let mut best = (None, f32::MAX);
        for opponent in near {
            let Some(offset) = offset_if_hit(&opponent) else { continue };
            let penalty = if opponent.is_dead {
                self.dead_penalty
            } else if opponent.is_hostile {
                0.0
            } else {
                self.friend_penalty
            };
            if offset + penalty <= best.1 {
                best = (Some(opponent.who), offset + penalty);
            }
        }
        // The player counts as an enemy in any case.
        if let Some(player) = player
            && offset_if_hit(&player).is_some_and(|offset| offset <= best.1)
        {
            return Some(player.who);
        }
        best.0
    }

    /// Whether somebody who begins to strike will hit: now, or soon if both go on as they do.
    ///
    /// `distances_squared` are those now and after [`expected_time`](Self::expected_time).
    pub fn will_hit(
        &self,
        striker: &Striker<'_>,
        target: Vec3,
        is_dead: bool,
        reach: f32,
        extents: f32,
        distances_squared: [f32; 2],
    ) -> bool {
        let offset = striker.offset(target, false);
        self.hits(striker, offset, self.expected_angle_factor, is_dead)
            && distances_squared
                .iter()
                .any(|&distance| is_in_range(distance, reach * self.expected_reach_factor, extents))
    }

    /// How many seconds people look ahead who expect a blow.
    pub fn expected_time(&self) -> f32 {
        self.expected_time
    }
}

fn is_out_of_range(distance_squared: f32, reach: f32, extents: f32) -> bool {
    let range = reach + extents;
    distance_squared > range * range
}

#[cfg(test)]
mod tests {
    use f4_forms::person::Attack;
    use glam::Vec3;

    use super::{Opponent, ROTATES, StrikeSettings, Striker};

    const STRIKER: Striker<'static> = Striker { eyes: Vec3::ZERO, heading: 0.0, aim_help: 0.0, attack: None };

    fn opponent(who: u32, degrees: f32) -> Opponent<u32> {
        let angle = degrees.to_radians();
        let place = Vec3::new(angle.sin(), angle.cos(), 0.0) * 100.0;
        Opponent { who, place, distance_squared: 10_000.0, extents: 60.0, is_dead: false, is_hostile: true }
    }

    #[test]
    fn a_blow_to_the_side() {
        let attack = Attack { attack_angle: 90.0, strike_angle: 20.0, flags: ROTATES, ..Attack::default() };
        let striker = Striker { attack: Some(&attack), ..STRIKER };
        let place = opponent(0, 75.0).place;
        assert!((striker.offset(place, false) - 15.0).abs() < 1e-3);
        assert!((striker.offset(place, true) - 75.0).abs() < 1e-3);
        let settings = StrikeSettings::default();
        assert!(settings.hits(&striker, 15.0, 1.0, false) && !settings.hits(&striker, 15.0, 0.5, false));
        assert!(settings.hits(&striker, 15.0, 0.5, true));
    }

    #[test]
    fn enemies_in_front_are_hit_first() {
        let settings = StrikeSettings::default();
        let facing = |target, near: &[Opponent<u32>], player| {
            settings.facing(&STRIKER, 50.0, target, near.iter().copied(), player)
        };
        let friend = Opponent { is_hostile: false, ..opponent(1, 5.0) };
        let body = Opponent { is_dead: true, ..opponent(2, 1.0) };
        let near = [friend, body, opponent(3, 15.0), opponent(4, 90.0)];
        assert_eq!(facing(None, &near, None), Some(3));
        assert_eq!(facing(None, &near, Some(opponent(9, 10.0))), Some(9));
        assert_eq!(facing(Some(opponent(4, 90.0)), &near, None), None);
        let far = Opponent { distance_squared: 12_101.0, ..opponent(3, 0.0) };
        assert_eq!(facing(None, &[far], None), None);
    }

    #[test]
    fn a_blow_that_will_hit() {
        let hits = |degrees, distances: [f32; 2]| {
            let place = opponent(0, degrees).place;
            let squared = distances.map(|distance| distance * distance);
            StrikeSettings::default().will_hit(&STRIKER, place, false, 100.0, 50.0, squared)
        };
        assert!(hits(40.0, [190.0, 500.0]) && hits(40.0, [500.0, 190.0]));
        assert!(!hits(40.0, [201.0, 201.0]) && !hits(50.0, [10.0, 10.0]));
    }
}
