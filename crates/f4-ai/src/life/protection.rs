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

/// What keeps somebody from losing health at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Immunity {
    /// Their record says so.
    pub by_record: bool,
    /// They are a ghost, whom everything passes through.
    pub is_ghost: bool,
    /// They are a child.
    pub is_child: bool,
}

impl Immunity {
    /// Whether nothing harms them.
    pub fn holds(self) -> bool {
        self.by_record || self.is_ghost || self.is_child
    }
}

/// What keeps the player from losing health.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerImmunity {
    /// The cheat against all harm is on, and the difficulty is not the hardest one, in which it does nothing.
    pub by_cheat: bool,
    /// They are a ghost.
    pub is_ghost: bool,
    /// For how many more seconds nothing harms them, such as after traveling.
    pub seconds: f32,
}

impl PlayerImmunity {
    /// Whether nothing harms them.
    pub fn holds(self) -> bool {
        self.by_cheat || self.is_ghost || self.seconds > 0.0
    }
}

/// What has to be noted so that somebody is a ghost from now on, or is none, when their record says `by_record`.
/// Nothing if no note is necessary. Whoever asks looks for the note first, and then at the record.
pub fn note_ghost(by_record: bool, is_ghost: bool) -> Option<bool> {
    (by_record != is_ghost).then_some(is_ghost)
}
