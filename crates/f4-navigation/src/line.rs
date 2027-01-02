//! How to walk through the triangles that a search has found.
//!
//! The way goes straight from corner to corner and around these in arcs, so that the walker, with its radius, fits.
//! It is cut in parts where the walker jumps from a ledge or gets in or out of water.

mod corners;
mod obstacles;
mod points;
mod room;
mod split;
mod straight;

use f4_core::maths::Sphere;
use f4_forms::{Any, Link, navigation::Navigation};
use glam::Vec3;

use self::{
    corners::{Corners, Leg},
    points::Plane,
};
pub(crate) use self::{obstacles::is_on_way, room::is_open};
use crate::{
    meshes::{EdgeAt, Location, TriangleAt},
    search::{Route, Search},
    walker::Surface,
};

/// Where somebody wants to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// The place.
    pub place: Location,
    /// How much higher or lower the last corner before it can be, however close it is.
    pub height_difference: f32,
}

impl Goal {
    /// The difference in height that is usual.
    pub const HEIGHT_DIFFERENCE: f32 = 180.0;

    /// A goal with the usual difference in height.
    pub fn new(place: Location) -> Self {
        Self { place, height_difference: Self::HEIGHT_DIFFERENCE }
    }
}

/// A point of a [`Line`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathPoint {
    /// What is below it. Points in water can be far above that.
    pub footing: Footing,
    /// The place in the world.
    pub position: Vec3,
    /// The direction and strength with which a curve goes through it. Zero if it does not say.
    pub tangent: Vec3,
    /// Whether the walker swims, or floats, there.
    pub is_in_water: bool,
    /// What the walker has to do there to go on.
    pub action: Option<Action>,
    /// Whether it is the place behind the part of the way that is loaded.
    pub is_not_loaded: bool,
}

impl PathPoint {
    pub(crate) fn new(footing: Footing, position: Vec3, tangent: Vec3) -> Self {
        Self { footing, position, tangent, is_in_water: false, action: None, is_not_loaded: false }
    }

    /// The place on a mesh, if the triangle is known.
    pub(crate) fn location(&self) -> Option<Location> {
        match self.footing {
            Footing::Triangle(at) => Some(Location { at, position: self.position }),
            Footing::Mesh(_) | Footing::Unknown => None,
        }
    }
}

/// What is below a point of a path, as far as it is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footing {
    /// This triangle.
    Triangle(TriangleAt),
    /// This mesh, which can be one that is not loaded.
    Mesh(Link<Navigation>),
    /// The point is beside the meshes.
    Unknown,
}

/// What a walker does at a point of its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// It jumps down a ledge.
    Jump,
    /// It goes through a door that leads to another place.
    Door(Link<Any>),
}

/// A way to walk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// Its points, from the start to the end. There can be some even if it is not complete, and then they lead as
    /// close to the goal as the walker gets.
    pub points: Vec<PathPoint>,
    /// Whether the walker fits through all of it.
    pub is_complete: bool,
    /// Edges that are too narrow for the walker, if the line is not complete. A [`Search`] can avoid them next time.
    pub narrow: Vec<EdgeAt>,
}

impl Search<'_> {
    /// Finds out how to walk through the triangles of a route from a position in the first one to a goal in the last.
    ///
    /// # Panics
    ///
    /// If a mesh of the route is no longer loaded.
    pub fn line(&self, route: &Route, start: Vec3, goal: Goal) -> Line {
        let mut line = Line::default();
        let ground = self.ground();
        for (number, part) in self.split(route, start, goal.place.position).into_iter().enumerate() {
            let corners = Corners::new(self, &ground, &part, goal.height_difference);
            let (legs, is_complete) = corners.find();
            line.is_complete = is_complete;
            if !is_complete {
                line.narrow.extend(corners.narrow_edges().filter(|edge| !self.narrow.contains(edge)));
            }
            let mut points = self.points(&legs, part.water_plane(self));
            if points.len() >= 2 {
                if is_complete && let Some(last) = points.last_mut() {
                    last.action = part.ends_with_jump.then_some(Action::Jump);
                }
                line.points.append(&mut points);
            } else if number > 0
                && let Some(last) = line.points.last_mut()
            {
                // There is nothing to jump to.
                last.action = None;
            }
            if !is_complete {
                break;
            }
        }
        line
    }
}

/// A part of a route that the walker takes without jumping, all of it in water or none.
struct Part {
    start: Location,
    end: Location,
    edges: Vec<EdgeAt>,
    first: TriangleAt,
    ends_with_jump: bool,
}

impl Part {
    /// In water, points lie on a plane through the start and the end.
    fn water_plane(&self, search: &Search<'_>) -> Option<Plane> {
        let is_in_water = search.meshes.surface(self.first).contains(Surface::WATER);
        is_in_water.then(|| Plane::through(self.start.position, self.end.position))
    }
}

/// A straight piece of the way, and the corner before it.
type Legs<'a> = Vec<(Option<&'a Sphere>, Leg)>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        meshes::Meshes,
        test_floor::{Floor, at},
        walker::{PathSettings, Walker},
    };

    fn line(floor: Floor, [from, to]: [(f32, f32); 2], radius: f32) -> (Line, Vec3) {
        let (mut meshes, settings) = (Meshes::default(), PathSettings::default());
        let mesh = floor.add(&mut meshes, 0x800);
        let [start, goal] = [from, to].map(|(x, y)| at(&meshes, mesh, x, y));
        let walker = Walker { radius, ..Walker::default() };
        let search = Search::new(&meshes, &settings, &walker);
        let route = search.triangles(&[start], goal);
        assert!(route.is_complete);
        (search.line(&route, start.position, Goal::new(goal)), goal.position)
    }

    #[test]
    fn open_ground_is_crossed_in_a_straight_line() {
        let (line, goal) = line(Floor::new(6, 3), [(50.0, 150.0), (550.0, 160.0)], 20.0);
        assert!(line.is_complete && line.narrow.is_empty());
        let [start, end] = line.points[..] else { panic!("{:?}", line.points) };
        assert_eq!((start.position, end.position), (Vec3::new(50.0, 150.0, 0.0), goal));
    }

    #[test]
    fn walls_are_passed_at_the_distance_of_the_radius() {
        // The wall is one square wide, and its end is the corner (300, 200).
        let wall = |x, y| !(x == 2 && y > 1);
        let floor = Floor::new(5, 5).with_squares(wall);
        let (line, _) = line(floor, [(100.0, 400.0), (400.0, 400.0)], 30.0);
        assert!(line.is_complete);
        let around = &line.points[1..line.points.len() - 1];
        assert!(!around.is_empty());
        for point in around {
            let corner = Vec3::new(point.position.x.clamp(200.0, 300.0), 200.0, 0.0);
            assert!((point.position.distance(corner) - 30.0).abs() < 0.5, "{point:?}");
        }
    }

    #[test]
    fn gaps_can_be_too_narrow() {
        let wall = |x, y| x != 2 || y == 1;
        let way = [(50.0, 150.0), (450.0, 150.0)];
        assert!(line(Floor::new(5, 3).with_squares(wall), way, 40.0).0.is_complete);
        let (line, _) = line(Floor::new(5, 3).with_squares(wall), way, 60.0);
        assert!(!line.is_complete && !line.narrow.is_empty());
    }

    #[test]
    fn without_a_route_there_is_no_line() {
        let (meshes, settings, walker) = (Meshes::default(), PathSettings::default(), Walker::default());
        let search = Search::new(&meshes, &settings, &walker);
        let mut others = Meshes::default();
        let mesh = Floor::new(1, 1).add(&mut others, 0x800);
        let goal = Goal::new(at(&others, mesh, 50.0, 50.0));
        assert_eq!(search.line(&Route::default(), Vec3::ZERO, goal), Line::default());
    }
}
