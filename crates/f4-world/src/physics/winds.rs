//! The winds that blow at cloth.

use f4_core::{random::Random, settings::settings};
use f4_physics::cloth::Wind;
use glam::Vec2;

use crate::weather::Gusts;

settings! {
    /// How cloth feels the wind of the weather.
    pub struct PhysicsWindSettings {
        /// How fast the strongest wind is, in units of the game in a second.
        speed: f32 = Ini("fHavokWindMultiplier:HAVOK", 1500.0),
        /// How many seconds lie between the first of the winds and the last one.
        spread: f32 = Ini("fMaxWindActionTimingDifference:HAVOK", 0.8),
    }
}

/// Some winds that blow alike, but each a little later than the one before. Each cloth gets one of them, so that flags beside
/// each other do not move together.
#[derive(Clone, Debug, PartialEq)]
pub struct Winds {
    all: [Wind; Self::COUNT],
    /// Whether they blow. In rooms they do not.
    is_blowing: bool,
}

impl Winds {
    /// How many there are.
    pub const COUNT: usize = 10;

    /// Winds before anybody has looked at the weather.
    pub fn new(settings: &PhysicsWindSettings) -> Self {
        let apart = settings.spread / Self::COUNT as f32;
        let all = std::array::from_fn(|place| Wind { time: place as f32 * apart, ..Wind::default() });
        Self { all, is_blowing: true }
    }

    /// Chooses one for a new cloth.
    pub fn choose(dice: &mut Random) -> usize {
        dice.below(Self::COUNT as u32) as usize
    }

    /// One of them, if it blows.
    pub fn get(&self, place: usize) -> Option<&Wind> {
        self.all.get(place).filter(|_| self.is_blowing)
    }

    /// Lets them blow as the weather says, or not at all in a room.
    pub fn follow(&mut self, weather: Option<(Vec2, Gusts)>, settings: &PhysicsWindSettings) {
        self.is_blowing = weather.is_some();
        let Some((direction, gusts)) = weather else { return };
        for wind in &mut self.all {
            wind.direction = direction.extend(0.0);
            wind.speeds = [gusts.weakest, gusts.strongest].map(|speed| settings.speed * speed);
            wind.frequency = gusts.frequency;
        }
    }

    /// Lets time pass for them, in the seconds of the frame and not of its steps.
    pub fn go_on(&mut self, seconds: f32) {
        if self.is_blowing {
            self.all.iter_mut().for_each(|wind| wind.time += seconds);
        }
    }
}
