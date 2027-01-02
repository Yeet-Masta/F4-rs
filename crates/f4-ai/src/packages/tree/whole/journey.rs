//! All that somebody can ask for who wants to go somewhere.

use f4_navigation::{ClosedDoors, Facing, Hazard};
use f4_world::ReferenceKey;

use crate::packages::{
    places::Space,
    tree::{
        guard::{self, Goal, Maneuver, Route},
        live::{self, WalkManner},
        use_object::activation,
        walk::order::{Aim, Order, Where},
    },
};

/// What somebody asks for. Most of it is the [`Order`], which is all that somebody needs who just goes to a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Journey {
    /// Where they go and how.
    pub order: Order,
    /// Where the way leads, if that is not only the goal of the order.
    pub leads: Leads,
    /// What they keep away from on the way.
    pub hazards: Vec<Hazard>,
    /// How they deal with closed doors, if that is not as always for them.
    pub closed_doors: Option<ClosedDoors>,
    /// Whether a way will do that does not get there. Nothing if it is as always for them.
    pub may_end_early: Option<bool>,
    /// Whether the goal is the closest place to this on a navigation mesh.
    pub is_on_mesh: bool,
    /// Whether they go it as fast as they move now, whatever is usual for ways.
    pub keeps_speed: bool,
}

/// Where a way leads besides its goal, and what somebody does there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Leads {
    /// Just to the goal.
    #[default]
    There,
    /// To a point from which an animation leads into furniture.
    IntoFurniture,
    /// To the other side of a door.
    Behind(ReferenceKey),
    /// Anywhere, if it is so far away from all [hazards](Journey::hazards).
    Away(f32),
    /// Through the air, to this at the end.
    Air(Maneuver),
    /// Through the air to where they land, on this if it is anything.
    Landing(Option<ReferenceKey>),
}

impl From<Order> for Journey {
    fn from(order: Order) -> Self {
        Self {
            order,
            leads: Leads::There,
            hazards: Vec::new(),
            closed_doors: None,
            may_end_early: None,
            is_on_mesh: false,
            keeps_speed: false,
        }
    }
}

impl Journey {
    /// What somebody asks for who spends time. `pace` is how fast they move now, where 1 is walking and 2 is running. They
    /// keep it if they do not slow down.
    pub(super) fn of_walk(walk: &live::Walk, pace: f32) -> Self {
        let goal = Where { position: walk.position, space: walk.space };
        let keeps_walking = matches!(walk.manner, WalkManner::IntoFurniture { keeps_walking: true });
        let order = Order {
            is_soft: !walk.is_area,
            aim: walk
                .facing
                .map(|(heading, tolerance)| Aim { at: Facing::Heading(heading), tolerance: Some(tolerance) }),
            goes_on: keeps_walking,
            end_pace: if keeps_walking { pace } else { 0.0 },
            ..Order::new(goal, walk.radius)
        };
        let leads = match walk.manner {
            WalkManner::Ordinary | WalkManner::ToFurniture => Leads::There,
            WalkManner::Land(perch) => Leads::Landing(Some(perch)),
            WalkManner::IntoFurniture { .. } => Leads::IntoFurniture,
        };
        // To furniture, only a way that gets there will do.
        let may_end_early = matches!(walk.manner, WalkManner::Ordinary | WalkManner::Land(_));
        Self { leads, may_end_early: Some(may_end_early), ..Self::from(order) }
    }

    /// What somebody asks for who uses an object, with their `pace`.
    pub(super) fn of_use(walk: &activation::Walk, pace: f32) -> Self {
        let goal = Where { position: walk.position, space: walk.space };
        let order = Order {
            is_soft: !walk.stops_at_edge,
            aim: walk.facing.map(|facing| match facing {
                activation::Facing::Heading { heading, tolerance } => Aim { at: Facing::Heading(heading), tolerance },
                activation::Facing::At(position) => Aim { at: Facing::Toward(position), tolerance: None },
            }),
            goes_on: walk.keeps_speed,
            end_pace: if walk.keeps_speed { pace } else { 0.0 },
            may_warp: walk.may_warp,
            floats: walk.has_exact_height,
            ..Order::new(goal, walk.radius)
        };
        Self { may_end_early: walk.may_end_early, is_on_mesh: walk.is_on_mesh, ..Self::from(order) }
    }

    /// What somebody asks for who flees, or flies somewhere. `here` is where they are, for goals that are only near, and
    /// `heading` is how they look.
    pub(super) fn of_route(route: &Route, here: Where, heading: f32) -> Self {
        match route {
            Route::Walk(walk) => Self::of_flight(walk, here, heading),
            Route::Fly(fly) => {
                let space = fly.world.map(Space::World).or(fly.cell.map(Space::Room));
                let goal = Where { position: fly.position, space };
                let order = Order { flies: true, ..Order::new(goal, fly.radius) };
                Self { leads: Leads::Air(fly.maneuver), ..Self::from(order) }
            }
        }
    }

    fn of_flight(walk: &guard::Walk, here: Where, heading: f32) -> Self {
        let (goal, aim, leads) = match walk.goal {
            Goal::Near(position) => (Where { position, ..here }, None, Leads::There),
            Goal::Place { position, cell, world, heading } => {
                let space = world.map(Space::World).or(cell.map(Space::Room));
                let aim = heading.map(|[at, tolerance]| Aim { at: Facing::Heading(at), tolerance: Some(tolerance) });
                (Where { position, space }, aim, Leads::There)
            }
            Goal::Behind(door) => (here, None, Leads::Behind(door)),
            Goal::Away(distance) => (here, None, Leads::Away(distance)),
        };
        let order =
            Order { aim, is_soft: walk.passes_goal, start_heading: Some(heading), ..Order::new(goal, walk.radius) };
        Self {
            leads,
            hazards: walk.hazards.clone(),
            closed_doors: Some(walk.closed_doors),
            may_end_early: Some(true),
            keeps_speed: walk.keeps_speed,
            ..Self::from(order)
        }
    }
}
