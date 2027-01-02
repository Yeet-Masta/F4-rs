//! What the player looks at while building: what they could take up, and where a wire could end.

use f4_physics::{Hit, Pose, Shape, Sought, Sweep};
use glam::{Quat, Vec3};

use super::{
    JOINED, Surroundings, View, filter_of,
    item::meters,
    layer::{ACTOR_ZONE, NAVIGATION_CUT, NOT_COLLIDABLE, STATIC, TERRAIN, TRIGGER},
    sought,
};

/// What the player looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glance {
    /// Something to take up, scrap or store. What stands before it hides it.
    Choose,
    /// Something to which a wire can lead, also through walls.
    Connect,
    /// Something to lay a held thing beside. What stands before it hides it too.
    Beside,
}

impl Glance {
    /// How far the player can look.
    fn reach(self) -> f32 {
        match self {
            Self::Choose | Self::Connect => 600.0,
            Self::Beside => 500.0,
        }
    }

    /// Whether the first thing on the way ends the search, even if it is not what is looked for.
    fn is_hidden_by_others(self) -> bool {
        match self {
            Self::Choose | Self::Beside => true,
            Self::Connect => false,
        }
    }
}

/// What something on the way is for somebody who looks for a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Met<T> {
    /// Nothing that one sees: a marker, an area, or the player.
    Nothing,
    /// Something else, or something that the player may not touch.
    Other,
    /// What is looked for. For a part of a plant that can move, it is the plant.
    Sought(T),
}

/// What the player looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen<T> {
    /// The thing.
    pub thing: T,
    /// Where the look meets it.
    pub place: Vec3,
}

/// What decides whether something can be chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// Whether it belongs to the settlement.
    pub is_member: bool,
    /// Whether it is somebody who works for the settlement, and lives.
    pub is_worker: bool,
    /// Whether it can be built, scrapped, stored or carried.
    pub can_be_handled: bool,
    /// Whether it is in the area of the settlement.
    pub is_inside: bool,
    /// Whether somebody uses a place on it.
    pub is_used: bool,
}

impl Choice {
    /// Whether the player can choose it. What belongs to the settlement can also be chosen from outside of it.
    pub fn is_open(self) -> bool {
        (self.is_member || self.is_worker || self.can_be_handled && self.is_inside) && !self.is_used
    }
}

/// Finds what the player looks at. `judge` says what each thing on the way is.
pub fn look<S: Surroundings>(
    around: &S,
    view: &View,
    glance: Glance,
    judge: impl Fn(S::Thing) -> Met<S::Thing>,
) -> Option<Seen<S::Thing>> {
    let is_hidden = glance.is_hidden_by_others();
    for hit in on_the_way(around, view, glance.reach()) {
        let filter = filter_of(around, &hit);
        if is_hidden && filter.group == JOINED && filter.layer != NOT_COLLIDABLE {
            return None;
        }
        if filter.layer == TRIGGER {
            continue;
        }
        match around.owner(hit.body).map(&judge) {
            Some(Met::Sought(thing)) => return Some(Seen { thing, place: hit.point }),
            Some(Met::Other) if is_hidden => return None,
            None if is_hidden && matches!(filter.layer, TERRAIN | STATIC) => return None,
            Some(Met::Other | Met::Nothing) | None => {}
        }
    }
    None
}

/// What a small ball meets that flies to where the player looks, the nearest first. Each body is there once, where it is
/// nearest to the eyes.
fn on_the_way(around: &impl Surroundings, view: &View, reach: f32) -> Vec<Hit> {
    /// How large the ball is, in meters.
    const RADIUS: f32 = 0.1;
    let shape = Shape::Sphere { center: Vec3::ZERO, radius: meters(RADIUS) };
    let hidden = 1_u64 << ACTOR_ZONE | 1_u64 << NAVIGATION_CUT;
    let sweep = Sweep {
        shape: &shape,
        from: Pose { position: view.place, rotation: Quat::IDENTITY },
        to: view.place + view.direction * reach,
        sought: Sought { layers: Some(!hidden), ..sought(&[]) },
    };
    let mut hits = Vec::new();
    around.physics().sweep_all(&sweep, &mut hits);
    let away = |hit: &Hit| hit.point.distance_squared(view.place);
    let mut nearest: Vec<Hit> = Vec::new();
    for hit in hits {
        match nearest.iter_mut().find(|other| other.body == hit.body) {
            Some(other) if away(&hit) < away(other) => *other = hit,
            Some(_) => {}
            None => nearest.push(hit),
        }
    }
    nearest.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    nearest
}

#[cfg(test)]
mod tests {
    use super::Choice;

    #[test]
    fn strangers_can_only_be_chosen_inside() {
        let stranger = Choice { can_be_handled: true, ..Choice::default() };
        assert!(!stranger.is_open());
        assert!(Choice { is_inside: true, ..stranger }.is_open());
        assert!(!Choice { is_inside: true, ..Choice::default() }.is_open());
    }

    #[test]
    fn what_somebody_uses_stays_where_it_is() {
        let member = Choice { is_member: true, ..Choice::default() };
        assert!(member.is_open() && !Choice { is_used: true, ..member }.is_open());
    }
}
