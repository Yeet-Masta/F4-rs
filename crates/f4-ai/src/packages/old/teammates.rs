//! Who is a companion of the player, and what changes when somebody becomes one.

use f4_world::ReferenceKey;
use slotmap::SecondaryMap;

/// What somebody is for the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Partnership {
    /// Whether they are a companion.
    pub is_teammate: bool,
    /// Whether the player can tell them what to do. Saves keep it also for who is no companion.
    pub does_favors: bool,
    /// Whether the player gets experience for what they kill.
    pub gives_experience: bool,
}

impl Partnership {
    /// Among what the running game notes about somebody.
    const TEAMMATE: u32 = 1 << 26;
    const GIVES_EXPERIENCE: u32 = 1 << 27;
    /// Among more that it notes.
    const DOES_FAVORS: u32 = 1 << 7;

    /// What a save says: `flags` are those of [`ChangedActor`](f4_save::ChangedActor), and `more_flags` those of
    /// [`Circumstances`](f4_save::actor::Circumstances).
    pub fn load(flags: u32, more_flags: u32) -> Self {
        Self {
            is_teammate: flags & Self::TEAMMATE != 0,
            does_favors: more_flags & Self::DOES_FAVORS != 0,
            gives_experience: flags & Self::GIVES_EXPERIENCE != 0,
        }
    }

    /// Puts it into what a save has in the two places that [`load`](Self::load) names, and leaves all else there as it is.
    pub fn save(self, flags: &mut u32, more_flags: &mut u32) {
        let set = |all: &mut u32, bit, is_on| *all = if is_on { *all | bit } else { *all & !bit };
        set(flags, Self::TEAMMATE, self.is_teammate);
        set(flags, Self::GIVES_EXPERIENCE, self.gives_experience);
        set(more_flags, Self::DOES_FAVORS, self.does_favors);
    }
}

/// How the body of somebody counts for what it runs into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodyGroup {
    /// A child.
    Child,
    /// A companion of the player.
    Teammate,
    /// Anybody else.
    Other,
}

/// What has to happen because somebody became a companion, or is none any more, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    /// Their body counts as one of this group.
    SetGroup(BodyGroup),
    /// The actor value `WaitingForPlayer` becomes 0.
    StopWaiting,
    /// They do nothing for a command any more.
    DropCommand,
    /// They choose what to do in the next frame, and think as if they had not done so for an hour.
    ChooseSoon,
}

/// What matters about somebody who becomes a companion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Whether they think at all.
    pub has_mind: bool,
    /// Whether they have a body in the world of physics. Who does not think has none.
    pub has_body: bool,
    /// Whether their race is one of children.
    pub is_child: bool,
    /// Whether they are dead. Who cannot die, and only lies there, is not.
    pub is_dead: bool,
    /// Whether `WaitingForPlayer` is still above 0 after it was [set](Change::StopWaiting), because something adds to it.
    pub still_waits: bool,
    /// Whether a command keeps them from choosing anything else, after they [dropped](Change::DropCommand) the last one.
    pub is_held_by_command: bool,
}

/// What everybody is for the player.
#[derive(Clone, Debug, Default)]
pub struct Teammates {
    known: SecondaryMap<ReferenceKey, Partnership>,
}

impl Teammates {
    /// What somebody is for the player.
    pub fn of(&self, person: ReferenceKey) -> Partnership {
        self.known.get(person).copied().unwrap_or_default()
    }

    /// Takes over what a save says about somebody.
    pub fn load(&mut self, person: ReferenceKey, partnership: Partnership) {
        self.known.insert(person, partnership);
    }

    /// How many companions the player has.
    pub fn count(&self) -> usize {
        self.known.values().filter(|partnership| partnership.is_teammate).count()
    }

    /// Makes somebody a companion, or ends that. Nobody does favors or gives experience who is none.
    ///
    /// It counts as new also for who is a companion already: they stop to wait, and choose what to do. Nothing happens to
    /// the player.
    pub fn set(
        &mut self,
        person: ReferenceKey,
        wanted: Partnership,
        candidate: Candidate,
        player: ReferenceKey,
    ) -> Vec<Change> {
        if person == player {
            return Vec::new();
        }
        let is_teammate = wanted.is_teammate;
        let mut changes = Vec::new();
        if is_teammate != self.of(person).is_teammate && candidate.has_mind && candidate.has_body {
            changes.push(Change::SetGroup(match (is_teammate, candidate.is_child) {
                (true, _) => BodyGroup::Teammate,
                (false, true) => BodyGroup::Child,
                (false, false) => BodyGroup::Other,
            }));
        }
        self.known.insert(
            person,
            Partnership {
                is_teammate,
                does_favors: is_teammate && wanted.does_favors,
                gives_experience: is_teammate && wanted.gives_experience,
            },
        );
        changes.push(Change::StopWaiting);
        if candidate.has_mind {
            changes.push(Change::DropCommand);
            if !candidate.is_dead && !candidate.still_waits && !candidate.is_held_by_command {
                changes.push(Change::ChooseSoon);
            }
        }
        changes
    }
}
