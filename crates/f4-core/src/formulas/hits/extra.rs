//! Whether the player sees a hit near them.

use glam::Vec3;

use super::HitFlash;

impl HitFlash {
    /// The strength for something that is hit at a place, or nothing if the player sees nothing of it. In V.A.T.S.,
    /// they never do.
    pub fn of_hit(&self, player: Vec3, hit: Vec3, is_in_vats: bool) -> Option<f32> {
        Some(self.strength(player.distance(hit))).filter(|&strength| strength > 0.0 && !is_in_vats)
    }
}
