//! What happens in a fight, and who is told of it.
//!
//! Each [`Fighter`](super::controller::Fighter) has [`Listeners`]. Something that happens is told at once, and to the
//! fighter's own listeners only. What a whole group should hear is told to each of its members.

use f4_core::name::Name;
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{
    board::SuppressionKey,
    controller::{AreaKey, GroupId, SelectorKey, ViewKey},
};

/// Something that happened in a fight.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The fighter was hit.
    Hit {
        /// Who hit them.
        attacker: Option<ActorKey>,
        /// The fighter.
        target: ActorKey,
    },
    /// Somebody of the group or one of its targets died.
    Killed {
        /// Who died.
        actor: ActorKey,
        /// Who killed them.
        attacker: Option<ActorKey>,
    },
    /// The behavior graph of the fighter said something.
    Animation {
        /// The fighter.
        actor: ActorKey,
        /// What it said.
        event: Name,
        /// What it added to that.
        payload: Name,
    },
    /// The fighter has to stay in another area than before.
    AreaChanged(ActorKey),
    /// Two groups became one.
    GroupMerged {
        /// The one that is left.
        new: GroupId,
        /// The one that is gone.
        merged: GroupId,
    },
    /// Somebody noticed that the area that they hold cannot be held.
    HoldAreaInvalidated {
        /// Who noticed it.
        actor: ActorKey,
        /// The reference in its middle.
        area: Option<ReferenceKey>,
        /// What it is held for.
        purpose: HoldArea,
    },
    /// The fighter struck.
    MeleeAttack {
        /// The fighter.
        attacker: ActorKey,
        /// Who was struck.
        target: Option<ActorKey>,
    },
    /// Something else than before moves the fighter.
    MotionChanged {
        /// The fighter.
        actor: ActorKey,
        /// What moved them.
        from: Motion,
        /// What moves them now.
        to: Motion,
    },
    /// Somebody takes up a place.
    Moved {
        /// Who it is.
        actor: ActorKey,
        /// Where they go.
        to: Vec3,
    },
    /// Somebody of the group wants the fighter to move.
    MovementRequested,
    /// A danger is near that was not there before.
    NewThreat,
    /// The fighter bumped into something.
    Bumped {
        /// Where.
        at: Vec3,
        /// Into what.
        obstacle: Option<ReferenceKey>,
    },
    /// The fighter set out on a way.
    PathStarted(ActorKey),
    /// Something changed about the way that the fighter takes.
    PathChanged {
        /// The fighter.
        actor: ActorKey,
        /// What was done with the way.
        from: PathState,
        /// What is done with it now.
        to: PathState,
    },
    /// The way led the fighter through a door.
    PathTeleported(ActorKey),
    /// The fighter shot or threw something.
    ProjectileFired {
        /// The fighter.
        attacker: ActorKey,
        /// What flies.
        projectile: ReferenceKey,
    },
    /// Somebody of the group wants covering fire.
    SuppressiveFireRequested {
        /// Who wants it.
        actor: ActorKey,
        /// What they do meanwhile, and who helps them.
        suppression: SuppressionKey,
    },
    /// The fighter found out that they cannot come to somebody.
    UnreachableTarget {
        /// The fighter.
        attacker: ActorKey,
        /// The other one.
        target: ActorKey,
    },
}

/// What kind of thing an [`Event`] is. One listens to a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "Event says what they are")]
pub enum EventKind {
    Hit,
    Killed,
    Animation,
    AreaChanged,
    GroupMerged,
    HoldAreaInvalidated,
    MeleeAttack,
    MotionChanged,
    Moved,
    MovementRequested,
    NewThreat,
    Bumped,
    PathStarted,
    PathChanged,
    PathTeleported,
    ProjectileFired,
    SuppressiveFireRequested,
    UnreachableTarget,
}

impl Event {
    /// What kind of thing it is.
    pub fn kind(&self) -> EventKind {
        match self {
            Self::Hit { .. } => EventKind::Hit,
            Self::Killed { .. } => EventKind::Killed,
            Self::Animation { .. } => EventKind::Animation,
            Self::AreaChanged(_) => EventKind::AreaChanged,
            Self::GroupMerged { .. } => EventKind::GroupMerged,
            Self::HoldAreaInvalidated { .. } => EventKind::HoldAreaInvalidated,
            Self::MeleeAttack { .. } => EventKind::MeleeAttack,
            Self::MotionChanged { .. } => EventKind::MotionChanged,
            Self::Moved { .. } => EventKind::Moved,
            Self::MovementRequested => EventKind::MovementRequested,
            Self::NewThreat => EventKind::NewThreat,
            Self::Bumped { .. } => EventKind::Bumped,
            Self::PathStarted(_) => EventKind::PathStarted,
            Self::PathChanged { .. } => EventKind::PathChanged,
            Self::PathTeleported(_) => EventKind::PathTeleported,
            Self::ProjectileFired { .. } => EventKind::ProjectileFired,
            Self::SuppressiveFireRequested { .. } => EventKind::SuppressiveFireRequested,
            Self::UnreachableTarget { .. } => EventKind::UnreachableTarget,
        }
    }
}

/// What an area is held for, from the widest to the narrowest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldArea {
    /// The fighter never leaves it.
    Hold,
    /// The fighter would rather stay in it.
    Preferred,
    /// The fighter stays in it until the fight really begins.
    UntilEngaged,
}

/// What moves somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// The AI.
    Steered,
    /// An animation.
    Animated,
    /// An animation, while the AI turns them.
    AnimatedButTurning,
}

/// What is done with a way in a fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathState {
    /// Nothing yet.
    #[default]
    None,
    /// It is searched for.
    Building,
    /// The fighter is on it.
    Following,
    /// It was not found and is searched for again.
    Retrying,
    /// The fighter stopped on it for now.
    Paused,
    /// The fighter is at its end.
    Completed,
    /// It could not be found, or not be followed.
    Failed,
    /// The search waits for others.
    Queued,
    /// It was found.
    Built,
    /// The search for another one waits while the fighter still is on this.
    Requeuing,
}

/// Somebody who can be told of an [`Event`]. All are parts of one fighter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Listener {
    /// The [`Fighter`](super::controller::Fighter) itself.
    Fighter,
    /// The [`Machine`](super::tree::Machine), which tells its tasks and contexts.
    Tree,
    /// An area that the fighter stays in.
    Area(AreaKey),
    /// Something that says where the fighter looks.
    View(ViewKey),
    /// Something that chooses the target.
    Selector(SelectorKey),
    /// The map of places that are taken.
    Places,
}

/// Who listens to what.
///
/// Whoever listens twice is told twice.
#[derive(Clone, Debug)]
pub struct Listeners<L> {
    /// In the order in which they are told.
    listeners: Vec<(EventKind, L)>,
}

impl<L> Default for Listeners<L> {
    fn default() -> Self {
        Self { listeners: Vec::new() }
    }
}

impl<L: Copy + PartialEq> Listeners<L> {
    /// Lets somebody listen, after those who do so already.
    pub fn listen(&mut self, kind: EventKind, listener: L) {
        self.listeners.push((kind, listener));
    }

    /// Lets somebody listen no longer, however many times they did.
    pub fn leave(&mut self, kind: EventKind, listener: L) {
        self.listeners.retain(|&other| other != (kind, listener));
    }

    /// Whether anybody listens.
    pub fn is_heard(&self, kind: EventKind) -> bool {
        self.listeners.iter().any(|&(heard, _)| heard == kind)
    }

    /// Whether somebody listens.
    pub fn listens(&self, kind: EventKind, listener: L) -> bool {
        self.listeners.contains(&(kind, listener))
    }

    /// Who listens now, in the order in which they have to be told.
    ///
    /// Listeners can leave while others are told. So ask [`listens`](Self::listens) before telling the next one. Who
    /// begins to listen meanwhile does not hear of this event.
    pub fn of(&self, kind: EventKind) -> Vec<L> {
        self.listeners.iter().filter(|&&(heard, _)| heard == kind).map(|&(_, listener)| listener).collect()
    }
}

/// Tells everybody who listens to an event, as [`Listeners::of`] describes.
///
/// `state` has the listeners, and `hear` changes it. Says whether anybody was told.
pub fn tell<S, L: Copy + PartialEq>(
    state: &mut S,
    kind: EventKind,
    listeners: impl Fn(&S) -> &Listeners<L>,
    mut hear: impl FnMut(&mut S, L),
) -> bool {
    let mut was_told = false;
    for listener in listeners(state).of(kind) {
        if listeners(state).listens(kind, listener) {
            hear(state, listener);
            was_told = true;
        }
    }
    was_told
}

#[cfg(test)]
mod tests {
    use super::{EventKind, Listeners, tell};

    #[derive(Default)]
    struct Scene {
        listeners: Listeners<char>,
        told: String,
    }

    #[test]
    fn who_leaves_is_told_no_longer() {
        let mut scene = Scene::default();
        for listener in ['a', 'b', 'c', 'a'] {
            scene.listeners.listen(EventKind::Hit, listener);
        }
        scene.listeners.listen(EventKind::Killed, 'd');
        let was_told = tell(
            &mut scene,
            EventKind::Hit,
            |scene| &scene.listeners,
            |scene, listener| {
                scene.told.push(listener);
                if listener == 'a' {
                    scene.listeners.leave(EventKind::Hit, 'b');
                    scene.listeners.listen(EventKind::Hit, 'e');
                }
            },
        );
        assert!(was_told);
        assert_eq!(scene.told, "aca");
        assert_eq!(scene.listeners.of(EventKind::Hit), ['a', 'c', 'a', 'e', 'e']);
        assert!(!tell(&mut scene, EventKind::NewThreat, |scene| &scene.listeners, |_, _| {}));
    }
}
