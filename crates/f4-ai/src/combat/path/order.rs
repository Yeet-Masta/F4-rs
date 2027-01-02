//! What a path asks of whoever searches for ways and walks along them.

use std::sync::Arc;

use bitflags::bitflags;
use f4_forms::{movement::Speeds, navmesh};
use f4_navigation::{ClosedDoors, Destination, Facing, Footing, Moves, Outcome, Path, PathPoint, Start, Stop, Walker};
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{PathSettings, Rules, Search, kind::AskKind};
use crate::{
    combat::ways::{PossibleGoal, Request},
    movement::speed::pace::Quickness,
};

/// Stands for the position of a goal that nobody knows yet.
pub(super) const NOWHERE: Vec3 = Vec3::MAX;

/// What a path is asked for with.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// A way from cover to cover.
    Covered,
    /// Through the air.
    Fly,
    /// Through the air, to attack somebody.
    AttackFromAir(Option<ReferenceKey>),
    /// From place to place in the air, staying there.
    Hover(Vec<Destination>),
    /// Out of the air to the ground.
    Land(Landing),
    /// To the best one of several goals.
    ToAny,
    /// Around a place in the air, with this radius.
    Orbit(f32),
    /// Nowhere: the fighter only turns.
    Turn,
    /// Over the ground.
    Walk,
    /// Straight ahead.
    GoStraight,
    /// To the best one of several goals. Each has a number that the way there costs more.
    ToCheapest(Vec<f32>),
    /// To a place that is not known yet.
    LookFor(Search),
}

/// How somebody lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// What they land at, such as a marker.
    pub at: Option<ReferenceKey>,
    /// Which way they look then.
    pub heading: f32,
    /// A number for the way in which they come down. What each one means is not known.
    pub manner: u32,
    /// How far around the goal they look for a place to land. Without one, they look no further.
    pub search_radius: f32,
}

impl Ask {
    /// The kind, without what belongs to it.
    pub fn kind(&self) -> AskKind {
        match self {
            Self::Covered => AskKind::Covered,
            Self::Fly => AskKind::Flight,
            Self::AttackFromAir(_) => AskKind::FlyingAttack,
            Self::Hover(_) => AskKind::Hover,
            Self::Land(_) => AskKind::Landing,
            Self::ToAny => AskKind::MultiGoal,
            Self::Orbit(_) => AskKind::Orbit,
            Self::Turn => AskKind::RotatePath,
            Self::Walk => AskKind::Standard,
            Self::GoStraight => AskKind::StraightPath,
            Self::ToCheapest(_) => AskKind::WeightedMultiGoal,
            Self::LookFor(search) => AskKind::Search(*search),
        }
    }

    /// Nobody has to search for a way that only goes straight ahead.
    pub(super) fn is_straight(&self) -> bool {
        matches!(self, Self::Turn | Self::GoStraight)
    }

    /// Whoever moves somebody in the air keeps the first order, and only hears what is new in it.
    pub(super) fn is_in_air(&self) -> bool {
        match self {
            Self::Fly | Self::AttackFromAir(_) | Self::Hover(_) | Self::Land(_) | Self::Orbit(_) => true,
            Self::Covered
            | Self::ToAny
            | Self::Turn
            | Self::Walk
            | Self::GoStraight
            | Self::ToCheapest(_)
            | Self::LookFor(_) => false,
        }
    }

    /// Completes an order once its destination is known.
    pub(super) fn complete(&self, order: &mut Order) {
        match self {
            Self::Land(landing) => {
                order.request.path.goal.facing = Some(Facing::Heading(landing.heading));
                order.request.path.allowance.insert(f4_navigation::Allowance::INCOMPLETE);
            }
            Self::ToCheapest(costs) => {
                for (goal, cost) in order.goals.iter_mut().zip(costs) {
                    goal.cost = *cost;
                }
            }
            Self::Covered
            | Self::Fly
            | Self::AttackFromAir(_)
            | Self::Hover(_)
            | Self::ToAny
            | Self::Orbit(_)
            | Self::Turn
            | Self::Walk
            | Self::GoStraight
            | Self::LookFor(_) => {}
        }
    }
}

/// How fast somebody goes and turns on a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// The pace, where 1 is walking and 2 is running.
    pub pace: f32,
    /// How fast they get to it, in parts of their running speed per second.
    pub acceleration: f32,
    /// How fast they get slower.
    pub deceleration: f32,
    /// How fast they begin to turn.
    pub turning: f32,
}

bitflags! {
    /// What has happened to an [`Order`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Searched: u8 {
        /// The search for a way is over.
        const IS_OVER = 1;
        /// It found one.
        const FOUND = 1 << 1;
    }
}

/// What is asked of whoever searches for the way and walks along it.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// Where the way begins, where it leads, and what to keep away from.
    pub request: Request,
    /// The goals of who takes [any of several](Ask::ToAny). Who searches gives back the number of the one that it leads
    /// to as [`Self::chosen`].
    pub goals: Vec<PossibleGoal>,
    /// The number of the goal that the way leads to, if there are several.
    pub chosen: Option<usize>,
    /// Who goes. The radius is the one for ways.
    pub walker: Walker,
    /// How far above the ground they float, or 0.
    pub float_height: f32,
    /// How fast they go. Without it, as they usually do.
    pub drive: Option<Drive>,
    /// Somebody whom they do not make way for. They do for all others.
    pub ignores: Option<ActorKey>,
    /// Whose keys open the doors on the way.
    pub keys: Option<ActorKey>,
    /// What applies to the search. Only the rules for that count here.
    pub rules: Rules,
    /// Whether the way ends without an animation.
    pub ends_plainly: bool,
    /// What has happened to it.
    pub searched: Searched,
}

/// Somebody who wants to go, as the world knows them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Where they are.
    pub position: Vec3,
    /// The cell around that.
    pub place: navmesh::Place,
    /// Half of their width.
    pub radius: f32,
    /// The same for ways. Who flies has another one than who walks.
    pub path_radius: f32,
    /// The same for ways on the ground.
    pub walk_radius: f32,
    /// How tall they are.
    pub height: f32,
    /// How far above the ground they float, or 0.
    pub float_height: f32,
    /// How they get ahead.
    pub moves: Moves,
    /// Whether they fight on when they swim. Who does not keeps out of water.
    pub fights_in_water: bool,
    /// Whether their race can open doors.
    pub opens_doors: bool,
    /// How fast they move now.
    pub speed: f32,
    /// Whether they sprint.
    pub is_sprinting: bool,
    /// Where to they move, as a compass direction.
    pub heading: f32,
    /// How quickly they get faster, slower, and around.
    pub quickness: Quickness,
    /// How fast they can go, if that is known.
    pub speeds: Option<Speeds>,
}

impl Order {
    /// An order for somebody, without a goal.
    pub(super) fn new(actor: ActorKey, body: &Body, rules: Rules, settings: &PathSettings) -> Self {
        let start = Start {
            position: body.position,
            place: body.place,
            heading: (body.speed > settings.course.heading_speed).then_some(body.heading),
        };
        let mut goal = Destination::new(NOWHERE, navmesh::Place::Cell(None));
        goal.radius = if body.radius > 0.0 { body.radius } else { f32::MAX };
        let mut request = Request::new(f4_navigation::Request::new(start, goal));
        request.path.allowance = f4_navigation::Allowance::empty();
        request.target_height = settings.course.target_height;
        request.never_straight = rules.contains(Rules::NEVER_STRAIGHT);
        request.keeps_to_triangles = rules.contains(Rules::KEEPS_TO_TRIANGLES);
        request.looks_at_goal = rules.contains(Rules::LOOKS_AT_GOAL);
        let mut moves = body.moves;
        moves.set(Moves::SWIM, body.fights_in_water);
        let closed_doors = if body.opens_doors { ClosedDoors::IfAllowed } else { ClosedDoors::Avoid };
        Self {
            request,
            goals: Vec::new(),
            chosen: None,
            walker: Walker { radius: body.path_radius, height: body.height, moves, closed_doors },
            float_height: body.float_height,
            drive: None,
            ignores: None,
            keys: body.opens_doors.then_some(actor),
            rules: rules & Rules::FOR_SEARCH,
            ends_plainly: false,
            searched: Searched::empty(),
        }
    }

    /// Changes the pace, and keeps how quickly somebody gets to it.
    pub(super) fn set_pace(
        &mut self,
        pace: f32,
        quickness: impl FnOnce() -> Option<Quickness>,
        settings: &PathSettings,
    ) {
        self.drive = match self.drive {
            Some(drive) => Some(Drive { pace, ..drive }),
            None => quickness().map(|quickness| Drive {
                pace,
                acceleration: quickness.acceleration * settings.course.acceleration,
                deceleration: quickness.deceleration * settings.course.deceleration,
                turning: quickness.turning * settings.course.turning,
            }),
        };
    }

    /// Takes over a way that somebody has found. Who did not know the goal knows it now.
    pub(super) fn accept(&mut self, way: &Path) {
        if let Some(last) = way.points.last().filter(|_| !self.request.has_goal) {
            self.request.path.goal.position = last.position;
            self.request.path.goal.place = way.stops.last().map_or(self.request.path.goal.place, |stop| stop.place);
            self.request.has_goal = true;
        }
        self.searched = Searched::all();
    }

    /// The straight way from the start to the goal. Nobody checks what is between them.
    pub(super) fn straight_way(&self) -> Arc<Path> {
        let (start, goal) = (&self.request.path.start, &self.request.path.goal);
        let point = |position| PathPoint {
            footing: Footing::Unknown,
            position,
            tangent: Vec3::ZERO,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        };
        Arc::new(Path {
            stops: vec![Stop::at(start.position, start.place), Stop::at(goal.position, goal.place)],
            loaded: Some(0..=1),
            points: vec![point(start.position), point(goal.position)],
            outcome: Outcome::Complete,
        })
    }
}
