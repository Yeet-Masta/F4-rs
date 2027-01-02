//! Bodies that stand where they are, and the questions about them.

use std::{cmp::Ordering, sync::Arc};

use f4_core::maths::Transform;
use glam::Mat3;
use slotmap::SlotMap;

use crate::{
    BodyKey, Layers, SystemKey,
    body::{Filter, Pose, System},
    cast::Line,
    distance::Hull,
    form::{Form, Forms, Piece, Search},
    layers::Groups,
    query::{Hit, Near, Ray, Sought, Sweep},
    question::{Answer, Moving, Near as Nearby, Question, Visitor},
    shape::{Bounds, Material, Shape},
    tree::{Leaf, Tree},
};

/// Bodies and where they are. This is the part of [`Physics`](crate::Physics) that needs no time.
#[derive(Debug)]
pub struct World {
    layers: Layers,
    groups: Groups,
    bodies: SlotMap<BodyKey, Placed>,
    systems: SlotMap<SystemKey, Vec<BodyKey>>,
    forms: Forms,
    /// The bodies by their boxes.
    tree: Tree<BodyKey>,
}

/// Many threads ask at once.
const _: () = {
    const fn is_shared<T: Send + Sync>() {}
    is_shared::<World>();
};

/// A body at its place.
#[derive(Debug)]
struct Placed {
    form: Arc<Form>,
    place: Transform,
    materials: Vec<Material>,
    filter: Filter,
    /// The box around it.
    bounds: Bounds,
    /// Where it is in the tree. Questions do not find what is not in it.
    leaf: Option<Leaf>,
}

/// Which of the things that a question finds are wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    First,
    All,
}

impl World {
    /// A world without bodies.
    pub fn new(layers: Layers) -> Self {
        Self {
            layers,
            groups: Groups::default(),
            bodies: SlotMap::with_key(),
            systems: SlotMap::with_key(),
            forms: Forms::default(),
            tree: Tree::default(),
        }
    }

    /// The [group](Filter::group) for bodies that come in as several systems but belong together, by the filter of the first
    /// one. It is a new one if nothing else says which it has to be.
    pub fn group_for(&mut self, first: Filter) -> u16 {
        self.groups.of(first)
    }

    /// Adds bodies. `place` moves, turns and scales all of them.
    ///
    /// All of them get one [group](Filter::group), as what belongs together does not collide. It is that of the first
    /// body if it has one. So what has several systems, such as some meshes, should be added as one.
    pub fn add(&mut self, system: &System, place: &Transform) -> SystemKey {
        let first = system.bodies.first().map(|body| body.filter).unwrap_or_default();
        let group = self.groups.of(first);
        let keys = system.bodies.iter().map(|body| {
            let form = self.forms.of(&body.shape);
            let place = *place * transform(body.pose);
            let bounds = form.bounds_at(&place);
            let (materials, filter) = (body.materials.clone(), Filter { group, ..body.filter });
            self.bodies.insert_with_key(|key| {
                let leaf = Some(self.tree.add(bounds, key));
                Placed { form, place, materials, filter, bounds, leaf }
            })
        });
        let keys = keys.collect();
        self.systems.insert(keys)
    }

    /// Takes a system with all its bodies out of the world.
    pub fn remove(&mut self, system: SystemKey) {
        for body in self.take_out(system) {
            self.forget(body);
        }
        self.clean();
    }

    /// Lets go of what was worked out for shapes that no body has any more.
    pub(crate) fn clean(&mut self) {
        self.forms.clean();
    }

    /// Takes a system out, but keeps the keys of its bodies, so that no other body gets them before they are
    /// [forgotten](Self::forget).
    pub(crate) fn take_out(&mut self, system: SystemKey) -> Vec<BodyKey> {
        let bodies = self.systems.remove(system).unwrap_or_default();
        for &body in &bodies {
            self.hide(body);
        }
        bodies
    }

    /// Lets another body have the key of one that was taken out.
    pub(crate) fn forget(&mut self, body: BodyKey) {
        self.hide(body);
        self.bodies.remove(body);
    }

    /// Lets no question find a body until it is [shown](Self::show) again.
    pub(crate) fn hide(&mut self, body: BodyKey) {
        if let Some(leaf) = self.bodies.get_mut(body).and_then(|body| body.leaf.take()) {
            self.tree.remove(leaf);
        }
    }

    /// Lets questions find a body again.
    pub(crate) fn show(&mut self, body: BodyKey) {
        if let Some(placed) = self.bodies.get_mut(body).filter(|placed| placed.leaf.is_none()) {
            placed.leaf = Some(self.tree.add(placed.bounds, body));
        }
    }

    /// The bodies of a system, in the order of [`System::bodies`].
    pub fn bodies(&self, system: SystemKey) -> &[BodyKey] {
        self.systems.get(system).map_or(&[], Vec::as_slice)
    }

    /// The box around a body.
    pub fn bounds(&self, body: BodyKey) -> Option<Bounds> {
        self.bodies.get(body).map(|body| body.bounds)
    }

    /// The shape of a body with what makes questions about it fast, and how large the body is.
    pub(crate) fn form(&self, body: BodyKey) -> Option<(&Arc<Form>, f32)> {
        self.bodies.get(body).map(|body| (&body.form, body.place.scale))
    }

    /// What a piece of a body with some material collides with.
    pub(crate) fn filter_of(&self, body: BodyKey, material: u16) -> Option<Filter> {
        self.bodies.get(body).map(|body| body.filter_of(material))
    }

    /// The shape of a body, and in which size it has it.
    pub fn shape(&self, body: BodyKey) -> Option<(&Arc<Shape>, f32)> {
        self.bodies.get(body).map(|body| (&body.form.shape, body.place.scale))
    }

    /// Where a body is, with its size.
    pub fn place_of(&self, body: BodyKey) -> Option<Transform> {
        self.bodies.get(body).map(|body| body.place)
    }

    /// What collides with what here.
    pub fn layers(&self) -> &Layers {
        &self.layers
    }

    /// What a body collides with, with the group that it got here.
    pub fn filter(&self, body: BodyKey) -> Option<Filter> {
        self.bodies.get(body).map(|body| body.filter)
    }

    /// Lets a body collide with other things.
    pub(crate) fn set_filter(&mut self, body: BodyKey, filter: Filter) {
        if let Some(placed) = self.bodies.get_mut(body) {
            placed.filter = filter;
        }
    }

    /// The materials of a body.
    pub fn materials(&self, body: BodyKey) -> &[Material] {
        self.bodies.get(body).map_or(&[], |body| &body.materials)
    }

    /// Changes one of the materials of a body, if it has that many.
    pub(crate) fn set_material(&mut self, body: BodyKey, index: usize, material: Material) {
        if let Some(known) = self.bodies.get_mut(body).and_then(|body| body.materials.get_mut(index)) {
            *known = material;
        }
    }

    /// The box that would be around a body if it was somewhere else, in the size that it has.
    pub(crate) fn bounds_at(&self, body: BodyKey, pose: Pose) -> Bounds {
        let bounds = |body: &Placed| body.form.bounds_at(&Transform { scale: body.place.scale, ..transform(pose) });
        self.bodies.get(body).map_or(Bounds::EMPTY, bounds)
    }

    /// Puts a body somewhere else, in the size that it has.
    pub fn put(&mut self, body: BodyKey, pose: Pose) {
        let scale = self.bodies.get(body).map_or(1.0, |body| body.place.scale);
        self.place(body, Transform { scale, ..transform(pose) });
    }

    /// Gives a body another size.
    pub(crate) fn set_scale(&mut self, body: BodyKey, scale: f32) {
        if let Some(place) = self.bodies.get(body).map(|body| body.place) {
            self.place(body, Transform { scale, ..place });
        }
    }

    fn place(&mut self, body: BodyKey, place: Transform) {
        let Some(placed) = self.bodies.get_mut(body) else { return };
        placed.place = place;
        placed.bounds = placed.form.bounds_at(&place);
        if let Some(leaf) = placed.leaf.take() {
            self.tree.remove(leaf);
            placed.leaf = Some(self.tree.add(placed.bounds, body));
        }
    }

    /// The first thing that a ray meets.
    pub fn ray(&self, ray: &Ray) -> Option<Hit> {
        let mut hits = Vec::new();
        self.cast(ray, Wanted::First, &mut hits);
        hits.pop()
    }

    /// Adds everything that a ray meets to `hits`, the nearest first. Each triangle and each part is one.
    pub fn ray_all(&self, ray: &Ray, hits: &mut Vec<Hit>) {
        self.cast(ray, Wanted::All, hits);
    }

    fn cast(&self, ray: &Ray, wanted: Wanted, hits: &mut Vec<Hit>) {
        let way = ray.to - ray.from;
        let line = Line { from: ray.from, way };
        self.ask(&[line], ray.sought, 1.0, way.length(), wanted, hits);
    }

    /// Whether something has met the back of a triangle, as a bullet does that leaves a wall. Solids have none.
    pub fn is_back(&self, hit: &Hit) -> bool {
        let front = || {
            let body = self.bodies.get(hit.body)?;
            let (shape, place) = match (&*body.form.shape, hit.part) {
                (Shape::Compound(parts), Some(part)) => {
                    let part = parts.get(part as usize)?;
                    (&*part.shape, body.place * part.place)
                }
                (shape, _) => (shape, body.place),
            };
            let Shape::Mesh(mesh) = shape else { return None };
            let corners = mesh.triangles.get(hit.triangle? as usize)?.corners;
            let [a, b, c] = corners.map(|corner| mesh.points.get(corner as usize).copied().unwrap_or_default());
            Some(place.rotation * (b - a).cross(c - a))
        };
        front().is_some_and(|front| front.dot(hit.normal) < 0.0)
    }

    /// The first thing that a moving shape meets.
    ///
    /// It stops 1 mm after it touches something, as in the original, and goes through what it only grazes.
    pub fn sweep(&self, sweep: &Sweep<'_>) -> Option<Hit> {
        let mut hits = Vec::new();
        self.follow(sweep, Wanted::First, &mut hits);
        hits.pop()
    }

    /// Adds everything that a moving shape meets to `hits`, the nearest first. Each triangle and each part is one.
    pub fn sweep_all(&self, sweep: &Sweep<'_>, hits: &mut Vec<Hit>) {
        self.follow(sweep, Wanted::All, hits);
    }

    fn follow(&self, sweep: &Sweep<'_>, wanted: Wanted, hits: &mut Vec<Hit>) {
        let way = sweep.to - sweep.from.position;
        let moving = visitors(sweep.shape, sweep.from).into_iter().map(|visitor| Moving { visitor, way });
        self.ask(&moving.collect::<Vec<_>>(), sweep.sought, 1.0, way.length(), wanted, hits);
    }

    /// Adds the closest points of everything near a shape to `hits`, the nearest first. Each triangle and each part is
    /// one.
    ///
    /// What the shape is inside of has a negative distance.
    pub fn closest(&self, near: &Near<'_>, hits: &mut Vec<Hit>) {
        let nearby: Vec<_> = visitors(near.shape, near.pose).into_iter().map(Nearby).collect();
        self.ask(&nearby, near.sought, near.distance, 1.0, Wanted::All, hits);
    }

    /// Adds the bodies whose bounds touch `bounds` to `bodies`, in an order that is the same in each run.
    pub fn bodies_in(&self, bounds: Bounds, sought: Sought, bodies: &mut Vec<BodyKey>) {
        let first = bodies.len();
        let distance = |own: &Bounds| if own.touches(&bounds) { 0.0 } else { f32::INFINITY };
        self.tree.visit(0.0, distance, |key| {
            if self.layers.finds(sought, self.bodies[key].filter) {
                bodies.push(key);
            }
            0.0
        });
        bodies[first..].sort_unstable();
    }

    /// Asks all bodies that `sought` finds, and adds what they answer to `hits`.
    ///
    /// `unit` is how far something with a distance of 1 is.
    fn ask<Q: Question>(
        &self,
        questions: &[Q],
        sought: Sought,
        limit: f32,
        unit: f32,
        wanted: Wanted,
        hits: &mut Vec<Hit>,
    ) {
        let first = hits.len();
        let mut limit = limit;
        for question in questions {
            self.tree.visit(limit, question.to_boxes(), |key| {
                let body = &self.bodies[key];
                if !self.layers.finds(sought, body.filter) {
                    return limit;
                }
                let counts = |material| self.layers.finds(sought, body.filter_of(material));
                let mut take = |piece: &Piece, answer: Answer| {
                    let hit = body.hit(key, piece, answer, unit);
                    if wanted == Wanted::All {
                        hits.push(hit);
                        return limit;
                    }
                    if hits.get(first).is_none_or(|known| hit.distance < known.distance) {
                        hits.truncate(first);
                        hits.push(hit);
                    }
                    answer.distance
                };
                let piece = Piece { place: body.place, ..Piece::default() };
                let mut search = Search { counts: &counts, limit, take: &mut take };
                body.form.ask(&question.seen_from(&body.place), piece, &mut search);
                limit = search.limit;
                limit
            });
        }
        hits[first..].sort_by(nearest_first);
    }
}

/// What is at the same distance is in an order that does not depend on how it was found.
fn nearest_first(one: &Hit, other: &Hit) -> Ordering {
    let place = |hit: &Hit| (hit.body, hit.part, hit.triangle, hit.solid);
    one.distance.total_cmp(&other.distance).then_with(|| place(one).cmp(&place(other)))
}

impl Placed {
    /// What a piece of it collides with.
    fn filter_of(&self, material: u16) -> Filter {
        if self.filter.layer != Layers::CHARACTER {
            return self.filter;
        }
        self.materials.get(usize::from(material)).and_then(|material| material.filter).unwrap_or(self.filter)
    }

    /// Puts an answer into the world.
    fn hit(&self, body: BodyKey, piece: &Piece, answer: Answer, unit: f32) -> Hit {
        let material = self.materials.get(usize::from(piece.material)).or(self.materials.first());
        Hit {
            body,
            point: piece.place.point(answer.point),
            normal: piece.place.rotation * answer.normal,
            distance: answer.distance * unit,
            surface: material.map_or(0, |material| material.surface),
            part: piece.part,
            triangle: piece.triangle,
            solid: piece.solid,
        }
    }
}

fn transform(pose: Pose) -> Transform {
    Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 }
}

/// The solid pieces of a shape at a place.
fn visitors(shape: &Shape, pose: Pose) -> Vec<Visitor> {
    let mut visitors = Vec::new();
    Form::each_solid(shape, &transform(pose), &mut |hull: Hull, place| visitors.push(Visitor::new(hull, place)));
    visitors
}
