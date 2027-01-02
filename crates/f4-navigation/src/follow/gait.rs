//! Where to go to follow a path, for somebody who is not exactly on it.

use glam::Vec3;

use super::{
    FollowSettings,
    track::{Mark, Spot, Track, Way},
};
use crate::walk::{Body, Medium};

/// The square of the length, in the order in which the original adds it up in most places.
pub(super) fn square(vector: Vec3) -> f32 {
    vector.x * vector.x + vector.z * vector.z + vector.y * vector.y
}

/// The length. What is infinitely long counts as nothing.
pub(super) fn length(vector: Vec3) -> f32 {
    let length = square(vector).sqrt();
    if length == f32::INFINITY { 0.0 } else { length }
}

/// The square of the length, added up in the other order.
fn square_from_level(vector: Vec3) -> f32 {
    vector.x * vector.x + vector.y * vector.y + vector.z * vector.z
}

/// The unit vector, or 0 for what has no length or an infinite one.
pub(super) fn unit(vector: Vec3) -> Vec3 {
    let length = square_from_level(vector).sqrt();
    if length == 0.0 || length == f32::INFINITY { Vec3::ZERO } else { vector / length }
}

/// The square of the shortest way that has a direction.
const SHORTEST_SQUARED: f32 = 0.01;

/// Where the path leads from a place, for somebody who is beside it by `to_path`. Nothing if nobody can tell.
///
/// Where its direction is not known, or leads away from somebody who is farther than their radius from the path, it is
/// that to a place a bit ahead.
pub(super) fn direction(track: Track<'_>, spot: Spot, to_path: Vec3, radius: f32) -> Option<Vec3> {
    /// How far ahead, or back, to look.
    const STEP: f32 = 10.0;
    // Beyond the end, the original goes on with the direction at the end.
    let tangent = track.tangent(spot.mark).or_else(|| track.tangent(track.end())).unwrap_or_default();
    let along = {
        let product = to_path * tangent;
        product.x + product.y + product.z
    };
    let is_close = to_path.x * to_path.x + to_path.y * to_path.y <= radius * radius;
    if square_from_level(tangent) > SHORTEST_SQUARED && (along >= 0.0 || is_close) {
        return Some(unit(tangent));
    }
    if let Some(ahead) = track.at_distance(spot.mark, STEP, Way::Ahead, 1.0) {
        return Some(unit(ahead.position - spot.position));
    }
    if let Some(behind) = track.at_distance(spot.mark, STEP, Way::Back, 1.0) {
        return Some(unit((behind.position - spot.position) * -1.0));
    }
    let way = track.position(track.end())? - spot.position;
    (square_from_level(way) >= SHORTEST_SQUARED).then(|| unit(way))
}

/// Where somebody goes, and whether that leads them back to the path.
pub(super) struct Heading {
    pub(super) direction: Vec3,
    pub(super) leads_back: bool,
}

/// Where somebody has to go to follow the path. The farther they are beside it, the more directly they go to it.
///
/// Whoever has begun to go back, as `leads_back` says, does so until they are exactly on it.
pub(super) fn heading(
    track: Track<'_>,
    spot: Spot,
    body: &Body,
    [radius, path_radius]: [f32; 2],
    leads_back: bool,
    settings: &FollowSettings,
) -> Option<Heading> {
    /// Closer than this, somebody is on the path.
    const ON_PATH: f32 = 0.1;
    let to_path = level_on_ground(spot.position - body.position, body);
    let distance = length(to_path);
    let Some(along) = direction(track, spot, to_path, radius) else {
        return (square_from_level(to_path) > SHORTEST_SQUARED)
            .then_some(Heading { direction: to_path, leads_back: false });
    };
    if distance <= if leads_back { ON_PATH } else { radius } {
        return Some(Heading { direction: along, leads_back: false });
    }
    let part = distance / (path_radius * settings.straight_back);
    let part = if part > 1.0 {
        1.0
    } else if part >= 0.0 {
        part
    } else {
        0.0
    };
    let back = to_path * (1.0 / distance);
    Some(Heading { direction: along * (1.0 - part) + back * part, leads_back: true })
}

/// Who is on the ground cannot go up or down to get to the path.
pub(super) fn level_on_ground(way: Vec3, body: &Body) -> Vec3 {
    match body.medium {
        Medium::Ground => way.with_z(0.0),
        Medium::Open => way,
    }
}

/// How far it is along the path to a place, or to its end. What lies behind is not far.
pub(super) fn length_to(track: Track<'_>, from: Mark, to: Mark) -> f32 {
    if from < to { track.length_between(from, to) } else { 0.0 }
}
