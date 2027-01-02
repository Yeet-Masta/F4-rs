//! Where a companion goes if the player points at a place.

use f4_core::settings::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

settings! {
    /// Where companions can be sent.
    pub struct SendSettings {
        /// Whether there has to be room for them.
        needs_room: bool = Ini("bValidateTravelCommand:Pathing", true),
        /// How far from the place they can stand instead, for each unit of their own radius.
        shift: f32 = Ini("fMaxCommandTravelShiftMult:Pathing", 1.5),
    }
}

/// How the player looks at a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sight {
    /// Where the camera is, if it looks through the player's eyes.
    pub lens: Option<Vec3>,
    /// Where the player is.
    pub position: Vec3,
    /// Where their eyes are from there.
    pub eyes: Vec3,
    /// How far the camera looks past their shoulder, if it is behind them.
    pub shoulder: Option<Vec3>,
    /// Where the camera looks to.
    pub direction: Vec3,
}

/// What a line met.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    /// Where.
    pub place: Vec3,
    /// The thing there. Ground has none. The place is in the same cell as the thing.
    pub thing: Option<ReferenceKey>,
}

/// The world around the player, for a companion who is sent somewhere.
pub trait Ground {
    /// What a line that the player sees along meets first.
    fn ray(&self, from: Vec3, direction: Vec3, length: f32) -> Option<Hit>;

    /// The closest place on the navigation mesh. The mesh can be so far `below` and `above` it.
    fn on_mesh(&self, hit: &Hit, below: f32, above: f32) -> Option<Vec3>;

    /// Whether a companion of this radius has room somewhere.
    fn has_room(&self, hit: &Hit, radius: f32) -> bool;

    /// The closest place with room that they can walk to from there, at most so far away.
    fn room_near(&self, hit: &Hit, radius: f32, farthest: f32) -> Option<Vec3>;

    /// Puts the mark there to which they go.
    fn mark(&mut self, hit: &Hit) -> Option<ReferenceKey>;

    /// The companion says that they cannot do it, and is done with their command.
    fn refuse(&mut self);
}

impl Sight {
    /// How far away a companion can be sent.
    const REACH: f32 = 5000.0;
    /// How far the navigation mesh can be below and above what the player points at.
    const HEIGHTS: [f32; 2] = [180.0, 64.0];

    fn start(&self) -> Vec3 {
        self.lens.unwrap_or_else(|| self.eyes + self.position + self.shoulder.unwrap_or_default())
    }

    /// Sends a companion of this radius where the player points, and gives back the mark there. If they cannot get there
    /// they say so. If the player points at nothing, nobody says anything.
    pub fn send(&self, radius: f32, ground: &mut impl Ground, settings: &SendSettings) -> Option<ReferenceKey> {
        let mut hit = ground.ray(self.start(), self.direction, Self::REACH)?;
        let [below, above] = Self::HEIGHTS;
        if let Some(place) = ground.on_mesh(&hit, below, above) {
            hit.place = place;
        }
        let place = if !settings.needs_room || ground.has_room(&hit, radius) {
            Some(hit.place)
        } else {
            ground.room_near(&hit, radius, settings.shift * radius)
        };
        let mark = place.and_then(|place| ground.mark(&Hit { place, ..hit }));
        if mark.is_none() {
            ground.refuse();
        }
        mark
    }
}
