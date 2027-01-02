//! What becomes of things when that on which they stand is gone.

use f4_core::maths::{AngleOrder, Transform, rotation::to_angles};
use glam::Vec3;

use super::{Footing, Item, Purpose, Rules, Surroundings, hold::standing};

/// What happens to a thing that has lost what it stood on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loose {
    /// Nothing: it falls by itself, as everything does that can be carried.
    Free,
    /// It is scrapped.
    Scrapped,
    /// It goes into the workshop.
    Stored,
    /// It is put on what is below it.
    Falls,
    /// It is gone.
    Deleted,
}

/// A thing that has lost what it stood on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unsupported {
    /// Whether it can be carried.
    pub is_carryable: bool,
    /// Whether it is something of the world that can only be scrapped.
    pub is_scrap: bool,
    /// `WorkshopStacksWhenSnapped`: it was a part of the other thing.
    pub stacks_when_snapped: bool,
    /// Whether it can be built, or has components to scrap it for.
    pub is_built: bool,
}

impl Unsupported {
    /// What happens to it.
    pub fn fate(self) -> Loose {
        if self.is_carryable {
            Loose::Free
        } else if self.is_scrap {
            Loose::Scrapped
        } else if self.stacks_when_snapped {
            Loose::Stored
        } else if self.is_built {
            Loose::Falls
        } else {
            Loose::Deleted
        }
    }
}

/// Adds a thing to those that will fall, which are in the order of their heights: what is below comes first, so that
/// others can land on it.
pub fn wait_to_fall<T: Copy + PartialEq>(waiting: &mut Vec<(T, f32)>, thing: T, height: f32) {
    if !waiting.iter().any(|(other, _)| *other == thing) {
        let place = waiting.iter().position(|(_, other)| *other >= height).unwrap_or(waiting.len());
        waiting.insert(place, (thing, height));
    }
}

/// Where a thing lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fall<T> {
    /// It cannot stand by itself, and goes into the workshop.
    Stored,
    /// It is put there.
    To {
        /// The place.
        place: Vec3,
        /// What it belongs to from now on, and goes along with.
        on: Option<T>,
    },
}

impl<T: Copy + PartialEq> Fall<T> {
    /// Lets a thing fall to what is below it. `is_plant` is for plants, which do not survive that.
    pub fn of<S: Surroundings<Thing = T>>(
        around: &S,
        thing: T,
        item: &Item<'_>,
        at: &Transform,
        is_plant: bool,
        rules: &Rules,
    ) -> Self {
        if item.facing.is_some() || item.traits.hangs || is_plant {
            return Self::Stored;
        }
        let heading = to_angles(AngleOrder::Zxy, &at.rotation).z;
        let at = standing(at.translation, heading);
        // Nobody looks up here, so it does not matter where the eyes are.
        let footing = Footing::find(around, item, &at, Purpose::Fall(thing), f32::MAX, rules);
        let stays = item.sink_depth != 0.0 && footing.fits_depth;
        let height = footing.height.filter(|_| !stays).map(|ground| ground + item.foot);
        let on = footing.rests_on.filter(|&on| goes_along(around, item, on, false));
        Self::To { place: at.translation.with_z(height.unwrap_or(at.translation.z)), on }
    }
}

/// Whether a thing that stands on another one goes along when that is moved.
///
/// Parts of buildings do not, as they are connected by points. But those that belong to the other one, and things on
/// walls, have `ignores_points`.
pub fn goes_along<S: Surroundings>(around: &S, item: &Item<'_>, on: S::Thing, ignores_points: bool) -> bool {
    let takes_along = around.neighbor(on).is_some_and(|on| on.takes_along);
    takes_along && !item.traits.is_wire && (ignores_points || !item.has_points)
}

#[cfg(test)]
mod tests {
    use super::{Loose, Unsupported, wait_to_fall};

    #[test]
    fn what_is_below_falls_first() {
        let mut waiting = Vec::new();
        for (thing, height) in [(1, 5.0), (2, 1.0), (3, 9.0), (4, 5.0), (1, 0.0)] {
            wait_to_fall(&mut waiting, thing, height);
        }
        assert_eq!(waiting.iter().map(|(thing, _)| *thing).collect::<Vec<_>>(), [2, 4, 1, 3]);
    }

    #[test]
    fn what_can_be_carried_falls_by_itself() {
        let all = Unsupported { is_carryable: true, is_scrap: true, stacks_when_snapped: true, is_built: true };
        let rest = Unsupported { is_carryable: false, ..all };
        assert_eq!([all.fate(), rest.fate()], [Loose::Free, Loose::Scrapped]);
        let rest = Unsupported { is_scrap: false, ..rest };
        assert_eq!(rest.fate(), Loose::Stored);
        let rest = Unsupported { stacks_when_snapped: false, ..rest };
        assert_eq!([rest.fate(), Unsupported::default().fate()], [Loose::Falls, Loose::Deleted]);
    }
}
