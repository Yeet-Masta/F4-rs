//! Commands that give the player back what scripts forbid.

use bitflags::bitflags;
use f4_script::console::{Call, World as _};

use super::whole;
use crate::commands::Running;

bitflags! {
    /// Groups of controls. The bits are those of [`InputLayer::controls`](f4_save::player::InputLayer::controls).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Groups: u32 {
        /// Walking and running.
        const MOVEMENT = 1;
        /// Looking around.
        const LOOKING = 1 << 1;
        /// Shooting and hitting.
        const FIGHTING = 1 << 6;
        /// Sneaking.
        const SNEAKING = 1 << 7;
        /// The Pip-Boy.
        const PIPBOY = 1 << 8;
        /// Jumping.
        const JUMPING = 1 << 10;
    }
}

bitflags! {
    /// Everything else that can be forbidden. The bits are those of
    /// [`InputLayer::others`](f4_save::player::InputLayer::others).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Others: u32 {
        /// The journal.
        const JOURNAL = 1;
        /// Using things.
        const ACTIVATION = 1 << 1;
        /// Changing between the first and the third person.
        const POINT_OF_VIEW = 1 << 3;
        /// V.A.T.S.
        const VATS = 1 << 4;
        /// The menu of favorites.
        const FAVORITES = 1 << 5;
        /// Running.
        const RUNNING = 1 << 8;
    }
}

/// What scripts forbid the player to do, in layers of which each can forbid something.
///
/// `f4_platform::input::layers` has them, which this crate does not know.
pub trait Controls {
    /// Allows these whatever the layers say, until [`end_force`](Self::end_force).
    fn force(&mut self, groups: Groups, others: Others);

    /// Lets only the layers count again.
    fn end_force(&mut self);

    /// Lets a layer allow everything again. Returns whether somebody holds a layer with this number.
    fn reset_layer(&mut self, layer: u32) -> bool;
}

/// Allows the player what was typed, whatever scripts say. Without arguments, that is everything.
pub(super) fn force(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    /// What each argument is about, in their order.
    const ASKED: [(Groups, Others); 11] = [
        (Groups::MOVEMENT.union(Groups::JUMPING), Others::empty()),
        (Groups::FIGHTING, Others::empty()),
        (Groups::empty(), Others::POINT_OF_VIEW),
        (Groups::LOOKING, Others::empty()),
        (Groups::SNEAKING, Others::empty()),
        (Groups::PIPBOY, Others::empty()),
        (Groups::empty(), Others::ACTIVATION),
        (Groups::empty(), Others::JOURNAL),
        (Groups::empty(), Others::VATS),
        (Groups::empty(), Others::FAVORITES),
        (Groups::empty(), Others::RUNNING),
    ];

    let controls = game.lent.controls.as_mut()?;
    let (mut groups, mut others) = (Groups::empty(), Others::empty());
    for (place, asked) in ASKED.into_iter().enumerate() {
        if whole(call, place) != Some(0) {
            groups |= asked.0;
            others |= asked.1;
        }
    }
    controls.force(groups, others);
    Some(())
}

/// Lets only scripts say what the player can do.
pub(super) fn end_force(game: &mut Running<'_>) -> Option<()> {
    game.lent.controls.as_mut()?.end_force();
    Some(())
}

/// Lets a layer forbid nothing any more.
pub(super) fn reset_layer(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let number = whole(call, 0).unwrap_or_default();
    let controls = game.lent.controls.as_mut()?;
    let is_reset = u32::try_from(number).is_ok_and(|layer| controls.reset_layer(layer));
    let outcome = if is_reset { "has been successfully reset" } else { "is invalid or not in use" };
    game.print(&format!("Layer ID {number} {outcome}"));
    Some(())
}
