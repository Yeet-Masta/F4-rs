//! What it means for a thing that its bodies woke or came to rest.
//!
//! Things that lie still are drawn with everything else in their cell, which is fast. What moves has a part of the scene of
//! its own. So a thing that is kicked goes from one to the other, and back when it lies still again. Saves only have the
//! places of what has moved, magic lets go of what has come to rest, and so on.
//!
//! [`wake`] and [`rest`] say what has to be done, in the order in which the game does it. They know a thing only as
//! [`Thing`] describes it.

use f4_physics::Layers;
use f4_save::change::ReferenceChanges;

/// What the game knows of a thing one of whose bodies woke or came to rest. If it hangs on another thing, that one counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thing {
    /// What kind of thing it is.
    pub kind: Kind,
    /// Whether it belongs to a settlement.
    pub is_in_settlement: bool,
    /// Whether it moves by itself besides, as an animated thing or a lamp that flickers does.
    pub is_animated: bool,
    /// Whether it hangs on another thing.
    pub is_attached: bool,
    /// Where its model is, if it is loaded and in a cell.
    pub branch: Option<Branch>,
    /// Whether its model fades with the distance, as most do.
    pub fades: bool,
    /// Whether its model has to be updated even if one cannot see it, for a reason other than physics.
    pub is_always_updated: bool,
    /// Whether it is blurred while it moves.
    pub is_blurred: bool,
    /// Whether the bodies of its model move by themselves, so that one can rest while others do not, as limp bodies do. That
    /// is what the flag for it in the `BSXFlags` of a model says.
    pub has_many_bodies: bool,
}

/// What kind of thing something is, as far as it matters for physics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It belongs to the place, as a house does. Its base object is a `STAT` or a `SCOL`.
    Scenery,
    /// Somebody, dead or alive.
    Somebody {
        /// Whether physics moves them, and not their own feet.
        is_limp: bool,
        /// Whether they were dead before the player met them, and the game goes on with them nevertheless.
        was_always_dead: bool,
    },
    /// Something that was shot or thrown.
    Projectile,
    /// An explosion.
    Explosion,
    /// The ashes of somebody.
    AshPile,
    /// Anything else.
    Other,
}

/// A part of the scene of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Branch {
    /// With what lies still.
    Still,
    /// With what moves.
    Moving,
    /// With people and creatures.
    Actors,
}

/// Something that has to be done with a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// Lets saves have this of it.
    Save(ReferenceChanges),
    /// Notes whether physics moves it, as long as it stays where it is in the scene.
    NoteMoving(bool),
    /// Lets the process of somebody who was always dead go on or stand still.
    LetCorpseMove(bool),
    /// Takes its model out of the rooms in which it is always drawn.
    LeaveRooms,
    /// Puts its model into another part of the scene.
    MoveTo(Branch),
    /// Updates its model even if one cannot see it, or not any more.
    UpdateAlways(bool),
    /// Forgets in which box for hiding things it is.
    LeaveBox,
    /// Counts it with what is blurred.
    Blur,
    /// Blurs nothing any more until something else wakes. That other things may still move does not count.
    BlurNothing,
    /// Lets go of the body: magic does not hold it any more, it was not thrown by anybody any more, and it weighs what it
    /// weighed before. See [`CellPhysics::calm`](super::CellPhysics::calm).
    Calm,
    /// Tells a projectile that it has come to an end.
    EndFlight,
    /// Works out once more where the parts of its model are, as nobody does from now on.
    Settle,
    /// Lets all of its bodies never move again.
    Fix,
    /// Lets only the game move the body.
    Hold,
}

/// What is to be done with the thing of a body that woke, or that came into the world awake.
pub fn wake(thing: &Thing) -> Vec<Task> {
    let mut tasks = Vec::new();
    let Thing { kind, .. } = *thing;
    if kind == Kind::Scenery {
        return tasks;
    }
    let is_somebody = matches!(kind, Kind::Somebody { .. });
    if !matches!(kind, Kind::Somebody { is_limp: false, .. }) {
        let changes = if thing.is_in_settlement {
            ReferenceChanges::MOVED | ReferenceChanges::MOVED_BY_PHYSICS
        } else {
            ReferenceChanges::MOVED_BY_PHYSICS
        };
        tasks.push(Task::Save(changes));
    }
    if thing.is_animated || thing.is_attached {
        tasks.push(Task::NoteMoving(true));
        return tasks;
    }
    if let Kind::Somebody { was_always_dead: true, .. } = kind {
        tasks.push(Task::LetCorpseMove(true));
    }
    if let Some(branch) = thing.branch {
        let wanted = if is_somebody { Branch::Actors } else { Branch::Moving };
        if branch != wanted {
            if !is_somebody {
                tasks.push(Task::LeaveRooms);
            }
            tasks.push(Task::MoveTo(wanted));
        }
        if thing.fades {
            tasks.push(Task::UpdateAlways(true));
        }
        tasks.push(Task::LeaveBox);
    }
    if thing.is_blurred {
        tasks.push(Task::Blur);
    }
    tasks
}

/// What is to be done with a body that came to rest, or that went out of the world while it was awake, and with its thing if it
/// has one.
///
/// `all_rest` says whether all bodies of the thing rest, this one among them, and `layer` is that of the body.
pub fn rest(thing: Option<&Thing>, all_rest: bool, layer: u8) -> Vec<Task> {
    /// The layer of large pieces of what broke. Once they lie still, nobody can kick them any more.
    const LARGE_DEBRIS: u8 = 20;

    let mut tasks = vec![Task::Calm];
    let is_somebody = thing.is_some_and(|thing| matches!(thing.kind, Kind::Somebody { .. }));
    if let Some(thing) = thing {
        tasks.push(Task::NoteMoving(false));
        if all_rest || !(is_somebody || thing.has_many_bodies) {
            settle(thing, &mut tasks);
        }
    }
    if layer == LARGE_DEBRIS && !is_somebody {
        tasks.push(Task::Hold);
    }
    tasks
}

/// What is to be done with a thing that lies still as a whole.
fn settle(thing: &Thing, tasks: &mut Vec<Task>) {
    let kind = thing.kind;
    if kind == Kind::Projectile {
        tasks.push(Task::EndFlight);
    }
    if thing.branch == Some(Branch::Moving) {
        tasks.push(Task::MoveTo(Branch::Still));
    }
    if thing.is_blurred {
        tasks.push(Task::BlurNothing);
    }
    if let Kind::Somebody { was_always_dead: true, .. } = kind {
        tasks.push(Task::LetCorpseMove(false));
    }
    if thing.branch.is_none() {
        return;
    }
    if !matches!(kind, Kind::Somebody { .. } | Kind::Explosion) && !thing.is_animated {
        tasks.push(Task::Settle);
    }
    if kind == Kind::AshPile {
        tasks.push(Task::Fix);
    }
    if thing.fades && !thing.is_always_updated {
        tasks.push(Task::UpdateAlways(false));
    }
}

/// Whether anybody has to be told of a body that woke or came to rest. Of triggers and of the bodies with which people walk,
/// nobody is.
pub fn is_told(layer: u8, is_trigger: bool) -> bool {
    layer != Layers::CHARACTER && !is_trigger
}
