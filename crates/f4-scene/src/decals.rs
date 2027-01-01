//! Decals: marks of bullets, blood, scorch marks and the like, which lie on other things.
//!
//! On walls and the ground, a decal is a box. Whoever draws it puts its picture on all surfaces in the box. Such decals
//! are in [`marks`], which also says how many there can be and which goes first. What bones move gets triangles of its
//! own instead, cut out of its mesh: see [`skin`].

pub mod marks;
pub mod skin;

use f4_core::{
    maths::{self, Transform},
    random::Random,
};
use f4_forms::{
    Forms,
    impact::Impact,
    material::{self, TextureSet},
};
use glam::{Mat3, Vec3};

/// Where a decal is, how large and how turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decal {
    /// The middle of it, on the surface.
    pub place: Vec3,
    /// Where triangles face away from that get it on skin.
    pub into: Vec3,
    /// How it is turned: its picture is in the plane of x and y, and z points into the surface.
    pub rotation: Mat3,
    /// Its width and height, and how far the box goes through the surface, half to each side.
    pub size: Vec3,
    /// Which quarter of its picture it shows, if not all of it.
    pub quarter: Option<Quarter>,
}

/// A quarter of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quarter {
    /// Above, on the left.
    TopLeft,
    /// Above, on the right.
    TopRight,
    /// Below, on the left.
    BottomLeft,
    /// Below, on the right.
    BottomRight,
}

impl Quarter {
    /// All of them, in the order in which the game counts them.
    pub const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    fn any(random: &mut Random) -> Self {
        Self::ALL[random.index_between(0, 4) as usize]
    }
}

/// Where something has hit a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The place.
    pub place: Vec3,
    /// Where the surface faces, as a unit vector.
    pub normal: Vec3,
}

impl Decal {
    /// The decal of an effect that has hit something, with a random size, turn and quarter.
    pub fn of_effect(look: &material::Decal, hit: Hit, random: &mut Random) -> Self {
        let turn = -random.angle();
        let width = random.between(look.width[0], look.width[1]);
        let height = random.between(look.height[0], look.height[1]);
        let is_whole = look.flags & material::Decal::IS_WHOLE != 0;
        Self {
            place: hit.place,
            into: hit.normal,
            rotation: facing(-hit.normal) * Mat3::from_rotation_z(turn),
            size: Vec3::new(width, height, look.depth),
            quarter: (!is_whole).then(|| Quarter::any(random)),
        }
    }

    /// The same decal, as something sees it that is at a place in the world and takes it along.
    ///
    /// Its size stays that in the world.
    #[must_use]
    pub fn on(&self, thing: &Transform) -> Self {
        let back = thing.inverse();
        Self { place: back.point(self.place), rotation: back.rotation * self.rotation, ..*self }
    }
}

/// A rotation whose z axis points along `direction`. Where the other two point is up to the largest part of it.
pub fn facing(direction: Vec3) -> Mat3 {
    let forward = maths::direction(direction);
    let parts = forward.abs();
    let level = if parts.x <= parts.y && parts.x <= parts.z {
        Vec3::new(0.0, -forward.z, forward.y)
    } else if parts.y <= parts.x && parts.y <= parts.z {
        Vec3::new(-forward.z, 0.0, forward.x)
    } else {
        Vec3::new(-forward.y, forward.x, 0.0)
    };
    let side = maths::direction(maths::direction(level).cross(forward));
    Mat3::from_cols(maths::direction(side.cross(forward)), side, forward)
}

/// How the decals of an impact look, and their textures. Without textures there are none.
pub fn look<'a>(forms: &'a Forms, impact: &'a Impact) -> Option<(&'a TextureSet, material::Decal)> {
    let textures = &forms.get(impact.textures?)?.data;
    let look =
        if impact.uses_decal_of_textures { textures.decal.clone().unwrap_or_default() } else { impact.decal.clone() };
    Some((textures, look))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decals_face_the_surface() {
        for normal in [Vec3::X, -Vec3::Y, Vec3::Z, Vec3::new(0.6, 0.0, -0.8), Vec3::new(2.0, -1.0, 2.0) / 3.0] {
            let rotation = facing(-normal);
            assert!(rotation.z_axis.distance(-normal) < 1e-6);
            assert!((rotation.determinant() - 1.0).abs() < 1e-6, "{rotation} is no rotation");
            assert!(rotation.x_axis.dot(normal).abs() < 1e-6);
        }
    }

    #[test]
    fn decals_move_with_what_they_are_on() {
        let decal = Decal {
            place: Vec3::new(10.0, 2.0, 0.0),
            into: Vec3::X,
            rotation: facing(Vec3::X),
            size: Vec3::ONE,
            quarter: None,
        };
        // A box that is turned by a quarter and twice as large.
        let rotation = Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let thing = Transform { rotation, translation: Vec3::new(10.0, 0.0, 0.0), scale: 2.0 };
        let on = decal.on(&thing);
        assert!(on.place.distance(Vec3::X) < 1e-6);
        assert!(on.rotation.z_axis.distance(-Vec3::Y) < 1e-6);
        assert!(thing.point(on.place).distance(decal.place) < 1e-5);
    }
}
