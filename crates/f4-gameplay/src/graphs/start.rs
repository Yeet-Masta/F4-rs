//! What a graph knows about somebody from the start.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_animation::graph::Graph;

use super::{Moving, parts::View};

/// What somebody is like, as far as their graph has to know it when it begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    /// Whether they are the player.
    pub is_player: bool,
    /// Whether they move as a woman.
    pub is_female: bool,
    /// How thin, muscular and heavy they are. Together that is 1.
    pub weight: [f32; 3],
    /// Whether they cannot stand up any more because of their legs.
    pub is_crippled: bool,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether they aim along their weapon.
    pub is_sighted: bool,
    /// Whether the feet of people are put on the ground: `bHumanoidFootIKEnable:Animation`.
    pub puts_feet_down: bool,
}

impl Build {
    /// How somebody stands because of how they are built, from 0 to 1.
    ///
    /// The three weights are corners of a triangle with sides of 1, and somebody is a place in it.
    #[must_use]
    pub fn stance(&self) -> f32 {
        let [thin, muscular, heavy] = self.weight;
        let height = 3.0 / (3.0_f32.sqrt() * 2.0);
        let across = 0.5 * muscular + heavy;
        let up = height * thin + height * heavy;
        let stance = if across > 0.5 { across * 1.5 - up * 0.25 - 0.25 } else { across - up * 0.25 };
        stance.clamp(0.0, 1.0)
    }

    /// Tells a graph that begins about somebody. What perks change comes after it.
    pub fn tell(&self, graph: &mut Graph, view: View, moving: &Moving) {
        /// Who is slower stands.
        const SLOWEST: f32 = 5.0;
        const SLOWEST_TURN: f32 = 1.0_f32.to_radians();

        graph.set_real("fScale", moving.scale);
        graph.set_real("fBodyMorphOffset", self.stance());
        graph.set_real("FemaleOffset", if self.is_female { 1.0 } else { 0.0 });
        let goes = moving.speed >= SLOWEST;
        let direction = if goes { within_half_turn(moving.direction) } else { 0.0 };
        let turn = moving.degrees_turned();
        let turns = turn.abs().to_radians() >= SLOWEST_TURN;
        let turn_state = match (turns, turn > 0.0) {
            (false, _) => 1,
            (true, true) => 2,
            (true, false) => 0,
        };
        let whole = [
            ("IsPlayer", self.is_player.into()),
            ("IsNPC", (!self.is_player).into()),
            ("iIsPlayer", self.is_player.into()),
            ("IsFirstPerson", (self.is_player && view == View::Own).into()),
            ("bHumanoidFootIKEnable", self.puts_feet_down.into()),
            ("bActorMobilityNotFullyCrippled", (!self.is_crippled).into()),
            ("bIsFemale", self.is_female.into()),
            ("iSyncIdleLocomotion", goes.into()),
            ("iSyncTurnState", turn_state),
            ("iSyncForwardState", (direction.abs() > FRAC_PI_2).into()),
            ("iSyncStrafeState", (goes && direction <= 0.0).into()),
            ("iSyncSightedState", self.is_sighted.into()),
            ("iSyncWeaponDrawState", 1),
            ("iIsInSneak", self.is_sneaking.into()),
            ("bAnimationDriven", 0),
            ("bAllowRotation", 0),
            ("iSyncJumpState", 0),
        ];
        for (variable, value) in whole {
            graph.set_integer(variable, value);
        }
    }
}

/// An angle between half a turn to the left and half a turn to the right.
fn within_half_turn(angle: f32) -> f32 {
    if angle > PI {
        (angle + PI) % TAU - PI
    } else if angle < -PI {
        (angle + PI) % TAU + PI
    } else {
        angle
    }
}

#[cfg(test)]
mod tests {
    use super::{Build, within_half_turn};

    #[test]
    fn thin_people_stand_differently_than_heavy_ones() {
        let build = |weight| Build {
            is_player: false,
            is_female: false,
            weight,
            is_crippled: false,
            is_sneaking: false,
            is_sighted: false,
            puts_feet_down: true,
        };
        // The height of the triangle is 0.866, a quarter of which is 0.2165.
        assert_eq!(build([1.0, 0.0, 0.0]).stance(), 0.0);
        assert_eq!(build([0.0, 1.0, 0.0]).stance(), 0.5);
        assert_eq!(build([0.0, 0.0, 1.0]).stance(), 1.0);
    }

    #[test]
    fn angles_come_back_within_half_a_turn() {
        use std::f32::consts::TAU;

        for (angle, expected) in [(4.0, 4.0 - TAU), (-4.0, TAU - 4.0), (1.0, 1.0)] {
            assert!((within_half_turn(angle) - expected).abs() < 1e-5, "{angle}");
        }
    }
}
