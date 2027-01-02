//! Where the muzzle of a weapon is, and where a shot goes that leaves it.
//!
//! As long as the model is there, its node says where the muzzle is. Without it, the animations of each weapon say so
//! for each way to stand and aim; `f4_ai::combat` has these places.

use f4_ai::combat::questions::directions::{aim_along, along_aim};
use f4_core::maths::{self, AngleOrder, Transform, rotation};
use glam::{Mat3, Vec2, Vec3};

/// Where the gun of somebody is, as far as one knows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Barrel {
    /// Where the node of the muzzle is.
    pub muzzle: Option<Vec3>,
    /// Where the bone is that holds the weapon.
    pub hand: Option<Vec3>,
    /// Where somebody stands.
    pub feet: Vec3,
    /// How their body is turned.
    pub body: Mat3,
    /// How the arms aim away from the body, to the right and down in radians.
    pub arms: Vec2,
    /// Where the muzzle is from the feet, as seen from the body, if they aim like that and have the gun raised.
    pub raised: Option<Vec3>,
}

impl Barrel {
    /// A level line from the muzzle back to the body, this far above the gun. For a lowered gun, it is where it would be
    /// if it were raised.
    pub fn line(&self, is_lowered: bool, above: f32) -> Option<[Vec3; 2]> {
        let above = Vec3::Z * above;
        if let (false, Some(muzzle), Some(hand)) = (is_lowered, self.muzzle, self.hand) {
            let muzzle = muzzle + above;
            return Some([muzzle, Vec3 { z: muzzle.z, ..hand }]);
        }
        let place = self.raised?;
        let back = place - along_aim(self.arms) * place.y;
        Some([place, back].map(|place| self.feet + above + self.body * place))
    }
}

/// Where a muzzle is as seen from the bone that holds the weapon. What one throws leaves the hand there.
pub fn from_bone(bone: &Transform, muzzle: Vec3) -> Vec3 {
    bone.rotation.transpose() * (muzzle - bone.translation)
}

/// A node of a model in the world, such as that of the muzzle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    /// Where it is.
    pub place: Vec3,
    /// How it is turned. It points along its second axis.
    pub rotation: Mat3,
}

impl Node {
    fn forward(&self) -> Vec3 {
        self.rotation.y_axis
    }

    /// The way it points, as a heading and an angle down.
    fn aim(&self) -> Vec2 {
        let angles = rotation::to_angles(AngleOrder::Zxy, &self.rotation);
        Vec2::new(angles.z, angles.x)
    }
}

/// Where a shot begins, and in which direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// The place.
    pub origin: Vec3,
    /// The heading, and how far down, in radians.
    pub aim: Vec2,
}

/// What the player shoots with, and what they look at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayersAim {
    /// The muzzle of the model that one sees.
    pub muzzle: Option<Node>,
    /// The muzzle of the model that others see, if the one that one sees has none.
    pub outer_muzzle: Option<Node>,
    /// Where the model for the player's own eyes is from where they stand. Nothing if one sees them from behind.
    pub own_view: Option<Vec3>,
    /// The camera.
    pub camera: Node,
    /// What the crosshair is on, where help with aiming counts.
    pub target: Vec3,
    /// Where the player stands.
    pub feet: Vec3,
    /// Whether shots go where the muzzle points and not where the player looks: for weapons without a model of their own,
    /// such as those of vehicles, and while the camera turns freely.
    pub follows_muzzle: bool,
    /// Whether the shot is a missile, which begins beside the player and not before them.
    pub is_missile: bool,
}

impl PlayersAim {
    /// Where a shot of the player begins and goes. V.A.T.S. and grenades have their own ways.
    pub fn start(&self) -> Start {
        let camera = self.camera.forward();
        let Some(muzzle) = self.muzzle.or(self.outer_muzzle) else {
            return Start { origin: self.camera.place, aim: aim_along(camera) };
        };
        let mut origin = muzzle.place;
        if let (Some(_), Some(away)) = (self.muzzle, self.own_view) {
            origin += away;
        }
        if self.follows_muzzle {
            return Start { origin, aim: aim_along(muzzle.forward()) };
        }
        let to_target = self.target - origin;
        if self.is_missile {
            let forward = muzzle.forward();
            let back = self.feet - origin;
            origin += forward * (back.x * forward.x + back.y * forward.y);
        }
        // What is behind the muzzle but before the camera cannot be hit.
        let is_ahead = to_target.dot(camera) > 0.0;
        Start { origin, aim: aim_along(if is_ahead { self.target - origin } else { camera }) }
    }
}

/// What somebody other than the player aims at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// They fight, and shoot at this place. Nothing if they cannot find any.
    Enemy(Option<Vec3>),
    /// They flee, and shoot wherever the weapon points.
    Anywhere,
    /// They do not fight, but shoot at something: this is where the shot has to go.
    Target(Vec3),
    /// They do not fight, and shoot as they aim: the heading, and how far down.
    Ahead(Vec2),
}

/// Where a shot of somebody other than the player begins and goes. Nothing if they cannot shoot at anything.
///
/// `place` is where the muzzle has to be if its node is not there, or else where somebody stands. Flames and the like go
/// where the muzzle points (`is_stream`).
pub fn start(muzzle: Option<Node>, place: Vec3, goal: Goal, is_stream: bool) -> Option<Start> {
    let origin = muzzle.map_or(place, |muzzle| muzzle.place);
    let along_muzzle = || muzzle.map_or(Vec2::ZERO, |muzzle| muzzle.aim());
    let aim = match goal {
        Goal::Enemy(target) => {
            let target = target?;
            if is_stream { along_muzzle() } else { aim_along(target - origin) }
        }
        Goal::Anywhere => along_muzzle(),
        Goal::Target(target) => {
            let way = target - origin;
            Vec2::new(maths::raw_heading(way).unwrap_or(0.0), -(way.z / way.length()).clamp(-1.0, 1.0).asin())
        }
        Goal::Ahead(aim) => aim,
    };
    Some(Start { origin, aim })
}

/// Where a shot of something that is nobody begins and goes, such as that of a trap. Without a muzzle, it is where the
/// thing is, and the way it faces.
pub fn start_of_thing(muzzle: Option<Node>, place: Vec3, angles: Vec3) -> Start {
    match muzzle {
        Some(muzzle) => Start { origin: muzzle.place, aim: muzzle.aim() },
        None => Start { origin: place, aim: Vec2::new(angles.z, angles.x) },
    }
}
