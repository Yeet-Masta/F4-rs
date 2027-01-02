//! How fast time goes by for whom.
//!
//! The whole world has one factor. The player, and sometimes somebody else, get one of their own on top of it, so that
//! they are faster or slower than everything around them.

use f4_core::settings::settings;
use f4_forms::camera::CameraShot;

settings! {
    /// The player's time, and what hurts them meanwhile.
    pub struct TimeSettings {
        /// Reloading is at least so fast, compared with time without V.A.T.S.
        least_for_reloading: f32 = Ini("fVATSReloadMinTimeMult:VATS", 0.66),
        /// Factor for damage to the player while the shots are shown.
        damage: f32 = Game("fVATSPlayerDamageMult", 0.1),
        /// The same while they choose.
        damage_in_menu: f32 = Game("fVATSPlayerMenuDamageMult", 1.0),
    }
}

/// The world's time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldTime {
    /// Its factor in this frame.
    pub factor: f32,
    /// The factor that it will have next.
    pub next: f32,
}

/// Time that magic slows down, for the world and for the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlowTime {
    /// The factor for the world. 0 if nothing slows it down.
    pub world: f32,
    /// The factor for the player.
    pub player: f32,
}

impl SlowTime {
    /// Begins or ends this. Gives the factor that the world gets, if that changes.
    pub fn set(&mut self, world: f32, player: f32) -> Option<f32> {
        let was_slow = self.world > 0.0;
        *self = Self { world, player };
        if world > 0.0 { Some(world) } else { was_slow.then_some(1.0) }
    }
}

impl From<f4_save::player::SlowTime> for SlowTime {
    fn from(saved: f4_save::player::SlowTime) -> Self {
        Self { world: saved.world, player: saved.player }
    }
}

impl From<SlowTime> for f4_save::player::SlowTime {
    fn from(SlowTime { world, player }: SlowTime) -> Self {
        Self { world, player }
    }
}

/// What is on the screen, as far as time goes by it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown<'a> {
    /// The shot of the camera that is shown now, if it has begun.
    pub shot: Option<&'a CameraShot>,
    /// Whether the player reloads as a command of V.A.T.S.
    pub reloads: bool,
}

/// The player's factor, on top of the world's.
pub fn of_player(settings: &TimeSettings, shown: Shown<'_>, slow: SlowTime, world: WorldTime) -> f32 {
    let mut factor = of_shot(shown.shot.map(|shot| shot.time_factors[0]));
    if slow.world > 0.0 {
        factor *= slow.player / slow.world;
    }
    if world.factor <= 0.0 {
        return 0.0;
    }
    factor *= world.next / world.factor;
    if factor > 0.0 && shown.reloads {
        let whole = (world.factor * factor).max(settings.least_for_reloading);
        factor = whole / world.factor;
    }
    factor
}

/// The factor for anybody else, on top of the world's. `with_player` is the player's own for somebody who plays an
/// animation together with them.
pub fn of_others(shown: Shown<'_>, with_player: Option<f32>, world: WorldTime) -> f32 {
    if let Some(factor) = with_player {
        return factor;
    }
    let factor = of_shot(shown.shot.map(|shot| shot.time_factors[1]));
    if world.factor > 0.0 { factor * (world.next / world.factor) } else { 0.0 }
}

fn of_shot(factor: Option<f32>) -> f32 {
    factor.filter(|&factor| factor > 0.0).unwrap_or(1.0)
}

impl TimeSettings {
    /// Factor for damage to the player.
    pub fn damage_factor(&self, shows_shots: bool, is_menu_open: bool) -> f32 {
        if shows_shots {
            self.damage
        } else if is_menu_open {
            self.damage_in_menu
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::camera::CameraShot;

    use super::{Shown, SlowTime, TimeSettings, WorldTime, of_others, of_player};

    const STEADY: WorldTime = WorldTime { factor: 0.25, next: 0.25 };

    #[test]
    fn a_shot_has_factors_for_the_player_and_others() {
        let shot = CameraShot { time_factors: [0.5, 0.2, 0.1], ..CameraShot::default() };
        let shown = Shown { shot: Some(&shot), reloads: false };
        assert_eq!(of_player(&TimeSettings::default(), shown, SlowTime::default(), STEADY), 0.5);
        assert_eq!(of_others(shown, None, STEADY), 0.2);
        assert_eq!(of_others(shown, Some(0.5), STEADY), 0.5);
    }

    #[test]
    fn nobody_waits_long_for_reloading() {
        let shown = Shown { shot: None, reloads: true };
        assert_eq!(of_player(&TimeSettings::default(), shown, SlowTime::default(), STEADY), 0.66 / 0.25);
    }

    #[test]
    fn magic_slows_the_world_and_gives_it_back() {
        let mut slow = SlowTime::default();
        assert_eq!(slow.set(0.0, 1.0), None);
        assert_eq!(slow.set(0.25, 0.5), Some(0.25));
        assert_eq!(of_player(&TimeSettings::default(), Shown::default(), slow, STEADY), 2.0);
        assert_eq!(slow.set(0.0, 1.0), Some(1.0));
    }
}
