//! The stops of a way over whole meshes.

use std::ops::RangeInclusive;

use f4_forms::{Any, Link, navigation::Navigation, navmesh::Place};
use glam::Vec3;

use super::{Allowance, PathBuilder};
use crate::{Footing, Gateway, MapRoute, Presence, Reach, Surface, TriangleAt, map::Stand, plane};

/// A stop on the way over whole meshes: the start, the goal, a mesh, or one side of a door.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// The position. If it is not exact, it is about the middle of the mesh.
    pub position: Vec3,
    /// The cell around it.
    pub place: Place,
    /// The mesh that it is on, if that is known.
    pub mesh: Option<Link<Navigation>>,
    /// The place of the triangle in the mesh, if that is known.
    pub triangle: Option<u16>,
    /// Whether the way goes through the position, and not only over the mesh.
    pub is_exact: bool,
    /// The door through which the way leads to the next stop.
    pub door: Option<Link<Any>>,
}

impl Stop {
    /// A stop at a position of which the mesh is not known.
    pub(super) fn at(position: Vec3, place: Place) -> Self {
        Self { position, place, mesh: None, triangle: None, is_exact: true, door: None }
    }
}

/// Stops that are all on meshes that join, or all beside the meshes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stretch {
    pub(super) stops: RangeInclusive<usize>,
    pub(super) is_on_meshes: bool,
}

impl PathBuilder<'_> {
    /// Finds out on which mesh and triangle a stop is, as far as it does not say so yet. Says whether the mesh is known.
    pub(super) fn find_mesh(&self, stop: &mut Stop, reach: &Reach) -> bool {
        match stop.mesh {
            None => {
                let presence = self.surroundings.presence(stop.place);
                let stand = self.map.stand(self.meshes, stop.position, stop.place, presence, reach);
                let Some(Stand { mesh, triangle }) = stand else { return false };
                (stop.mesh, stop.triangle) = (Some(mesh), triangle);
            }
            Some(mesh) if stop.triangle.is_none() => {
                let below = self.meshes.key(mesh).and_then(|key| self.meshes.triangle_below(key, stop.position, reach));
                stop.triangle = below.map(|(at, _)| at.triangle());
            }
            Some(_) => {}
        }
        true
    }

    /// The triangle that a stop is on, if its mesh is loaded.
    pub(super) fn triangle_of(&self, stop: &Stop) -> Option<TriangleAt> {
        self.meshes.triangle_at(self.meshes.key(stop.mesh?)?, stop.triangle?)
    }

    pub(super) fn footing(&self, stop: &Stop) -> Footing {
        let triangle = self.triangle_of(stop).map(Footing::Triangle);
        triangle.or(stop.mesh.map(Footing::Mesh)).unwrap_or(Footing::Unknown)
    }

    pub(super) fn is_on_triangle(&self, stop: &Stop) -> bool {
        self.triangle_of(stop).is_some()
    }

    /// Gives a stop the height of the ground, if it is on a mesh and not in water.
    pub(super) fn put_on_ground(&self, stop: &mut Stop) {
        self.find_mesh(stop, &Reach::USUAL);
        if let Some(at) = self.triangle_of(stop)
            && !self.meshes.surface(at).contains(Surface::WATER)
            && let Some(height) = plane::height_at(self.meshes.corners(at), stop.position)
        {
            stop.position.z = height;
        }
        stop.triangle = None;
    }

    /// Moves a stop to the closest place on a mesh that the walker can stand on, if there is one in its cell.
    pub(super) fn move_to_mesh(&self, stop: &mut Stop) {
        let keys: Vec<_> = self.map.meshes_in(stop.place).iter().filter_map(|&mesh| self.meshes.key(mesh)).collect();
        if let Some(place) = self.meshes.closest_place(&keys, stop.position, &self.reach()) {
            stop.position = place.position;
            (stop.mesh, stop.triangle) = (Some(Link::new(self.meshes.id(place.at.mesh()))), Some(place.at.triangle()));
        }
    }

    /// Adds the stops of a way from the start to the goal. Says whether it gets there.
    pub(super) fn add_stops(&self, route: &MapRoute, [start, goal]: [Stop; 2], stops: &mut Vec<Stop>) -> bool {
        let last = route.meshes.len().saturating_sub(1);
        if last == 0 {
            return false;
        }
        stops.push(start);
        for (number, &mesh) in route.meshes[..last].iter().enumerate() {
            if let Some(door) = route.doors[number] {
                let Some(Gateway { here, there, .. }) = self.surroundings.gateway(door) else { return false };
                let next = route.meshes[number + 1];
                stops.extend(self.stop_on(mesh).map(|stop| Stop {
                    position: here,
                    is_exact: true,
                    door: Some(door),
                    ..stop
                }));
                stops.extend(self.stop_on(next).map(|stop| Stop { position: there, is_exact: true, ..stop }));
            } else if number > 0 && (number + 1 < last || route.doors[number - 1].is_none()) {
                stops.extend(self.stop_on(mesh));
            }
        }
        if route.is_complete {
            stops.push(goal);
        }
        route.is_complete
    }

    /// A stop somewhere on a mesh.
    fn stop_on(&self, mesh: Link<Navigation>) -> Option<Stop> {
        let info = self.map.info(mesh)?;
        Some(Stop { mesh: Some(mesh), is_exact: false, ..Stop::at(Vec3::from_array(info.position), info.place?) })
    }

    /// The last stop up to which all cells are there. It is never behind a door. Gives nothing if not even the first one
    /// is there.
    pub(super) fn last_loaded(&self, stops: &[Stop], allowance: Allowance) -> Option<usize> {
        let presence = |stop: &Stop| self.surroundings.presence(stop.place);
        let first = presence(stops.first()?);
        // The original asks the first cell, and not the one that it is at, whether it is loaded. So if that is allowed,
        // all stops up to the next door count as loaded.
        let is_enough = first >= Presence::Loaded && allowance.contains(Allowance::LOADED);
        let is_there = |presence| presence == Presence::Attached || is_enough;
        if !is_there(first) {
            return None;
        }
        let mut last = 0;
        for (number, stop) in stops.iter().enumerate().skip(1) {
            if !is_there(presence(stop)) {
                break;
            }
            last = number;
            if stop.door.is_some() {
                break;
            }
        }
        Some(last)
    }

    /// Cuts the stops where the way leaves the meshes, and between meshes that do not join.
    pub(super) fn stretches(&self, stops: &[Stop]) -> Vec<Stretch> {
        let mut stretches: Vec<Stretch> = Vec::new();
        for (number, stop) in stops.iter().enumerate() {
            let is_on_meshes = stop.mesh.is_some();
            match stretches.last_mut() {
                Some(stretch) if stretch.is_on_meshes == is_on_meshes && self.do_join(&stops[number - 1], stop) => {
                    stretch.stops = *stretch.stops.start()..=number;
                }
                _ => stretches.push(Stretch { stops: number..=number, is_on_meshes }),
            }
        }
        stretches
    }

    /// Whether one can get from one stop to the next without leaving the meshes. Those beside the meshes always join.
    fn do_join(&self, before: &Stop, next: &Stop) -> bool {
        let (Some(before), Some(next)) = (before.mesh, next.mesh) else { return true };
        before == next
            || self.map.info(before).is_some_and(|info| {
                info.neighbors.iter().chain(&info.preferred_neighbors).flatten().any(|&mesh| mesh == next)
            })
    }
}
