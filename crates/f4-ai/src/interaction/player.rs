//! The player in furniture. The game leads them in and out, and they cannot walk meanwhile.

use f4_world::ReferenceKey;

use super::{Deed, Lead, Scene, Seating};

/// What came of the player's wish to sit down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seated {
    /// They go there.
    Goes,
    /// Nothing happens, as they go somewhere already.
    Ignored,
    /// No place is free. A message says so, or that the object is in use.
    Refused {
        /// Whether somebody uses it. Otherwise it only says that this is not possible.
        is_in_use: bool,
    },
}

impl<S: Scene> Seating<'_, S> {
    /// Lets the player go to furniture that they chose.
    ///
    /// If a workbench is not free, its user gets up, unless their package does not let them go. The player can try again
    /// then.
    pub fn seat_player(&mut self, furniture: ReferenceKey) -> Seated {
        let player = self.scene.player();
        if self.scene.lead() == Lead::In {
            return Seated::Ignored;
        }
        if self.free_place(furniture, None, None).is_none() {
            return self.ask_for_workbench(furniture);
        }
        self.act(player, Deed::StopObeying);
        self.act(player, Deed::Lead(Lead::In));
        self.act(player, Deed::PutAllAway);
        if let Some(user) = self.near_mut(player) {
            user.goal_place = None;
        }
        self.act(player, Deed::SitAt(furniture));
        self.act(furniture, Deed::LimitInput(furniture));
        self.go_to(player, Some(furniture));
        Seated::Goes
    }

    fn ask_for_workbench(&mut self, furniture: ReferenceKey) -> Seated {
        if !self.scene.is_shared_bench(furniture) {
            return Seated::Refused { is_in_use: false };
        }
        let Some(user) = self.place_user(furniture, 0) else { return Seated::Refused { is_in_use: false } };
        if self.scene.can_interrupt(user) {
            self.state.wanted_bench = Some((furniture, user));
            self.want_up(user);
        }
        Seated::Refused { is_in_use: true }
    }

    /// Lets the player get up.
    pub fn free_from_seat(&mut self) {
        let player = self.scene.player();
        self.act(player, Deed::Lead(Lead::Out));
        self.act(player, Deed::StopObeying);
        self.want_up(player);
    }

    /// Puts the player into a place of some furniture at once. Returns whether they are there, or will be.
    pub fn put_player_there(&mut self, furniture: Option<ReferenceKey>, place: Option<u32>) -> bool {
        let player = self.scene.player();
        self.act(player, Deed::StopObeying);
        self.act(player, Deed::Lead(Lead::In));
        self.put_there(player, furniture, place)
    }
}
