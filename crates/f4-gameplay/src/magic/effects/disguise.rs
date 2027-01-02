//! Magic that makes the player look like somebody else.

use super::{Deed, Step};
use crate::magic::active::{Affected, EffectKey, Marks, Notice, World};

/// Whether somebody saw the player put on a disguise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Sight {
    /// That is found out just now.
    #[default]
    Asking,
    /// Everybody near was asked, and the answers come later.
    Waiting,
    /// Nobody did, so it works.
    Unseen,
    /// Somebody did, so it does not work.
    Seen,
}

impl Sight {
    pub(super) fn from_number(number: u32) -> Self {
        match number {
            0 => Self::Asking,
            1 => Self::Waiting,
            2 => Self::Unseen,
            _ => Self::Seen,
        }
    }
}

impl<W: World> Affected<'_, W> {
    fn sight(&mut self, key: EffectKey) -> Option<&mut Sight> {
        if let Some(Deed::Disguise(sight)) = self.deed(key) { Some(sight) } else { None }
    }

    /// Finds out whether somebody sees the player. Whom they pretended to be until now, they are not any more.
    pub(in crate::magic) fn look_for_witnesses(&mut self, key: EffectKey) {
        let Some(sight) = self.sight(key) else { return };
        *sight = Sight::Asking;
        if let Some(is_seen) = self.world.look_for_player() {
            self.hear_of_sight(key, is_seen);
        }
        let part = self.effects.get(key).map(|active| (active.magic, active.place));
        let player = self.world.player();
        if let (Some(before), Some((magic, place))) = (self.world.disguise(), part) {
            if self.whose == before.into() {
                self.dispel_place(magic, place, player, false);
            } else {
                self.world.end_place_of(before, magic, place, player);
            }
        }
        if let Some(sight @ Sight::Asking) = self.sight(key) {
            *sight = Sight::Waiting;
        }
    }

    /// The answer came whether somebody near [saw the player](super::Deeds::look_for_player).
    pub fn player_was_looked_for(&mut self, is_seen: bool) {
        for key in self.effects.keys() {
            if matches!(self.deed(key), Some(Deed::Disguise(Sight::Waiting))) {
                self.hear_of_sight(key, is_seen);
                return;
            }
        }
    }

    fn hear_of_sight(&mut self, key: EffectKey, is_seen: bool) {
        let Some(sight) = self.sight(key) else { return };
        let was_waiting = *sight == Sight::Waiting;
        if !is_seen {
            *sight = Sight::Unseen;
            return;
        }
        if was_waiting {
            self.end(key, false);
        }
        if let Some(sight) = self.sight(key) {
            *sight = Sight::Seen;
        }
        let item = self.effects.get(key).and_then(|active| self.rules.item(active.magic));
        self.world.sound_of_failure(item.and_then(|item| item.kind()));
    }

    /// A disguise only works while nobody has seen how it was put on. The player is told a second time if it turned on
    /// or off.
    pub(in crate::magic) fn hide_disguise(&mut self, key: EffectKey, was_active: bool) {
        let Some(&mut sight) = self.sight(key) else { return };
        if sight != Sight::Unseen {
            self.mark(key, Marks::INACTIVE);
        }
        if self.effects.get(key).is_some_and(|active| active.is_active() != was_active) {
            self.notice(key, Notice::Turned);
        }
    }

    pub(super) fn start_disguise(&mut self, step: &Step<'_>) {
        let (Some(target), Some(player)) = (step.target, self.world.player()) else { return };
        self.world.put_on_disguise(target);
        if self.world.is_fighting_with(target, player) {
            self.world.stop_fighting(target);
        }
    }

    pub(super) fn finish_disguise(&mut self, step: &Step<'_>) {
        if let Some(target) = step.target {
            self.world.take_off_disguise(target);
        }
    }

    pub(super) fn finish_loading_disguise(&mut self, key: EffectKey) {
        if self.sight(key).is_some_and(|sight| matches!(sight, Sight::Asking | Sight::Waiting)) {
            self.look_for_witnesses(key);
        }
    }
}
