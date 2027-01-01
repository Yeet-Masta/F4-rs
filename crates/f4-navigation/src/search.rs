//! Which triangles lead from one place to another.

use std::collections::{HashMap, HashSet, hash_map};

use f4_core::maths::Sphere;
use f4_forms::navmesh::EdgeKind;
use glam::{Vec3, Vec3Swizzles};

use crate::{
    meshes::{EdgeAt, Location, MeshKey, Meshes, TriangleAt},
    queue::Queue,
    walker::{Moves, PathSettings, Preference, Surface, Walker},
};

/// A search for a way.
#[derive(Clone, Copy, Debug)]
pub struct Search<'a> {
    /// The loaded meshes.
    pub meshes: &'a Meshes,
    /// What ways cost.
    pub settings: &'a PathSettings,
    /// Who wants to go.
    pub walker: &'a Walker,
    /// What the walker thinks of preferred triangles.
    pub preference: Preference,
    /// If given, the way goes through these meshes only.
    pub allowed: Option<&'a HashSet<MeshKey>>,
    /// If given, the middle of each triangle on the way is in here.
    pub area: Option<Sphere>,
    /// Edges that are avoided, such as those that [`Line::narrow`](crate::Line::narrow) had in an earlier try.
    pub narrow: &'a [EdgeAt],
}

/// A way through triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    /// The triangles, beginning with that of a start. All but this one have the position of their middle.
    pub triangles: Vec<Location>,
    /// The edges between them, each from the side of the earlier triangle.
    pub edges: Vec<EdgeAt>,
    /// Whether it gets to the goal. Otherwise it ends at the triangle closest to it.
    pub is_complete: bool,
}

/// A triangle that the search has seen.
struct Node {
    place: Location,
    cost: f32,
    /// An estimate of what the rest costs.
    rest: f32,
    /// The node before it, and the edge from there.
    before: Option<(usize, EdgeAt)>,
}

/// The number of a triangle among all meshes.
///
/// The original has only 16 bits for the mesh. So two meshes whose forms have the same last four digits are the same
/// to a search that gets to both, and it may not find a way through the second one.
fn number(meshes: &Meshes, at: TriangleAt) -> u32 {
    meshes.id(at.mesh).0 << 16 | u32::from(at.triangle)
}

impl<'a> Search<'a> {
    /// A search through all loaded meshes.
    pub fn new(meshes: &'a Meshes, settings: &'a PathSettings, walker: &'a Walker) -> Self {
        Self { meshes, settings, walker, preference: Preference::Seek, allowed: None, area: None, narrow: &[] }
    }

    /// Finds the triangles that lead from one of some starts to a goal.
    ///
    /// It begins with the start that is closest to the goal. Ways from the others are only tried once those from there
    /// are at an end, or cost [too much](PathSettings::patience).
    ///
    /// The way is a good one, but not always the cheapest, because the estimate of what is left can be too high.
    ///
    /// # Panics
    ///
    /// If a start is on a mesh that is no longer loaded.
    pub fn triangles(&self, starts: &[Location], goal: Location) -> Route {
        let farthest = starts.iter().map(|start| (start.position - goal.position).length()).fold(0.0, f32::max);
        let most = farthest * self.settings.patience;
        let mut open = Open { nodes: Vec::new(), by_number: HashMap::new(), queue: Queue::default(), most };
        for &place in starts {
            let rest = (place.position - goal.position).length();
            open.start(number(self.meshes, place.at), Node { place, cost: 0.0, rest, before: None });
        }
        let Some(mut current) = open.queue.pop() else { return Route::default() };
        let mut best = current;
        let mut beside = Vec::with_capacity(3);
        loop {
            if open.nodes[current].place.at == goal.at {
                return open.route(current, true);
            }
            self.neighbors(&mut open, current, goal.position, &mut beside);
            for (node, edge) in beside.drain(..) {
                if !open.follow(node, current, edge) {
                    break;
                }
                if open.nodes[node].rest < open.nodes[best].rest {
                    best = node;
                }
            }
            match open.queue.pop() {
                Some(next) => current = next,
                None => return open.route(best, false),
            }
        }
    }

    /// Collects the triangles beside one to which this is the cheapest way so far.
    fn neighbors(&self, open: &mut Open, current: usize, goal: Vec3, beside: &mut Vec<(usize, EdgeAt)>) {
        let Node { place: from, cost: cost_before, before, .. } = open.nodes[current];
        let parent = before.map(|(node, _)| open.nodes[node].place.at);
        for edge in 0..3 {
            let edge = EdgeAt { at: from.at, edge };
            let Some(EdgeAt { at, .. }) = self.meshes.other_side(edge) else { continue };
            if parent == Some(at) {
                continue;
            }
            let place = Location { at, position: self.meshes.center(at) };
            let Some(cost) = self.cost(from, edge, place) else { continue };
            let rest = || (place.position - goal).length() * self.settings.preferred;
            let number = number(self.meshes, at);
            beside.extend(open.improve(number, place, cost + cost_before, rest).map(|node| (node, edge)));
        }
    }

    /// What it costs to go to the next triangle, or nothing if that is not possible.
    fn cost(&self, from: Location, edge: EdgeAt, to: Location) -> Option<f32> {
        let Self { meshes, settings, walker, .. } = *self;
        if to.at.mesh != from.at.mesh && self.allowed.is_some_and(|allowed| !allowed.contains(&to.at.mesh)) {
            return None;
        }
        let (surface, before) = (meshes.surface(to.at), meshes.surface(from.at));
        let is_wet = surface.contains(Surface::WATER);
        let can_be_wet = walker.moves.intersects(Moves::SWIM | Moves::FLY | Moves::FLOAT);
        let is_possible = if is_wet { can_be_wet } else { walker.moves.contains(Moves::WALK) };
        let is_too_narrow = surface.contains(Surface::NOT_FOR_LARGE) && walker.is_large(settings);
        let is_over_gap = surface.contains(Surface::FLOATING_ONLY) && !walker.moves.contains(Moves::FLOAT);
        let is_outside = |area: &Sphere| (to.position - area.center).length_squared() > area.radius * area.radius;
        let is_ledge =
            matches!(meshes.edge_kind(edge), Some(EdgeKind::LedgeUp | EdgeKind::SwitchedPortal | EdgeKind::Other(_)));
        if !is_possible
            || is_too_narrow
            || is_over_gap
            || self.area.as_ref().is_some_and(is_outside)
            || is_ledge
            || !walker.can_pass_doors(surface)
        {
            return None;
        }
        let mut cost = (to.position - from.position).xy().length();
        let (preferred, crossing) = match self.preference {
            Preference::Seek => (settings.preferred, 1.0),
            Preference::Avoid => (settings.avoided, settings.avoided_crossing),
        };
        let changed = surface.symmetric_difference(before);
        // Those who can only swim or only walk have no choice, so water costs them nothing more.
        let has_choice = can_be_wet && walker.moves.contains(Moves::WALK);
        let factors = [
            (Surface::PREFERRED, preferred, crossing, true),
            (Surface::WATER, settings.water, settings.water_crossing, has_choice),
        ];
        for (flag, factor, crossing, _) in factors.into_iter().filter(|factor| factor.3) {
            if changed.contains(flag) {
                cost *= crossing;
            }
            if surface.contains(flag) {
                cost *= factor;
            }
        }
        if self.narrow.contains(&edge) {
            cost *= settings.narrow;
        }
        let [start, end] = meshes.ends(edge).map(|end| end.xy());
        let shortness = (1.0 - (start - end).length() / settings.longest_edge).clamp(0.0, 1.0);
        // With a factor below 0, or a corner that is not a number, the original goes around in circles and never ends.
        Some(((shortness + 1.0) * 0.5 * cost).max(0.0))
    }
}

/// The triangles that a search has seen, and those among them from which it can go on.
struct Open {
    nodes: Vec<Node>,
    by_number: HashMap<u32, usize>,
    queue: Queue,
    /// Triangles with a greater estimate come last, together with the starts.
    most: f32,
}

impl Open {
    fn start(&mut self, number: u32, node: Node) {
        if let hash_map::Entry::Vacant(entry) = self.by_number.entry(number) {
            entry.insert(self.nodes.len());
            self.queue.push_late(self.nodes.len(), node.cost + node.rest);
            self.nodes.push(node);
        }
    }

    /// Notes what a triangle costs, unless a cheaper way to it is known. Takes it out of the queue if it does.
    fn improve(&mut self, number: u32, place: Location, cost: f32, rest: impl FnOnce() -> f32) -> Option<usize> {
        match self.by_number.entry(number) {
            hash_map::Entry::Occupied(entry) => {
                let node = *entry.get();
                if cost >= self.nodes[node].cost {
                    return None;
                }
                self.queue.remove(node);
                self.nodes[node].cost = cost;
                Some(node)
            }
            hash_map::Entry::Vacant(entry) => {
                entry.insert(self.nodes.len());
                self.nodes.push(Node { place, cost, rest: rest(), before: None });
                Some(self.nodes.len() - 1)
            }
        }
    }

    /// Lets a node follow another one. Gives `false` if that would be a circle.
    fn follow(&mut self, node: usize, before: usize, edge: EdgeAt) -> bool {
        self.queue.remove(node);
        self.nodes[node].cost = self.nodes[node].cost.max(self.nodes[before].cost);
        if self.nodes[before].before.is_some_and(|(parent, _)| parent == node) {
            return false;
        }
        self.nodes[node].before = Some((before, edge));
        let estimate = self.nodes[node].rest + self.nodes[node].cost;
        if estimate >= self.most {
            self.queue.push_late(node, estimate);
        } else {
            self.queue.push(node, estimate);
        }
        true
    }

    /// The way to a node.
    fn route(&self, last: usize, is_complete: bool) -> Route {
        let mut route = Route { is_complete, ..Route::default() };
        let mut node = &self.nodes[last];
        while let Some((before, edge)) = node.before {
            route.triangles.push(node.place);
            route.edges.push(edge);
            node = &self.nodes[before];
        }
        route.triangles.push(node.place);
        route.triangles.reverse();
        route.edges.reverse();
        route
    }
}

#[cfg(test)]
mod tests {
    use f4_core::settings::Settings;

    use super::*;
    use crate::test_floor::{Floor, at};

    /// The squares that a route goes through, each once.
    fn squares(route: &Route, width: u16) -> Vec<(u16, u16)> {
        let mut squares: Vec<_> = route.triangles.iter().map(|place| place.at.triangle() / 2).collect();
        squares.dedup();
        squares.into_iter().map(|square| (square % width, square / width)).collect()
    }

    fn settings() -> PathSettings {
        PathSettings::default()
    }

    #[test]
    fn roads_are_worth_a_detour_unless_one_avoids_them() {
        // The road is one row away from the straight way.
        let road = |_, y| if y == 1 { Surface::PREFERRED } else { Surface::empty() };
        let (mut meshes, settings, walker) = (Meshes::default(), settings(), Walker::default());
        let mesh = Floor::new(5, 3).with_surfaces(road).add(&mut meshes, 0x800);
        let (start, goal) = (at(&meshes, mesh, 50.0, 50.0), at(&meshes, mesh, 450.0, 50.0));
        let mut search = Search::new(&meshes, &settings, &walker);
        let route = search.triangles(&[start], goal);
        assert!(route.is_complete);
        assert!(squares(&route, 5).contains(&(2, 1)));
        assert_eq!(route.edges.len() + 1, route.triangles.len());
        search.preference = Preference::Avoid;
        assert!(!squares(&search.triangles(&[start], goal), 5).contains(&(2, 1)));
    }

    #[test]
    fn walkers_go_only_where_they_can() {
        let cases = [
            (Surface::WATER, Moves::WALK, false),
            (Surface::WATER, Moves::WALK | Moves::SWIM, true),
            (Surface::NOT_FOR_LARGE, Moves::WALK | Moves::LARGE, false),
            (Surface::NOT_FOR_LARGE, Moves::WALK, true),
            (Surface::FLOATING_ONLY, Moves::WALK | Moves::SWIM, false),
            (Surface::FLOATING_ONLY, Moves::WALK | Moves::FLOAT, true),
        ];
        for (surface, moves, is_possible) in cases {
            let mut meshes = Meshes::default();
            let barrier = |x, _| if x == 1 { surface } else { Surface::empty() };
            let mesh = Floor::new(3, 1).with_surfaces(barrier).add(&mut meshes, 0x800);
            let (settings, walker) = (settings(), Walker { moves, ..Walker::default() });
            let (start, goal) = (at(&meshes, mesh, 50.0, 50.0), at(&meshes, mesh, 250.0, 50.0));
            let route = Search::new(&meshes, &settings, &walker).triangles(&[start], goal);
            assert_eq!(route.is_complete, is_possible, "{surface:?} {moves:?}");
            assert_eq!(route.triangles.last().unwrap().at == goal.at, is_possible);
        }
    }

    #[test]
    fn meshes_with_the_same_last_digits_are_mixed_up() {
        // A bug of the original that is kept: the way goes through other triangles there.
        for (second, is_possible) in [(0x1_0801, true), (0x1_0800, false)] {
            let mut meshes = Meshes::default();
            let mesh = Floor::new(3, 1).with_exit_to(second).add(&mut meshes, 0x800);
            let other = Floor::new(3, 1).at(300.0).add(&mut meshes, second);
            let (settings, walker) = (settings(), Walker::default());
            let (start, goal) = (at(&meshes, mesh, 50.0, 50.0), at(&meshes, other, 550.0, 50.0));
            let route = Search::new(&meshes, &settings, &walker).triangles(&[start], goal);
            assert_eq!(route.is_complete, is_possible, "{second:x}");
        }
    }

    #[test]
    fn other_starts_come_last() {
        let (mut meshes, settings, walker) = (Meshes::default(), settings(), Walker::default());
        // A wall in front of the start that is closer to the goal leaves only a detour.
        let wall = |x, y| if x == 3 && y > 2 { Surface::FLOATING_ONLY } else { Surface::empty() };
        let mesh = Floor::new(5, 5).with_surfaces(wall).add(&mut meshes, 0x800);
        let [near, far, goal] = [(250.0, 450.0), (250.0, 50.0), (450.0, 450.0)].map(|(x, y)| at(&meshes, mesh, x, y));
        let route = Search::new(&meshes, &settings, &walker).triangles(&[far, near], goal);
        assert!(route.is_complete);
        assert_eq!(route.triangles[0], near);
        // Nothing leads there from a start that is alone.
        let lonely = Floor::new(1, 1).at(900.0).add(&mut meshes, 0x900);
        let lonely = at(&meshes, lonely, 950.0, 50.0);
        let route = Search::new(&meshes, &settings, &walker).triangles(&[lonely, far], goal);
        assert_eq!((route.is_complete, route.triangles[0]), (true, far));
        assert_eq!(Search::new(&meshes, &settings, &walker).triangles(&[], goal), Route::default());
    }

    #[test]
    fn searches_end_with_any_settings() {
        let mut meshes = Meshes::default();
        let some = |x, y| Surface::from_bits_truncate(u8::from((x + y) % 3 == 0) << 1);
        let mesh = Floor::new(6, 6).with_surfaces(some).add(&mut meshes, 0x800);
        let wall = Floor::new(1, 1).at(900.0).add(&mut meshes, 0x900);
        let (start, goal) = (at(&meshes, mesh, 50.0, 50.0), at(&meshes, wall, 950.0, 50.0));
        for value in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let mut settings = settings();
            settings.visit(&mut |_, _, setting| {
                if let f4_core::settings::Value::Float(setting) = setting {
                    *setting = value;
                }
            });
            for radius in [0.0, 1e-9, 35.0] {
                let walker = Walker { radius, ..Walker::default() };
                let search = Search::new(&meshes, &settings, &walker);
                let route = search.triangles(&[start], goal);
                assert!(!route.is_complete);
                search.line(&route, start.position, crate::Goal::new(goal));
            }
        }
    }
}
