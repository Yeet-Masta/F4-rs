//! The points of a patrol: what they are, and how somebody gets there.

use f4_core::maths;
use f4_navigation::Facing;
use f4_world::ReferenceKey;

use super::{Patrol, Patroller, Scene, Visit};
use crate::{
    life::Movement,
    packages::{
        places::{Area, Around, Kind, Surroundings},
        tree::walk::order::{Aim, Order, WayKey, Where},
    },
};

/// How close to markers somebody has to come at least, in game units.
const LEAST_RADIUS: f32 = 35.0;

/// A point of a patrol.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    /// Where it is.
    pub place: Where,
    /// The direction of it, as an angle from north in radians.
    pub heading: f32,
    /// What it is.
    pub kind: Kind,
    /// Whether it cannot be seen. This is so for all kinds of markers.
    pub is_marker: bool,
    /// Whether it is for those who fly. Only markers can be.
    pub is_in_sky: bool,
    /// Whether it floats in the water or the air.
    pub floats: bool,
    /// Whether this is furniture that the original calls special, where nobody stays just because it is there.
    pub is_special: bool,
    /// For how many seconds somebody stays there, if it says so.
    pub seconds: Option<f32>,
}

impl Patrol {
    /// The point to which somebody goes, or where they are.
    pub(super) fn current<W, P: Patroller>(&self, visit: &Visit<'_, W, P>) -> Option<(ReferenceKey, Post)> {
        let point = self.route.current()?;
        Some((point, visit.patroller.post(point)?))
    }

    /// A point that comes later.
    pub(super) fn later<W, P: Patroller>(
        &self,
        steps: u32,
        repeats: bool,
        visit: &Visit<'_, W, P>,
    ) -> Option<(ReferenceKey, Post)> {
        let point = self.route.ahead(steps, repeats)?;
        Some((point, visit.patroller.post(point)?))
    }

    /// How close to the current point is close enough.
    pub(super) fn radius_of_point<W, P: Patroller>(&self, visit: &Visit<'_, W, P>) -> f32 {
        match self.current(visit).map(|(_, post)| post.kind) {
            Some(Kind::IdleMarker) => LEAST_RADIUS,
            Some(kind) if self.radius == 0.0 || kind == Kind::HeadingMarker => self.radius.max(LEAST_RADIUS),
            _ => self.radius,
        }
    }

    /// Whether the person is at the current point.
    pub(super) fn is_at_point<W: Surroundings, P: Patroller>(
        &self,
        (point, post): (ReferenceKey, Post),
        visit: &Visit<'_, W, P>,
    ) -> bool {
        /// How much further up or down they can be.
        const HEIGHT: f32 = 180.0;

        let Scene { person, world, nearness, settings, .. } = *visit.scene;
        let radius = self.radius_of_point(visit) + settings.slack;
        let area = Around::new(point, post.kind, radius, nearness).with_height(HEIGHT, nearness);
        Area::Around(area).contains(person, world)
    }

    /// Whether somebody passes a point without stopping there.
    pub(super) fn passes_by<W: Surroundings, P: Patroller>(&self, post: &Post, visit: &Visit<'_, W, P>) -> bool {
        let sentry = visit.patroller.sentry();
        if sentry.is_flying() {
            return post.is_in_sky;
        }
        let Scene { inputs, settings, .. } = visit.scene;
        let is_marker = matches!(post.kind, Kind::Marker | Kind::HeadingMarker | Kind::IdleMarker);
        if !is_marker
            || post.seconds_there(inputs.seconds_at_points, settings.seconds_at_furniture) > 0.0
            || self.later(1, inputs.repeats, visit).is_none()
            || sentry.has_idles
        {
            return false;
        }
        if self.route.points().len() > 2 || sentry.place.space != post.place.space {
            return true;
        }
        // With two points, they would otherwise turn around at once.
        let width = (self.radius_of_point(visit) + settings.slack) * 2.0;
        let apart = (sentry.place.position - post.place.position).abs();
        apart.x >= width || apart.y >= width
    }

    /// Goes at the right speed for the distance to a point. One that is gone is far away. `way` is the one behind which they do not stop.
    pub(super) fn set_speed<W, P: Patroller>(
        &self,
        post: Option<&Post>,
        way: Option<WayKey>,
        visit: &mut Visit<'_, W, P>,
    ) {
        /// From how far away somebody can be faster than walking.
        const FAR: f32 = 64.0;

        let radius = self.radius_of_point(visit);
        let Visit { patroller, .. } = visit;
        let sentry = patroller.sentry();
        let distance = post.map_or(f32::MAX, |post| sentry.place.distance_squared(&post.place));
        let is_far = sentry.package_has_speed && distance > FAR * FAR;
        let movement = if is_far { patroller.movement_for(distance, radius) } else { Movement::WALKS };
        patroller.set_movement(movement, is_far);
        if let Some(way) = way {
            let pace = patroller.pace();
            patroller.set_end_pace(way, pace);
        }
    }
}

impl Post {
    /// For how many seconds somebody stays there, of what the package says and what is usual at furniture.
    pub(super) fn seconds_there(&self, by_package: Option<f32>, at_furniture: f32) -> f32 {
        match (self.seconds, by_package) {
            (Some(seconds), _) => seconds.max(0.0),
            (None, Some(seconds)) => seconds,
            (None, None) if self.kind == Kind::Furniture && !self.is_special => at_furniture,
            (None, None) => 0.0,
        }
    }

    /// What is asked for the way there.
    pub(super) fn order(&self, radius: f32, patroller: &impl Patroller) -> Order {
        let sentry = patroller.sentry();
        let flies = sentry.is_flying();
        Order {
            is_soft: self.is_marker,
            flies,
            floats: sentry.floats && self.floats,
            ..Order::new(self.place, if flies { f32::MAX } else { radius })
        }
    }

    /// The same where the player is not close. There, all points count as equally large, and who flies is decided by them.
    pub(super) fn order_far(&self, patroller: &impl Patroller) -> Order {
        Order {
            is_soft: self.is_marker,
            flies: self.is_in_sky,
            floats: self.floats && patroller.sentry().floats,
            ..Order::new(self.place, if self.is_in_sky { f32::MAX } else { LEAST_RADIUS })
        }
    }

    /// Where somebody looks there, in case a marker says it.
    pub(super) fn aim(&self, marker_angle: f32) -> Option<Aim> {
        let tolerance = match self.kind {
            Kind::IdleMarker => Some(marker_angle.to_radians()),
            Kind::HeadingMarker => None,
            _ => return None,
        };
        Some(Aim { at: Facing::Heading(self.heading), tolerance })
    }
}

/// The direction in which a way ends, if it has one.
pub(super) fn heading_at_end(order: &Order) -> Option<f32> {
    match order.aim?.at {
        Facing::Heading(heading) => Some(heading),
        Facing::Toward(point) => {
            maths::heading((point - order.goal.position).with_z(0.0)).map(f4_navigation::walk::angles::wrapped)
        }
    }
}
