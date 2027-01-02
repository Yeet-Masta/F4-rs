//! Plans that somebody else decides: where to go and where to look in the world, without a path.

use f4_core::settings::settings;
use f4_forms::movement::Speeds;
use f4_navigation::walk::{
    Motion,
    angles::wrapped,
    speed::{SLOWEST, can_strafe},
};
use glam::Vec3;

settings! {
    /// When somebody goes backward.
    pub struct OrderSettings {
        /// From how many degrees between where they go and where they look somebody goes backward who cannot go sideways.
        backward_angle: f32 = Ini("fBackPedalAngle:Pathfinding", 160.0),
    }
}

/// Where somebody is told to go and to look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ordered {
    /// How they are to go in the world.
    pub motion: Motion,
    /// The heading in which they are to look, if it matters.
    pub heading: Option<f32>,
}

impl Ordered {
    /// Where they have to look, as angles. Without one, they look where they go.
    ///
    /// Who cannot go sideways looks elsewhere only if they can go backward and it is nearly behind them.
    pub fn facing(&self, speeds: &Speeds, settings: &OrderSettings) -> Option<Vec3> {
        let heading = self.heading?;
        let is_behind = || wrapped(heading - self.motion.direction.z).abs() >= settings.backward_angle.to_radians();
        let can_look_there = can_strafe(speeds) || can_go_backward(speeds) && is_behind();
        can_look_there.then_some(Vec3::Z * heading)
    }
}

fn can_go_backward(speeds: &Speeds) -> bool {
    /// The place of going backward in [`Speeds`].
    const BACKWARD: usize = 3;
    let [_, walking, running, _] = speeds[BACKWARD];
    walking >= SLOWEST || running >= SLOWEST
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;

    #[test]
    fn who_cannot_go_sideways_looks_ahead_or_back() {
        let (none, can) = ([0.0; 4], [0.0, 80.0, 300.0, 0.0]);
        let person = [can, can, can, can, none, none, none];
        let backward = [none, none, can, can, none, none, none];
        let ahead = [none, none, can, none, none, none, none];
        let looks = |heading, speeds| {
            let ordered = Ordered { heading: Some(heading), ..Ordered::default() };
            ordered.facing(&speeds, &OrderSettings::default()).is_some()
        };
        assert_eq!([person, backward, ahead].map(|speeds| looks(1.0, speeds)), [true, false, false]);
        assert_eq!([person, backward, ahead].map(|speeds| looks(PI, speeds)), [true, true, false]);
        assert_eq!(Ordered::default().facing(&person, &OrderSettings::default()), None);
    }
}
