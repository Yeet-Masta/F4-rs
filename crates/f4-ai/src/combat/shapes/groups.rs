//! Several shapes that together say where something may be.

use super::Shape;

/// Shapes that are asked together, such as the areas in which somebody looks for a way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// The shapes, in the order in which they were added.
    pub members: Vec<Member>,
}

/// One shape of a [`Group`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    /// Who added it. Several can have the same number, and go together.
    pub id: u16,
    /// What has to overlap it.
    pub shape: Shape,
    /// Whether it is the other way around: a shape fits if it does *not* overlap this one.
    pub is_forbidden: bool,
}

impl Member {
    /// Whether a shape overlaps this one, or does not if it is forbidden.
    fn fits(&self, shape: &Shape) -> bool {
        self.shape.overlaps(shape) != self.is_forbidden
    }
}

impl Group {
    /// Whether a shape fits all members. It does if there are none.
    pub fn fits_all(&self, shape: &Shape) -> bool {
        self.members.iter().all(|member| member.fits(shape))
    }

    /// Whether a shape fits at least one member. It does not if there are none.
    pub fn fits_any(&self, shape: &Shape) -> bool {
        self.members.iter().any(|member| member.fits(shape))
    }

    /// Takes away all members with a number.
    pub fn remove(&mut self, id: u16) {
        self.members.retain(|member| member.id != id);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use glam::Vec3;

    use super::{Group, Member};
    use crate::combat::shapes::{Shape, Solid};

    fn ball(x: f32, radius: f32) -> Shape {
        Solid::Ball(Sphere { center: Vec3::X * x, radius }).into()
    }

    #[test]
    fn forbidden_shapes_are_to_be_left_out() {
        let mut ring = Group {
            members: vec![
                Member { id: 1, shape: ball(0.0, 10.0), is_forbidden: false },
                Member { id: 2, shape: ball(0.0, 5.0), is_forbidden: true },
            ],
        };
        assert!(ring.fits_all(&ball(8.0, 1.0)));
        assert!(!ring.fits_all(&ball(0.0, 1.0)) && ring.fits_any(&ball(0.0, 1.0)));
        ring.remove(2);
        assert!(ring.fits_all(&ball(0.0, 1.0)));
    }

    #[test]
    fn everything_fits_an_empty_group() {
        let nothing = Group::default();
        assert!(nothing.fits_all(&ball(0.0, 1.0)) && !nothing.fits_any(&ball(0.0, 1.0)));
    }
}
