//! Joins a path that was found while somebody already walked to the one that they are on.

use crate::{
    Footing, Meshes, Path, PathPoint, Reach, TriangleAt, curves,
    follow::track::{Mark, Track},
    meshes::is_deleted,
    plane,
};

impl Path {
    /// Lets this path begin on another one, at the place where somebody is on that. So they go on without a bend: it
    /// gets the point of the old path behind them, and the place itself if that is not close to the point.
    ///
    /// Nothing changes if the old path ends before that place, or if its point there is not on a loaded mesh any more.
    pub fn join(&mut self, old: &Self, mark: Mark, meshes: &Meshes) {
        /// The place itself counts from this distance on, in game units.
        const FAR: f32 = 64.0;

        let track = Track::new(&old.points);
        let Some(before) = old.points.get(mark as usize).filter(|point| is_on_mesh(meshes, point)) else { return };
        let Some(position) = track.position(mark) else { return };
        let mut first = vec![*before];
        if (before.position - position).length_squared() >= FAR * FAR {
            let Some(at) = before.location().and_then(|hint| meshes.triangle_at_or_around(hint.at, position)) else {
                return;
            };
            let tangent = track.tangent(mark).unwrap_or_default();
            let here = PathPoint::new(Footing::Triangle(at), position, tangent);
            if !is_on_mesh(meshes, &here) {
                return;
            }
            first.push(here);
        }
        self.points.splice(0..0, first);
        self.forget_meshes_that_are_gone(meshes);
        curves::smooth(meshes, &mut self.points, curves::Fixed { start: true, end: false });
    }

    /// Lets the path end at a place on it. Nothing changes if that is at its end or beyond.
    pub fn end_at(&mut self, mark: Mark, meshes: &Meshes) {
        let before = mark.floor().max(0.0) as usize;
        let track = Track::new(&self.points);
        let end = self.points.get(before).zip(self.points.get(before + 1));
        let (Some((point, _)), Some(position)) = (end, track.position(mark)) else { return };
        let at = point.location().filter(|place| is_loaded(meshes, place.at));
        let at = at.and_then(|hint| meshes.triangle_at_or_around(hint.at, position));
        let footing = at.map_or(Footing::Unknown, Footing::Triangle);
        let last = PathPoint::new(footing, position, track.tangent(mark).unwrap_or_default());
        self.points.truncate(before + 1);
        self.points.push(last);
    }

    /// Forgets the triangles of points whose meshes are not loaded any more, as nobody can ask about them.
    pub fn forget_meshes_that_are_gone(&mut self, meshes: &Meshes) {
        for point in &mut self.points {
            if let Footing::Triangle(at) = point.footing
                && !is_loaded(meshes, at)
            {
                point.footing = Footing::Unknown;
            }
        }
    }
}

fn is_loaded(meshes: &Meshes, at: TriangleAt) -> bool {
    meshes.get(at.mesh()).is_some()
}

/// Whether a point is on a triangle that is still there, as somebody stands on it.
fn is_on_mesh(meshes: &Meshes, point: &PathPoint) -> bool {
    let Some(place) = point.location().filter(|place| is_loaded(meshes, place.at)) else { return false };
    let height = plane::height_over(meshes.corners(place.at), place.position);
    let is_within = height.is_some_and(|height| (-Reach::USUAL.up..=Reach::USUAL.down).contains(&height));
    is_within && !is_deleted(meshes.triangle(place.at))
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::{
        Location,
        test_floor::{Floor, at},
        test_world::mesh,
    };

    fn path(meshes: &Meshes, key: crate::MeshKey, places: &[[f32; 2]]) -> Path {
        let point = |&[x, y]: &[f32; 2]| {
            let Location { at, position } = at(meshes, key, x, y);
            PathPoint::new(Footing::Triangle(at), position, Vec3::X * 100.0)
        };
        let mut path = Path { points: places.iter().map(point).collect(), ..Path::default() };
        curves::smooth(meshes, &mut path.points, curves::Fixed::default());
        path
    }

    #[test]
    fn a_new_path_goes_on_where_somebody_is() {
        let mut meshes = Meshes::default();
        let key = Floor::new(10, 10).add(&mut meshes, 0x800);
        let old = path(&meshes, key, &[[50.0, 50.0], [450.0, 50.0], [850.0, 50.0]]);
        let new = path(&meshes, key, &[[650.0, 50.0], [650.0, 650.0]]);
        let joined = |mark| {
            let mut path = new.clone();
            path.join(&old, mark, &meshes);
            path.points.iter().map(|point| [point.position.x.round(), point.position.y.round()]).collect::<Vec<_>>()
        };
        // A quarter of 400 units is more than 64 away, and a tenth is not.
        let here = Track::new(&old.points).position(1.25).unwrap().x.round();
        assert!(here > 450.0 + 64.0);
        assert_eq!(joined(1.25), [[450.0, 50.0], [here, 50.0], [650.0, 50.0], [650.0, 650.0]]);
        assert_eq!(joined(1.1), [[450.0, 50.0], [650.0, 50.0], [650.0, 650.0]]);
        // Beyond the end there is nothing to go on from.
        assert_eq!(joined(7.0), [[650.0, 50.0], [650.0, 650.0]]);
        // The first point keeps its direction, and the next ones get new ones.
        let mut round = new.clone();
        round.join(&old, 1.1, &meshes);
        assert_eq!(round.points[0].tangent, old.points[1].tangent);
        assert!(round.points[1].tangent.y > 0.0 && round.points[1].tangent.x > 0.0);
    }

    #[test]
    fn a_mesh_that_went_away_ends_what_is_known_about_a_path() {
        let mut meshes = Meshes::default();
        let key = Floor::new(10, 1).add(&mut meshes, 0x800);
        let old = path(&meshes, key, &[[50.0, 50.0], [450.0, 50.0]]);
        let other = Floor::new(10, 1).add(&mut meshes, 0x900);
        let mut new = path(&meshes, other, &[[150.0, 50.0], [650.0, 50.0]]);
        meshes.remove(mesh(0x800));
        let before = new.clone();
        new.join(&old, 0.5, &meshes);
        assert_eq!(new, before);
        meshes.remove(mesh(0x900));
        new.forget_meshes_that_are_gone(&meshes);
        assert!(new.points.iter().all(|point| point.footing == Footing::Unknown));
    }

    #[test]
    fn paths_end_where_they_are_cut() {
        let mut meshes = Meshes::default();
        let key = Floor::new(10, 1).add(&mut meshes, 0x800);
        let whole = path(&meshes, key, &[[50.0, 50.0], [450.0, 50.0], [850.0, 50.0]]);
        let mut cut = whole.clone();
        cut.end_at(1.5, &meshes);
        let x: Vec<_> = cut.points.iter().map(|point| point.position.x.round()).collect();
        assert_eq!(x, [50.0, 450.0, 650.0]);
        let mut same = whole.clone();
        same.end_at(2.0, &meshes);
        assert_eq!(same, whole);
    }
}
