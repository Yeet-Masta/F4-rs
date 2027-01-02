//! Going straight to a goal, without a search.

use f4_forms::navmesh::EdgeKind;

use super::{Footing, PathPoint};
use crate::{
    meshes::Location,
    ray::{self, Crossing, Ground},
    search::Search,
    walker::{Moves, Surface},
};

impl Search<'_> {
    pub(crate) fn ground(&self) -> Ground<'_> {
        Ground { meshes: self.meshes, walker: self.walker, doorkeeper: self.doorkeeper() }
    }

    /// The points of a straight way from one place to another, if there is room for the walker.
    ///
    /// This is for dry ground only. Closed doors right in front of the walker do not count, only those beside its way.
    ///
    /// # Panics
    ///
    /// If one of the places is on a mesh that is no longer loaded.
    pub fn straight(&self, start: Location, goal: Location) -> Option<Vec<PathPoint>> {
        let end = ray::cast(self.meshes, start, goal.position, |crossing| self.can_cross_dry(crossing))?;
        let is_open = self.ground().has_room_beside(start, goal.position, [true; 2], None) && end.at == goal.at;
        is_open.then(|| {
            let point = |place: Location, tangent| PathPoint::new(Footing::Triangle(place.at), place.position, tangent);
            let between =
                self.points_of_leg(start, goal, None).into_iter().map(|(place, tangent)| point(place, tangent));
            let [first, last] = [start, goal].map(|place| point(place, glam::Vec3::ZERO));
            std::iter::once(first).chain(between).chain([last]).collect()
        })
    }

    fn can_cross_dry(&self, crossing: &Crossing) -> bool {
        let [before, behind] = [crossing.from.at, crossing.to.at].map(|at| self.meshes.surface(at));
        matches!(crossing.kind, None | Some(EdgeKind::Portal))
            && !(before | behind).contains(Surface::WATER)
            && self.walker.moves.contains(Moves::WALK)
            && self.walker.moves.can_be_on(behind)
            && !(behind.contains(Surface::NOT_FOR_LARGE) && self.walker.is_large(self.settings))
    }
}
