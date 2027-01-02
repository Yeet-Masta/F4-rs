//! Which lamps light which thing, and which the camera sees anything of.
//!
//! Solid things get the light of every lamp, pixel by pixel. Clear ones, effects and water are drawn with a few lamps
//! that are chosen for the whole thing.

use std::f32::consts::TAU;

use f4_core::maths::{Plane, Side, Sphere, Transform};
use glam::{Mat4, Vec3};

use super::{CONE_WIDTH, Lamp, LampShape};
use crate::{View, camera::sees};

/// The most lamps that light a clear thing. The sun comes on top of them.
pub const MOST_ON_CLEAR: usize = 15;
/// The same for an effect.
pub const MOST_ON_EFFECTS: usize = 4;
/// The same for water.
pub const MOST_ON_WATER: usize = 6;

/// How far from the camera lamps with shadows still are there.
///
/// The original begins with its setting `fShadowDistance`, but takes this from the first cell on, inside and outside.
pub const SHADOW_DISTANCE: f32 = 200_000.0;

impl Lamp {
    /// The sphere around where its light goes. If the lamp of a cone is scaled, its middle moves and its size stays.
    pub fn bound(&self) -> Sphere {
        match self.shape {
            LampShape::Cone { .. } => {
                let Sphere { center, radius } = around_cone(self.frustum().top.abs() * CONE_WIDTH, self.radius);
                Sphere { center: self.position + self.rotation * center * self.scale, radius }
            }
            LampShape::Ball | LampShape::HalfBall | LampShape::Box { .. } => {
                Sphere { center: self.position, radius: self.radius }
            }
        }
    }

    /// How many pixels the images for its shadows have on each side, of `most`. `from` is where the camera is: far away,
    /// it needs fewer.
    pub fn shadow_image_size(&self, from: Vec3, most: u32) -> u32 {
        /// As in the game's `flocalShadowMapHalveEveryXUnit`.
        const HALF_AFTER: f32 = 750.0;
        const LEAST: u32 = 128;
        let Sphere { center, radius } = self.bound();
        let halvings = ((center.distance(from) - radius) / HALF_AFTER).max(0.0);
        ((most as f32 / 2_f32.powf(halvings)) as u32).min(most).max(LEAST)
    }

    /// Whether its light reaches a thing with this sphere around it. Only its radius counts, not its shape.
    pub fn reaches(&self, thing: Sphere) -> bool {
        self.position.distance(thing.center) - thing.radius < self.radius
    }

    /// How far away the nearest point of a thing is, where 1 is as far as the light goes.
    pub fn relative_distance(&self, thing: Sphere) -> f32 {
        (self.position.distance(thing.center) - thing.radius) / self.radius
    }

    /// Whether the camera could see anything of its light.
    ///
    /// Lamps with shadows have to be near for that, unless they never fade. Those with a cone are compared with more
    /// care, as each of them costs an image.
    pub fn is_in_view(&self, camera: &View) -> bool {
        let Some(shadow) = self.shadow else {
            return self.color != Vec3::ZERO && sees(&camera.planes(), self.bound());
        };
        let bound = self.bound();
        let distance_squared = bound.center.distance_squared(camera.position) - bound.radius * bound.radius;
        if !shadow.never_fades && distance_squared >= SHADOW_DISTANCE * SHADOW_DISTANCE {
            return false;
        }
        match self.shape {
            LampShape::Cone { .. } => {
                let place = Transform { rotation: self.rotation, translation: self.position, scale: 1.0 };
                Pyramid::new(camera).meets(&Pyramid::new(&View::new(&place, &self.frustum())))
            }
            LampShape::Ball | LampShape::HalfBall | LampShape::Box { .. } => sees(&camera.planes(), bound),
        }
    }
}

/// The lamps to draw a thing with that is not solid, at most `most`. `lamps` are those of the space that it is in, without
/// those that are off or only change the light from all sides.
///
/// Lamps with shadows never light such things. If there are too many lamps, a small thing keeps those at whose edge it
/// is, and not the nearest ones, as the original does. A large one keeps the first.
pub fn lamps_on<'a>(lamps: impl IntoIterator<Item = &'a Lamp>, thing: Sphere, most: usize) -> Vec<&'a Lamp> {
    /// From this radius on, the original does not sort.
    const LARGE: f32 = 150.0;
    let mut near: Vec<_> = lamps.into_iter().filter(|lamp| lamp.shadow.is_none() && lamp.reaches(thing)).collect();
    if thing.radius < LARGE {
        near.sort_by(|a, b| b.relative_distance(thing).total_cmp(&a.relative_distance(thing)));
    }
    near.truncate(most);
    near
}

/// The sphere around a cone that begins at 0 and goes along the x axis. `width` is its radius at a distance of 1.
///
/// The cone of the original has 15 sides, and it leaves the last two corners of the far end out. So the sphere is a
/// little beside the middle.
fn around_cone(width: f32, length: f32) -> Sphere {
    const SIDES: u8 = 15;
    const LEFT_OUT: usize = 2;
    let corner = |side: u8, x: f32, radius: f32| {
        let (sine, cosine) = (f32::from(side) * (TAU / f32::from(SIDES))).sin_cos();
        Vec3::new(x, cosine * radius, sine * radius)
    };
    let near = (1..=SIDES).map(|side| corner(side, 0.0, width));
    let far = (1..=SIDES).map(|side| corner(side, length, width * length));
    let middles = [Vec3::ZERO, Vec3::X * length];
    let corners: Vec<_> = middles.into_iter().chain(near).chain(far).collect();
    Sphere::around(&corners[..corners.len() - LEFT_OUT])
}

/// What a camera sees: from its own place to the corners of the farthest picture.
struct Pyramid {
    /// The camera, and then the corners: upper right, upper left, lower right, lower left.
    corners: [Vec3; 5],
    /// With their fronts inside.
    planes: [Plane; 6],
}

impl Pyramid {
    fn new(view: &View) -> Self {
        let back: Mat4 = view.combined().inverse();
        let corner = |x, y| view.position + back.project_point3(Vec3::new(x, y, 1.0));
        let corners = [view.position, corner(1.0, 1.0), corner(-1.0, 1.0), corner(1.0, -1.0), corner(-1.0, -1.0)];
        Self { corners, planes: view.planes() }
    }

    /// Whether they have a point in common: then a corner of one is inside of the other, or an edge goes through a side.
    fn meets(&self, other: &Self) -> bool {
        [(self, other), (other, self)].into_iter().any(|(a, b)| {
            a.corners.iter().any(|&corner| b.planes.iter().all(|plane| plane.side_of(corner) == Side::Front))
        }) || [(self, other), (other, self)].into_iter().any(|(a, b)| a.edges().any(|edge| b.is_entered_by(edge)))
    }

    fn edges(&self) -> impl Iterator<Item = [Vec3; 2]> {
        const ENDS: [[usize; 2]; 8] = [[0, 1], [0, 2], [0, 3], [0, 4], [1, 2], [1, 3], [2, 4], [3, 4]];
        ENDS.into_iter().map(|ends| ends.map(|end| self.corners[end]))
    }

    /// Whether a line from one point to another goes through one of the sides.
    fn is_entered_by(&self, [start, end]: [Vec3; 2]) -> bool {
        self.planes.iter().enumerate().any(|(index, plane)| {
            let [before, after] = [start, end].map(|point| plane.distance_to(point));
            if before.signum() == after.signum() && before != 0.0 && after != 0.0 {
                return false;
            }
            if before == after {
                return true;
            }
            let crossing = start + (end - start) * (before / (before - after));
            let mut others = self.planes.iter().enumerate().filter(|&(other, _)| other != index);
            others.all(|(_, other)| other.side_of(crossing) != Side::Back)
        })
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Frustum;
    use glam::Mat3;

    use super::*;
    use crate::shadow_pass::Shadow;

    const SHADOW: Option<Shadow> = Some(Shadow { near: 1.0, bias: 1.0, never_fades: false });

    /// A white lamp on the x axis.
    fn lamp(x: f32) -> Lamp {
        Lamp { position: Vec3::X * x, radius: 100.0, ..Lamp::default() }
    }

    /// Looks along the x axis, and sees as far to the side as ahead.
    fn camera() -> View {
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1000.0, orthographic: false };
        View::new(&Transform::IDENTITY, &frustum)
    }

    #[test]
    fn small_things_keep_the_lamps_that_hardly_reach_them() {
        let lamps = [90.0, 10.0, 109.0, 50.0, 111.0].map(lamp);
        let places = |radius, most| {
            let thing = Sphere { center: Vec3::ZERO, radius };
            lamps_on(&lamps, thing, most).iter().map(|lamp| lamp.position.x).collect::<Vec<_>>()
        };
        assert_eq!(places(10.0, 9), [109.0, 90.0, 50.0, 10.0]);
        assert_eq!(places(10.0, 2), [109.0, 90.0]);
        assert_eq!(places(150.0, 3), [90.0, 10.0, 109.0]);
        assert!(lamps_on(&[Lamp { shadow: SHADOW, ..lamp(0.0) }], Sphere::default(), 9).is_empty());
    }

    #[test]
    fn cones_beside_the_view_are_not_seen() {
        let shape = LampShape::Cone { angle: 60_f32.to_radians(), power: 1.0 };
        // Above the camera, turned around the axis to its right.
        let cone = |height: f32, turn: f32| Lamp {
            shape,
            shadow: SHADOW,
            rotation: Mat3::from_rotation_z(turn.to_radians()),
            position: Vec3::new(50.0, height, 0.0),
            ..lamp(0.0)
        };
        for (height, turn, expected) in [
            // Both look at the same.
            (0.0, 0.0, true),
            // It looks at the view from above, and does not reach it, and looks away from it.
            (120.0, -90.0, true),
            (260.0, -90.0, false),
            (60.0, 90.0, false),
        ] {
            assert_eq!(cone(height, turn).is_in_view(&camera()), expected, "{height} {turn}");
        }
    }

    #[test]
    fn narrow_cones_through_the_view_are_seen() {
        // No corner is in the other.
        let shape = LampShape::Cone { angle: 2_f32.to_radians(), power: 1.0 };
        let through = Lamp {
            shape,
            shadow: SHADOW,
            rotation: Mat3::from_rotation_z(-90_f32.to_radians()),
            position: Vec3::new(50.0, 200.0, 0.0),
            radius: 400.0,
            ..lamp(0.0)
        };
        assert!(through.is_in_view(&camera()));
        assert!(!Lamp { position: Vec3::new(-50.0, 200.0, 0.0), ..through }.is_in_view(&camera()));
    }

    #[test]
    fn spheres_around_cones_hold_nearly_all_of_them() {
        // Half of it is as wide as it is long, without the factor for its flat sides.
        let Sphere { center, radius } = around_cone(1.0, 100.0);
        assert_eq!(center.x, 50.0);
        assert!((-3.3..-3.1).contains(&center.y) && (0.0..0.01).contains(&center.z.abs()), "{center}");
        assert!((111.0..115.0).contains(&radius), "{radius}");
    }

    #[test]
    fn far_lamps_need_smaller_images() {
        let lamp = Lamp { shadow: SHADOW, ..lamp(0.0) };
        for (distance, size) in [(0.0, 2048), (100.0, 2048), (850.0, 1024), (1600.0, 512), (9e3, 128)] {
            assert_eq!(lamp.shadow_image_size(Vec3::Y * distance, 2048), size, "{distance}");
        }
    }

    #[test]
    fn far_lamps_with_shadows_are_gone() {
        let endless = Some(Shadow { never_fades: true, ..SHADOW.unwrap() });
        let ball = Lamp { radius: 1.0, shadow: SHADOW, ..lamp(0.0) };
        let cone = Lamp { shape: LampShape::Cone { angle: 1.0, power: 1.0 }, ..ball };
        let sees = Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1e6, orthographic: false };
        let camera = View::new(&Transform::IDENTITY, &sees);
        for (lamp, near, far) in [
            (ball, true, false),
            (cone, true, false),
            (Lamp { shadow: None, ..ball }, true, true),
            (Lamp { shadow: endless, ..ball }, true, true),
            // The original has these off, near ones too.
            (Lamp { shadow: endless, ..cone }, true, true),
        ] {
            let seen = [-10.0, 10.0]
                .map(|more| Lamp { position: Vec3::X * (SHADOW_DISTANCE + more), ..lamp }.is_in_view(&camera));
            assert_eq!(seen, [near, far], "{lamp:?}");
        }
    }

    #[test]
    fn dark_and_far_lamps_are_not_there() {
        assert!(lamp(50.0).is_in_view(&camera()));
        assert!(!Lamp { color: Vec3::ZERO, ..lamp(50.0) }.is_in_view(&camera()));
        assert!(!lamp(-110.0).is_in_view(&camera()));
        let far = View { depths: [5.0, 1e6], ..camera() };
        assert!(Lamp { shadow: SHADOW, ..lamp(1050.0) }.is_in_view(&far));
    }
}
