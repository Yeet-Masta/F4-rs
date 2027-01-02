//! Ways over whole meshes.

use f4_forms::{
    Any, Link,
    navigation::{MeshInfo, Navigation},
};
use glam::Vec3;

use super::{IS_ROAD_END, Map, is_same_space};
use crate::{
    locate::Reach,
    meshes::Meshes,
    open::{Found, Node, Open, Step},
    surroundings::{Gateway, Surroundings},
    walker::{ClosedDoors, PathSettings},
};

/// A search for a way over whole meshes, which do not have to be loaded.
#[derive(Clone, Copy, Debug)]
pub struct MapSearch<'a> {
    /// All meshes.
    pub map: &'a Map,
    /// Those that are loaded. They tell more exactly where doors lead.
    pub meshes: &'a Meshes,
    /// Knows the doors.
    pub surroundings: &'a dyn Surroundings,
    /// What doors cost.
    pub settings: &'a PathSettings,
    /// What the walker does about doors.
    pub closed_doors: ClosedDoors,
}

/// A way over whole meshes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapRoute {
    /// The meshes, beginning with that of the start.
    pub meshes: Vec<Link<Navigation>>,
    /// How one gets from each mesh to the next: through a door, or else over an edge that they share.
    pub doors: Vec<Option<Link<Any>>>,
    /// Whether it gets to the goal. Otherwise it may end at the mesh closest to it, or be empty.
    pub is_complete: bool,
}

/// Where a way begins or ends.
#[derive(Clone, Copy, Debug)]
struct End {
    position: Vec3,
    mesh: Link<Navigation>,
}

/// Which way somebody would go through the doors that a search finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    /// From the start of the search to its goal.
    Onward,
    /// From the goal to the start. So it is the door on the other side that has to open.
    Back,
}

/// Factor for the estimate of what the rest of the way costs.
const ESTIMATE: f32 = 0.1;
/// The estimate if the goal is in another world or cell, where distances say nothing.
const UNKNOWN_ESTIMATE: f32 = 1.0;
/// Factor for ways that do not follow a road.
const OFF_ROAD: f32 = 3.0;
/// However much of a mesh is road, the way over it still costs this part of what it costs without one.
const LEAST_ROAD_FACTOR: f32 = 0.1;

fn position(info: &MeshInfo) -> Vec3 {
    Vec3::from_array(info.position)
}

impl MapSearch<'_> {
    /// Finds the meshes between two positions, whose meshes are known.
    ///
    /// Long ways go along roads, for which the plugins have them already. Then the search only looks for the closest
    /// roads around both ends. So the way is not always the shortest one.
    pub fn route(
        &self,
        start: Vec3,
        start_mesh: Link<Navigation>,
        goal: Vec3,
        goal_mesh: Link<Navigation>,
    ) -> MapRoute {
        let start = End { position: start, mesh: start_mesh };
        let goal = End { position: goal, mesh: goal_mesh };
        let to_road = self.search(start, goal, Direction::Onward);
        let first_road = match to_road.meshes.last() {
            Some(&road) if to_road.is_complete && road != goal.mesh => road,
            _ => return to_road,
        };
        let incomplete = MapRoute::default();
        let from_goal = self.search(goal, start, Direction::Back);
        let Some(&last_road) = from_goal.meshes.last().filter(|_| from_goal.is_complete) else { return incomplete };
        let Some(from_road) = self.reversed(from_goal) else { return incomplete };
        if last_road == start.mesh {
            return from_road;
        }
        if first_road == last_road {
            let shared = to_road.shared_with(&from_road);
            return to_road.joined_with(from_road, shared);
        }
        let Some(road) = self.map.roads.way(first_road, last_road) else { return incomplete };
        let road = MapRoute { meshes: road.to_vec(), doors: vec![None; road.len() - 1], is_complete: true };
        let shared = to_road.shared_with(&road);
        let on_road = to_road.joined_with(road, shared);
        let shared = on_road.shared_with(&from_road);
        on_road.joined_with(from_road, shared)
    }

    /// Finds the meshes between two positions without using the ways along roads that the plugins have. This is for ways
    /// that are not long.
    pub fn short_route(
        &self,
        start: Vec3,
        start_mesh: Link<Navigation>,
        goal: Vec3,
        goal_mesh: Link<Navigation>,
    ) -> MapRoute {
        let [start, goal] = [(start, start_mesh), (goal, goal_mesh)].map(|(position, mesh)| End { position, mesh });
        self.search_until(start, goal, Direction::Onward, |_| false)
    }

    /// Finds the way from a mesh to another one, or to a closer one with a road.
    fn search(&self, start: End, goal: End, direction: Direction) -> MapRoute {
        let is_road_end = |mesh| self.map.info(mesh).is_some_and(|info| info.flags & IS_ROAD_END != 0);
        self.search_until(start, goal, direction, is_road_end)
    }

    /// Finds the way from a mesh to another one, or to a closer one that is good enough.
    fn search_until(
        &self,
        start: End,
        goal: End,
        direction: Direction,
        is_enough: impl Fn(Link<Navigation>) -> bool,
    ) -> MapRoute {
        let Some(first) = self.map.info(start.mesh) else { return MapRoute::default() };
        let Some(last) = self.map.info(goal.mesh) else { return MapRoute::default() };
        let is_same_space =
            matches!((first.place, last.place), (Some(first), Some(last)) if is_same_space(first, last));
        let rest = |from: Vec3| {
            if is_same_space { (goal.position - from).length() * ESTIMATE } else { UNKNOWN_ESTIMATE }
        };
        // All of them have one queue here, without late ones.
        let mut open = Open::new(f32::INFINITY);
        open.start(start.mesh, start.mesh, rest(position(first)));
        let found = open.find(
            |&mesh| mesh == goal.mesh || is_enough(mesh),
            |open, current, steps| {
                let Node { place: mesh, cost, .. } = *open.node(current);
                let Some(info) = self.map.info(mesh) else { return };
                let here = if mesh == start.mesh { start.position } else { position(info) };
                let place_of = |mesh, info| if mesh == goal.mesh { goal.position } else { position(info) };
                let roads = (1.0 - info.preferred).max(LEAST_ROAD_FACTOR);
                steps.extend(self.map.neighbors(info).map(|(next, info, is_preferred)| {
                    let factor = if is_preferred { 1.0 } else { OFF_ROAD };
                    Step {
                        key: next,
                        place: next,
                        link: None,
                        cost: (place_of(next, info) - here).length() * roads * factor + cost,
                        rest: rest(position(info)),
                    }
                }));
                for door in info.doors.iter().copied().flatten() {
                    let Some((gateway, toll)) = self.gateway(door, direction) else { continue };
                    let Some(next) = self.mesh_behind(&gateway) else { continue };
                    let Some(info) = self.map.info(next) else { continue };
                    let [before, behind] = [gateway.here - here, place_of(next, info) - gateway.there];
                    steps.push(Step {
                        key: next,
                        place: next,
                        link: Some(door),
                        cost: before.length() * OFF_ROAD + cost + behind.length() * OFF_ROAD + toll,
                        rest: rest(gateway.here),
                    });
                }
            },
        );
        let Some(Found { places, links, is_complete }) = found else { return MapRoute::default() };
        MapRoute { meshes: places, doors: links, is_complete }
    }

    /// Where a door leads and what it costs to go through, if the walker can.
    fn gateway(&self, door: Link<Any>, direction: Direction) -> Option<(Gateway, f32)> {
        let gateway = self.surroundings.gateway(door)?;
        let to_open = match direction {
            Direction::Onward => door,
            Direction::Back => gateway.other_door,
        };
        let opening = match self.closed_doors {
            ClosedDoors::Avoid => return None,
            ClosedDoors::Open => 0.0,
            ClosedDoors::IfAllowed => self.settings.toll(self.surroundings.passage(to_open))?,
        };
        let extra = if gateway.is_expensive { self.settings.expensive_door } else { 0.0 };
        Some((gateway, opening + extra))
    }

    fn mesh_behind(&self, gateway: &Gateway) -> Option<Link<Navigation>> {
        let Gateway { there, place, .. } = *gateway;
        let presence = self.surroundings.presence(place);
        self.map.stand(self.meshes, there, place, presence, &Reach::USUAL).map(|stand| stand.mesh)
    }

    /// The same way from its end to its start. Gives nothing if a door has no other side.
    fn reversed(&self, mut route: MapRoute) -> Option<MapRoute> {
        route.meshes.reverse();
        route.doors.reverse();
        for door in route.doors.iter_mut().flatten() {
            *door = self.surroundings.gateway(*door)?.other_door;
        }
        Some(route)
    }
}

impl MapRoute {
    /// How many meshes at the end of this way the next one goes back over. The next one begins where this one ends, so
    /// there is at least one.
    fn shared_with(&self, next: &Self) -> usize {
        let back = self.meshes.iter().rev();
        back.zip(&next.meshes).take_while(|(before, after)| before == after).count()
    }

    /// This way and then the next one, without going to and fro over what they share.
    fn joined_with(mut self, next: Self, shared: usize) -> Self {
        let (kept, skipped) = (self.meshes.len() - shared, shared.saturating_sub(1));
        self.meshes.truncate(kept);
        self.doors.truncate(kept);
        self.meshes.extend_from_slice(&next.meshes[skipped..]);
        self.doors.extend_from_slice(&next.doors[skipped.min(next.doors.len())..]);
        self.is_complete = next.is_complete;
        self
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::navigation::NavigationMap;

    use super::*;
    use crate::{
        Passage,
        test_world::{TestWorld, door, info, inside, map, mesh, outside},
    };

    const OUTER: u32 = 0x10;
    const INNER: u32 = 0x11;

    fn route(map: &Map, world: &TestWorld, closed_doors: ClosedDoors, [from, to]: [(f32, u32); 2]) -> MapRoute {
        let (meshes, settings) = (Meshes::default(), PathSettings::default());
        let search = MapSearch { map, meshes: &meshes, surroundings: world, settings: &settings, closed_doors };
        let position = |x| Vec3::new(x, 50.0, 0.0);
        search.route(position(from.0), mesh(from.1), position(to.0), mesh(to.1))
    }

    #[test]
    fn the_shorter_way_counts() {
        // From 1 to 4 over 2, which is close, or over 3, which is far away.
        let map = map([
            info(1, outside(), 0.0, &[2, 3]),
            info(2, outside(), 100.0, &[1, 4]),
            info(3, outside(), 900.0, &[1, 4]),
            info(4, outside(), 200.0, &[2, 3]),
            info(5, outside(), 300.0, &[6]),
            info(6, outside(), 400.0, &[5]),
        ]);
        let way = |to| route(&map, &TestWorld::default(), ClosedDoors::Avoid, [(0.0, 1), to]);
        let expected = MapRoute { meshes: [1, 2, 4].map(mesh).into(), doors: vec![None; 2], is_complete: true };
        assert_eq!(way((200.0, 4)), expected);
        assert!(!way((400.0, 6)).is_complete);
    }

    #[test]
    fn doors_lead_to_other_cells_if_they_can_be_opened() {
        let with_door = |(mesh, mut info): (_, MeshInfo), number| {
            info.doors = vec![Some(door(number))];
            (mesh, info)
        };
        let map = map([with_door(info(1, outside(), 0.0, &[]), OUTER), with_door(info(2, inside(), 0.0, &[]), INNER)]);
        let mut world = TestWorld::default().with_door([OUTER, INNER], Vec3::ZERO, Vec3::X * 500.0);
        let way = |world: &TestWorld, mode| route(&map, world, mode, [(0.0, 1), (500.0, 2)]);
        let through = MapRoute { meshes: [1, 2].map(mesh).into(), doors: vec![Some(door(OUTER))], is_complete: true };
        assert_eq!(way(&world, ClosedDoors::IfAllowed), through);
        world.locks.insert(OUTER, Passage::Locked);
        assert_eq!(way(&world, ClosedDoors::Open), through);
        assert!(!way(&world, ClosedDoors::IfAllowed).is_complete);
    }

    #[test]
    fn long_ways_take_the_road_that_is_known() {
        // Roads begin at 2 and 4. The one between them goes over 3, and nothing else does.
        let with_road = |(mesh, mut info): (_, MeshInfo)| {
            info.flags |= IS_ROAD_END;
            (mesh, info)
        };
        let meshes = [
            info(1, outside(), 0.0, &[2]),
            with_road(info(2, outside(), 100.0, &[1, 3])),
            info(3, outside(), 200.0, &[2, 4]),
            with_road(info(4, outside(), 300.0, &[3, 5])),
            info(5, outside(), 400.0, &[4]),
        ];
        let road = |numbers: &[u32]| numbers.iter().copied().map(mesh).collect::<Vec<_>>();
        let map = |roads| {
            let path_places = [(mesh(2), 0), (mesh(4), 1)].into();
            Map::new(NavigationMap { meshes: meshes.clone().into(), paths: roads, path_places, is_old: false })
        };
        let way = |map: &Map| route(map, &TestWorld::default(), ClosedDoors::Avoid, [(0.0, 1), (400.0, 5)]);
        let found = way(&map(vec![road(&[]), road(&[2, 3, 4]), road(&[4, 3, 2]), road(&[])]));
        assert_eq!((found.meshes, found.is_complete), (road(&[1, 2, 3, 4, 5]), true));
        // Without it, nobody looks for another one.
        assert!(!way(&map(vec![Vec::new(); 4])).is_complete);
    }
}
