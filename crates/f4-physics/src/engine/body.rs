//! What the engine knows of each body.

use glam::{Mat3, Quat, Vec3};

use super::{
    MotionKey,
    grid::Box16,
    islands::IslandKey,
    motion::Motion,
    packed::{PackedRotation, cut},
    properties::Properties,
    quality::Quality,
    weight::Weight,
};
use crate::{
    METER,
    body::{Mass, Pose},
    shape::Bounds,
};

/// Where something is in the world, in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// How it is turned.
    pub rotation: Mat3,
    /// Where its origin is.
    pub position: Vec3,
}

/// A body, which may move. Lengths are in meters.
///
/// Its shape, its materials and what it collides with are in the [`World`](crate::World), which questions ask.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// Where it is.
    pub place: Place,
    /// What moves it. Nothing moves what has none.
    pub motion: Option<MotionKey>,
    /// The center of its motion's mass, in the body.
    pub center: Vec3,
    /// How the axes of its motion's mass are turned in the body.
    pub axes: PackedRotation,
    /// How far it reaches from that center.
    pub radius: f32,
    /// How heavy it is by itself, in the body.
    pub weight: Weight,
    /// What its shape weighs by its description. See [`crate::Body::shape_mass`].
    pub shape_mass: Option<Mass>,
    /// What its motion does by itself if something else than the game moves it.
    pub properties: Properties,
    /// How much care is taken with its contacts.
    pub quality: Quality,
    /// How far around it things are noticed in any case.
    pub margin: f32,
    /// Whether the game hears of it when something begins to push it. See [`crate::Body::reports_hits`].
    pub reports_hits: bool,
    /// Whether it notices everything whose [cells](Self::bounds) touch its own, if it is a trigger, and not only what
    /// touches its shape. See [`Engine::notice_boxes`](super::Engine::notice_boxes).
    pub notices_boxes: bool,
    /// Whether it is in the world, or was only made for it.
    pub is_added: bool,
    /// What it does there.
    pub activity: Activity,
    /// The cells that it can come into during a step.
    pub bounds: Box16,
    /// The cells of the last step. It is empty if all contacts have to be found anew.
    pub last_bounds: Box16,
    /// What contacts may still think about its place.
    pub drift: Drift,
    /// Whether all its contacts have to be found anew, also those with what has not moved.
    pub needs_contacts: bool,
    /// Whether contacts that are known have to be worked out anew.
    pub drops_contacts: bool,
    /// Whether its [`bounds`](Self::bounds) are others than in the last step, or its motion has another cell.
    pub has_new_bounds: bool,
}

/// What a body does in the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    /// Nothing, as it never moves or is not there.
    #[default]
    None,
    /// It moves, or can at any time. The number is its place in the [list](super::Engine::awake) of those that do.
    Awake(usize),
    /// It rests together with what touches it, or did before it was hidden or fixed, and that has not woken since.
    Resting(IslandKey),
}

/// How much a body may have moved since its contacts were found, and how far it can come.
///
/// The numbers are small so that they can be compared fast, and always rather too large than too small.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drift {
    /// How far it has turned, in steps of half a turn divided by 255.
    pub turned: u8,
    /// How far it has moved, in steps of 100 meters divided by 32,767.
    pub moved: u16,
    /// How far it can come in the next step, in the same steps.
    pub reach: u16,
}

impl Place {
    /// Where the world itself is.
    pub const ORIGIN: Self = Self { rotation: Mat3::IDENTITY, position: Vec3::ZERO };

    /// Turns a pose in units of the game into a place.
    pub fn new(pose: Pose) -> Self {
        Self { rotation: Mat3::from_quat(pose.rotation), position: pose.position / METER }
    }

    /// The same place in units of the game.
    pub fn pose(&self) -> Pose {
        Pose { position: self.position * METER, rotation: Quat::from_mat3(&self.rotation) }
    }

    /// Where a point of it is in the world.
    pub fn point(&self, point: Vec3) -> Vec3 {
        self.rotation * point + self.position
    }

    /// Where a point of the world is in it.
    pub fn local(&self, point: Vec3) -> Vec3 {
        self.rotation.transpose() * (point - self.position)
    }

    /// The same place as seen from another one.
    #[must_use]
    pub fn seen_from(&self, other: &Self) -> Self {
        Self { rotation: other.rotation.transpose() * self.rotation, position: other.local(self.position) }
    }

    /// Whether another place is the same but for the last digit.
    pub fn is_close(&self, other: &Self) -> bool {
        self.position.abs_diff_eq(other.position, f32::EPSILON)
            && self.rotation.abs_diff_eq(other.rotation, f32::EPSILON)
    }
}

impl Drift {
    const STEPS_OF_A_METER: f32 = 327.67;

    /// Steps of a way, in meters.
    pub fn steps(meters: f32) -> u16 {
        // Ways are never negative, and what does not fit becomes the largest number.
        (meters * Self::STEPS_OF_A_METER) as u16
    }

    /// How many meters some steps are.
    pub fn meters(steps: f32) -> f32 {
        steps / Self::STEPS_OF_A_METER
    }

    /// Steps of a way, rounded up.
    pub fn steps_up(meters: f32) -> u16 {
        (meters * Self::STEPS_OF_A_METER + 0.999) as u16
    }

    /// Steps of an angle, in radians, rounded up.
    pub fn angle(radians: f32) -> u16 {
        (radians * (510.0 / std::f32::consts::PI) + 0.999) as u16
    }

    /// Says that it can be anywhere.
    pub fn lose(&mut self) {
        self.turned = u8::MAX;
        self.moved = u16::MAX;
    }

    /// Adds another way and another angle.
    pub fn add(&mut self, moved: u16, turned: u16) {
        self.moved = self.moved.saturating_add(moved);
        self.turned = u16::from(self.turned).saturating_add(turned).min(u8::MAX.into()) as u8;
    }
}

impl Body {
    /// A body that is not in the world yet.
    pub fn new(place: Place, weight: Weight, properties: Properties) -> Self {
        let mut body = Self {
            place,
            motion: None,
            center: Vec3::ZERO,
            axes: PackedRotation::new(Quat::IDENTITY),
            radius: 1.0,
            weight,
            shape_mass: None,
            properties,
            quality: Quality::Fixed,
            margin: 0.0,
            reports_hits: false,
            notices_boxes: false,
            is_added: false,
            activity: Activity::None,
            bounds: Box16::EMPTY,
            last_bounds: Box16::EMPTY,
            drift: Drift::default(),
            needs_contacts: true,
            drops_contacts: false,
            has_new_bounds: false,
        };
        body.follow_nothing();
        body
    }

    /// Whether it lies still, and waits for something to wake it.
    pub fn is_resting(&self) -> bool {
        self.motion.is_some() && matches!(self.activity, Activity::Resting(_))
    }

    /// Takes the origin of the world for its center, as for everything that never moves.
    pub fn follow_nothing(&mut self) {
        self.center = self.place.local(Vec3::ZERO);
        self.axes = PackedRotation::new(Quat::from_mat3(&self.place.rotation.transpose()));
    }

    /// Takes the center and the axes of a motion, seen from here.
    pub fn follow(&mut self, motion: &Motion) {
        self.follow_center(motion);
        let rotation = Quat::from_mat3(&self.place.rotation);
        self.axes = PackedRotation::new(rotation.conjugate() * motion.axes);
    }

    /// The same for the center only.
    pub fn follow_center(&mut self, motion: &Motion) {
        self.center = self.place.local(motion.center);
    }

    /// Finds out how far it reaches from the center of its motion. `bounds` is the box around the shape in the body.
    pub fn measure(&mut self, motion: &Motion, bounds: &Bounds) {
        let center = self.place.local(motion.center);
        let corner = (bounds.max - center).abs().max((bounds.min - center).abs());
        self.radius = cut(corner.length());
    }

    /// Where it is if its motion has a center and axes.
    pub fn place_at(&self, center: Vec3, axes: Quat) -> Place {
        let rotation = Mat3::from_quat(axes * self.axes.get().conjugate());
        Place { rotation, position: center - rotation * self.center }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_in_meters() {
        let pose = Pose { position: Vec3::new(METER, -2.0 * METER, 0.0), rotation: Quat::from_rotation_z(0.5) };
        let place = Place::new(pose);
        assert!(place.position.abs_diff_eq(Vec3::new(1.0, -2.0, 0.0), 1e-6));
        assert!(place.pose().rotation.abs_diff_eq(pose.rotation, 1e-6));
        assert!(place.local(place.point(Vec3::ONE)).abs_diff_eq(Vec3::ONE, 1e-6));
    }

    #[test]
    fn ways_and_angles_stop_at_the_largest_number() {
        assert_eq!([Drift::steps(100.0), Drift::steps(1e9), Drift::steps_up(0.001)], [32_767, u16::MAX, 1]);
        assert_eq!([Drift::angle(0.0), Drift::angle(std::f32::consts::PI)], [0, 510]);
        let mut drift = Drift { turned: 200, moved: 65_000, reach: 0 };
        drift.add(600, 300);
        assert_eq!(drift, Drift { turned: 255, moved: 65_535, reach: 0 });
    }
}
