//! What an actor lost, as saves keep it.

use f4_core::name::Name;

use super::Limb;

/// The limbs that an actor lost. `W` is something that they wore.
#[derive(Clone, Debug, PartialEq)]
pub struct LostLimbs<W> {
    /// Has a bit for each of the first 16 kinds of limbs.
    pub known: u16,
    /// Which of them the model shows as lost, with a bit for each. It is not in saves, as they have no models.
    pub shown: u16,
    /// Each of them, in the order in which they came off.
    pub limbs: Vec<LostLimb<W>>,
}

/// A limb that came off or burst.
#[derive(Clone, Debug, PartialEq)]
pub struct LostLimb<W> {
    /// Which one it is.
    pub limb: Limb,
    /// Whether it burst.
    pub is_burst: bool,
    /// The bone at which it came off.
    pub bone: Name,
    /// How far along the bone it was cut, in game units.
    pub offset: f32,
    /// What the actor wore when it came off.
    pub outfit: Outfit<W>,
    /// Whether the limb itself is gone, such as from a body that was eaten.
    pub is_removed: bool,
    /// Whether it is falling to ash or to goo.
    pub is_disintegrating: bool,
}

/// What an actor wore when a limb came off. It is only kept if it is known and changed since the last limb.
#[derive(Clone, Debug, PartialEq)]
pub enum Outfit<W> {
    /// All of it.
    Worn(Vec<W>),
    /// The same as when the limb before came off, or of no use, as nothing is left of the limb.
    Same,
}

impl<W> Default for LostLimbs<W> {
    fn default() -> Self {
        Self { known: 0, shown: 0, limbs: Vec::new() }
    }
}

impl<W: PartialEq> LostLimbs<W> {
    /// Writes down that a limb came off. Nothing happens if it was lost already.
    ///
    /// Players and things that are no actors have no known outfit, which counts as an empty one.
    ///
    /// The kinds above the 15th have no bit, so they are written down each time, as in the original. Saves have them.
    pub fn add(&mut self, limb: Limb, is_burst: bool, bone: Name, offset: f32, outfit: Option<Vec<W>>) {
        if self.known & Self::bit(limb) != 0 {
            return;
        }
        self.known |= Self::bit(limb);
        let outfit = match outfit {
            _ if is_burst => Outfit::Same,
            Some(worn) if self.last_outfit() == Some(&worn) => Outfit::Same,
            worn => Outfit::Worn(worn.unwrap_or_default()),
        };
        self.limbs.push(LostLimb { limb, is_burst, bone, offset, outfit, is_removed: false, is_disintegrating: false });
    }

    /// What was worn when the last limb came off of which that is known.
    fn last_outfit(&self) -> Option<&Vec<W>> {
        self.limbs.iter().rev().find_map(|limb| match &limb.outfit {
            Outfit::Worn(worn) => Some(worn),
            Outfit::Same => None,
        })
    }
}

impl<W> LostLimbs<W> {
    /// More about a limb, if it was lost.
    pub fn get(&self, limb: Limb) -> Option<&LostLimb<W>> {
        self.limbs.iter().find(|lost| lost.limb == limb)
    }

    /// Whether the trunk burst, so that limbs have nothing to leave an end on.
    pub fn has_burst(&self) -> bool {
        self.limbs.iter().any(|lost| lost.limb == Limb::TORSO && lost.is_burst)
    }

    /// Says whether a limb that came off is gone.
    pub fn set_removed(&mut self, limb: Limb, is_removed: bool) {
        for lost in self.limbs.iter_mut().filter(|lost| lost.limb == limb) {
            lost.is_removed = is_removed;
        }
    }

    /// Writes down that the model shows a limb as lost.
    pub fn set_shown(&mut self, limb: Limb) {
        self.shown |= Self::bit(limb);
    }

    /// Whether the model shows a limb as lost. Only the first 16 kinds can be known to.
    pub fn is_shown(&self, limb: Limb) -> bool {
        self.shown & Self::bit(limb) != 0
    }

    /// The limbs that have to come off a new model, such as after loading a save.
    pub fn not_shown(&self) -> impl Iterator<Item = &LostLimb<W>> {
        self.limbs.iter().filter(|lost| !self.is_shown(lost.limb))
    }

    /// The bit of a limb, or 0 if it has none.
    fn bit(limb: Limb) -> u16 {
        1_u16.checked_shl(limb.0.into()).unwrap_or(0)
    }
}
