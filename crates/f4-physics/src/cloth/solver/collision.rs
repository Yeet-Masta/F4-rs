//! Keeps particles out of legs, shoulders and whatever else a cloth cannot go through.

use std::sync::Arc;

use glam::{Affine3A, Mat3A, Quat, Vec3, Vec3A};

use super::{
    super::{
        Cloth, MovingCollider,
        fabric::{ColliderShape, Particle},
    },
    axis_and_angle, direction_and_length,
};

/// What is nearest to a particle on the surface of a collider.
struct Nearest {
    /// Which way the surface faces there.
    normal: Vec3,
    /// How far away the particle is. Less than 0 inside.
    distance: f32,
}

/// A [`ColliderShape`] at its place in the world.
struct Placed {
    /// The ends of its line.
    ends: [Vec3; 2],
    /// Its size at both.
    radii: [f32; 2],
}

impl Cloth {
    /// Gives colliders the speed with which they get to their bones in this time.
    pub(super) fn aim_colliders(&mut self, bones: &[Affine3A], seconds: f32) {
        for (moving, collider) in self.colliders.iter_mut().zip(&self.fabric.colliders) {
            if let Some((bone, offset)) = collider.bone {
                moving.aim(bones[bone] * offset, seconds);
            }
        }
    }

    /// Lets colliders move on.
    pub(super) fn move_colliders(&mut self, seconds: f32) {
        self.colliders.iter_mut().for_each(|collider| collider.advance(seconds));
    }

    /// Puts all particles out of the colliders that stop them, one collider after the other. `seconds` is how long the
    /// part of a step is.
    pub fn collide(&mut self, seconds: f32) {
        let fabric = Arc::clone(&self.fabric);
        for (number, (moving, collider)) in self.colliders.iter().zip(&fabric.colliders).enumerate() {
            let placed = Placed::new(&collider.shape, moving.place);
            let points = self.particles.positions.iter_mut().zip(&mut self.previous);
            for ((position, previous), particle) in points.zip(&fabric.particles) {
                if !particle.is_stopped_by(number) {
                    continue;
                }
                let nearest = placed.nearest(*position);
                if nearest.distance < particle.radius {
                    let surface = *position - nearest.normal * nearest.distance;
                    *position += nearest.normal * (particle.radius - nearest.distance);
                    // Sticking to it is the same as having come from nearer, seen from the collider.
                    let slid = *position - *previous - moving.speed_at(surface) * seconds;
                    let slid = slid - nearest.normal * slid.dot(nearest.normal);
                    *previous += slid * particle.friction;
                }
            }
        }
    }
}

impl Particle {
    fn is_stopped_by(&self, collider: usize) -> bool {
        const LAST_BIT: usize = 30;
        self.stopped_by >> collider.min(LAST_BIT) & 1 != 0
    }
}

impl MovingCollider {
    fn aim(&mut self, goal: Affine3A, seconds: f32) {
        /// Turns are left out if the sine of half the angle has a square below this, which are 0.04 degrees. The collider
        /// stays behind until there is more.
        const SMALL: f32 = f32::EPSILON;

        let [from, to] = [&self.place, &goal].map(|place| Quat::from_mat3a(&place.matrix3).normalize());
        let turn = to * from.conjugate();
        let (axis, angle) = axis_and_angle(turn);
        let is_turned = turn.xyz().length_squared() > SMALL;
        self.velocity.linear = ((goal.translation - self.place.translation) / seconds).into();
        self.velocity.angular = if is_turned { axis * (angle / seconds) } else { Vec3::ZERO };
    }

    fn advance(&mut self, seconds: f32) {
        let turn = Quat::from_scaled_axis(self.velocity.angular * seconds);
        self.place.matrix3 = Mat3A::from_quat((turn * Quat::from_mat3a(&self.place.matrix3)).normalize());
        self.place.translation += Vec3A::from(self.velocity.linear * seconds);
    }

    /// How fast a point moves that hangs on it.
    fn speed_at(&self, point: Vec3) -> Vec3 {
        self.velocity.linear + self.velocity.angular.cross(point - Vec3::from(self.place.translation))
    }
}

impl Placed {
    fn new(shape: &ColliderShape, place: Affine3A) -> Self {
        let (ends, radii) = match *shape {
            ColliderShape::Capsule { ends, radius } => (ends, [radius; 2]),
            ColliderShape::Tapered { ends, radii } => (ends, radii),
        };
        Self { ends: ends.map(|end| place.transform_point3(end)), radii }
    }

    /// The side between both balls is that of a cone, which touches each of them where its slope fits.
    fn nearest(&self, position: Vec3) -> Nearest {
        let Self { ends: [small, big], radii: [small_radius, big_radius] } = *self;
        let (axis, length) = direction_and_length(big - small);
        let slope = (big_radius - small_radius) / length;
        // One ball is in the other, or at the same place.
        if slope.is_nan() || slope >= 1.0 {
            return Nearest::to_ball(position, big, big_radius);
        }
        let from_small = position - small;
        let along = from_small.dot(axis);
        let (outwards, away) = direction_and_length(from_small - axis * along);
        let cosine = (1.0 - slope * slope).sqrt();
        // How far along the axis the ball is that touches the side where it is nearest.
        let touching = along + away * slope / cosine;
        if touching <= 0.0 {
            Nearest::to_ball(position, small, small_radius)
        } else if touching >= length {
            Nearest::to_ball(position, big, big_radius)
        } else {
            Nearest { normal: outwards * cosine - axis * slope, distance: away * cosine - along * slope - small_radius }
        }
    }
}

impl Nearest {
    fn to_ball(position: Vec3, middle: Vec3, radius: f32) -> Self {
        let (normal, distance) = direction_and_length(position - middle);
        Self { normal, distance: distance - radius }
    }
}
