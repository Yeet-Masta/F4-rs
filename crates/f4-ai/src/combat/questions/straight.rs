//! Whether somebody can go straight to a place, and how far.

use f4_core::{
    maths::{self, Sphere},
    settings::settings,
};
use f4_navigation::{Crossing, Location, Moves, Reach, Surface};
use glam::Vec3;

use super::ground::{self, Floor, Line};
use crate::combat::shapes::{Capsule, Segment, Shape, Solid, first_touch};

/// A straight way that somebody wants to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// Where it begins.
    pub start: Vec3,
    /// Where it should end.
    pub end: Vec3,
    /// How far they have to get at least. If this is negative, they have to get to the end.
    pub min_distance: f32,
}

/// Who wants to go there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// How far their body reaches to the front. For a thing, this is the size of its model.
    pub depth: f32,
    /// How far it reaches to each side.
    pub half_width: f32,
    /// How far above the ground they are, if they float.
    pub float_height: f32,
    /// Whether they go through water or over it.
    pub goes_in_water: bool,
    /// Whether they fly. Then the ground can be far below them.
    pub flies: bool,
    /// Where they can be.
    pub moves: Moves,
}

/// How carefully one looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care {
    /// Only along the middle of the way.
    Middle,
    /// Also along both sides.
    Sides,
}

settings! {
    /// How one looks along a straight way.
    pub struct WaySettings {
        /// Everybody counts as at least so large.
        min_radius: f32 = Game("fCombatPathingStraightPathRadiusMin", 8.0),
        /// How far in front of the walker the lines along the sides begin, as a factor for their size.
        side_start: f32 = Game("fCombatPathingStraightPathSideStartOffsetMult", 1.0),
        /// How far before the end they end.
        side_end: f32 = Game("fCombatPathingStraightPathSideEndOffsetMult", 1.0),
        /// People who are so near to the way are looked at.
        people_distance: f32 = Game("fCombatPathingStraightPathCheckDistance", 384.0),
    }
}

/// Somebody who may come into the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passerby<F> {
    /// Where they are, and how much room they need.
    pub body: Sphere,
    /// Where they will be after some seconds.
    pub later: F,
}

/// The square of the distance on the level at which a line ends, or the largest number if it does not.
type End = (f32, Location);

impl WaySettings {
    /// How far somebody can go on the ground: to the end of the way, or to where they have to stop. Nothing if that is
    /// not far enough.
    ///
    /// Nothing holds up those who do not stand on a mesh. `can_cross` says which edges they can cross; ledges are never
    /// among them.
    ///
    /// # Panics
    ///
    /// If a mesh is no longer loaded.
    pub fn on_ground(
        &self,
        way: &Way,
        walker: &Walker,
        care: Care,
        floor: &impl Floor,
        mut can_cross: impl FnMut(&Crossing) -> bool,
    ) -> Option<Vec3> {
        let down = if walker.flies || walker.moves.contains(Moves::FLOAT) { f32::MAX } else { Reach::USUAL.down };
        let reach = Reach { down, moves: Some(walker.moves), ..Reach::USUAL };
        let at = floor.triangle_at(way.start, &reach).filter(|at| {
            let ground = floor.meshes().height_at(*at, way.start);
            ground.is_some_and(|ground| way.start.z - ground < down)
        });
        let Some(at) = at else { return Some(way.end) };
        let stands_on = Location { at, position: way.start };
        let is_in_water = floor.meshes().surface(stands_on.at).contains(Surface::WATER);
        if is_in_water && !walker.goes_in_water {
            return None;
        }
        let radius = walker.depth.max(self.min_radius);
        let forward = maths::direction((way.end - way.start).with_z(0.0));
        // Their front has to fit there, too.
        let goal = forward * radius + way.end;
        let needed = match care {
            _ if way.min_distance < 0.0 => f32::MAX,
            Care::Sides if way.min_distance == 0.0 => 0.0,
            Care::Sides | Care::Middle => (radius + way.min_distance) * (radius + way.min_distance),
        };
        let mut look = |start: Location, goal: Vec3| -> Option<End> {
            let found = ground::go(floor, start, goal, |crossing| can_cross(crossing) && Line::Walk.allows(crossing));
            let end = match found {
                Ok(there) => (f32::MAX, there),
                Err(end) => ((start.position - end.position).truncate().length_squared(), end),
            };
            (end.0 >= needed).then_some(end)
        };
        let (mut reached, farthest) = look(stands_on, goal)?;
        if care == Care::Sides {
            let half_width = walker.half_width.max(self.min_radius);
            let aside = maths::direction((way.end - way.start).cross(Vec3::Z)) * half_width;
            let [after_start, before_end] = [self.side_start, self.side_end].map(|factor| forward * radius * factor);
            for aside in [-aside, aside] {
                let position = stands_on.position + aside + after_start;
                // Who has no ground there at all gets nowhere.
                let end = match floor.triangle_at(position, &Reach::USUAL) {
                    Some(at) => look(Location { at, position }, goal + aside - before_end)?.0,
                    None => 0.0,
                };
                if end < needed {
                    return None;
                }
                reached = reached.min(end);
            }
        }
        let end = if reached < f32::MAX {
            let distance = reached.sqrt() - radius;
            let distance = if care == Care::Sides { distance.max(0.0) } else { distance };
            forward * distance + way.start
        } else {
            way.end
        };
        // From where the line got, back to where they will stop. That gives the height there.
        let there = Line::Walk.go(floor, farthest, end).or_else(|_| Line::Walk.go(floor, stands_on, end)).ok()?;
        Some(there.position + Vec3::Z * walker.float_height)
    }

    /// How far somebody can go before they run into other people or into something that has to be avoided. Nothing if
    /// that is not far enough.
    ///
    /// `place` is where the walker is now, as only those in front of them count. `people` are all who are near but the
    /// walker, and not the dead.
    pub fn past_others<F: Fn(f32) -> Vec3>(
        &self,
        way: &Way,
        half_width: f32,
        speed: f32,
        place: Vec3,
        people: impl IntoIterator<Item = Passerby<F>>,
        obstacles: impl IntoIterator<Item = Sphere>,
    ) -> Option<Vec3> {
        /// Nobody looks farther ahead than so many seconds.
        const LONGEST: f32 = 10.0;

        let path = way.end - way.start;
        let length = path.length();
        let seconds = (length / speed).min(LONGEST);
        let walker = Sphere { center: way.start, radius: half_width };
        let near = Capsule { segment: Segment::along(way.start, path), radius: half_width + self.people_distance };
        let near = Shape::from(Solid::Capsule(near));

        let met_people = people.into_iter().filter_map(|Passerby { body, later }| {
            let is_ahead = (body.center - place).dot(path) > 0.0;
            if !is_ahead || !near.overlaps(&Solid::Ball(body).into()) {
                return None;
            }
            first_touch(&walker, path, &body, later(seconds) - body.center)
        });
        let met_obstacles =
            obstacles.into_iter().filter_map(|obstacle| first_touch(&walker, path, &obstacle, Vec3::ZERO));
        let mut part = f32::MAX;
        for met in met_people.chain(met_obstacles) {
            part = part.min(met);
            if way.min_distance < 0.0 || met * length < way.min_distance {
                return None;
            }
        }
        Some(if part < f32::MAX { path * part + way.start } else { way.end })
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use glam::Vec3;

    use super::{Passerby, Way, WaySettings};

    fn past(way: Way, center: Vec3, movement: Vec3) -> Option<Vec3> {
        let body = Sphere { center, radius: 20.0 };
        let passerby = Passerby { body, later: |seconds| center + movement * seconds };
        WaySettings::default().past_others(&way, 20.0, 100.0, way.start, [passerby], [])
    }

    #[test]
    fn people_in_the_way_stop_one() {
        let way = Way { start: Vec3::ZERO, end: Vec3::Y * 200.0, min_distance: 50.0 };
        // The bodies touch 40 units before the other one.
        let end = past(way, Vec3::Y * 140.0, Vec3::ZERO).unwrap();
        assert!(end.abs_diff_eq(Vec3::Y * 100.0, 1e-3), "{end}");
        assert_eq!(past(way, Vec3::Y * 80.0, Vec3::ZERO), None);
        assert_eq!(past(Way { min_distance: -1.0, ..way }, Vec3::Y * 140.0, Vec3::ZERO), None);
        // Nobody minds who is behind them, or who will be gone.
        assert_eq!(past(way, Vec3::Y * -30.0, Vec3::ZERO), Some(way.end));
        assert_eq!(past(way, Vec3::Y * 140.0, Vec3::X * 200.0), Some(way.end));
    }
}
