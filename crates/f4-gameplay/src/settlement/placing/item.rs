//! What does not change about a thing while the player holds it.

use std::sync::Arc;

use f4_core::maths::{AngleOrder, Transform, rotation::to_angles};
use f4_physics::{Bounds, Filter, METER, Shape};
use glam::{Mat3, Vec3};

use super::{Rules, proxy::lower_side};
use crate::settlement::{placement::Ground, snapping::Point};

/// What actor values and keywords say about how a thing is placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traits {
    /// Whether it is a wire.
    pub is_wire: bool,
    /// Whether it is somebody, such as a turret.
    pub is_person: bool,
    /// `WorkshopAnythingIsGround`, or something that could be carried: it stands on everything.
    pub stands_on_all: bool,
    /// `WorkshopItemClampDirection` above 0: it hangs from the ceiling.
    pub hangs: bool,
    /// `WorkshopIgnoreSimpleIntersections`: things may be between its lower side and the ground.
    pub ignores_ground: bool,
    /// `WorkshopAllowUnsupportedStacking`: if it can sink, it needs no support.
    pub needs_no_support: bool,
    /// `WorkshopMustSnap`, as keyword or actor value: it cannot stand alone.
    pub must_snap: bool,
    /// `WorkshopStacksWhenSnapped`: it belongs to what it is snapped to, and goes along with it.
    pub stacks_when_snapped: bool,
    /// Whether it can be carried, and is no base that only the game makes. Then its points are not used.
    pub ignores_points: bool,
    /// `WorkshopSnapTransmitsPower`: it shares power with what it is snapped to.
    pub shares_power: bool,
    /// `WorkshopSnapPointRadius`: how far away a point can be to snap to it, or 0 for the usual.
    pub snap_reach: f32,
    /// How wide it counts when it snaps, from side to side and from front to back, or 0 if the next one says so.
    pub snap_width: f32,
    /// What it has to stand on.
    pub needs: Ground,
    /// How much room it [keeps clear](crate::settlement::placement::ClearLimits::radius) around it. 0 for most things.
    pub clear: f32,
    /// The lowest and highest corner that count then, in place of those of the model. 0 for those of the model.
    pub snap_bounds: [Vec3; 2],
}

impl Default for Traits {
    /// Something that stands on any dry floor, and nothing more.
    fn default() -> Self {
        Self {
            is_wire: false,
            is_person: false,
            stands_on_all: false,
            hangs: false,
            ignores_ground: false,
            needs_no_support: false,
            must_snap: false,
            stacks_when_snapped: false,
            ignores_points: false,
            shares_power: false,
            snap_reach: 0.0,
            snap_width: 0.0,
            needs: Ground::Dry,
            clear: 0.0,
            snap_bounds: [Vec3::ZERO; 2],
        }
    }
}

/// Something solid of a thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// Its shape.
    pub shape: Arc<Shape>,
    /// Where it is on the thing.
    pub place: Transform,
    /// What it collides with.
    pub filter: Filter,
    /// Whether it belongs to the thing itself, and not to something that is attached to it. These come first.
    pub is_own: bool,
}

/// What a thing is like when it is picked up.
#[derive(Clone, Copy, Debug)]
pub struct Description<'a> {
    /// What its actor values and keywords say.
    pub traits: Traits,
    /// Where it is.
    pub place: Transform,
    /// The box around its model, in the space of the model.
    pub bounds: Bounds,
    /// The points of its mesh.
    pub points: &'a [Point<'a>],
    /// What it is made of.
    pub blocks: &'a [Block],
}

/// A thing that the player holds.
#[derive(Clone, Debug)]
pub struct Item<'a> {
    /// What its actor values and keywords say.
    pub traits: Traits,
    /// The box around its model, in the space of the model.
    pub bounds: Bounds,
    /// How high it is above its lowest point, which the mesh names.
    pub foot: f32,
    /// How deep it can sink into the ground. 0 if it cannot.
    pub sink_depth: f32,
    /// For things on walls: how it is turned away from the wall, in radians.
    pub facing: Option<f32>,
    /// The point that it turns around, in place of its middle.
    pub pivot: Option<Vec3>,
    /// How far away a point can be to snap to it.
    pub snap_reach: f32,
    /// Whether its mesh has points for parts, used or not.
    pub has_points: bool,
    /// Its points that parts can snap to.
    pub points: Vec<Point<'a>>,
    /// What it is made of.
    pub blocks: &'a [Block],
    sides: Vec<Option<Shape>>,
    flattest: usize,
    extent: Bounds,
}

/// Names of points that say how a thing stands.
mod special {
    /// Its lowest point.
    pub const ORIGIN: &str = "P-WS-Origin";
    /// What it turns around.
    pub const ROTATION: &str = "P-WS-Rotation";
    /// How deep it can sink into the ground.
    pub const DEEPEST: &str = "P-WS-SinkMax";
    /// What is put against a wall.
    pub const AGAINST: &str = "P-WS-AutoPlace";
}

impl<'a> Item<'a> {
    /// Looks at a thing that is picked up.
    pub fn new(description: &Description<'a>, rules: &Rules) -> Self {
        let Description { traits, place, bounds, points, blocks } = *description;
        let snap_reach = if traits.snap_reach > 0.0 { traits.snap_reach } else { rules.snap_reach };
        let empty = Self {
            traits,
            bounds,
            foot: 0.0,
            sink_depth: 0.0,
            facing: None,
            pivot: None,
            snap_reach,
            has_points: points.iter().any(Point::is_for_parts),
            points: Vec::new(),
            blocks: &[],
            sides: Vec::new(),
            flattest: 0,
            extent: Bounds::EMPTY,
        };
        if traits.is_wire {
            return empty;
        }
        let special = |name: &str| points.iter().find(|point| point.name.eq_ignore_ascii_case(name));
        let height = |name| special(name).map(|point| place.point(point.place).z);
        let lowest = height(special::ORIGIN).unwrap_or(place.translation.z);
        let foot = place.translation.z - lowest;
        let facing = |point: &Point<'_>| to_angles(AngleOrder::Zxy, &Mat3::from_quat(point.rotation)).z;
        let sides: Vec<_> = blocks.iter().map(|block| lower_side(&block.shape, traits.hangs, foot, rules)).collect();
        let extent = sides.iter().flatten().map(bounds_of).fold(Bounds::EMPTY, Bounds::with);
        let is_used = |point: &&Point<'_>| !traits.ignores_points && point.is_for_parts();
        Self {
            foot,
            sink_depth: height(special::DEEPEST).map_or(0.0, |deepest| (deepest - lowest).abs()),
            facing: special(special::AGAINST).filter(|_| !traits.hangs).map(facing),
            pivot: special(special::ROTATION).map(|point| point.place),
            points: points.iter().filter(is_used).copied().collect(),
            blocks,
            sides,
            flattest: flattest(blocks, &place),
            extent,
            ..empty
        }
    }

    /// How high its model is.
    pub fn height(&self) -> f32 {
        self.bounds.max.z - self.bounds.min.z
    }

    /// Whether something about it can sink into the ground.
    pub fn can_sink(&self) -> bool {
        self.sink_depth > 0.0
    }

    /// The side of each block that is put on something, as many small balls. What has no size has none.
    pub fn sides(&self) -> &[Option<Shape>] {
        &self.sides
    }

    /// The box around all sides.
    pub fn extent(&self) -> Bounds {
        self.extent
    }

    /// The block whose side is put on the ground, which is the one of its own that is the least high.
    pub fn flattest(&self) -> usize {
        self.flattest
    }

    /// The side that is put on the ground.
    pub(super) fn side(&self) -> Option<&Shape> {
        self.sides.get(self.flattest)?.as_ref()
    }

    /// The box that must be free when it snaps, in the space of the model.
    pub(super) fn snap_bounds(&self, rules: &Rules) -> Bounds {
        /// The part of a small thing that does not count on each side.
        const PART: f32 = 0.2;
        let Traits { snap_width, snap_bounds: [low, high], .. } = self.traits;
        let mut bounds = self.bounds;
        bounds.min.z += self.sink_depth;
        if snap_width != 0.0 {
            let half = Vec3::new(snap_width * 0.5, snap_width * 0.5, 0.0);
            bounds = Bounds { min: (-half).with_z(bounds.min.z), max: half.with_z(bounds.max.z) };
        } else {
            let pick = |own: Vec3, other: Vec3| Vec3::select(other.cmpne(Vec3::ZERO), other, own);
            bounds = Bounds { min: pick(bounds.min, low), max: pick(bounds.max, high) };
        }
        let size = bounds.max - bounds.min;
        let margin = Vec3::splat(rules.snap_margin);
        let margin = Vec3::select(size.cmpgt(margin * 2.0), margin, size * PART);
        Bounds { min: bounds.min + margin, max: bounds.max - margin }
    }
}

/// The block of the thing itself that is the least high, where it stands now.
fn flattest(blocks: &[Block], place: &Transform) -> usize {
    let height = |block: &Block| {
        let bounds = bounds_at(&block.shape, &(*place * block.place));
        bounds.max.z - bounds.min.z
    };
    let own = blocks.iter().take_while(|block| block.is_own).map(height).enumerate();
    own.min_by(|(_, one), (_, other)| one.total_cmp(other)).map_or(0, |(index, _)| index)
}

/// The box around a shape.
pub(super) fn bounds_of(shape: &Shape) -> Bounds {
    bounds_at(shape, &Transform::IDENTITY)
}

/// The box around a shape at a place.
pub(super) fn bounds_at(shape: &Shape, place: &Transform) -> Bounds {
    let around = |points: &[Vec3], radius: f32| {
        Bounds::around(points.iter().map(|&point| place.point(point))).grown(radius * place.scale)
    };
    match shape {
        Shape::Sphere { center, radius } => around(&[*center], *radius),
        Shape::Capsule { ends, radius } => around(ends, *radius),
        Shape::Convex { points, radius, .. } => around(points, *radius),
        Shape::Mesh(mesh) => {
            let solids = mesh.solids.iter().map(|part| bounds_at(&part.shape, &(*place * part.place)));
            solids.fold(around(&mesh.points, mesh.radius), Bounds::with)
        }
        Shape::Compound(parts) => {
            let parts = parts.iter().map(|part| bounds_at(&part.shape, &(*place * part.place)));
            parts.fold(Bounds::EMPTY, Bounds::with)
        }
        // Nobody builds ground.
        Shape::Heights(_) => Bounds::EMPTY,
    }
}

/// A box as a shape.
pub(super) fn block_around(bounds: Bounds) -> Shape {
    use f4_core::maths::Plane;
    let side = |normal: Vec3, corner: Vec3| Plane { normal, distance: normal.dot(corner) };
    let sides = [Vec3::X, Vec3::Y, Vec3::Z].into_iter();
    let sides = sides.flat_map(|axis| [side(axis, bounds.max), side(-axis, bounds.min)]).collect();
    Shape::Convex { points: bounds.corners().to_vec(), sides, corners: Vec::new(), radius: 0.0 }
}

/// Meters as units of the game.
pub(super) fn meters(length: f32) -> f32 {
    length * METER
}
