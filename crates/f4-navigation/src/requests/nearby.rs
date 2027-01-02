//! Any place close to another one, by chance.

use std::cell::{Cell, RefCell};

use f4_core::random::Random;
use f4_forms::navmesh::Place;
use glam::{Vec3, Vec3Swizzles};

use crate::{
    ClosedDoors, Hazard, HazardKind, Location, PathBuilder, Reach, Search, Stop, Surface, Walker,
    avoid::cost_at,
    meshes::{EdgeAt, TriangleAt},
    open::{Open, Step},
    plane,
    search::number,
};

/// Which roads count for a [`Stroll`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Roads {
    /// The place can be on a road or beside it.
    #[default]
    Any,
    /// It is where [people like to walk](Surface::PREFERRED).
    Only,
    /// It is never there.
    Never,
}

/// Which place of a triangle is taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// Any place on it. The least distance counts from this position. Without one, it does not count at all.
    Anywhere(Option<Vec3>),
    /// Any place on the first triangle whose middle fits: it is further away than some distance between the least and the
    /// greatest one, and there is room. If there is none, any place on the last triangle that looked good.
    ByMiddle,
}

/// A search for any place close to another one.
#[derive(Clone, Copy, Debug)]
pub struct Stroll<'a> {
    /// Where it begins.
    pub from: Vec3,
    /// The cell around that.
    pub place: Place,
    /// How far away the place is at least and at most, in game units.
    pub distance: [f32; 2],
    /// Whether it is on a road.
    pub roads: Roads,
    /// Which place of a triangle it is.
    pub pick: Pick,
    /// Where it is not.
    pub hazards: &'a [Hazard],
}

/// Where the hazards are, more or less: the search goes away from there first.
#[derive(Clone, Copy, Debug, Default)]
struct Danger {
    center: Vec3,
    reach: f32,
}

impl Danger {
    /// The middle of all hazards, seen from a position, where those that cost more count more.
    fn of(hazards: &[Hazard], from: Vec3) -> Self {
        if hazards.is_empty() {
            return Self::default();
        }
        let closest = |hazard: &Hazard| match hazard.kind {
            HazardKind::Sphere | HazardKind::Blocked => hazard.position,
            HazardKind::Line(end) => plane::closest_on_segment(from, [hazard.position, end]),
        };
        let sum = hazards.iter().fold(Vec3::ZERO, |sum, hazard| sum + closest(hazard) * hazard.cost);
        let cost: f32 = hazards.iter().fold(0.0, |sum, hazard| sum + hazard.cost);
        Self { center: sum * (1.0 / cost), reach: hazards.iter().fold(0.0, |sum, hazard| sum + hazard.radius) }
    }

    /// How much there is left to go to get out of it.
    fn rest(&self, position: Vec3, factor: f32) -> f32 {
        let rest = (self.reach - (position - self.center).length()) * factor;
        // Unlike `clamp`, this also takes a reach below 0.
        if rest > self.reach { self.reach } else { rest.max(0.0) }
    }
}

/// Any place on a triangle, each as likely as the others.
fn any_place([a, b, c]: [Vec3; 3], random: &mut Random) -> Vec3 {
    let (mut first, mut second) = (random.unit(), random.unit());
    if second + first >= 1.0 {
        (first, second) = (1.0 - first, 1.0 - second);
    }
    a + ((b - a) * first + (c - a) * second)
}

fn distance_squared(a: Vec3, b: Vec3) -> f32 {
    (a - b).xy().length_squared()
}

impl PathBuilder<'_> {
    /// Finds any place that the walker can get to, by chance. Gives nothing if there is none, or if nothing to walk on is
    /// where it is to begin. The walker has room there.
    pub fn stroll(&self, wanted: &Stroll<'_>, random: &mut Random) -> Option<Location> {
        let mut start = Stop::at(wanted.from, wanted.place);
        self.move_to_mesh(&mut start);
        let at = self.triangle_of(&start)?;
        let [least, most] = wanted.distance;
        let farther_than = random.between(least, most);
        let danger = Danger::of(wanted.hazards, start.position);
        // Unlike on a path, somebody who may open all doors does not go through closed ones. Only locks are asked.
        let closed_doors = match self.walker.closed_doors {
            ClosedDoors::Open => ClosedDoors::Avoid,
            other => other,
        };
        let walker = Walker { closed_doors, ..*self.walker };
        let surroundings = Some(self.surroundings);
        let search = Search { surroundings, ..Search::new(self.meshes, self.settings, &walker) };

        let mut open = Open::new(f32::INFINITY);
        let first = Location { at, position: self.meshes.center(at) };
        open.start(number(self.meshes, at), first, danger.rest(first.position, self.settings.preferred));
        let (random, found) = (RefCell::new(random), Cell::new(None));
        let is_goal = |place: &Location| {
            let goal = match wanted.pick {
                Pick::Anywhere(apart) => self.place_on(place, wanted, start.position, apart, &mut random.borrow_mut()),
                Pick::ByMiddle => {
                    let way = distance_squared(start.position, place.position).sqrt();
                    let fits = self.is_wanted_road(place.at, wanted.roads) && way >= farther_than;
                    (fits && self.is_free(place, wanted.hazards)).then_some(*place)
                }
            };
            found.set(goal);
            goal.is_some()
        };
        let way = open.find(is_goal, |open, current, steps| {
            let node = open.node(current);
            for edge in in_any_order(node.place.at, &mut random.borrow_mut()) {
                let Some(EdgeAt { at, .. }) = self.meshes.other_side(edge) else { continue };
                let place = Location { at, position: self.meshes.center(at) };
                let toll = if search.can_go(edge, place) { search.doorkeeper().toll(at) } else { None };
                let Some(toll) = toll else { continue };
                let length = (place.position - node.place.position).xy().length();
                let cost = search.cost_with_water(length, node.place.at, at) + toll;
                let is_marked = self.meshes.surface(at).contains(Surface::PREFERRED);
                let is_better = match wanted.roads {
                    Roads::Any => false,
                    Roads::Only => is_marked,
                    Roads::Never => !is_marked,
                };
                let factor = if is_better { self.settings.preferred } else { 1.0 };
                let rest = danger.rest(place.position, factor);
                steps.push(Step { key: number(self.meshes, at), place, link: edge, cost: cost + node.cost, rest });
            }
        });
        if wanted.pick == Pick::ByMiddle {
            let last = *way?.places.last()?;
            return Some(Location {
                position: any_place(self.meshes.corners(last.at), &mut random.borrow_mut()),
                ..last
            });
        }
        found.get()
    }

    fn is_wanted_road(&self, at: TriangleAt, roads: Roads) -> bool {
        let is_road = self.meshes.surface(at).contains(Surface::PREFERRED);
        match roads {
            Roads::Any => true,
            Roads::Only => is_road,
            Roads::Never => !is_road,
        }
    }

    /// Looks for a place on a triangle that is not too close, by trying some.
    fn place_on(
        &self,
        triangle: &Location,
        wanted: &Stroll<'_>,
        start: Vec3,
        apart: Option<Vec3>,
        random: &mut Random,
    ) -> Option<Location> {
        /// How often to try if no distance is too short, and how often else for each of the corners and the middle that
        /// is far enough away.
        const TRIES: usize = 20;
        const TRIES_FOR_EACH: usize = 10;

        // The same heights count as for somebody who stands there, but the other way round.
        let height = triangle.position.z - start.z;
        if !self.is_wanted_road(triangle.at, wanted.roads) || height > Reach::USUAL.down || -height > Reach::USUAL.up {
            return None;
        }
        let [least, most] = wanted.distance;
        let least = least.min(most * 0.5);
        let is_far = |place: Vec3| apart.is_none_or(|apart| distance_squared(apart, place) >= least * least);
        let corners = self.meshes.corners(triangle.at);
        let tries = if apart.is_none() {
            TRIES
        } else {
            let places = corners.into_iter().chain([triangle.position]);
            places.filter(|&place| is_far(place)).count() * TRIES_FOR_EACH
        };
        (0..tries).find_map(|_| {
            let position = any_place(corners, random);
            let place = Location { position, ..*triangle };
            let is_near = distance_squared(start, position) <= most * most;
            (is_near && is_far(position) && self.is_free(&place, wanted.hazards)).then_some(place)
        })
    }

    /// Whether the walker has room at a place, and no hazard is there.
    fn is_free(&self, place: &Location, hazards: &[Hazard]) -> bool {
        self.has_room(place, self.walker.radius, true) && cost_at(hazards, place.position) <= 0.0
    }
}

/// The edges of a triangle, in any order.
fn in_any_order(at: TriangleAt, random: &mut Random) -> impl Iterator<Item = EdgeAt> {
    /// In so many ways can three edges follow each other.
    const ORDERS: usize = 6;
    let order = random.below(u32::MAX) as usize % ORDERS;
    let (first, step) = (order / 2, order % 2 + 1);
    (0..3).map(move |count| EdgeAt { at, edge: (first + count * step) % 3 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Meshes, Moves, PathSettings, Walker,
        test_floor::Floor,
        test_world::{TestWorld, info, map, outside},
    };

    #[test]
    fn strolls_end_where_they_may() {
        // Ten squares in a row. The second half is a road, and the last square is under water.
        let road = |x, _| match x {
            9 => Surface::PREFERRED | Surface::WATER,
            5.. => Surface::PREFERRED,
            _ => Surface::empty(),
        };
        let mut meshes = Meshes::default();
        Floor::new(10, 2).with_surfaces(road).add(&mut meshes, 0x800);
        let (map, settings) = (map([info(0x800, outside(), 500.0, &[0x801])]), PathSettings::default());
        let walker = Walker { radius: 10.0, moves: Moves::WALK, ..Walker::default() };
        let world = TestWorld::default();
        let builder =
            PathBuilder { map: &map, meshes: &meshes, surroundings: &world, settings: &settings, walker: &walker };
        let from = Vec3::new(50.0, 50.0, 0.0);
        let wanted = Stroll {
            from,
            place: outside(),
            distance: [200.0, 700.0],
            roads: Roads::Any,
            pick: Pick::Anywhere(Some(from)),
            hazards: &[],
        };
        let mut random = Random::new(3);
        let mut places = |wanted: Stroll<'_>| -> Vec<Vec3> {
            (0..200).filter_map(|_| builder.stroll(&wanted, &mut random)).map(|found| found.position).collect()
        };
        let all = places(wanted);
        assert_eq!(all.len(), 200);
        let is_right = |place: &Vec3| (200.0..=700.0).contains(&(*place - from).xy().length());
        assert!(all.iter().all(is_right));
        // Nobody is closer to an edge than they are wide.
        assert!(all.iter().all(|place| (10.0..=190.0).contains(&place.y)));
        assert!(places(Stroll { roads: Roads::Only, ..wanted }).iter().all(|place| place.x >= 500.0));
        assert!(places(Stroll { roads: Roads::Never, ..wanted }).iter().all(|place| place.x <= 500.0));
        // The water is too far for who walks, and there is nothing else so far away.
        assert!(places(Stroll { distance: [1900.0, 2000.0], ..wanted }).is_empty());
        let hazard = Hazard { position: from, radius: 500.0, cost: 1.0, kind: HazardKind::Sphere };
        let away = places(Stroll { hazards: &[hazard], ..wanted });
        assert!(!away.is_empty() && away.iter().all(|place| (*place - from).length() >= 500.0));
    }
}
