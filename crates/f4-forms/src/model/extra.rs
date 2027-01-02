//! Questions about what a loaded model consists of: how large it is, and which of its nodes are for a stage of damage.

use f4_core::maths::Transform;
use f4_formats::nif::{
    Block, Link, Nif,
    object::Placed,
    shape::{TriShape, VertexPart},
};
use glam::Vec3;

use crate::Form;

/// A box whose sides are along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Its lowest corner.
    pub low: Vec3,
    /// Its highest corner.
    pub high: Vec3,
}

impl Bounds {
    /// The box with the least that there is in it: nothing.
    const EMPTY: Self = Self { low: Vec3::MAX, high: Vec3::MIN };
    /// The largest box that a form can have.
    const LARGEST: Self = Self { low: Vec3::splat(i16::MIN as f32), high: Vec3::splat(i16::MAX as f32) };

    /// The box around a model and what is below it. `place` is where it stands; the place that the model has itself does
    /// not count.
    ///
    /// Shapes that only editors show count if `with_markers`, or if there are only particles besides. Particles alone
    /// have the largest box that there is, and a model with neither has none.
    pub fn of_model(model: &Nif, root: Link, place: Transform, with_markers: bool) -> Option<Self> {
        let measure = |with_markers| {
            let mut measured = Measured { bounds: Self::EMPTY, has_triangles: false, has_particles: false };
            measured.add(model, root, place, with_markers, &mut Vec::new());
            measured
        };
        let mut measured = measure(with_markers);
        if !measured.has_triangles && measured.has_particles && !with_markers {
            measured = measure(true);
        }
        match measured {
            Measured { has_triangles: true, bounds, .. } => Some(bounds),
            Measured { has_particles: true, .. } => Some(Self::LARGEST),
            _ => None,
        }
    }

    fn include(&mut self, point: Vec3) {
        self.low = self.low.min(point);
        self.high = self.high.max(point);
    }
}

/// What was found in a model so far.
struct Measured {
    bounds: Bounds,
    has_triangles: bool,
    has_particles: bool,
}

impl Measured {
    /// Adds an object and what is below it. What is already `seen` is left out, or a model that is below itself would
    /// have no end.
    fn add(&mut self, model: &Nif, object: Link, place: Transform, with_markers: bool, seen: &mut Vec<Link>) {
        let Some(block) = model.get(object).filter(|_| !seen.contains(&object)) else { return };
        seen.push(object);
        if let Some(node) = block.node() {
            for &child in &node.children {
                if let Some(Placed { transform, .. }) = model.get(child).and_then(Block::placed) {
                    self.add(model, child, place * *transform, with_markers, seen);
                }
            }
        } else if let Some(shape) = block.shape().filter(|shape| shape.vertex_count > 0)
            && (with_markers || !is_marker(&shape.geometry.placed.object.name))
        {
            self.has_triangles = true;
            self.add_shape(shape, place);
        } else if matches!(block, Block::NiParticleSystem(_)) {
            self.has_particles = true;
        }
    }

    /// Adds a shape.
    ///
    /// The original only turns two corners of the box around it, and lets the scale change the place too. So the box is
    /// wrong for shapes that are turned or have another size.
    fn add_shape(&mut self, shape: &TriShape, place: Transform) {
        let mut own = Bounds::EMPTY;
        let mut positions = positions(shape).peekable();
        if positions.peek().is_none() {
            return;
        }
        positions.for_each(|position| own.include(position));
        for corner in [own.low, own.high] {
            self.bounds.include((place.rotation * corner + place.translation) * place.scale);
        }
    }
}

/// Whether something with this name is only for editors.
fn is_marker(name: &str) -> bool {
    const MARKER: &[u8] = b"EditorMarker";
    name.as_bytes().windows(MARKER.len()).any(|part| part.eq_ignore_ascii_case(MARKER))
}

/// Where the vertices of a shape are.
fn positions(shape: &TriShape) -> impl Iterator<Item = Vec3> {
    let layout = shape.geometry.layout;
    let at = layout.offset(VertexPart::Position);
    shape.vertices.chunks_exact(layout.size().max(1)).filter_map(move |vertex| {
        let bytes = vertex.get(at?..)?;
        let numbers = if layout.has_full_precision() {
            let (numbers, _) = bytes.as_chunks();
            [0, 1, 2].map(|axis| numbers.get(axis).copied().map(f32::from_le_bytes))
        } else {
            let (numbers, _) = bytes.as_chunks();
            [0, 1, 2].map(|axis| numbers.get(axis).copied().map(|bytes| half::f16::from_le_bytes(bytes).to_f32()))
        };
        let [x, y, z] = numbers;
        Some(Vec3::new(x?, y?, z?))
    })
}

impl<T> Form<T> {
    /// Takes the box around the model as its own, if it has none yet. It has to fit into whole numbers of 16 bits.
    ///
    /// A model can have a box written into it, which then counts. Otherwise see [`Bounds::of_model`].
    pub fn measure(&mut self, model: &Nif, root: Link, with_markers: bool) {
        let is_missing = self.bounds.is_none_or(|[low, high]| low[0] == i16::MIN || [low, high] == [[0; 3]; 2]);
        if !is_missing {
            return;
        }
        let bounds = written_bounds(model, root)
            .or_else(|| Bounds::of_model(model, root, Transform::IDENTITY, with_markers))
            .unwrap_or(Bounds { low: Vec3::ZERO, high: Vec3::ZERO });
        let corners = [bounds.low, bounds.high];
        let Bounds { low, high } = Bounds::LARGEST;
        if corners.iter().all(|corner| corner.cmpge(low).all() && corner.cmple(high).all()) {
            self.bounds = Some(corners.map(|corner| corner.to_array().map(|number| number as i16)));
        }
    }
}

/// The box that a model has written into it.
fn written_bounds(model: &Nif, root: Link) -> Option<Bounds> {
    const NAME: &str = "BBX";
    let root = model.get(root)?.placed()?;
    root.object.extra_data.iter().find_map(|&data| match model.get(data)? {
        Block::BSBound(bound) if bound.name.eq_ignore_ascii_case(NAME) => {
            Some(Bounds { low: bound.center - bound.half_size, high: bound.center + bound.half_size })
        }
        _ => None,
    })
}

/// What a node that belongs to stages of damage is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagePart {
    /// It flies away when the object explodes.
    Blast,
    /// It is what the object looks like.
    Look,
}

/// The nodes of a model for a stage of damage, from top to bottom. What is attached to the model later is left out.
pub fn nodes_for_stage(model: &Nif, root: Link, part: StagePart, stage: u32) -> Vec<Link> {
    fn add(
        model: &Nif,
        object: Link,
        is_wanted: &impl Fn(&Block) -> bool,
        found: &mut Vec<Link>,
        seen: &mut Vec<Link>,
    ) {
        /// The node below which other objects are attached.
        const ATTACHED: &str = "AttachRef";
        let Some(block) = model.get(object).filter(|_| !seen.contains(&object)) else { return };
        seen.push(object);
        if is_wanted(block) {
            found.push(object);
        }
        if let Some(node) = block.node().filter(|node| !node.placed.object.name.eq_ignore_ascii_case(ATTACHED)) {
            node.children.iter().for_each(|&child| add(model, child, is_wanted, found, seen));
        }
    }
    let is_wanted = |block: &Block| {
        let range = match (part, block) {
            (StagePart::Blast, Block::BSBlastNode(range)) | (StagePart::Look, Block::BSDamageStage(range)) => range,
            _ => return false,
        };
        (u32::from(range.min)..=range.max.into()).contains(&stage)
    };
    let mut found = Vec::new();
    add(model, root, &is_wanted, &mut found, &mut Vec::new());
    found
}
