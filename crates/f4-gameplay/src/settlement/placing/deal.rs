//! Taking something up, putting it back, and putting it down: what it costs, and what else changes.

use f4_core::maths::{AngleOrder, Transform, rotation::from_angles};
use glam::Vec3;

use super::{Hold, Item, Placing, Rules, Surroundings, View, goes_along, shares_power_with};

/// Whether the player can have something new.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// Whether the workshop has one that was stored before.
    pub is_stored: bool,
    /// Whether it stood in the settlement already, and is only moved.
    pub is_moved: bool,
    /// Whether building costs nothing now.
    pub is_free: bool,
    /// Whether the workshop has all components for it.
    pub has_components: bool,
}

/// What is taken from the workshop for something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Price {
    /// Nothing.
    Nothing,
    /// The same thing, which was stored before.
    Stored,
    /// Its components. The player learns something from that.
    Components,
}

impl Offer {
    /// What a thing costs, or nothing if the player cannot have it.
    ///
    /// What is stored is used up first, even if building is free.
    pub fn price(self, rules: &Rules) -> Option<Price> {
        if self.is_stored {
            Some(Price::Stored)
        } else if self.is_moved || self.is_free {
            Some(Price::Nothing)
        } else {
            let price = if rules.keeps_components { Price::Nothing } else { Price::Components };
            self.has_components.then_some(price)
        }
    }
}

/// Where something was before the player took it up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    /// The place.
    pub place: Vec3,
    /// How it was turned, as angles.
    pub angles: Vec3,
}

impl Origin {
    /// Whether the thing is somewhere else now. If not, everything that went along goes back to where it was.
    pub fn has_moved(&self, place: Vec3, heading: f32) -> bool {
        /// The square of a distance.
        const NEAR: f32 = 0.1;
        const SAME_HEADING: f32 = 0.01;
        self.place.distance_squared(place) > NEAR || (heading - self.angles.z).abs() > SAME_HEADING
    }
}

/// What changes when a thing is put down.
#[derive(Clone, Debug, PartialEq)]
pub struct Settled<T> {
    /// What it belongs to from now on, and goes along with.
    pub on: Option<T>,
    /// What it gets power from, or gives power to, without a wire.
    pub shares_power: Vec<T>,
}

impl<T: Copy + PartialEq> Placing<T> {
    /// Takes up something that stands in the settlement, and holds it where it is. `middle` is that of a ball around
    /// it, in its own space.
    pub fn take_up(view: &View, item: &Item<'_>, origin: &Origin, middle: Vec3) -> Self {
        let at =
            Transform { rotation: from_angles(AngleOrder::Zxy, origin.angles), translation: origin.place, scale: 1.0 };
        let middle = item.pivot.unwrap_or(middle);
        let mut hold = Hold { heading: origin.angles.z - view.heading, middle, ..Hold::default() };
        if !item.traits.is_wire {
            hold.grab(view, at.point(middle));
        }
        Self { hold, ..Self::default() }
    }

    /// What changes when the thing that is held is left at a place, where it [fits](super::Frame::fits).
    ///
    /// `own` is the thing itself. This asks about things around it, so its bodies can be there already.
    pub fn settle<S: Surroundings<Thing = T>>(
        &self,
        around: &S,
        own: T,
        item: &Item<'_>,
        at: &Transform,
    ) -> Settled<T> {
        let ignores_points = item.facing.is_some() || item.traits.stacks_when_snapped;
        Settled {
            on: self.rests_on.filter(|&on| goes_along(around, item, on, ignores_points)),
            shares_power: shares_power_with(around, own, item, at),
        }
    }
}

/// The wires of a thing that are of no use any more, as what is at their other ends shares power with it now.
///
/// `wires` has the other end of each.
pub fn redundant_wires<W: Copy, T: PartialEq>(wires: &[(W, T)], shares_power: &[T]) -> Vec<W> {
    wires.iter().filter(|(_, end)| shares_power.contains(end)).map(|(wire, _)| *wire).collect()
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Offer, Origin, Price, redundant_wires};
    use crate::settlement::placing::Rules;

    #[test]
    fn stored_things_are_used_first() {
        let rules = Rules::default();
        let all = Offer { is_stored: true, is_moved: false, is_free: true, has_components: true };
        assert_eq!(all.price(&rules), Some(Price::Stored));
        let rest = Offer { is_stored: false, ..all };
        assert_eq!(rest.price(&rules), Some(Price::Nothing));
        let rest = Offer { is_free: false, ..rest };
        assert_eq!(rest.price(&rules), Some(Price::Components));
        assert_eq!(Offer::default().price(&rules), None);
        let rules = Rules { keeps_components: true, ..rules };
        assert_eq!([rest.price(&rules), Offer::default().price(&rules)], [Some(Price::Nothing), None]);
    }

    #[test]
    fn a_thing_that_is_put_back_has_not_moved() {
        let origin = Origin { place: Vec3::new(100.0, 0.0, 0.0), angles: Vec3::Z };
        assert!(!origin.has_moved(Vec3::new(100.3, 0.0, 0.0), 1.005));
        assert!(origin.has_moved(Vec3::new(100.4, 0.0, 0.0), 1.0));
        assert!(origin.has_moved(origin.place, 0.98));
    }

    #[test]
    fn a_wire_between_parts_that_share_power_goes() {
        assert_eq!(redundant_wires(&[('a', 1), ('b', 2), ('c', 1)], &[1, 3]), ['a', 'c']);
    }
}
