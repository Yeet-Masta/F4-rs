//! What a piece of cloth is made of, as the file of a mesh has it.
//!
//! All numbers of particles, bones, colliders, rules and so on fit: whoever makes a [`Fabric`] has to see to it. Lengths
//! are in the units of the game.

use glam::{Affine3A, Vec3};

/// A piece of cloth, which any number of people can [wear](super::Cloth).
#[derive(Clone, Debug, Default)]
pub struct Fabric {
    /// What it is called.
    pub name: String,
    /// What moves. The cloth is between them.
    pub particles: Vec<Particle>,
    /// Where each particle is at first, in the space of who wears it.
    pub rest: Vec<Vec3>,
    /// The triangles between particles.
    pub triangles: Vec<Triangle>,
    /// What it cannot go through, such as legs.
    pub colliders: Vec<Collider>,
    /// What holds the particles together.
    pub rules: Vec<Rule>,
    /// How much faster it falls after each second.
    pub gravity: Vec3,
    /// Which part of its speed it loses in a second.
    pub damping: f32,
    /// How near colliders are noticed.
    pub tolerance: f32,
    /// What takes it along when somebody runs.
    pub carrier: Option<Carrier>,
    /// How many vertices each list has that exists only for operators.
    pub scratch: Vec<usize>,
    /// What can be done with it.
    pub operators: Vec<Operator>,
    /// Which operators make a step in which it falls, in their order.
    pub falling: Vec<usize>,
    /// Which make one in which it only follows the bones. Without them it always falls.
    pub following: Option<Vec<usize>>,
    /// For each bone of its skeleton, whether an operator has to know where it is.
    pub needs: Vec<bool>,
}

/// A point of cloth that has a mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// Its mass. Nothing but bones moves it if this is 0.
    pub mass: f32,
    /// How far colliders stay away.
    pub radius: f32,
    /// How much it sticks to them.
    pub friction: f32,
    /// Which colliders stop it, with a bit for each. Bit 30 stands for the 31st and all that follow.
    pub stopped_by: u32,
}

/// A triangle of cloth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triangle {
    /// The particles at its corners.
    pub corners: [u16; 3],
    /// Whether it faces the other way.
    pub is_flipped: bool,
}

/// Something that cloth cannot go through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collider {
    /// Its form.
    pub shape: ColliderShape,
    /// Where it is at first, in the space of who wears the cloth.
    pub rest: Affine3A,
    /// The bone that it hangs on, and its place in the space of that. Without one it never moves.
    pub bone: Option<(usize, Affine3A)>,
}

/// The form of a [`Collider`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColliderShape {
    /// All that is this near to the line between two points.
    Capsule {
        /// The ends of the line.
        ends: [Vec3; 2],
        /// The distance.
        radius: f32,
    },
    /// What is between two balls of different size, and the balls.
    Tapered {
        /// The middles of both. The small one comes first.
        ends: [Vec3; 2],
        /// Their sizes.
        radii: [f32; 2],
    },
}

/// A bone that passes some of its movement on to the particles, so that cloth does not lag too far behind.
///
/// How much depends on how fast the bone is: the lower part at the lower speed and below, the higher at the higher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carrier {
    /// The bone.
    pub bone: usize,
    /// For ways, if any are passed on. Speeds are in units in a second.
    pub moves: Option<Share>,
    /// For turns, if any are passed on. Speeds are in degrees in a second.
    pub turns: Option<Share>,
}

/// Which part of a movement a [`Carrier`] passes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    /// The lower and the higher speed.
    pub speeds: [f32; 2],
    /// The part that is passed on at each.
    pub parts: [f32; 2],
}

/// Where operators find vertices, or put them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buffer {
    /// The particles themselves.
    Particles,
    /// One of the lists that exist only for operators.
    Scratch(usize),
}

/// A part of a step.
#[derive(Clone, Debug)]
pub enum Operator {
    /// Puts vertices where the bones have them.
    Skin(Skin),
    /// Copies vertices.
    Copy {
        /// Where they come from.
        from: Buffer,
        /// Where they go.
        to: Buffer,
        /// The number of each in both.
        vertices: Vec<[u16; 2]>,
        /// Whether to copy which way they face, too.
        with_normals: bool,
    },
    /// Takes particles along that hang on bones.
    Hold {
        /// Where the vertices are.
        from: Buffer,
        /// Each vertex with its particle.
        particles: Vec<[u16; 2]>,
    },
    /// Lets time pass.
    Simulate {
        /// Into how many parts the time is cut.
        parts: u32,
        /// What to do in each part, in this order.
        order: Vec<Solve>,
    },
    /// Puts bones where triangles of the cloth are. This is how cloth gets to the eye: meshes hang on these bones.
    MoveBones {
        /// Where the corners of the triangles are.
        from: Buffer,
        /// The bones.
        bones: Vec<BoneOnTriangle>,
    },
}

/// What [`Operator::Simulate`] does to the particles one after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solve {
    /// Applies the rule with this number.
    Rule(usize),
    /// Keeps them out of the colliders.
    Colliders,
}

/// Vertices that follow bones.
#[derive(Clone, Debug)]
pub struct Skin {
    /// Where they go.
    pub to: Buffer,
    /// The bones, each with the place of the vertices in its space.
    pub bones: Vec<(usize, Affine3A)>,
    /// The vertices. Some are there more than once, always with the same values.
    pub vertices: Vec<SkinVertex>,
}

/// A vertex of a [`Skin`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinVertex {
    /// Its number.
    pub vertex: u16,
    /// Its place if no bone moves it.
    pub position: Vec3,
    /// Which way it faces then.
    pub normal: Vec3,
    /// Which of the skin's bones move it, and how much. Those that do not count have a weight of 0.
    pub weights: [(u16, f32); 4],
}

/// A bone that a triangle of cloth moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoneOnTriangle {
    /// The bone.
    pub bone: usize,
    /// The triangle.
    pub triangle: usize,
    /// Its place in the space of the triangle, which starts in the middle of that. The first two axes go from there to
    /// the first two corners, and the third is their cross product, so this space is stretched.
    pub offset: Affine3A,
}

/// Something that holds particles together.
#[derive(Clone, Debug)]
pub enum Rule {
    /// Pulls and pushes pairs towards their distance.
    Links(Vec<Link>),
    /// Pulls pairs together that are too far apart.
    StretchLinks(Vec<Link>),
    /// Does both, each with a distance and a stiffness of its own.
    BendLinks(Vec<BendLink>),
    /// As [`Self::Links`], for pairs that may also come closer.
    CompressibleLinks(Vec<CompressibleLink>),
    /// Keeps two triangles with a common side at their angle.
    Bends {
        /// The pairs of triangles.
        bends: Vec<Bend>,
        /// Whether the cloth was bent at rest. Otherwise it wants to be flat.
        has_rest: bool,
    },
    /// Keeps particles near the skin.
    Ranges {
        /// Where the vertices of the skin are.
        skin: Buffer,
        /// The particles.
        ranges: Vec<Range>,
        /// How strongly they are pulled back.
        stiffness: f32,
        /// Whether the distances along the normal count.
        has_normals: bool,
    },
    /// Keeps particles on one side of planes that hang on bones.
    Planes(Vec<BonePlane>),
    /// Keeps the form of a thick piece.
    Volume(Volume),
}

/// Two particles and how far apart they want to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    /// The particles.
    pub particles: [u16; 2],
    /// Their distance.
    pub length: f32,
    /// How much of a difference is taken away at once.
    pub stiffness: f32,
}

/// A link of [`Rule::BendLinks`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendLink {
    /// The particles.
    pub particles: [u16; 2],
    /// Below this distance they are pushed apart.
    pub shortest: f32,
    /// Above this distance they are pulled together.
    pub longest: f32,
    /// How strongly they are pushed.
    pub push: f32,
    /// How strongly they are pulled.
    pub pull: f32,
}

/// A link of [`Rule::CompressibleLinks`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompressibleLink {
    /// The particles.
    pub particles: [u16; 2],
    /// Their distance.
    pub length: f32,
    /// How near they may come.
    pub shortest: f32,
    /// How much of a difference is taken away at once.
    pub stiffness: f32,
}

/// Two triangles with a common side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// The particles at the four corners.
    pub particles: [u16; 4],
    /// How much each corner counts.
    pub weights: [f32; 4],
    /// How strongly they go back.
    pub stiffness: f32,
    /// How much they are bent at rest.
    pub rest: f32,
}

/// A particle that stays near a vertex of the skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// The particle.
    pub particle: u16,
    /// The vertex.
    pub vertex: u16,
    /// How far away it can be.
    pub distance: f32,
    /// How far it can go along the normal of the vertex: the least and the most.
    pub along_normal: [f32; 2],
}

/// A particle that stays on one side of a plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BonePlane {
    /// The particle.
    pub particle: u16,
    /// The bone that the plane hangs on.
    pub bone: usize,
    /// The normal of the plane in the space of the bone.
    pub normal: Vec3,
    /// What is added to the distance along the normal to get that from the plane.
    pub offset: f32,
    /// How strongly the particle is pushed back.
    pub stiffness: f32,
}

/// A thick piece of cloth, which has a place and a turn of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Volume {
    /// What its place follows from.
    pub frame: Vec<VolumePoint>,
    /// What it moves.
    pub moved: Vec<VolumePoint>,
}

/// A particle of a [`Volume`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumePoint {
    /// The particle.
    pub particle: u16,
    /// Where it is in the piece.
    pub place: Vec3,
    /// How much it counts for the frame, or how strongly it is moved.
    pub weight: f32,
}

impl Rule {
    /// How much of its stiffness is left in one of the parts that a step is cut into, which count from 0.
    ///
    /// `slowdown` is how many times slower than usual time passes, or 1. All rules are made for whole steps, and would
    /// make cloth too stiff if they were applied more often.
    pub fn softened(&self, part: u32, parts: u32, slowdown: f32) -> f32 {
        const EXPONENT: f32 = -1.725;
        if parts == 1 && slowdown == 1.0 {
            return 1.0;
        }
        match self {
            // These must have their way at the end of a step, and only then.
            Self::Ranges { .. } | Self::Planes(_) => f32::from(part + 1 == parts),
            Self::Links(_)
            | Self::StretchLinks(_)
            | Self::BendLinks(_)
            | Self::CompressibleLinks(_)
            | Self::Bends { .. }
            | Self::Volume(_) => (parts as f32 * slowdown).powf(EXPONENT),
        }
    }
}

impl Operator {
    /// The bones that it moves.
    pub fn moved_bones(&self) -> impl Iterator<Item = usize> {
        let bones = if let Self::MoveBones { bones, .. } = self { &bones[..] } else { &[] };
        bones.iter().map(|bone| bone.bone)
    }
}

#[cfg(test)]
mod tests {
    use super::Rule;
    use crate::cloth::Buffer;

    #[test]
    fn rules_get_softer_with_the_parts_of_a_step() {
        let links = Rule::Links(Vec::new());
        assert_eq!(links.softened(0, 1, 1.0), 1.0);
        // 2 to the power of -1.725, by a calculator.
        assert!((links.softened(0, 2, 1.0) - 0.302_499).abs() < 1e-5);
        assert_eq!(links.softened(0, 2, 2.0), links.softened(3, 4, 1.0));

        let ranges = Rule::Ranges { skin: Buffer::Particles, ranges: Vec::new(), stiffness: 1.0, has_normals: false };
        for rule in [ranges, Rule::Planes(Vec::new())] {
            assert_eq!([0, 1, 2].map(|part| rule.softened(part, 3, 1.0)), [0.0, 0.0, 1.0]);
        }
    }
}
