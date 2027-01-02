//! Things that fly against somebody.

/// A thing that has touched somebody's capsule.
#[derive(Clone, Copy, Debug, Default)]
pub struct Thing {
    /// Whether the player holds it, or has just thrown it by hand.
    pub is_held: bool,
    /// Whether it is a grenade, and whether it still goes off by touching somebody.
    pub grenade: Option<bool>,
    /// Whether telekinesis moves it.
    pub is_moved_by_telekinesis: bool,
    /// How heavy it is.
    pub mass: f32,
    /// How fast it is, in meters per second.
    pub speed: f32,
}

/// What a thing does that has touched somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    /// Nothing.
    None,
    /// It is a grenade, which has to know.
    Grenade,
    /// It hurts, this much before armor.
    Hit(f32),
}

impl Thing {
    /// What it does. `damage` works out what a mass and a speed do. What the player holds or moves by magic does not
    /// hurt the player.
    pub fn touch(&self, is_player: bool, damage: impl FnOnce(f32, f32) -> f32) -> Touch {
        match self.grenade {
            _ if self.is_held => Touch::None,
            Some(true) => Touch::Grenade,
            Some(false) => Touch::None,
            None if is_player && self.is_moved_by_telekinesis => Touch::None,
            None => Touch::Hit(damage(self.mass, self.speed)),
        }
    }
}
