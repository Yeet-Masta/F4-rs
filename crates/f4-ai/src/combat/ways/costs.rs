//! What a step costs: its length, the detour around what the fighter keeps away from, and the areas that they like.

use std::f32::consts::PI;

use f4_core::maths::Sphere;
use f4_navigation::{Hazard, HazardKind};
use glam::{Vec3, Vec3Swizzles};

use super::{Request, SearchSettings, search::Spot};
use crate::combat::shapes::{Line, Part, Segment};

/// A step from one triangle to the next.
#[derive(Clone, Copy, Debug)]
pub struct Leg<'a> {
    /// Where it begins.
    pub from: &'a Spot,
    /// Where it ends.
    pub to: &'a Spot,
    /// How long it is.
    pub length: f32,
}

/// The square of a distance, added up in the order of the original.
pub(super) fn distance_squared(one: Vec3, other: Vec3) -> f32 {
    let offset = one - other;
    offset.y * offset.y + offset.x * offset.x + offset.z * offset.z
}

pub(super) fn distance(one: Vec3, other: Vec3) -> f32 {
    distance_squared(one, other).sqrt()
}

/// What a step costs everybody who fights. The greatest number stands for what is not possible.
pub(super) fn price(leg: &Leg<'_>, request: &Request, is_backward: bool, settings: &SearchSettings) -> f32 {
    let Leg { from, to, length } = *leg;
    let segment = Segment::between(from.place.position, to.place.position);
    let mut cost = length;
    for hazard in &request.path.hazards {
        match detour(&segment, length, hazard, request.keeps_to_triangles, is_backward) {
            Some(detour) => cost += detour,
            None => return f32::MAX,
        }
    }
    if cost >= f32::MAX {
        cost
    } else if from.is_preferred && !to.is_preferred {
        cost + settings.leaving_preferred
    } else if to.is_preferred {
        cost * settings.preferred
    } else {
        cost
    }
}

/// What a step costs more because it goes through something to keep away from: the way around it, as often as its cost
/// says. Gives nothing if nobody may go through.
fn detour(segment: &Segment, length: f32, hazard: &Hazard, is_strict: bool, is_backward: bool) -> Option<f32> {
    // Of a line, only the first end counts here.
    let ball = Sphere { center: hazard.position, radius: hazard.radius };
    if ball.radius <= 0.0 || segment.through_ball(&ball).is_none() {
        return Some(0.0);
    }
    let Some(part) = Line(*segment).through_ball(&ball) else { return Some(0.0) };
    let is_wall = hazard.cost >= f32::MAX || hazard.kind == HazardKind::Blocked && is_strict;
    let weight = match hazard.kind {
        _ if is_wall && !is_leaving(segment, &part, &ball, is_backward) => return None,
        _ if is_wall => 1.0,
        // Nobody goes through this either, but that is for who straightens the way.
        HazardKind::Blocked => 1.0,
        HazardKind::Sphere | HazardKind::Line(_) => hazard.cost,
    };
    let offset = |place: f32| segment.start() + segment.vector() * place - ball.center;
    let (first, last) = (offset(part.from), offset(part.to));
    let cosine = (first.y * last.y + first.x * last.x + first.z * last.z) / (ball.radius * ball.radius);
    let angle = if cosine <= -1.0 {
        PI
    } else if cosine < 1.0 {
        cosine.acos()
    } else {
        0.0
    };
    let arc = ball.radius * angle;
    // How much of the step is inside.
    let inside = part.to.min(1.0) - part.from.max(0.0);
    let more = inside / (part.to - part.from) * arc - inside * length;
    Some(more.max(0.0) * weight)
}

/// Whether a step that begins in a ball leads out of it. A backward search comes from the other side.
fn is_leaving(segment: &Segment, part: &Part, ball: &Sphere, is_backward: bool) -> bool {
    let outward = segment.vector().xy().dot((segment.start() - ball.center).xy());
    if is_backward { part.to >= 1.0 && outward < 0.0 } else { part.from <= 0.0 && outward > 0.0 }
}
