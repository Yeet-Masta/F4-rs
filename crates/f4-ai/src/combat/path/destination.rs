//! Where a path leads, and what happens if that moves.

use f4_world::{ActorKey, ReferenceKey, time::Timer};
use glam::Vec3;

use super::{
    CombatPath, Mover, Order, PathSettings,
    kind::DestinationKind,
    order::{NOWHERE, Searched},
};
use crate::combat::{events::PathState, state::Place, ways::PossibleGoal};
use crate::detection::cones::turn;

/// A place that it is enough to get close to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    /// The place.
    pub place: Place,
    /// How close. Without it, as close as the fighter's own radius.
    pub radius: Option<f32>,
}

/// A thing to go to, which can move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// Where the path leads. That is the thing, or where it will be soon.
    pub near: Near,
    /// The thing. Without it, the path still leads to one of [several](Destination::Things).
    pub thing: Option<ReferenceKey>,
    /// When it is looked at again.
    pub look: Timer,
}

/// Where a path leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Destination {
    /// To whatever the search finds.
    Nowhere,
    /// To a place.
    Place(Near),
    /// To one of several places.
    Places(Vec<Near>),
    /// To a thing.
    Thing(Target),
    /// To one of several things, each of which it is enough to get so close to.
    Things {
        /// The one that the path leads to, once that is known.
        target: Target,
        /// All of them.
        all: Vec<(Option<ReferenceKey>, Option<f32>)>,
    },
    /// To somebody.
    Person {
        /// Who and where.
        target: Target,
        /// How tall they are.
        height: f32,
    },
    /// To somebody, and it also matters where they look.
    Leader {
        /// Who and where.
        target: Target,
        /// How tall they are.
        height: f32,
        /// Which way they aimed when somebody looked last, in radians.
        heading: f32,
    },
}

/// What has become of a [`Destination`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// Nothing.
    None,
    /// It is gone.
    Gone,
    /// It is somewhere else.
    Moved,
}

impl Target {
    /// Somebody or something, where they are now.
    pub fn new(thing: ReferenceKey, place: Place, radius: Option<f32>) -> Self {
        Self { near: Near { place, radius }, thing: Some(thing), look: Timer::STOPPED }
    }

    /// Nothing yet, as long as nobody knows to which of several things the path leads.
    pub fn unknown() -> Self {
        let place = Place { position: Vec3::ZERO, space: None };
        Self { near: Near { place, radius: None }, thing: None, look: Timer::STOPPED }
    }
}

impl Destination {
    /// The kind, without the rest.
    pub fn kind(&self) -> DestinationKind {
        match self {
            Self::Nowhere => DestinationKind::None,
            Self::Place(_) => DestinationKind::Location,
            Self::Places(_) => DestinationKind::Locations,
            Self::Thing(_) => DestinationKind::Ref,
            Self::Things { .. } => DestinationKind::Refs,
            Self::Person { .. } => DestinationKind::Actor,
            Self::Leader { .. } => DestinationKind::FollowActor,
        }
    }

    fn target(&mut self) -> Option<&mut Target> {
        match self {
            Self::Nowhere | Self::Place(_) | Self::Places(_) => None,
            Self::Thing(target)
            | Self::Things { target, .. }
            | Self::Person { target, .. }
            | Self::Leader { target, .. } => Some(target),
        }
    }

    /// The thing that the path leads to. One that is gone is forgotten.
    fn thing(&mut self, mover: &impl Mover) -> Option<ReferenceKey> {
        let target = self.target()?;
        target.thing = target.thing.filter(|thing| mover.place(*thing).is_some());
        target.thing
    }

    /// Where the thing is that the path leads to, or will be soon. Nothing if it is no person but should be one.
    fn place_of(
        &self,
        thing: ReferenceKey,
        actor: ActorKey,
        settings: &PathSettings,
        mover: &impl Mover,
    ) -> Option<Place> {
        match self {
            Self::Person { height, .. } => {
                let person = mover.person(thing)?;
                mover.last_known_place(actor, person).or_else(|| Some(below(person, *height, settings, mover)))
            }
            Self::Leader { height, .. } => Some(below(mover.person(thing)?, *height, settings, mover)),
            Self::Nowhere | Self::Place(_) | Self::Places(_) | Self::Thing(_) | Self::Things { .. } => Some(Place {
                position: mover.place_later(thing, settings.course.anticipated),
                space: mover.place(thing)?.space,
            }),
        }
    }

    /// Writes into an order where it leads.
    pub(super) fn complete(
        &mut self,
        order: &mut Order,
        (actor, state): (ActorKey, PathState),
        settings: &PathSettings,
        mover: &impl Mover,
    ) {
        let has_way = order.searched.contains(Searched::FOUND);
        match self {
            Self::Nowhere if has_way => {}
            Self::Nowhere => order.request.has_goal = false,
            Self::Place(near) => near.complete(order, mover),
            Self::Places(_) if has_way => {}
            Self::Places(places) => {
                order.goals.extend(places.iter().map(|near| near.goal(mover)));
                order.request.has_goal = false;
            }
            Self::Things { all, .. } if !has_way => {
                order.goals.extend(all.iter().map(|&(thing, radius)| {
                    let place = thing.and_then(|thing| mover.place(thing));
                    place.map_or(NO_GOAL, |place| Near { place, radius }.goal(mover))
                }));
                order.request.has_goal = false;
            }
            Self::Thing(_) | Self::Things { .. } | Self::Person { .. } | Self::Leader { .. } => {
                self.aim(order, (actor, state), settings, mover);
            }
        }
        if let Self::Person { height, .. } | Self::Leader { height, .. } = self {
            order.request.target_height = *height;
        }
    }

    /// Leads an order to the one target. Before the path is asked for the first time, that is where it is now.
    fn aim(
        &mut self,
        order: &mut Order,
        (actor, state): (ActorKey, PathState),
        settings: &PathSettings,
        mover: &impl Mover,
    ) {
        if state == PathState::None
            && let Some(thing) = self.thing(mover)
            && mover.is_there(actor)
        {
            let place = self.place_of(thing, actor, settings, mover);
            if let (Some(place), Some(target)) = (place, self.target()) {
                target.near.place = place;
            }
            if let Some(person) = mover.person(thing) {
                order.ignores = Some(person);
            }
        }
        if let Some(target) = self.target() {
            target.near.complete(order, mover);
        }
    }

    /// Looks at where the target is, if it is time for that.
    pub(super) fn look(&mut self, path: &Glance, settings: &PathSettings, mover: &impl Mover) -> Change {
        if let Self::Things { target, all } = self
            && path.is_active
            && target.thing.is_none()
            && let Some(&(thing, radius)) = path.chosen.and_then(|number| all.get(number))
        {
            target.near.radius = radius;
            if let Some((thing, place)) = thing.and_then(|thing| Some((thing, mover.place(thing)?))) {
                (target.thing, target.near.place) = (Some(thing), place);
            }
        }
        let Some(&mut Target { look, .. }) = self.target().filter(|_| path.looks) else { return Change::None };
        let Some(thing) = self.thing(mover) else { return Change::Gone };
        if !look.is_over(mover.clock()) {
            return Change::None;
        }
        let has_moved = self.follow(thing, path.actor, settings, mover);
        let has_turned = self.turn(thing, mover);
        if has_moved || has_turned { Change::Moved } else { Change::None }
    }

    /// Notes where the target is now. Says whether the path has to lead somewhere else.
    fn follow(&mut self, thing: ReferenceKey, actor: ActorKey, settings: &PathSettings, mover: &impl Mover) -> bool {
        if !mover.is_there(actor) {
            return false;
        }
        let new = self.place_of(thing, actor, settings, mover);
        let interval = settings.look.interval(mover.distance_squared(actor, thing));
        let Some(target) = self.target() else { return false };
        target.look = Timer::start(interval, mover.clock());
        let Some(new) = new else { return false };
        let old = target.near.place;
        let has_moved = new.space != old.space
            || (new.position - old.position).length_squared()
                > settings.course.moved_distance * settings.course.moved_distance;
        if has_moved {
            target.near.place = new;
        }
        has_moved
    }

    /// Notes where a leader aims. Says whether that is another direction than before.
    fn turn(&mut self, thing: ReferenceKey, mover: &impl Mover) -> bool {
        /// A smaller turn does not matter.
        const SAME_HEADING: f32 = 5.0_f32.to_radians();
        let Self::Leader { heading, .. } = self else { return false };
        let old = *heading;
        *heading = mover.person(thing).map_or(0.0, |leader| mover.aim_heading(leader));
        turn(old, *heading).abs() > SAME_HEADING
    }
}

/// What a [`Destination`] has to know of its path when it looks at the target.
#[derive(Clone, Copy, Debug)]
pub(super) struct Glance {
    pub(super) actor: ActorKey,
    /// Whether something happens with the path, or is about to.
    pub(super) is_active: bool,
    /// Whether it is somebody's turn to look: they are on the way or try again, and not in the first frame of that.
    pub(super) looks: bool,
    /// Which of several goals the way leads to.
    pub(super) chosen: Option<usize>,
}

impl Glance {
    pub(super) fn of(path: &CombatPath) -> Self {
        use PathState::{Building, Following, Queued, Requeuing, Retrying};
        let (now, before) = (path.state, path.last_state);
        let has_just_found = matches!(before, Building | Queued) && now == Following;
        Self {
            actor: path.actor,
            is_active: matches!(now, PathState::None | Building | Following | Retrying),
            looks: matches!(now, Following | Retrying | Requeuing) && !has_just_found,
            chosen: path.order.as_ref().and_then(|order| order.chosen),
        }
    }
}

/// Stands for a goal that is not there any more, so that the others keep their numbers.
const NO_GOAL: PossibleGoal =
    PossibleGoal { position: NOWHERE, place: f4_forms::navmesh::Place::Cell(None), radius: -1.0, cost: 0.0 };

impl Near {
    fn goal(self, mover: &impl Mover) -> PossibleGoal {
        let radius = self.radius.unwrap_or(super::save::NO_RADIUS);
        PossibleGoal { position: self.place.position, place: mover.cell(self.place), radius, cost: 0.0 }
    }

    fn complete(self, order: &mut Order, mover: &impl Mover) {
        let goal = &mut order.request.path.goal;
        (goal.position, goal.place) = (self.place.position, mover.cell(self.place));
        let radius = self.radius.unwrap_or(goal.radius);
        goal.radius = if radius > 0.0 { radius } else { f32::MAX };
        order.request.has_goal = true;
    }
}

/// Where somebody will be soon. For who floats or hangs from the ceiling, it is a place below them.
fn below(person: ActorKey, height: f32, settings: &PathSettings, mover: &impl Mover) -> Place {
    let drop = if mover.float_height(person) > 0.0 {
        settings.course.float_drop
    } else if mover.is_on_ceiling(person) {
        height
    } else {
        0.0
    };
    let position = mover.place_later(person.into(), settings.course.anticipated) - Vec3::new(0.0, 0.0, drop);
    Place { position, space: mover.place(person.into()).and_then(|place| place.space) }
}
