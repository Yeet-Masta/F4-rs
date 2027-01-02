//! Places whose references were found: how far away somebody is, and where to go.

use std::f32::consts::PI;

use f4_core::maths::{AngleOrder, Transform, rotation};
use f4_forms::{Link, cell::Cell, placed::ShapeKind, world::World};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Kind, Nearness, Presence, Space, Spot, Surroundings, bounds::Bounds};

/// Where somebody has to be for a package.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Area {
    /// Around a reference, also if that moves.
    Around(Around),
    /// Around a fixed position.
    Fixed(Fixed),
    /// Anywhere in a cell.
    Cell {
        /// The cell.
        cell: Link<Cell>,
        /// Where somebody arrives who goes there.
        entrance: Vec3,
    },
    /// In a trigger.
    Trigger(Trigger),
}

/// An area around a reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    /// The reference in its middle.
    pub reference: ReferenceKey,
    /// How far it reaches along the ground.
    pub radius: f32,
    /// How far it reaches up and down.
    pub height: f32,
    /// How exactly somebody has to look in the direction of the reference, in radians.
    pub angle_tolerance: f32,
    /// See [`Area::prefers_soft_path`].
    pub prefers_soft_path: bool,
}

/// An area around a fixed position. It reaches as far up and down as along the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fixed {
    /// Its middle.
    pub position: Vec3,
    /// What it is in.
    pub space: Option<Space>,
    /// How far it reaches.
    pub radius: f32,
    /// Where somebody has to look who arrives, as an angle from north in radians.
    pub heading: Option<f32>,
    /// See [`Area::prefers_soft_path`].
    pub prefers_soft_path: bool,
}

/// The area in a trigger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trigger {
    /// The trigger.
    pub reference: ReferenceKey,
    /// Where to go, unless the trigger was gone from the beginning.
    position: Option<Vec3>,
    /// Whether the ground was looked for, found or not.
    pub(super) was_ground_sought: bool,
}

impl Around {
    /// The area around a reference. What it is decides how near somebody has to come at least.
    pub fn new(reference: ReferenceKey, kind: Kind, radius: f32, nearness: &Nearness) -> Self {
        let (reach, tolerance, prefers_soft_path) = match kind {
            Kind::Marker | Kind::HeadingMarker => (radius.max(nearness.marker), nearness.marker_angle, true),
            Kind::Furniture => (radius.max(nearness.furniture), nearness.furniture_angle, radius <= nearness.furniture),
            Kind::IdleMarker | Kind::Actor | Kind::Object => {
                let (reach, is_too_small) = nearness.reach(radius);
                (reach, nearness.angle, is_too_small)
            }
        };
        Self {
            reference,
            radius: reach,
            height: radius.max(nearness.height),
            angle_tolerance: tolerance * DEGREE,
            prefers_soft_path,
        }
    }

    /// The same area, but so far up and down.
    #[must_use]
    pub fn with_height(self, height: f32, nearness: &Nearness) -> Self {
        Self { height: height.max(nearness.height), ..self }
    }
}

/// One degree in radians.
const DEGREE: f32 = PI / 180.0;

impl Fixed {
    /// The area around a position. If it is very small, it becomes larger.
    pub fn new(position: Vec3, space: Option<Space>, heading: Option<f32>, radius: f32, nearness: &Nearness) -> Self {
        let (radius, prefers_soft_path) = nearness.reach(radius);
        Self { position, space, radius, heading, prefers_soft_path }
    }
}

impl Trigger {
    /// How much higher a position counts than it is, and how far above the bottom the ground can be.
    const LIFT: f32 = 0.1;

    /// The area in a trigger.
    pub fn new(reference: ReferenceKey, world: &impl Surroundings) -> Self {
        let mut trigger = Self { reference, position: None, was_ground_sought: false };
        let Some((presence, bounds)) = trigger.shape(world) else { return trigger };
        if presence.shape.is_some_and(|shape| shape.kind == ShapeKind::Box) {
            trigger.position = Some(transform(&presence).point(bounds.bottom()));
            trigger.find_ground(world);
        } else {
            trigger.position = Some(presence.position);
        }
        trigger
    }

    /// Looks for the ground in the middle of the trigger, if that is loaded.
    fn find_ground(&mut self, world: &impl Surroundings) {
        let Some((presence, bounds)) = self.shape(world).filter(|(presence, _)| presence.is_cell_loaded) else {
            return;
        };
        let transform = transform(&presence);
        let [bottom, top] = [bounds.bottom(), -bounds.bottom()].map(|end| transform.point(end));
        let ground = world.ground(self.reference, bottom, Self::LIFT, (top - bottom).length());
        self.position = ground.or(self.position);
        self.was_ground_sought = true;
    }

    fn shape(&self, world: &impl Surroundings) -> Option<(Presence, Bounds)> {
        let presence = world.presence(self.reference)?;
        Some((presence, Bounds::new(&presence.shape?)))
    }

    fn contains(&self, presence: &Presence, world: &impl Surroundings) -> bool {
        self.shape(world).is_some_and(|(trigger, bounds)| {
            let lifted = presence.position + Vec3::new(0.0, 0.0, Self::LIFT);
            trigger.space == presence.space && bounds.contains(transform(&trigger).inverse().point(lifted))
        })
    }
}

/// How a trigger is turned, moved and scaled.
fn transform(presence: &Presence) -> Transform {
    Transform {
        rotation: rotation::from_angles(AngleOrder::Xyz, presence.angle),
        translation: presence.position,
        scale: presence.scale,
    }
}

impl Area {
    /// The radius that a whole cell counts as.
    const CELL_RADIUS: f32 = 2.2e9;

    /// The reference that it is about.
    pub fn reference(&self) -> Option<ReferenceKey> {
        match self {
            Self::Around(Around { reference, .. }) | Self::Trigger(Trigger { reference, .. }) => Some(*reference),
            Self::Fixed(_) | Self::Cell { .. } => None,
        }
    }

    /// What is known of the reference that it is about, if it is about one that is still there.
    fn presence(&self, world: &impl Surroundings) -> Option<Presence> {
        world.presence(self.reference()?)
    }

    /// Whether a reference is in it.
    pub fn contains(&self, reference: ReferenceKey, world: &impl Surroundings) -> bool {
        let Some(other) = world.presence(reference) else { return false };
        match self {
            Self::Around(around) => world.presence(around.reference).is_some_and(|middle| {
                middle.space == other.space && is_within(other.position - middle.position, around.radius, around.height)
            }),
            Self::Fixed(fixed) => {
                fixed.space == other.space && is_within(other.position - fixed.position, fixed.radius, fixed.radius)
            }
            Self::Cell { cell, .. } => other.cell == Some(*cell),
            Self::Trigger(trigger) => trigger.contains(&other, world),
        }
    }

    /// The square of how far a reference is away from the middle, if both are in the same space. In a cell, everything
    /// is at the middle.
    pub fn distance_squared(&self, reference: ReferenceKey, world: &impl Surroundings) -> Option<f32> {
        let other = world.presence(reference)?;
        let (middle, space) = match self {
            Self::Around(around) => world.presence(around.reference).map(|it| (it.position, it.space))?,
            Self::Fixed(fixed) => (fixed.position, fixed.space),
            Self::Cell { cell, .. } => return (other.cell == Some(*cell)).then_some(0.0),
            Self::Trigger(trigger) => (trigger.position?, world.presence(trigger.reference)?.space),
        };
        (space == other.space).then(|| middle.distance_squared(other.position))
    }

    /// Where to go. In a trigger this is on the ground, which is looked for once the trigger is loaded.
    pub fn find_position(&mut self, world: &impl Surroundings) -> Option<Vec3> {
        match self {
            Self::Around(around) => Some(world.presence(around.reference)?.position),
            Self::Fixed(fixed) => Some(fixed.position),
            Self::Cell { entrance, .. } => Some(*entrance),
            Self::Trigger(trigger) => {
                if !trigger.was_ground_sought {
                    trigger.find_ground(world);
                }
                trigger.position
            }
        }
    }

    /// The direction that belongs to it, as an angle from north in radians. For a cell this is 1, as in the original.
    pub fn heading(&self, world: &impl Surroundings) -> f32 {
        match self {
            Self::Fixed(fixed) => fixed.heading.unwrap_or(0.0),
            Self::Cell { .. } => 1.0,
            Self::Around(_) | Self::Trigger(_) => self.presence(world).map_or(0.0, |presence| presence.angle.z),
        }
    }

    /// The cell that it is in. A position outdoors has none.
    pub fn cell(&self, world: &impl Surroundings) -> Option<Link<Cell>> {
        match self {
            Self::Fixed(Fixed { space: Some(Space::Room(cell)), .. }) | Self::Cell { cell, .. } => Some(*cell),
            Self::Fixed(_) => None,
            Self::Around(_) | Self::Trigger(_) => self.presence(world)?.cell,
        }
    }

    /// The world that it is in. Rooms are in none, and a [cell](Self::Cell) never says.
    pub fn world(&self, world: &impl Surroundings) -> Option<Link<World>> {
        let space = match self {
            Self::Fixed(fixed) => fixed.space,
            Self::Cell { .. } => None,
            Self::Around(_) | Self::Trigger(_) => self.presence(world)?.space,
        };
        match space? {
            Space::World(world) => Some(world),
            Space::Room(_) => None,
        }
    }

    /// How far it reaches along the ground. For a trigger this is the shorter side.
    pub fn radius(&self, world: &impl Surroundings) -> f32 {
        match self {
            Self::Around(around) => around.radius,
            Self::Fixed(fixed) => fixed.radius,
            Self::Cell { .. } => Self::CELL_RADIUS,
            Self::Trigger(trigger) => trigger.shape(world).map_or(0.0, |(_, bounds)| bounds.radius()),
        }
    }

    /// The radius of a ball around all of it.
    pub fn outer_radius(&self, world: &impl Surroundings) -> f32 {
        match self {
            Self::Trigger(trigger) => trigger.shape(world).map_or(0.0, |(_, bounds)| bounds.outer_radius()),
            Self::Around(_) | Self::Fixed(_) | Self::Cell { .. } => self.radius(world),
        }
    }

    /// How high a trigger is. For all others this is the radius.
    pub fn height(&self, world: &impl Surroundings) -> f32 {
        match self {
            Self::Trigger(trigger) => trigger.shape(world).map_or(0.0, |(_, bounds)| bounds.height()),
            Self::Around(_) | Self::Fixed(_) | Self::Cell { .. } => self.radius(world),
        }
    }

    /// Changes how far it reaches along the ground. Cells and triggers stay as they are.
    pub fn set_radius(&mut self, radius: f32) {
        match self {
            Self::Around(around) => around.radius = radius,
            Self::Fixed(fixed) => fixed.radius = radius,
            Self::Cell { .. } | Self::Trigger(_) => {}
        }
    }

    /// Whether it can move while somebody goes there.
    pub fn can_move(&self, world: &impl Surroundings) -> bool {
        self.presence(world).is_some_and(|presence| presence.can_move)
    }

    /// Whether it is around somebody who floats. Triggers never count as that.
    pub fn is_airborne(&self, world: &impl Surroundings) -> bool {
        matches!(self, Self::Around(_)) && self.presence(world).is_some_and(|presence| presence.floats)
    }

    /// Whether somebody who arrives has to turn in its [direction](Self::heading).
    pub fn turns_at_end(&self, world: &impl Surroundings) -> bool {
        match self {
            Self::Fixed(fixed) => fixed.heading.is_some(),
            Self::Cell { .. } => false,
            Self::Around(_) | Self::Trigger(_) => self
                .presence(world)
                .is_some_and(|presence| matches!(presence.kind, Kind::HeadingMarker | Kind::IdleMarker)),
        }
    }

    /// How exactly somebody has to turn there, in radians. In a cell any direction will do.
    pub fn angle_tolerance(&self, nearness: &Nearness) -> f32 {
        match self {
            Self::Around(around) => around.angle_tolerance,
            Self::Fixed(_) | Self::Trigger(_) => nearness.angle * DEGREE,
            Self::Cell { .. } => f32::MAX,
        }
    }

    /// What the original calls "prefer soft pathing" and gives to the search for a way. It is so for cells, triggers and
    /// markers, and for what would have been too small.
    pub fn prefers_soft_path(&self) -> bool {
        match self {
            Self::Around(around) => around.prefers_soft_path,
            Self::Fixed(fixed) => fixed.prefers_soft_path,
            Self::Cell { .. } | Self::Trigger(_) => true,
        }
    }

    /// Whether it is described by its [radius](Self::radius) alone.
    pub fn is_round(&self) -> bool {
        matches!(self, Self::Around(_) | Self::Fixed(_))
    }

    /// Whether one can still go there: the reference has not gone, and is somewhere.
    pub fn is_valid(&self, world: &impl Surroundings) -> bool {
        let is_somewhere = |presence: &Presence| presence.space.is_some() || presence.cell.is_some();
        match self {
            Self::Around(around) => world.presence(around.reference).is_some_and(|presence| is_somewhere(&presence)),
            Self::Fixed(fixed) => fixed.space.is_some(),
            Self::Cell { .. } => true,
            Self::Trigger(trigger) => trigger.shape(world).is_some_and(|(presence, _)| is_somewhere(&presence)),
        }
    }

    /// Its middle as a position in the world or the room. For a trigger this is not on the ground.
    pub fn spot(&self, world: &impl Surroundings) -> Option<Spot> {
        let (position, space) = match self {
            Self::Fixed(fixed) => (fixed.position, fixed.space),
            Self::Cell { cell, entrance } => (*entrance, Some(Space::Room(*cell))),
            Self::Around(_) | Self::Trigger(_) => self.presence(world).map(|it| (it.position, it.space))?,
        };
        Some(Spot { position, heading: self.heading(world), space })
    }
}

/// Whether something that far away is in a cylinder.
pub(super) fn is_within(distance: Vec3, radius: f32, height: f32) -> bool {
    distance.z.abs() <= height && distance.truncate().length_squared() <= radius * radius
}
