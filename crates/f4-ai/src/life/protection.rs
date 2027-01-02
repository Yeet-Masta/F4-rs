//! Whom nobody can kill, and whom only the player can.

use f4_world::ActorKey;

use super::LifeState;

/// What keeps somebody from being killed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Protection {
    /// Nobody can kill them.
    pub is_essential: bool,
    /// Only the player can kill them.
    pub is_protected: bool,
}

/// Where one of the two protections can come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// What a script said about this very person. It wins over the others, also if it says no.
    pub by_script: Option<bool>,
    /// What the record says: the one that a leveled person was made from, or else their own.
    pub by_record: bool,
    /// Whether they fill a place in a quest that protects whoever is there.
    pub by_quest: bool,
}

impl Sources {
    fn answer(self) -> bool {
        self.by_script.unwrap_or(self.by_record || self.by_quest)
    }
}

impl Protection {
    /// Works the protection out. Somebody who was reanimated has none.
    pub fn new(state: LifeState, essential: Sources, protected: Sources) -> Self {
        if state == LifeState::Reanimated {
            return Self::default();
        }
        Self { is_essential: essential.answer(), is_protected: protected.answer() }
    }

    /// Whether nobody can kill them, or if `also_protected`, whether not everybody can.
    pub fn holds(self, also_protected: bool) -> bool {
        self.is_essential || also_protected && self.is_protected
    }

    /// Whether somebody in this state can be killed by `attacker`, or by nobody in particular. Children cannot.
    pub fn allows_killing(
        self,
        state: LifeState,
        is_child: bool,
        attacker: Option<ActorKey>,
        player: ActorKey,
    ) -> bool {
        state == LifeState::Reanimated
            || !self.is_essential && !is_child && (!self.is_protected || attacker == Some(player))
    }
}
