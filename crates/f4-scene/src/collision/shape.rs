//! The shapes of bodies.

use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Arc,
};

use f4_core::maths::{Plane, Transform};
use f4_formats::Result;
use f4_physics::{
    Filter, METER, Material, Shape,
    body::Mass,
    shape::{Corners, Part},
};
use glam::{Quat, Vec3};

use super::{
    fields::{Fields, invalid},
    filter, mesh, unit,
};

/// Shapes that have been read, so that bodies with the same one share it.
#[derive(Default)]
pub struct Shapes {
    /// By the places of the objects in the file, with the surfaces that their parts name.
    known: HashMap<usize, (Arc<Shape>, Vec<Surface>)>,
}

/// What a part or a triangle has of its own in a [`Material`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Surface {
    /// The hash of its name.
    number: u32,
    /// What it collides with.
    filter: Option<Filter>,
}

/// The surfaces of a body that parts and triangles name by their places here.
#[derive(Clone, Debug)]
pub struct Surfaces<'a> {
    /// The list that the shape itself has. Triangles and parts have numbers in it.
    own: Option<Fields<'a>>,
    /// Those that something has. The first is that of the whole shape.
    found: Vec<Surface>,
}

impl Shapes {
    /// A shape and the materials that its parts and triangles name. `like` has all else of these materials.
    pub fn read(&mut self, shape: Fields, like: Material) -> Result<(Arc<Shape>, Vec<Material>)> {
        let (shape, surfaces) = match self.known.entry(shape.0.place()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => {
                let mut surfaces = Surfaces { own: None, found: vec![surface(shape)?] };
                let (read, _) = read(shape, &mut surfaces)?;
                new.insert((Arc::new(read), surfaces.found))
            }
        };
        let material = |&Surface { number, filter }: &Surface| Material { surface: number, filter, ..like };
        Ok((Arc::clone(shape), surfaces.iter().map(material).collect()))
    }
}

impl<'a> Surfaces<'a> {
    /// The place of a surface, which is added if it is new. What has none gets that of the whole shape.
    fn add(&mut self, mut surface: Surface) -> Result<u16, &'static str> {
        if let (0, Some(whole)) = (surface.number, self.found.first()) {
            surface.number = whole.number;
        }
        let place = self.found.iter().position(|&known| known == surface).unwrap_or_else(|| {
            self.found.push(surface);
            self.found.len() - 1
        });
        u16::try_from(place).map_err(|_| "there are too many surfaces")
    }

    /// The place of the surface with a number in the list of the shape, or nothing if the shape does not say so.
    pub fn listed(&mut self, number: u16) -> Result<Option<u16>> {
        /// Stands for no surface.
        const NONE: u16 = u16::MAX;
        let Some(list) = self.own.filter(|_| number != NONE) else { return Ok(None) };
        if list.list("MaterialA")?.is_empty() {
            return Ok(None);
        }
        let surface = list.at("MaterialA", number.into())?;
        let filter = filter(surface.number("uiFilterInfo")? as u32);
        let surface = Surface { number: surface.number("uiMaterialCRC")? as u32, filter: Some(filter) };
        self.add(surface).map(Some).map_err(|problem| invalid(&list.0, problem))
    }

    /// Lets `read` use the list of a shape.
    fn with_list_of<T>(&mut self, shape: Fields<'a>, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let outer = std::mem::replace(&mut self.own, surface_list(shape)?);
        let read = read(self);
        self.own = outer;
        read
    }
}

/// The surface of a shape that has only one. There is room for 64 bits, and a hash has 32.
fn surface(shape: Fields) -> Result<Surface> {
    let number = match shape.number("userData")? as u32 {
        // Some solids in another size leave this to what they are made from.
        0 if shape.0.class_name() == "hknpScaledConvexShape" => shape.link("coreShape")?.number("userData")? as u32,
        number => number,
    };
    Ok(Surface { number, filter: None })
}

/// The list of surfaces that is attached to a shape.
fn surface_list(shape: Fields<'_>) -> Result<Option<Fields<'_>>> {
    const KEY: usize = 0xf601;
    property(shape, KEY)
}

/// What a shape weighs if a cubic meter of it weighs 1 kg, if the file says so. Only solid shapes with sides do.
pub fn mass(shape: Fields) -> Result<Option<Mass>> {
    const KEY: usize = 0xf100;
    let Some(known) = property(shape, KEY)? else { return Ok(None) };
    let known = known.link("compressedMassProperties")?;
    let four = |name: &str| {
        let numbers = known.numbers(name, i16::from_le_bytes)?;
        numbers.try_into().map_err(|_| invalid(&known.0, &format!("{name} has not four numbers")))
    };
    Ok(Some(Mass {
        kilograms: known.real("mass")?,
        center: packed_vector(four("centerOfMass")?) * METER,
        inertia: Some(packed_vector(four("inertia")?) * METER * METER),
        axes: packed_rotation(four("majorAxisSpace")?),
    }))
}

/// Three numbers with 16 bits each, and what they are multiplied with.
fn packed_vector([x, y, z, factor]: [i16; 4]) -> Vec3 {
    // The factor is the upper half of a number with 32 bits, and the others are meant to be upper halves, too.
    let factor = f32::from_bits(u32::from(factor.cast_unsigned()) << 16);
    Vec3::from_array([x, y, z].map(|part| (i32::from(part) << 16) as f32)) * factor
}

/// A rotation, whose numbers begin at the lowest one that 16 bits can have.
fn packed_rotation(parts: [i16; 4]) -> Quat {
    /// Stands for 0.
    const MIDDLE: i32 = 1 << 15;
    unit(Quat::from_array(parts.map(|part| (i32::from(part.cast_unsigned()) - MIDDLE) as f32)))
}

/// Something that is attached to a shape under a number.
fn property(shape: Fields<'_>, key: usize) -> Result<Option<Fields<'_>>> {
    let Some(properties) = shape.optional_link("properties")? else { return Ok(None) };
    for entry in properties.structs("entries")? {
        let entry = entry?;
        if entry.number("key")? == key {
            return entry.optional_link("object");
        }
    }
    Ok(None)
}

/// Reads a shape, and the place of its surface if it has only one.
fn read<'a>(shape: Fields<'a>, surfaces: &mut Surfaces<'a>) -> Result<(Shape, u16)> {
    let problem = |problem: &str| invalid(&shape.0, problem);
    let read = match shape.0.class_name() {
        "hknpCompressedMeshShape" => {
            return Ok((Shape::Mesh(surfaces.with_list_of(shape, |surfaces| mesh::read(shape, surfaces))?), 0));
        }
        "hknpStaticCompoundShape" | "hknpDynamicCompoundShape" => {
            let parts = surfaces.with_list_of(shape, |surfaces| parts(shape, surfaces))?;
            return Ok((Shape::Compound(parts), 0));
        }
        "hknpScaledConvexShape" => stretched(shape)?,
        _ => solid(shape)?,
    };
    let material = surfaces.add(surface(shape)?).map_err(problem)?;
    Ok((read, material))
}

/// Reads a shape that is one solid piece.
fn solid(shape: Fields) -> Result<Shape> {
    let radius = shape.real("convexRadius")? * METER;
    Ok(match shape.0.class_name() {
        "hknpSphereShape" => {
            let center = shape.points("vertices")?.first().copied();
            Shape::Sphere { center: center.ok_or_else(|| invalid(&shape.0, "a ball without a center"))?, radius }
        }
        "hknpCapsuleShape" => Shape::Capsule {
            ends: [shape.vector("a")? * METER, shape.vector("b")? * METER],
            radius: radius / Shape::ROUND_PART_OF_CAPSULE,
        },
        "hknpConvexShape" => Shape::Convex { points: points(shape)?.0, sides: Vec::new(), corners: Vec::new(), radius },
        "hknpConvexPolytopeShape" => {
            let (points, places) = points(shape)?;
            Shape::Convex { points, sides: sides(shape)?, corners: corners(shape, &places)?, radius }
        }
        _ => return Err(invalid(&shape.0, "this shape is not known")),
    })
}

/// The corners of a solid shape, and for each that the file has its place among them.
///
/// Files repeat the last one until there are a multiple of four.
fn points(shape: Fields) -> Result<(Vec<Vec3>, Vec<u16>)> {
    let (mut points, mut places) = (Vec::new(), Vec::new());
    for point in shape.points("vertices")? {
        if points.last() != Some(&point) {
            points.push(point);
        }
        let place = u16::try_from(points.len() - 1);
        places.push(place.map_err(|_| invalid(&shape.0, "there are too many corners"))?);
    }
    if points.is_empty() { Err(invalid(&shape.0, "a shape without corners")) } else { Ok((points, places)) }
}

/// The corners of each side. `places` says where those of the file are among the points.
fn corners(shape: Fields, places: &[u16]) -> Result<Vec<Corners>> {
    let indices = shape.numbers("indices", u8::from_le_bytes)?;
    let side = |face: Result<Fields>| {
        let face = face?;
        let (first, count) = (face.number("firstIndex")?, face.number("numIndices")?);
        let place = |&index: &u8| places.get(usize::from(index)).copied();
        let corners = indices.get(first..first + count).and_then(|own| own.iter().map(place).collect::<Option<_>>());
        Ok(Corners {
            corners: corners.ok_or_else(|| invalid(&shape.0, "a side with corners that are not there"))?,
            spread: face.number("minHalfAngle")? as u8,
        })
    };
    shape.structs("faces")?.map(side).collect()
}

/// The sides of a solid shape.
fn sides(shape: Fields) -> Result<Vec<Plane>> {
    let count = shape.list("faces")?.len();
    let side = |value: f4_formats::hkx::Value| {
        let plane = value.as_vector()?;
        Some(Plane { normal: plane.truncate(), distance: -plane.w * METER })
    };
    // There are more planes than sides, to have a multiple of four.
    let sides = shape.list("planes")?.iter().take(count).map(side).collect::<Option<Vec<_>>>();
    sides.ok_or_else(|| invalid(&shape.0, "a side without a plane"))
}

/// Reads a solid shape in another size, which can be different along each axis.
fn stretched(shape: Fields) -> Result<Shape> {
    let size = shape.vector("scale")?;
    let moved = shape.vector("translation")? * METER;
    let radius = shape.real("convexRadius")? * METER;
    if size.cmpeq(Vec3::ZERO).any() {
        return Err(invalid(&shape.0, "a shape without a size"));
    }
    let stretch = |point: Vec3| point * size + moved;
    Ok(match solid(shape.link("coreShape")?)? {
        Shape::Sphere { center, .. } => Shape::Sphere { center: stretch(center), radius },
        Shape::Capsule { ends, .. } => {
            Shape::Capsule { ends: ends.map(stretch), radius: radius / Shape::ROUND_PART_OF_CAPSULE }
        }
        Shape::Convex { mut points, mut sides, corners, .. } => {
            for point in &mut points {
                *point = stretch(*point);
            }
            for side in &mut sides {
                let normal = side.normal / size;
                let length = normal.length();
                let normal = normal / length;
                *side = Plane { normal, distance: side.distance / length + normal.dot(moved) };
            }
            let corners = corners.into_iter().map(|corners| corners.stretched(size)).collect();
            Shape::Convex { points, sides, corners, radius }
        }
        Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => {
            return Err(invalid(&shape.0, "only solid shapes can be stretched"));
        }
    })
}

/// The parts of a compound.
fn parts<'a>(shape: Fields<'a>, surfaces: &mut Surfaces<'a>) -> Result<Vec<Part>> {
    let instances = shape.link("instances")?.structs("elements")?;
    let mut parts = Vec::with_capacity(instances.len());
    let mut known = HashMap::new();
    for instance in instances {
        let instance = instance?;
        let size = instance.vector("scale")?;
        if size != Vec3::splat(size.x) {
            return Err(invalid(&instance.0, "a part with another size along each axis"));
        }
        let place = Transform { scale: size.x, ..instance.place("transform")? };
        let inner = instance.link("shape")?;
        if inner.0.is_a("hknpCompoundShape") {
            // No file has this, and a broken one could go on without an end.
            return Err(invalid(&inner.0, "a compound in another one"));
        }
        let (shape, own) = if let Some(known) = known.get(&inner.0.place()) {
            Clone::clone(known)
        } else {
            let (shape, material) = read(inner, surfaces)?;
            let read = (Arc::new(shape), material);
            known.insert(inner.0.place(), read.clone());
            read
        };
        let tag = instance.number("shapeTag")? as u16;
        parts.push(Part { shape, place, material: surfaces.listed(tag)?.unwrap_or(own) });
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_numbers_are_unpacked() {
        // 0x3f80 is the upper half of 1, and 0x3000 that of 2⁻³¹.
        assert_eq!(packed_vector([1, -2, 0, 0x3f80]), Vec3::new(65_536.0, -131_072.0, 0.0));
        assert_eq!(packed_vector([i16::MAX, i16::MIN, 1 << 14, 0x3000]), Vec3::new(32_767.0 / 32_768.0, -1.0, 0.5));
        assert_eq!(packed_rotation([i16::MIN, i16::MIN, i16::MIN, -1]), Quat::from_xyzw(0.0, 0.0, 0.0, 1.0));
        let turned = packed_rotation([i16::MIN, -2_768, i16::MIN, -2_768]);
        assert!(turned.abs_diff_eq(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), 1e-6), "{turned}");
    }
}
