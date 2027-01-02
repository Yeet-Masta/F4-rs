//! The way that a fighter is on already.

use f4_forms::Link;
use f4_navigation::{
    Action, Footing, Location, PathPoint, Start, Stop,
    follow::track::{Nearness, Track},
    place_around,
};
use glam::Vec3;

use super::Job;

/// What is left of an old way: where the fighter is, and where it leads from there.
#[derive(Debug)]
pub(super) struct OldWay {
    pub(super) start: Location,
    pub(super) others: Vec<Location>,
}

impl Job<'_> {
    /// Finds out where the fighter is on their old way, if all of the rest is still on meshes. They go on to its last
    /// station in any case, so the points up to there belong to the new way, too.
    pub(super) fn take_up_old_way(&mut self) -> Option<OldWay> {
        let old = self.finder.old?;
        let Start { position, place, .. } = self.request.path.start;
        let points = &old.path.points;
        let here = Track::new(points).closest(position, 0.0, Nearness::Straight);
        let start = self.stop_at(position, place);
        let on_way = self.beside(&start, here.position);
        let next = if here.mark > 0.0 { here.mark.ceil() as usize } else { 1 };
        let station = old.stations.iter().copied().max().filter(|&station| station >= next);
        let start = match station {
            Some(station) => self.location_of_point(points.get(station)?),
            None => {
                let mut stop = if self.location_of(&start).is_some() { start } else { on_way };
                self.finder.ground.find_mesh(&mut stop, &self.finder.ground.reach());
                self.location_of(&stop)
            }
        }?;
        let first = station.map_or(next, |station| station + 1);
        let rest = points.get(first..)?;
        let is_door = |point: &PathPoint| matches!(point.action, Some(Action::Door(_)));
        let others = rest.iter().map(|point| self.location_of_point(point).filter(|_| !is_door(point)));
        let others = others.collect::<Option<Vec<_>>>()?;
        if let Some(kept) = points.get(next..first).filter(|kept| !kept.is_empty()) {
            self.path.points.push(self.point_at(&on_way));
            let shift = |number: &usize| (next..first).contains(number).then(|| number - next + self.path.points.len());
            self.stations.extend(old.stations.iter().filter_map(shift));
            self.digs_in.extend(old.digs_in.iter().filter_map(shift));
            self.path.points.extend(kept);
        }
        Some(OldWay { start, others })
    }

    /// A position close to a stop, with the mesh there as far as nobody has to look for it.
    fn beside(&self, hint: &Stop, position: Vec3) -> Stop {
        let ground = self.finder.ground;
        let stop = Stop::at(position, place_around(position, hint.place));
        if let Some(at) = ground.triangle_beside(&self.point_at(hint), position) {
            let mesh = Some(Link::new(ground.meshes.id(at.mesh())));
            return Stop { mesh, triangle: Some(at.triangle()), ..stop };
        }
        let mesh = if let [only] = ground.map.meshes_in(stop.place) { Some(*only) } else { None };
        Stop { mesh, ..stop }
    }

    /// Where a point of a path is on its mesh.
    pub(super) fn location_of_point(&self, point: &PathPoint) -> Option<Location> {
        let ground = self.finder.ground;
        let mesh = match point.footing {
            Footing::Triangle(at) => Some(Link::new(ground.meshes.id(at.mesh()))),
            Footing::Mesh(mesh) => Some(mesh),
            Footing::Unknown => None,
        };
        let space = place_around(point.position, self.request.path.start.place);
        let mut stop = Stop { mesh, ..Stop::at(point.position, space) };
        ground.find_mesh(&mut stop, &ground.reach());
        self.location_of(&stop)
    }
}
