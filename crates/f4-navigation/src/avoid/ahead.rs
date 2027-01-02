//! Asking for another path when more of the way is loaded.
//!
//! Far away, a path only knows the meshes that it goes over. Points to walk along are only in the part that was loaded
//! when it was made.

use f4_forms::navmesh::Place;

use super::Verdict;
use crate::{Path, Presence, Surroundings, map::is_same_space};

/// Where somebody is on the part of a path that is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// They are in it.
    Inside,
    /// They are close to its end.
    End,
    /// They are somewhere else.
    Outside,
}

/// Whether somebody in a cell needs another path. Who flies never does.
///
/// `between` are the numbers of the stops of the path behind and before them, if they are close to it.
pub fn look(path: &Path, place: Place, between: Option<[usize; 2]>, surroundings: &dyn Surroundings) -> Verdict {
    let Some([behind, before]) = between else { return Verdict::Continue };
    let (Some(from), Some(to)) = (path.stops.get(behind), path.stops.get(before)) else { return Verdict::Continue };
    if !is_same_space(place, from.place) || !is_same_space(place, to.place) {
        return Verdict::Repath;
    }
    let is_there = |place: Place| surroundings.presence(place) == Presence::Attached;
    let needs_path = match part(path, [behind, before]) {
        Part::Inside => false,
        // The next cell counts once it is another one than that in which they are.
        Part::End => path.stops.get(before + 1).is_some_and(|next| next.place != place && is_there(next.place)),
        Part::Outside => is_there(place),
    };
    if needs_path { Verdict::Repath } else { Verdict::Continue }
}

fn part(path: &Path, [behind, before]: [usize; 2]) -> Part {
    let Some(loaded) = path.loaded.as_ref().filter(|loaded| behind >= *loaded.start()) else { return Part::Outside };
    let last = *loaded.end();
    if before < last {
        Part::Inside
    } else if before <= last + 1 {
        Part::End
    } else {
        Part::Outside
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use f4_forms::{Any, Link, form::FormId, navigation::Navigation};
    use glam::Vec3;

    use super::*;
    use crate::{Gateway, Passage, Stop};

    /// Everything up to a column of cells is there.
    #[derive(Debug)]
    struct UpTo(i16);

    impl Surroundings for UpTo {
        fn presence(&self, place: Place) -> Presence {
            match place {
                Place::World { x, .. } if x <= self.0 => Presence::Attached,
                _ => Presence::Loaded,
            }
        }

        fn gateway(&self, _: Link<Any>) -> Option<Gateway> {
            None
        }

        fn passage(&self, _: Link<Any>) -> Passage {
            Passage::Open
        }

        fn obstacles(&self, _: Link<Navigation>) -> Vec<Sphere> {
            Vec::new()
        }

        fn water_height(&self, _: Vec3, _: Place) -> f32 {
            f32::MIN
        }
    }

    fn place(x: i16) -> Place {
        Place::World { world: Link::new(FormId(1)), x, y: 0 }
    }

    #[test]
    fn who_gets_to_the_end_of_what_was_loaded_asks_again() {
        let stop =
            |x| Stop { position: Vec3::ZERO, place: place(x), mesh: None, triangle: None, is_exact: true, door: None };
        let path = Path { stops: (0..7).map(stop).collect(), loaded: Some(1..=3), ..Path::default() };
        let look = |at, between, there| look(&path, place(at), Some(between), &UpTo(there));
        assert_eq!(look(1, [1, 2], 9), Verdict::Continue);
        // The stop after the next one counts.
        assert_eq!((look(2, [2, 3], 3), look(2, [2, 3], 4)), (Verdict::Continue, Verdict::Repath));
        assert_eq!((look(3, [3, 4], 4), look(3, [3, 4], 5)), (Verdict::Continue, Verdict::Repath));
        assert_eq!((look(4, [4, 5], 3), look(4, [4, 5], 4)), (Verdict::Continue, Verdict::Repath));
        // Before the loaded part is beside it too.
        assert_eq!(look(0, [0, 1], 0), Verdict::Repath);
        // Who got to another space has lost the path.
        let inside = Place::Cell(None);
        assert_eq!(super::look(&path, inside, Some([1, 2]), &UpTo(9)), Verdict::Repath);
        assert_eq!(super::look(&path, inside, None, &UpTo(9)), Verdict::Continue);
    }
}
