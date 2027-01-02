//! Which triangles lead from one place to another.

use std::collections::HashSet;

use f4_core::maths::Sphere;
use f4_forms::navmesh::EdgeKind;
use glam::{Vec3, Vec3Swizzles};

use crate::{
    avoid::{self, Hazard},
    doors::Doorkeeper,
    meshes::{EdgeAt, Location, MeshKey, Meshes, TriangleAt},
    open::{Found, Node, Open, Step},
    surroundings::Surroundings,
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
    /// Places to stay away from.
    pub hazards: &'a [Hazard],
    /// Says what stands on the meshes, and which closed doors the walker can open, if it
    /// [asks](crate::ClosedDoors::IfAllowed) for that.
    pub surroundings: Option<&'a dyn Surroundings>,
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

/// Those who can do one of these get through water.
const IN_WATER: Moves = Moves::SWIM.union(Moves::FLY).union(Moves::FLOAT);

/// The number of a triangle among all meshes.
///
/// The original has only 16 bits for the mesh. So two meshes whose forms have the same last four digits are the same
/// to a search that gets to both, and it may not find a way through the second one.
pub(crate) fn number(meshes: &Meshes, at: TriangleAt) -> u32 {
    meshes.id(at.mesh).0 << 16 | u32::from(at.triangle)
}

impl<'a> Search<'a> {
    /// A search through all loaded meshes.
    pub fn new(meshes: &'a Meshes, settings: &'a PathSettings, walker: &'a Walker) -> Self {
        let preference = Preference::Seek;
        let (narrow, hazards): (&[_], &[_]) = (&[], &[]);
        Self { meshes, settings, walker, preference, allowed: None, area: None, narrow, hazards, surroundings: None }
    }

    pub(crate) fn doorkeeper(&self) -> Doorkeeper<'a> {
        let Self { meshes, settings, walker, surroundings, .. } = *self;
        Doorkeeper { meshes, settings, walker, surroundings }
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
        let rest = |place: &Location| (place.position - goal.position).length();
        let farthest = starts.iter().map(rest).fold(0.0, f32::max);
        let mut open = Open::new(farthest * self.settings.patience);
        for place in starts {
            open.start(number(self.meshes, place.at), *place, rest(place));
        }
        let found = open.find(
            |place| place.at == goal.at,
            |open, current, steps| self.add_steps(open.node(current), goal.position, steps),
        );
        let Some(Found { places, links, is_complete }) = found else { return Route::default() };
        Route { triangles: places, edges: links, is_complete }
    }

    /// Adds the triangles beside one.
    fn add_steps(&self, node: &Node<Location, EdgeAt>, goal: Vec3, steps: &mut Vec<Step<u32, Location, EdgeAt>>) {
        let Node { place: from, cost, .. } = *node;
        for edge in (0..3).map(|edge| EdgeAt { at: from.at, edge }) {
            let Some(EdgeAt { at, .. }) = self.meshes.other_side(edge) else { continue };
            let place = Location { at, position: self.meshes.center(at) };
            if !self.can_go(edge, place) {
                continue;
            }
            let Some(toll) = self.doorkeeper().toll(at) else { continue };
            steps.push(Step {
                key: number(self.meshes, at),
                place,
                link: edge,
                cost: self.cost(from, edge, place, toll) + cost,
                rest: (place.position - goal).length() * self.settings.preferred,
            });
        }
    }

    /// Whether the walker can go through an edge to the triangle behind it.
    pub(crate) fn can_go(&self, edge: EdgeAt, to: Location) -> bool {
        let Self { meshes, settings, walker, .. } = *self;
        let is_allowed = to.at.mesh == edge.at.mesh || self.allowed.is_none_or(|allowed| allowed.contains(&to.at.mesh));
        let is_inside = self
            .area
            .as_ref()
            .is_none_or(|area| (to.position - area.center).length_squared() <= area.radius * area.radius);
        let is_open = matches!(meshes.edge_kind(edge), None | Some(EdgeKind::Portal | EdgeKind::LedgeDown));
        let surface = meshes.surface(to.at);
        let needed = if surface.contains(Surface::WATER) { IN_WATER } else { Moves::WALK };
        let is_wide = !surface.contains(Surface::NOT_FOR_LARGE) || !walker.is_large(settings);
        let is_ground = !surface.contains(Surface::FLOATING_ONLY) || walker.moves.contains(Moves::FLOAT);
        is_allowed && is_inside && is_open && walker.moves.intersects(needed) && is_wide && is_ground
    }

    /// Whether water costs more. Those who cannot walk, or never get into water, have no choice. For them it does not.
    fn minds_water(&self) -> bool {
        self.walker.moves.contains(Moves::WALK) && self.walker.moves.intersects(IN_WATER)
    }

    /// What a step costs with the water on its way, if it costs so much on land.
    pub(crate) fn cost_with_water(&self, cost: f32, from: TriangleAt, to: TriangleAt) -> f32 {
        if !self.minds_water() {
            return cost;
        }
        let [before, after] = [from, to].map(|at| self.meshes.surface(at).contains(Surface::WATER));
        let cost = if before == after { cost } else { cost * self.settings.water_crossing };
        if after { cost * self.settings.water } else { cost }
    }

    /// What it costs to go through an edge to the triangle behind it, where the walker has to pay a toll for doors.
    fn cost(&self, from: Location, edge: EdgeAt, to: Location, toll: f32) -> f32 {
        let Self { meshes, settings, .. } = *self;
        let (surface, before) = (meshes.surface(to.at), meshes.surface(from.at));
        let mut cost = (to.position - from.position).xy().length();
        let mut count = |flag, factor, crossing| {
            if surface.symmetric_difference(before).contains(flag) {
                cost *= crossing;
            }
            if surface.contains(flag) {
                cost *= factor;
            }
        };
        match self.preference {
            Preference::Seek => count(Surface::PREFERRED, settings.preferred, 1.0),
            Preference::Avoid => count(Surface::PREFERRED, settings.avoided, settings.avoided_crossing),
        }
        cost = self.cost_with_water(cost, from.at, to.at) + toll;
        if self.narrow.contains(&edge) {
            cost *= settings.narrow;
        }
        if !self.hazards.is_empty() {
            cost *= avoid::cost_at(self.hazards, to.position) + 1.0;
        }
        let [start, end] = meshes.ends(edge).map(|end| end.xy());
        let shortness = (1.0 - (start - end).length() / settings.longest_edge).clamp(0.0, 1.0);
        // With a factor below 0, or a corner that is not a number, the original goes around in circles and never ends.
        ((shortness + 1.0) * 0.5 * cost).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::settings::{Settings, Value};

    use super::*;
    use crate::{
        Goal,
        test_floor::{Floor, at},
    };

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
                if let Value::Float(setting) = setting {
                    *setting = value;
                }
            });
            for radius in [0.0, 1e-9, 35.0] {
                let walker = Walker { radius, ..Walker::default() };
                let search = Search::new(&meshes, &settings, &walker);
                let route = search.triangles(&[start], goal);
                assert!(!route.is_complete);
                search.line(&route, start.position, Goal::new(goal));
                let nowhere = Location { position: Vec3::splat(value), ..start };
                for (start, goal) in [(nowhere, start), (start, nowhere)] {
                    let route = search.triangles(&[start], Location { at: goal.at, ..goal });
                    search.line(&route, start.position, Goal::new(goal));
                }
            }
        }
    }
}
