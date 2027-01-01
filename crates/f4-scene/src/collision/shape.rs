//! The shapes of bodies.

use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Arc,
};

use f4_core::maths::{Plane, Transform};
use f4_formats::Result;
use f4_physics::{Filter, METER, Material, Shape, shape::Part};
use glam::Vec3;

use super::{
    fields::{Fields, invalid},
    filter, mesh,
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
    /// Those that something has.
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
    /// The place of a surface, which is added if it is new.
    fn add(&mut self, surface: Surface) -> Result<u16, &'static str> {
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
    Ok(Surface { number: shape.number("userData")? as u32, filter: None })
}

/// The list of surfaces that is attached to a shape.
fn surface_list(shape: Fields<'_>) -> Result<Option<Fields<'_>>> {
    const KEY: usize = 0xf601;
    let Some(properties) = shape.optional_link("properties")? else { return Ok(None) };
    for entry in properties.structs("entries")? {
        let entry = entry?;
        if entry.number("key")? == KEY {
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
        "hknpCapsuleShape" => Shape::Capsule { ends: [shape.vector("a")? * METER, shape.vector("b")? * METER], radius },
        "hknpConvexShape" => Shape::Convex { points: corners(shape)?, sides: Vec::new(), radius },
        "hknpConvexPolytopeShape" => Shape::Convex { points: corners(shape)?, sides: sides(shape)?, radius },
        _ => return Err(invalid(&shape.0, "this shape is not known")),
    })
}

/// The corners of a solid shape.
fn corners(shape: Fields) -> Result<Vec<Vec3>> {
    let mut points = shape.points("vertices")?;
    // The last one is repeated until there are a multiple of four.
    points.dedup();
    if points.is_empty() { Err(invalid(&shape.0, "a shape without corners")) } else { Ok(points) }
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
        Shape::Capsule { ends, .. } => Shape::Capsule { ends: ends.map(stretch), radius },
        Shape::Convex { mut points, mut sides, .. } => {
            for point in &mut points {
                *point = stretch(*point);
            }
            for side in &mut sides {
                let normal = side.normal / size;
                let length = normal.length();
                let normal = normal / length;
                *side = Plane { normal, distance: side.distance / length + normal.dot(moved) };
            }
            Shape::Convex { points, sides, radius }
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
