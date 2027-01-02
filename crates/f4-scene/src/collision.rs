//! Turns the data that meshes have for the physics engine Havok into bodies for [`f4_physics`].
//!
//! Such data is a [`HavokSystem`](f4_formats::nif::object::HavokSystem) of a mesh. Its lengths are meters, and what
//! comes out is in the units of the game.
//!
//! [`blueprint`] also says which objects of a mesh go with which bodies. [`f4_world::body::Bodies`] are made from it.

mod fields;
mod ground;
mod joined;
mod joint;
mod layers;
mod mesh;
mod objects;
mod shape;
mod tagfile;
mod thing;

use f4_core::maths::Transform;
use f4_formats::{Result, hkx::Packfile};
use f4_physics::{
    Body, Filter, METER, Material, Motion, Pose, System,
    body::{Damping, Mass, TopSpeed},
};
use glam::{Mat3, Quat, Vec3};

pub use self::{joined::joined, objects::blueprint};

use self::{
    fields::{Fields, invalid},
    shape::Shapes,
};
pub use self::{
    ground::{ground, surface},
    layers::layers,
    thing::of_mesh,
};

/// Stands for no body, and for no motion.
const NONE: usize = 0x7fff_ffff;

/// Reads the bodies and joints in the data of a mesh, with the materials and shapes of the bodies.
///
/// # Errors
///
/// If it is no such data, or does not fit together.
pub fn system(data: &[u8]) -> Result<System> {
    let file = Packfile::read(data)?;
    let Some(system) = file.objects().find(|object| object.is_a("hknpPhysicsSystemData")) else {
        return Err(invalid(&file.root(), "there are no bodies"));
    };
    let system = Fields(system);
    let mut shapes = Shapes::default();
    let bodies = system.structs("bodyCinfos")?.map(|found| body(system, found?, &mut shapes));
    let bodies = bodies.collect::<Result<Vec<_>>>()?;
    let joints = system.structs("constraintCinfos")?.map(|found| joint::read(found?, bodies.len()));
    let joints = joints.collect::<Result<_>>()?;
    Ok(System { bodies, joints })
}

/// What the 32 bits stand for that files have for what something collides with.
pub fn filter(bits: u32) -> Filter {
    const LAYER: u32 = 0x7f;
    const PART: u32 = 0x1f;
    const IS_OFF: u32 = 1 << 14;
    const IS_LINKED: u32 = 1 << 15;
    Filter {
        layer: (bits & LAYER) as u8,
        part: (bits >> 8 & PART) as u8,
        group: (bits >> 16) as u16,
        is_linked: bits & IS_LINKED != 0,
        is_off: bits & IS_OFF != 0,
    }
}

fn body(system: Fields, body: Fields, shapes: &mut Shapes) -> Result<Body> {
    /// The kind of trigger that only notices what comes in. No file has another one.
    const NOTICES: usize = 2;
    const NO_PROPERTIES: usize = 0xffff;
    const REPORTS_HITS: i64 = 1 << 7;
    const STARTS_HELD: i64 = 1 << 16;

    let material = system.at("materials", body.number("materialId")?)?;
    let surface = Material {
        friction: material.real("dynamicFriction")?,
        bounce: material.real("restitution")?,
        ..Material::default()
    };
    let form = body.link("shape")?;
    let (shape, materials) = shapes.read(form, surface)?;
    let flags = body.integer("flags")?;
    let pose = Pose { position: body.vector("position")? * METER, rotation: body.rotation("orientation")? };
    let mut read = Body {
        shape,
        materials,
        pose,
        motion: Motion::Fixed,
        mass: Mass::default(),
        shape_mass: shape::mass(form)?,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: filter(body.number("collisionFilterInfo")? as u32),
        is_trigger: material.number("triggerType")? == NOTICES,
        reports_hits: flags & REPORTS_HITS != 0,
        starts_held: flags & STARTS_HELD != 0,
    };
    let motion = body.number("motionId")?;
    if motion != NONE {
        let motion = system.at("motionCinfos", motion)?;
        read.mass = mass(motion, pose)?;
        read.motion = if read.mass.kilograms > 0.0 { Motion::Dynamic } else { Motion::Keyframed };
        let properties = motion.number("motionPropertiesId")?;
        // Most of those that only the game moves have none.
        if properties != NO_PROPERTIES {
            let properties = system.at("motionProperties", properties)?;
            let [linear, angular] = ["linearDamping", "angularDamping"].map(|name| properties.real(name));
            read.damping = Damping { linear: linear?, angular: angular? };
            let [linear, angular] = ["maxLinearSpeed", "maxAngularSpeed"].map(|name| properties.real(name));
            read.top_speed = TopSpeed { linear: linear? * METER, angular: angular? };
        }
    }
    Ok(read)
}

/// The mass of a body that can move. If only the game moves it, it weighs nothing, but turns around its center all the
/// same.
fn mass(motion: Fields, pose: Pose) -> Result<Mass> {
    let inverse = motion.real("inverseMass")?;
    let body = Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
    let held = Mass {
        center: body.inverse().point(motion.vector("centerOfMassWorld")? * METER),
        axes: Mass::axes_in(pose.rotation, motion.rotation("orientation")?),
        ..Mass::default()
    };
    if inverse <= 0.0 {
        return Ok(held);
    }
    let inertia = motion.vector("inverseInertiaLocal")?;
    // Without an inertia around an axis, nothing turns it, as if it was endless.
    let inertia = Some(Vec3::from_array(inertia.to_array().map(f32::recip)) * METER * METER);
    Ok(Mass { kilograms: inverse.recip(), inertia, ..held })
}

/// A rotation that is one, also if a file has some that are not quite.
///
/// If only the last digits are off, they stay, as they can decide how bodies lie on each other.
fn unit(rotation: Quat) -> Quat {
    const ROUNDING: f32 = 1e-6;

    let squared = rotation.length_squared();
    if (squared - 1.0).abs() < ROUNDING {
        rotation
    } else if squared > 0.0 {
        rotation.normalize()
    } else {
        Quat::IDENTITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_are_taken_from_their_bits() {
        let all = Filter { layer: 127, part: 31, group: u16::MAX, is_linked: true, is_off: true };
        assert_eq!(filter(u32::MAX), all);
        assert_eq!(filter(0x0003_0201), Filter { layer: 1, part: 2, group: 3, ..Filter::default() });
        assert_eq!(filter(0x4000), Filter { is_off: true, ..Filter::default() });
        assert_eq!(filter(0x8000), Filter { is_linked: true, ..Filter::default() });
        // Nobody reads these bits.
        assert_eq!(filter(0x2080), Filter::default());
    }

    #[test]
    fn other_data_has_no_bodies() {
        assert!(system(b"something else").is_err());
    }
}
