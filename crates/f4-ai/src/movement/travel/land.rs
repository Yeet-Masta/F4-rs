//! The meshes that are loaded, for who asks where somebody stands, or where they could stand instead.

use f4_core::random::Random;
use f4_forms::{Link, navigation::Navigation, navmesh::Place};
use f4_navigation::{
    Footing, Hazard, Location, Map, Meshes, Moves, Outcome, Path, PathBuilder, PathPoint, PathSettings, Presence,
    Reach, Stop, Surface, Surroundings, TriangleAt, Walker,
    follow::Course,
    place_around,
    requests::{Pick, Roads, Room, Stroll as Search},
};
use glam::Vec3;
use slotmap::Key;

use super::{
    safe_place::{Advice, Finder, Stroll},
    spot::{Ground, Stance},
};
use crate::movement::{
    agents::{saved::Spot, warp},
    controller::{Errand, Terms},
};

/// The meshes, and what is between them, as somebody sees it. Two people can have keys for different doors, so
/// `surroundings` can differ.
#[derive(Clone, Copy, Debug)]
pub struct Land<'a> {
    /// All meshes, also those that are not loaded.
    pub map: &'a Map,
    /// Those that are loaded.
    pub meshes: &'a Meshes,
    /// What the meshes do not say.
    pub surroundings: &'a dyn Surroundings,
    /// What ways cost.
    pub settings: &'a PathSettings,
}

impl<'a> Land<'a> {
    /// Who finds paths here for somebody.
    pub fn builder(&self, walker: &'a Walker) -> PathBuilder<'a> {
        let Self { map, meshes, surroundings, settings } = *self;
        PathBuilder { map, meshes, surroundings, settings, walker }
    }

    /// Finds the path for an errand. Who only wants to halt gets one that ends where it begins.
    pub fn path(&self, errand: &Errand) -> Path {
        if errand.terms.contains(Terms::IS_HALT) { self.halt(errand) } else { self.search(&errand.search) }
    }

    /// Finds a path.
    pub fn search(&self, search: &warp::Search) -> Path {
        self.builder(&search.walker).build(&search.request)
    }

    /// A path of no length. All of it counts as loaded, wherever it is.
    fn halt(&self, errand: &Errand) -> Path {
        let start = errand.search.request.start;
        let mesh = match self.map.meshes_in(start.place) {
            &[only] => Some(only),
            _ => None,
        };
        let stop = Stop { mesh, ..Stop::at(start.position, start.place) };
        let point = PathPoint {
            footing: mesh.map_or(Footing::Unknown, Footing::Mesh),
            position: start.position,
            tangent: Vec3::ZERO,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        };
        Path { stops: vec![stop; 2], loaded: Some(0..=1), points: vec![point; 2], outcome: Outcome::Complete }
    }

    /// The place on a loaded mesh of the cell around `near` that is closest to a position, among the triangles that
    /// count.
    pub fn closest(&self, near: Place, position: Vec3, reach: &Reach) -> Option<Location> {
        let keys: Vec<_> = self.map.meshes_in(near).iter().filter_map(|&mesh| self.meshes.key(mesh)).collect();
        self.meshes.closest_place(&keys, position, reach)
    }

    /// Where somebody should be who was put down on a path: where it comes into an [attached](Presence::Attached) cell
    /// for the second time, or the fourth, and so on. The last of these counts. Nothing if it only comes into one.
    ///
    /// The original takes such paths for broken ones, also those that simply go through several cells outside.
    pub fn reentry(&self, points: &[PathPoint]) -> Option<Vec3> {
        let mut before = None;
        let (mut is_second, mut found) = (false, None);
        for point in points {
            let place = self.place_of(point);
            if place.is_none() || place == before {
                continue;
            }
            before = place;
            if place.is_some_and(|place| self.surroundings.presence(place) == Presence::Attached) {
                if is_second {
                    found = Some(point.position);
                }
                is_second = !is_second;
            }
        }
        found
    }

    /// The cell around a point of a path, as far as its mesh says it.
    fn place_of(&self, point: &PathPoint) -> Option<Place> {
        let mesh = match point.footing {
            Footing::Triangle(at) => self.meshes.get(at.mesh()).map(|_| Link::new(self.meshes.id(at.mesh())))?,
            Footing::Mesh(mesh) => mesh,
            Footing::Unknown => return None,
        };
        self.map.info(mesh)?.place
    }
}

/// Where somebody stands on the meshes, in a cell.
#[derive(Clone, Copy, Debug)]
pub struct Standing<'a> {
    /// The meshes.
    pub land: Land<'a>,
    /// The cell around them.
    pub place: Place,
}

impl Standing<'_> {
    fn triangle(&self, spot: &Spot) -> Option<TriangleAt> {
        let meshes = self.land.meshes;
        meshes.triangle_at(meshes.key(spot.mesh?)?, spot.triangle?)
    }
}

impl Ground for Standing<'_> {
    fn find(&self, stance: &Stance) -> Spot {
        let Stance { position, moves, water, reach: [down, up] } = *stance;
        let Land { map, meshes, surroundings, .. } = self.land;
        let reach = Reach { down, up, moves: Some(moves), water };
        let stand = map.stand(meshes, position, self.place, surroundings.presence(self.place), &reach);
        let (mesh, triangle) = stand.map_or((None, None), |stand| (Some(stand.mesh), stand.triangle));
        Spot { mesh, triangle, ..Spot::new(position, self.place) }
    }

    fn span(&self, spot: &Spot) -> Option<[f32; 2]> {
        self.land.meshes.span(self.triangle(spot)?, spot.position)
    }

    fn rise(&self, spot: &Spot, position: Vec3) -> Option<f32> {
        self.land.meshes.rise(self.triangle(spot)?, position)
    }

    fn surface(&self, spot: &Spot) -> Option<Surface> {
        self.triangle(spot).map(|at| self.land.meshes.surface(at))
    }

    fn loading(&self, mesh: Link<Navigation>) -> Option<u64> {
        self.land.meshes.key(mesh).map(|key| key.data().as_ffi())
    }
}

/// Looks for a better place for somebody, on the meshes that are loaded.
#[derive(Debug)]
pub struct Seeker<'a> {
    /// The meshes, as they see them.
    pub land: Land<'a>,
    /// The cell around them.
    pub place: Place,
    /// How they look for a place nearby: how large they are, and what they do about doors. How they move is asked for
    /// each time.
    pub walker: Walker,
    /// The path that they are on, if they are on one.
    pub course: Option<&'a Course>,
    /// What their package says.
    pub advice: Advice,
    /// The game's random numbers.
    pub random: &'a mut Random,
}

impl Seeker<'_> {
    fn as_moving(&self, moves: Moves) -> Walker {
        Walker { moves, ..self.walker }
    }
}

impl Finder for Seeker<'_> {
    fn way_out(&mut self) -> Option<Vec3> {
        let points = &self.course?.path.points;
        if points.len() > 1 { self.land.reentry(points) } else { None }
    }

    fn path(&mut self, errand: &Errand) -> Option<Course> {
        Some(self.land.path(errand).into())
    }

    fn advice(&mut self) -> Advice {
        self.advice
    }

    fn on_mesh(&mut self, position: Vec3, moves: Moves, below: f32, above: f32) -> Option<Vec3> {
        let reach = Reach { down: below, up: above, moves: Some(moves), water: None };
        self.land.closest(self.place, position, &reach).map(|found| found.position)
    }

    fn stroll(&mut self, stroll: &Stroll) -> Option<Vec3> {
        let walker = self.as_moving(stroll.moves);
        let search = Search {
            from: stroll.from,
            place: place_around(stroll.from, self.place),
            distance: stroll.distance,
            roads: if stroll.only_roads { Roads::Only } else { Roads::Any },
            pick: Pick::Anywhere(Some(stroll.from)),
            hazards: &[],
        };
        self.land.builder(&walker).stroll(&search, self.random).map(|found| found.position)
    }

    fn closest(&mut self, near: Vec3, position: Vec3) -> Option<Vec3> {
        self.land.closest(place_around(near, self.place), position, &Reach::USUAL).map(|found| found.position)
    }

    fn is_loaded(&mut self, position: Vec3) -> bool {
        self.land.surroundings.presence(place_around(position, self.place)) != Presence::Away
    }

    fn room(&mut self, from: Vec3, within: f32, radius: f32, moves: Moves, hazards: &[Hazard]) -> Option<Vec3> {
        let walker = self.as_moving(moves);
        let place = place_around(from, self.place);
        let wanted = Room { from, place, within, radius, hazards, in_water: true };
        self.land.builder(&walker).room(&wanted).map(|found| found.position)
    }
}
