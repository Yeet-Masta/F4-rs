//! What of the world debris falls on, and in which form its solver gets it.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use f4_core::maths::{Plane, Transform};
use f4_physics::{
    BodyKey, Bounds, Filter, Layers, Polyhedron, Pose, Shape,
    debris::{Form, Obstacle, ObstacleId, Surface},
    shape::{Heights, Mesh},
};
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

/// A body near debris.
#[derive(Clone, Copy, Debug)]
pub struct Near<'a> {
    /// Which one it is.
    pub key: BodyKey,
    /// Its form.
    pub shape: &'a Arc<Shape>,
    /// Where it is, and its size.
    pub place: Transform,
    /// Where it was in the last frame, if it is a body that moves.
    pub last_place: Transform,
    /// What it collides with.
    pub filter: Filter,
    /// Whether it only notices what comes into it.
    pub is_trigger: bool,
    /// Whether questions find it. Those who are alive can have bodies that they do not.
    pub is_shown: bool,
}

/// The bodies around debris. Whoever has the world of physics implements it.
pub trait Surroundings {
    /// Calls `each` for every body whose box touches `bounds`, in an order that is the same in each run.
    fn each_body(&self, bounds: Bounds, each: &mut dyn FnMut(Near<'_>));
}

/// Shapes that were turned into what the solver wants. Those that nothing was near to for a while are forgotten.
#[derive(Debug, Default)]
pub struct Shapes {
    /// By the address of a shape and its size. The shape is kept, so that no other one gets its address.
    known: HashMap<(usize, u32), Known>,
    frame: u32,
}

#[derive(Debug)]
struct Known {
    parts: Arc<[Solid]>,
    _shape: Arc<Shape>,
    last_used: u32,
}

/// A solid part of a shape.
#[derive(Clone, Debug)]
pub struct Solid {
    /// Its form.
    pub form: Form,
    /// Where it is in the shape.
    pub pose: Pose,
    /// The box around it, in its own space.
    bounds: Bounds,
}

/// From this radius on, the edges of flat shapes count as round. It is that of the space that a ball of debris has.
const ROUND: f32 = super::RADIUS;

impl Near<'_> {
    /// Whether debris can touch it.
    pub fn is_solid(&self) -> bool {
        /// Of the layers from 12 on, these.
        const LAYERS: u64 = 0xff83_3c3e_2000;
        /// Things that one can see through.
        const TRANSPARENT: u8 = 3;

        let Self { shape, filter, is_trigger, is_shown, .. } = *self;
        let layer = filter.layer;
        let counts = layer <= 11 || LAYERS.checked_shr(layer.into()).is_some_and(|bits| bits & 1 == 1);
        let is_body_part = matches!(layer, Layers::BIPED | Layers::BIPED_ALONE);
        let is_pane = layer == TRANSPARENT && matches!(&**shape, Shape::Convex { sides, .. } if !sides.is_empty());
        counts && !is_trigger && !filter.is_off && (is_shown || is_body_part) && !is_pane
    }
}

impl Shapes {
    /// Everything that debris in some boxes can touch.
    pub fn obstacles(&mut self, surroundings: &dyn Surroundings, boxes: &[Bounds]) -> Vec<Obstacle> {
        /// How many frames a shape is kept that is not used.
        const KEPT: u32 = 600;

        self.frame = self.frame.wrapping_add(1);
        let (mut obstacles, mut seen) = (Vec::new(), HashSet::new());
        let mut add = |body: Near<'_>| {
            if !body.is_solid() || !seen.insert(body.key) {
                return;
            }
            for (part, solid) in (0..).zip(&*self.of(body.shape, body.place.scale)) {
                let id = ObstacleId { thing: body.key.data().as_ffi(), part };
                obstacles.push(solid.at(id, &body.place, &body.last_place));
            }
        };
        boxes.iter().for_each(|&bounds| surroundings.each_body(bounds, &mut add));
        let frame = self.frame;
        self.known.retain(|_, known| frame.wrapping_sub(known.last_used) <= KEPT);
        obstacles
    }

    fn of(&mut self, shape: &Arc<Shape>, scale: f32) -> Arc<[Solid]> {
        let known = self.known.entry((Arc::as_ptr(shape).addr(), scale.to_bits())).or_insert_with(|| Known {
            parts: solids(shape, scale).into(),
            _shape: Arc::clone(shape),
            last_used: 0,
        });
        known.last_used = self.frame;
        Arc::clone(&known.parts)
    }
}

impl Solid {
    fn new(form: Form, pose: Pose, bounds: Bounds) -> Self {
        Self { form, pose, bounds }
    }

    fn still(form: Form, bounds: Bounds) -> Self {
        Self::new(form, Pose::default(), bounds)
    }

    /// Puts it into the world with its body.
    fn at(&self, id: ObstacleId, place: &Transform, last_place: &Transform) -> Obstacle {
        let with = |body: &Transform| Pose {
            position: body.translation + body.rotation * self.pose.position,
            rotation: (Quat::from_mat3(&body.rotation) * self.pose.rotation).normalize(),
        };
        let pose = with(place);
        let bounds = Bounds::around(self.bounds.corners().map(|corner| pose.position + pose.rotation * corner));
        // What does not move is in the same place to the last bit.
        let last_pose = if place == last_place { pose } else { with(last_place) };
        Obstacle { id, form: self.form.clone(), pose, last_pose, bounds }
    }

    /// Everything that is near a line.
    fn capsule([one, other]: [Vec3; 2], radius: f32) -> Self {
        let middle = (one + other) * 0.5;
        let half = one - middle;
        let half_length = half.length();
        let rotation = half.try_normalize().map_or(Quat::IDENTITY, |way| Quat::from_rotation_arc(Vec3::X, way));
        let bounds = Bounds::around([Vec3::X * half_length, Vec3::X * -half_length]).grown(radius);
        Self::new(Form::Capsule { half_length, radius }, Pose { position: middle, rotation }, bounds)
    }

    fn surface(points: Vec<Vec3>, triangles: Vec<[u32; 3]>, scale: f32) -> Self {
        let bounds = Bounds::around(points.iter().map(|&point| point * scale));
        Self::still(Form::Surface { surface: Arc::new(Surface::new(points, triangles)), scale }, bounds)
    }
}

/// The solid parts of a shape in some size.
pub fn solids(shape: &Shape, scale: f32) -> Vec<Solid> {
    let mut found = Vec::new();
    add(shape, &Transform { scale, ..Transform::IDENTITY }, &mut found);
    found
}

fn add(shape: &Shape, place: &Transform, found: &mut Vec<Solid>) {
    let first = found.len();
    let scale = place.scale;
    match shape {
        Shape::Sphere { center, radius } => {
            let radius = radius * scale;
            let pose = Pose { position: *center * scale, ..Pose::default() };
            found.push(Solid::new(Form::Ball { radius }, pose, Bounds::around([Vec3::ZERO]).grown(radius)));
        }
        Shape::Capsule { ends, radius } => {
            // The thin block inside does not count.
            let radius = radius * Shape::ROUND_PART_OF_CAPSULE * scale;
            found.push(Solid::capsule(ends.map(|end| end * scale), radius));
        }
        Shape::Convex { points, sides, radius, .. } => add_convex(points, sides, *radius, scale, found),
        Shape::Mesh(mesh) => {
            for part in &mesh.solids {
                add(&part.shape, &(Transform { scale, ..Transform::IDENTITY } * part.place), found);
            }
            found.extend(mesh_surface(mesh, scale));
        }
        Shape::Heights(heights) => found.push(ground(heights, scale)),
        Shape::Compound(parts) => {
            for part in parts {
                add(&part.shape, &(Transform { scale, ..Transform::IDENTITY } * part.place), found);
            }
        }
    }
    // All of these are in the space of the part. It may be turned and somewhere else in the whole.
    if place.translation != Vec3::ZERO || place.rotation != Mat3::IDENTITY {
        let turned = Quat::from_mat3(&place.rotation);
        for solid in &mut found[first..] {
            solid.pose = Pose {
                position: place.translation + turned * solid.pose.position,
                rotation: (turned * solid.pose.rotation).normalize(),
            };
        }
    }
}

fn add_convex(points: &[Vec3], sides: &[Plane], radius: f32, scale: f32, found: &mut Vec<Solid>) {
    let points: Vec<_> = points.iter().map(|&point| point * scale).collect();
    let radius = radius * scale;
    let sides: Vec<_> = if sides.is_empty() {
        let Some(hull) = Polyhedron::around(&points) else { return add_flat(&points, radius, found) };
        hull.sides().collect()
    } else {
        sides.iter().map(|side| Plane { distance: side.distance * scale, ..*side }).collect()
    };
    let sides = sides.iter().map(|side| Plane { distance: side.distance + radius, ..*side }).collect();
    found.push(Solid::still(Form::Solid(sides), Bounds::around(points).grown(radius)));
}

/// Adds what is around a flat shape: both of its sides, and its edges if they are thick.
fn add_flat(points: &[Vec3], radius: f32, found: &mut Vec<Solid>) {
    let Some((rim, normal)) = rim(points) else { return };
    let count = rim.len() as u32;
    let faces = [1.0, -1.0].into_iter().flat_map(|side| rim.iter().map(move |&point| point + normal * (side * radius)));
    let triangles =
        (2..count).flat_map(|corner| [[0, corner - 1, corner], [count, count + corner, count + corner - 1]]);
    found.push(Solid::surface(faces.collect(), triangles.collect(), 1.0));
    if radius > ROUND {
        let next = rim.iter().cycle().skip(1);
        found.extend(rim.iter().zip(next).map(|(&one, &other)| Solid::capsule([one, other], radius)));
    }
}

/// The corners around points that lie on a plane, counterclockwise as seen from its front, and where that faces. Nothing if
/// they are on one line.
fn rim(points: &[Vec3]) -> Option<(Vec<Vec3>, Vec3)> {
    let &first = points.first()?;
    let farthest = |measure: &dyn Fn(Vec3) -> f32| {
        points.iter().copied().max_by(|&one, &other| measure(one).total_cmp(&measure(other)))
    };
    let second = farthest(&|point| point.distance_squared(first))?;
    let third = farthest(&|point| (second - first).cross(point - first).length_squared())?;
    let normal = (second - first).cross(third - first).try_normalize()?;
    let (across, up) = normal.any_orthonormal_pair();
    let mut flat: Vec<_> =
        points.iter().map(|&point| ((point - first).dot(across), (point - first).dot(up), point)).collect();
    flat.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1)));
    flat.dedup_by(|one, other| one.2 == other.2);
    // Andrew's way around: first along the lower side, then back along the upper one.
    let half = |points: &mut dyn Iterator<Item = (f32, f32, Vec3)>| {
        let mut chain: Vec<(f32, f32, Vec3)> = Vec::new();
        for point in points {
            while let [.., a, b] = chain[..]
                && (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0) <= 0.0
            {
                chain.pop();
            }
            chain.push(point);
        }
        chain.pop();
        chain
    };
    let lower = half(&mut flat.iter().copied());
    let upper = half(&mut flat.iter().rev().copied());
    // The pair of axes may be a left hand.
    let mut rim: Vec<_> = lower.into_iter().chain(upper).map(|(_, _, point)| point).collect();
    if across.cross(up).dot(normal) < 0.0 {
        rim.reverse();
    }
    (rim.len() > 2).then_some((rim, normal))
}

fn mesh_surface(mesh: &Mesh, scale: f32) -> Option<Solid> {
    let triangles: Vec<_> = mesh.triangles.iter().map(|triangle| triangle.corners).collect();
    (!triangles.is_empty()).then(|| Solid::surface(mesh.points.clone(), triangles, scale))
}

/// Ground as triangles: two for each square, which is cut along the other diagonal from one square to the next.
fn ground(heights: &Heights, scale: f32) -> Solid {
    let width = heights.width.max(1);
    let place = |(index, &height): (usize, &f32)| {
        let (x, y) = (index as u32 % width, index as u32 / width);
        Vec3::new(x as f32 * heights.spacing.x, y as f32 * heights.spacing.y, height)
    };
    let points: Vec<_> = heights.heights.iter().enumerate().map(place).collect();
    let rows = points.len() as u32 / width;
    let squares = (1..rows).flat_map(|y| (1..width).map(move |x| (x - 1, y - 1)));
    let triangles = squares.flat_map(|(x, y)| {
        let [here, east] = [0, 1].map(|east| y * width + x + east);
        let [north, across] = [here + width, east + width];
        if (x + y) % 2 == 1 {
            [[here, east, north], [north, east, across]]
        } else {
            [[here, across, north], [here, east, across]]
        }
    });
    Solid::surface(points, triangles.collect(), scale)
}
