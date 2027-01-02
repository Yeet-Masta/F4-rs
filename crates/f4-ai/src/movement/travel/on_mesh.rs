//! Walking on navigation meshes instead of on the ground, for who is so far away that nobody sees the difference.

use f4_core::settings::settings;
use glam::{Mat3, Vec3};

use crate::movement::body::angles::Tilt;

settings! {
    /// Who walks on meshes.
    pub struct MeshWalkSettings {
        /// Whether anybody does.
        is_used: bool = Ini("bUseNavMeshForMovement:Actor", true),
        /// How far away from the camera somebody has to be whom one could see, in game units.
        visible_distance: f32 = Ini("fVisibleNavmeshMoveDist:Actor", 4096.0),
        /// The same for somebody whom one cannot see.
        hidden_distance: f32 = Ini("fNotVisibleNavmeshMoveDist:Actor", 2048.0),
    }
}

/// Somebody who may walk on a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distant {
    /// Whether their body in the physics is on the ground.
    pub is_on_ground: bool,
    /// Whether that ground moves.
    pub is_on_moving_thing: bool,
    /// Whether they always stay on meshes.
    pub stays_on_mesh: bool,
    /// Whether they are on the screen, and large enough on it to be seen.
    pub is_visible: bool,
    /// The square of the distance from the camera.
    pub distance_squared: f32,
}

impl Distant {
    /// Whether they walk on a mesh.
    pub fn uses_mesh(&self, settings: &MeshWalkSettings) -> bool {
        let distance = if self.is_visible { settings.visible_distance } else { settings.hidden_distance };
        settings.is_used
            && self.is_on_ground
            && !self.is_on_moving_thing
            && (self.stays_on_mesh || self.distance_squared > distance * distance)
    }
}

/// Which ways a body follows the slope below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Follows {
    /// It pitches, as those with four legs.
    pub pitch: bool,
    /// It rolls.
    pub roll: bool,
}

impl Follows {
    /// The tilt of a body on a slope with this normal, if it stands with this rotation. What it does not follow stays as
    /// it is in `now`.
    ///
    /// The sine of an angle counts as the angle.
    pub fn tilt(self, now: Tilt, normal: Vec3, rotation: Mat3) -> Tilt {
        /// Nobody tilts further than this, in degrees.
        const MOST: f32 = 47.0;

        let most = MOST.to_radians();
        let seen = rotation.transpose() * normal;
        Tilt {
            pitch: if self.pitch { seen.y.clamp(-most, most) } else { now.pitch },
            roll: if self.roll { (-seen.x).clamp(-most, most) } else { now.roll },
        }
    }
}

/// A part of the way from one tilt to another, for each frame in which somebody walks on a mesh.
pub fn ease(from: Tilt, to: Tilt) -> Tilt {
    const PART: f32 = 0.3;
    let ease = |from: f32, to: f32| from + (to - from) * PART;
    Tilt { pitch: ease(from.pitch, to.pitch), roll: ease(from.roll, to.roll) }
}

/// Where a step of somebody on a mesh ends. `way` is the step in the world, as
/// [`way_in_world`](crate::movement::body::place::way_in_world) gives it. Nothing if there is no mesh: then the
/// physics have to do it. Who sits keeps their height.
pub fn step(position: Vec3, way: Vec3, mesh_height: Option<f32>, is_seated: bool) -> Option<Vec3> {
    let end = position + way;
    mesh_height.map(|height| if is_seated { end } else { end.with_z(height) })
}

/// How fast the physics think that somebody goes who made a step like this in a frame.
pub fn velocity(from: Vec3, to: Vec3, seconds: f32) -> Vec3 {
    if seconds > 0.0 { (to - from) * seconds.recip() } else { Vec3::ZERO }
}
