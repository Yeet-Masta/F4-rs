//! People who go where a part of something else goes.

use f4_navigation::walk::correction::Nudge;
use glam::Vec3;

/// How far somebody at a position has to move in this frame to be where the part is. They do not turn with it.
pub fn follow(position: Vec3, part: Vec3) -> Nudge {
    Nudge { translation: part - position, rotation: Vec3::ZERO }
}
