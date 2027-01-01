//! Planes, spheres around objects, and what a camera sees.

use glam::Vec3;

use super::{Transform, direction};

/// Where something is compared with a plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// On the side that the normal points to.
    Front,
    /// On the other side.
    Back,
    /// On the plane, or on both sides of it.
    On,
}

/// A plane in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    /// Unit vector at a right angle to the plane.
    pub normal: Vec3,
    /// Distance of the plane from the origin, along the normal.
    pub distance: f32,
}

impl Plane {
    /// The plane with a normal through a point.
    pub fn at(normal: Vec3, point: Vec3) -> Self {
        Self { normal, distance: normal.dot(point) }
    }

    /// The plane through three points, which are in counterclockwise order when seen from its front.
    /// If they are on one line, the normal is zero.
    pub fn through([a, b, c]: [Vec3; 3]) -> Self {
        Self::at(direction((b - a).cross(c - b)), a)
    }

    /// Distance of a point from the plane, negative on its back.
    pub fn distance_to(&self, point: Vec3) -> f32 {
        self.normal.dot(point) - self.distance
    }

    /// Where a point is.
    pub fn side_of(&self, point: Vec3) -> Side {
        match self.distance_to(point) {
            distance if distance < 0.0 => Side::Back,
            distance if distance > 0.0 => Side::Front,
            _ => Side::On,
        }
    }
}

/// A sphere around an object, for quick tests of whether it matters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sphere {
    /// Its middle.
    pub center: Vec3,
    /// Distance from there to its surface.
    pub radius: f32,
}

/// Where and when two moving spheres meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// 0 if they already touch.
    pub time: f32,
    /// Halfway between the centers if they already touch.
    pub point: Vec3,
    /// Direction from the center of the first sphere to that of the second.
    pub normal: Vec3,
}

impl Sphere {
    /// A sphere around points: it has the center of the box around them, so a smaller one may exist.
    pub fn around(points: &[Vec3]) -> Self {
        let Some((&first, rest)) = points.split_first() else { return Self::default() };
        let (low, high) = rest.iter().fold((first, first), |(low, high), &point| (low.min(point), high.max(point)));
        let center = (high + low) * 0.5;
        let radius_squared = points.iter().map(|point| point.distance_squared(center)).fold(0.0, f32::max);
        Self { center, radius: radius_squared.sqrt() }
    }

    /// The smallest sphere around this one and another.
    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        let offset = self.center - other.center;
        let growth = other.radius - self.radius;
        let distance_squared = offset.length_squared();
        if growth * growth >= distance_squared {
            return if growth >= 0.0 { other } else { self };
        }
        let distance = distance_squared.sqrt();
        let center =
            if distance > 1e-6 { other.center + (distance - growth) / (2.0 * distance) * offset } else { self.center };
        Self { center, radius: 0.5 * (other.radius + distance + self.radius) }
    }

    /// The sphere of an object after a transform.
    #[must_use]
    pub fn transformed(self, transform: &Transform) -> Self {
        Self { center: transform.point(self.center), radius: self.radius * transform.scale }
    }

    /// Where the whole sphere is, compared with a plane.
    pub fn side_of(self, plane: &Plane) -> Side {
        match plane.distance_to(self.center) {
            distance if distance <= -self.radius => Side::Back,
            distance if distance >= self.radius => Side::Front,
            _ => Side::On,
        }
    }

    /// Whether this sphere touches another within `time`, while both move with their velocities.
    pub fn meets(self, velocity: Vec3, other: Self, other_velocity: Vec3, time: f32) -> bool {
        let velocity = other_velocity - velocity;
        let offset = other.center - self.center;
        let (speed_squared, distance_squared) = (velocity.length_squared(), offset.length_squared());
        let reach = self.radius + other.radius;
        let approach = offset.dot(velocity);
        if speed_squared <= 0.0 || approach > 0.0 {
            distance_squared <= reach * reach
        } else if -time * speed_squared <= approach {
            // They are closest before the time is up.
            speed_squared * distance_squared - approach * approach <= speed_squared * (reach * reach)
        } else {
            time * (time * speed_squared + 2.0 * approach) + distance_squared <= reach * reach
        }
    }

    /// Where this sphere first touches another within `time`, while both move with their velocities.
    pub fn contact(self, velocity: Vec3, other: Self, other_velocity: Vec3, time: f32) -> Option<Contact> {
        let relative = other_velocity - velocity;
        let offset = other.center - self.center;
        let (speed_squared, distance_squared) = (relative.length_squared(), offset.length_squared());
        let reach = other.radius + self.radius;
        let gap = distance_squared - reach * reach;
        let touching = Contact { time: 0.0, point: (other.center + self.center) * 0.5, normal: direction(offset) };
        let approach = offset.dot(relative);
        if speed_squared <= 0.0 || approach > 0.0 {
            return (distance_squared <= reach * reach).then_some(touching);
        }

        let travel = time * speed_squared;
        let in_time = -travel <= approach || time * (travel + 2.0 * approach) + distance_squared <= reach * reach;
        let discriminant = approach * approach - speed_squared * gap;
        let meets = in_time && discriminant >= 0.0;
        if !meets {
            return None;
        }
        if gap <= 0.0 {
            return Some(touching);
        }
        let contact_time = (-(approach + discriminant.sqrt()) / speed_squared).max(0.0).min(time);
        let offset = relative * contact_time + offset;
        let point = offset * (self.radius / reach) + velocity * contact_time + self.center;
        Some(Contact { time: contact_time, point, normal: direction(offset) })
    }
}

/// The part of space that a camera sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum {
    /// Edges of the picture. In perspective they are at a distance of 1 from the camera.
    pub left: f32,
    /// See `left`.
    pub right: f32,
    /// See `left`.
    pub top: f32,
    /// See `left`.
    pub bottom: f32,
    /// Distance from the camera at which things begin to be drawn.
    pub near: f32,
    /// Distance from the camera at which they end.
    pub far: f32,
    /// Whether things look equally large at any distance.
    pub orthographic: bool,
}

impl Frustum {
    /// The planes around what a camera sees, with their fronts inside: near, far, left, right, top,
    /// bottom.
    ///
    /// A camera looks along its x axis, with y up and z to the right.
    pub fn planes(&self, camera: &Transform) -> [Plane; 6] {
        let eye = camera.translation;
        let [forward, up, right] = camera.rotation.to_cols_array_2d().map(Vec3::from_array);
        // `inward` points from the edge of the picture to its middle.
        let side = |axis: Vec3, edge: f32, inward: f32| {
            if self.orthographic {
                Plane::at(axis * inward, eye + axis * edge)
            } else {
                let inverse_length = 1.0 / (edge * edge + 1.0).sqrt();
                let forward_part = forward * (edge * inverse_length * -inward);
                Plane::at(forward_part + axis * (inverse_length * inward), eye)
            }
        };
        [
            Plane::at(forward, eye + forward * self.near),
            Plane::at(-forward, eye + forward * self.far),
            side(right, self.left, 1.0),
            side(right, self.right, -1.0),
            side(up, self.top, -1.0),
            side(up, self.bottom, 1.0),
        ]
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Contact, Frustum, Plane, Side, Sphere};
    use crate::maths::Transform;

    fn unit_sphere(x: f32) -> Sphere {
        Sphere { center: Vec3::X * x, radius: 1.0 }
    }

    #[test]
    fn planes_have_a_front() {
        let plane = Plane::through([Vec3::Z, Vec3::Z + Vec3::X, Vec3::Z + Vec3::Y]);
        assert_eq!(plane, Plane { normal: Vec3::Z, distance: 1.0 });
        assert_eq!([2.0, 1.0, 0.0].map(|z| plane.side_of(Vec3::Z * z)), [Side::Front, Side::On, Side::Back]);
        assert_eq!(Sphere { center: Vec3::ZERO, radius: 2.0 }.side_of(&plane), Side::On);
    }

    #[test]
    fn spheres_hold_what_they_are_made_of() {
        assert_eq!(Sphere::around(&[]), Sphere::default());
        assert_eq!(Sphere::around(&[Vec3::ZERO, Vec3::X * 4.0]), Sphere { center: Vec3::X * 2.0, radius: 2.0 });
        assert_eq!(unit_sphere(0.0).merge(unit_sphere(4.0)), Sphere { center: Vec3::X * 2.0, radius: 3.0 });
        let large = Sphere { center: Vec3::ZERO, radius: 9.0 };
        assert_eq!((large.merge(unit_sphere(1.0)), unit_sphere(1.0).merge(large)), (large, large));
    }

    #[test]
    fn moving_spheres_meet() {
        let (a, b) = (unit_sphere(0.0), unit_sphere(6.0));
        let contact = a.contact(Vec3::X, b, -Vec3::X, 5.0);
        assert_eq!(contact, Some(Contact { time: 2.0, point: Vec3::X * 3.0, normal: Vec3::X }));
        assert!(a.meets(Vec3::X, b, -Vec3::X, 5.0) && !a.meets(Vec3::X, b, -Vec3::X, 1.0));
        assert_eq!(a.contact(-Vec3::X, b, Vec3::X, 5.0), None);
    }

    #[test]
    fn a_camera_looks_along_its_x_axis() {
        for orthographic in [false, true] {
            let frustum =
                Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 10.0, orthographic };
            let planes = frustum.planes(&Transform::IDENTITY);
            let sees = |point: Vec3| planes.iter().all(|plane| plane.side_of(point) == Side::Front);
            assert!(sees(Vec3::X * 5.0) && !sees(Vec3::X * 0.5) && !sees(Vec3::X * 11.0) && !sees(Vec3::Y * 5.0));
            assert_eq!(sees(Vec3::new(5.0, 3.0, -3.0)), !orthographic);
        }
    }
}
