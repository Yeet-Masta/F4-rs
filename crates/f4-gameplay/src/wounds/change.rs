//! Bodies that turn to ash, goo or ice.

use f4_ai::life::LifeState;
use f4_save::extra::LostLimbs;

use super::{Deed, Hurt, Others};

/// What a body turns to. A critical hit or magic begins it, and an animation or a shader ends it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Change {
    /// It stays as it is.
    #[default]
    None = 0,
    /// It begins to melt.
    Melting = 1,
    /// It is a heap of goo.
    Goo = 2,
    /// It begins to fall to ash.
    Burning = 3,
    /// It is a heap of ash.
    Ash = 4,
    /// It freezes.
    Freezing = 5,
    /// It thaws.
    Thawing = 6,
}

impl Change {
    /// The change that a save or a script has as this number.
    pub fn from_number(number: u8) -> Option<Self> {
        [Self::None, Self::Melting, Self::Goo, Self::Burning, Self::Ash, Self::Freezing, Self::Thawing]
            .get(usize::from(number))
            .copied()
    }

    /// The number that saves and scripts have for it.
    pub fn number(self) -> u8 {
        self as u8
    }
}

/// What is hidden when nothing but ash or goo is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Remains {
    /// Only a limb that had come off, by its [kind](f4_forms::body::BodyPartNumbers::kind).
    Limb(u8),
    /// The whole body. The model of the player is only hidden, also for the view through their eyes, and that of others
    /// is given up.
    Body,
}

impl<O: Others> Hurt<'_, O> {
    /// Asks for [`apply_change`](Self::apply_change) at a safe moment.
    pub fn ask_for_change(&mut self) {
        if self.body.has_model {
            self.others.act(Deed::QueueChange);
        }
    }

    /// Does what the [change](Change) of the body asks for.
    ///
    /// `lost` are the limbs that are off. If one of them is what falls to ash, only that one is hidden: the first whose
    /// bone the model has, as `has_bone` says. `paralysis` is how much they are paralyzed beside what the ice does.
    pub fn apply_change(&mut self, lost: Option<&mut LostLimbs>, has_bone: impl Fn(u8) -> bool, paralysis: f32) {
        if !self.body.has_model {
            return;
        }
        match self.wounds.change {
            Change::Goo | Change::Ash => {
                let limb = lost.filter(|_| self.body.thinks).and_then(|lost| vanishing_limb(lost, has_bone));
                match limb {
                    Some(limb) => {
                        self.others.act(Deed::Hide(Remains::Limb(limb)));
                        self.wounds.change = Change::None;
                    }
                    None => self.vanish(),
                }
            }
            Change::Freezing => {
                self.others.act(Deed::ChangeParalysis(1.0));
                self.others.act(Deed::QueueParalyze);
            }
            Change::Thawing => {
                self.others.act(Deed::ChangeParalysis(-1.0));
                if paralysis == 0.0 {
                    self.others.act(Deed::SeparateParts);
                }
                self.wounds.change = Change::None;
            }
            Change::None | Change::Melting | Change::Burning => {}
        }
    }

    /// Nothing is left of the body. Who was still dying is dead now.
    fn vanish(&mut self) {
        if self.body.thinks {
            self.others.act(Deed::ForgetModel);
        }
        self.others.act(Deed::Hide(Remains::Body));
        self.others.act(Deed::LeavePhysics);
        if self.body.life == LifeState::Dying {
            self.others.act(Deed::FinishDeath);
        }
    }
}

/// The limb that falls to ash or goo, and not the body. All up to it count as burst from now on.
fn vanishing_limb(lost: &mut LostLimbs, has_bone: impl Fn(u8) -> bool) -> Option<u8> {
    lost.lost.iter_mut().filter(|limb| limb.is_disintegrating).find_map(|limb| {
        limb.is_exploded = true;
        has_bone(limb.limb).then_some(limb.limb)
    })
}
