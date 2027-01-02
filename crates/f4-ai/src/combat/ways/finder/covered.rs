//! Looks for the next cover along a path.

use f4_navigation::{Outcome as Reached, PathPoint};

use super::{Job, NoWay, WayFinder};
use crate::combat::{
    shapes::Member,
    ways::{
        AlongPath, Area, CoveredWaySettings, CoversAlongPath, Digging, FightingPlaceSettings, KeepOn, Request,
        TakeCover, Way,
        covered::{Advance, Window},
        goals::Purpose,
        search::{Found, Outcome, Search},
    },
};

/// The number of the area around a path. Nobody else has areas with this one.
const AROUND_PATH: u16 = u16::MAX;

impl WayFinder<'_> {
    /// Looks for a way to cover along a path. Also gives the number of the point of the path that comes after the cover.
    ///
    /// The way goes along the path up to a place close to the cover, and only then to the cover. So it does not matter if
    /// there is a shorter one.
    pub fn go_to_next_cover(
        &self,
        request: &Request,
        along: &AlongPath<'_>,
        covers: &mut dyn CoversAlongPath,
        (places, settings): (&FightingPlaceSettings, &CoveredWaySettings),
    ) -> (Way, Option<usize>) {
        let mut job = Job::new(*self, request);
        job.aim = request.has_goal.then_some(request.path.goal);
        let next = Advance::new(along, request.path.start.position, settings)
            .and_then(|advance| job.take_next_cover(advance, along.points, covers, (places, settings)));
        (job.finish(next.map(|_| Reached::Complete).ok_or(NoWay)), next)
    }
}

impl Job<'_> {
    fn take_next_cover(
        &mut self,
        mut advance: Advance<'_>,
        points: &[PathPoint],
        covers: &mut dyn CoversAlongPath,
        (places, settings): (&FightingPlaceSettings, &CoveredWaySettings),
    ) -> Option<usize> {
        // The triangles of the path up to the part where the fighter looks for cover.
        let mut before = Found::default();
        let mut first = None;
        for leading in advance.leading() {
            let number = leading.number;
            let ends = [number, number + 1].map(|number| self.location_of_point(&points[number]));
            let [Some(start), Some(end)] = ends else {
                // A path can begin beside the meshes, but not leave them.
                if first.is_some() {
                    return None;
                }
                continue;
            };
            let first = *first.get_or_insert(number);
            let window = advance.window(&leading, [start, end], &covers.range());
            let request = self.request_in(window.as_ref());
            let ground = self.finder.ground;
            let mut search = Search::new(&request, None, ground, self.finder.settings, &self.narrow);
            let manner = KeepOn { start: start.position, heading: leading.heading, settings };
            let path = search.go_along(start, end, &TakeCover::new(covers.range(), covers, places), &manner);
            let found = window.and_then(|window| {
                path.as_ref()?;
                if covers.is_enemy_lost() {
                    covers.expect_enemy(window.ahead);
                }
                covers.look_in(window.cover);
                let mut purpose = TakeCover::new(covers.range(), covers, places);
                purpose.begin();
                let (outcome, found) = search.find(&mut purpose, &manner, self.target_radius);
                (outcome == Outcome::Found).then_some(found)
            });
            let steps = self.finder.keeps_steps.then(|| search.steps().to_vec());
            let path = path?;
            self.tries.extend(steps);
            if let Some(found) = found {
                let mut whole = before.clone();
                whole.append(found);
                if let Some(spot) = whole.spots.first_mut() {
                    spot.place.position = points[first].position;
                }
                self.path.points.extend(&points[..first]);
                if self.straighten(&whole) {
                    return Some(number + 1);
                }
                self.path.points.clear();
            }
            before.append(path);
        }
        None
    }

    /// The request of somebody who stays in the area around a path.
    fn request_in(&self, window: Option<&Window>) -> Request {
        let mut request = Request { digging: Digging::Never, ..self.request.clone() };
        if let Some(window) = window {
            let member = Member { id: AROUND_PATH, shape: window.way, is_forbidden: false };
            request.areas.add(Area { member, is_preferred: false }, true);
        }
        request
    }
}
