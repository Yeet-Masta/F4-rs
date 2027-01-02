//! What happens when a thing leaves a settlement, because the player stores or scraps it or because what it stood on is
//! gone.
//!
//! These functions only say what has to be done, in the order of the original. Whoever has the world does it.

use super::handling::Life;

/// What has to be done when a thing goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// Note its kind in the workbench with [`Stored::add`](super::building::Stored::add), so that it can be built again
    /// for nothing. Beds have to be checked again after this, as it can have been a roof.
    Store,
    /// Take it out of everything that it is connected to, as [`part`] says.
    Part,
    /// Put what is in it into the container of the workbench, and tell the player. What the player dropped there
    /// before does not count as dropped any more.
    MoveContents,
    /// Put the thing itself into the workbench, as one can carry it, and tell the player.
    Keep,
    /// Fill the [shared container](super::sharing) anew.
    RefillShared,
    /// It does not stand there any more, although it is still in the world.
    Disable,
    /// Put the [scrap](super::scrapping::scrap_of) into the container of the workbench.
    GiveScrap,
    /// Give the player the holotape that is in it, if it is a terminal.
    GiveHolotape,
    /// Undo its link to the workbench.
    LeaveSettlement,
    /// Take its role from it, if it had one in the location of the settlement.
    LoseRole,
    /// Look at the power again, and add up all resources at once.
    AddUpResources,
    /// Take it off the [size](super::building::Size) of the settlement.
    Shrink,
    /// Tell scripts and menus that something was scrapped. What it was is not said.
    TellScrapped,
    /// Tell the thing that it is gone, and the workbench if there is one.
    TellDestroyed,
    /// Take it out of the world for good.
    Delete,
}

/// How a thing goes, if it is not scrapped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Manner {
    /// It was only tried where it could stand, and never put down.
    NeverPlaced,
    /// The player stores it.
    Stored,
    /// It goes together with something else. The player is not told of that.
    WithOther {
        /// Whether it is a wire of that other thing, whose connections are undone there.
        is_its_wire: bool,
    },
}

/// Who or what has things in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Holder {
    /// Something that is there to keep things in.
    Container,
    /// What is left of somebody.
    AshPile,
    /// Any other thing, such as a terminal.
    Thing,
    /// An actor that only shows clothes.
    Mannequin,
    /// A dead actor whom no quest needs. Turrets are never that.
    Corpse,
    /// Any other actor.
    Actor,
}

impl Holder {
    /// What an actor is. Mannequins count as alive or dead in `life`.
    pub fn of_actor(life: Life, is_mannequin: bool, is_needed_by_quest: bool) -> Self {
        match life {
            _ if is_mannequin => Self::Mannequin,
            Life::Dead if !is_needed_by_quest => Self::Corpse,
            Life::Thing | Life::Alive | Life::Dead | Life::Turret { .. } => Self::Actor,
        }
    }

    /// Whether the workbench gets what is in something that is stored. Actors keep theirs.
    fn gives_when_stored(self) -> bool {
        match self {
            Self::Container | Self::AshPile | Self::Thing | Self::Mannequin => true,
            Self::Corpse | Self::Actor => false,
        }
    }

    /// The same for something that is scrapped.
    fn gives_when_scrapped(self) -> bool {
        match self {
            Self::Container | Self::AshPile | Self::Mannequin | Self::Corpse => true,
            Self::Thing | Self::Actor => false,
        }
    }
}

/// A thing that goes, as far as it decides what has to be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaving {
    /// What it is beside other things.
    pub holder: Holder,
    /// Whether something is in it that one can carry.
    pub has_contents: bool,
    /// Whether one can carry it.
    pub can_be_carried: bool,
    /// Whether it is a wire.
    pub is_wire: bool,
    /// Whether it gives or takes power, with a wire or without one.
    pub has_power: bool,
    /// Whether it belongs to a settlement.
    pub is_in_settlement: bool,
    /// Whether its base has a role in locations.
    pub has_role: bool,
}

/// The workbench of the settlement where the player builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Workbench {
    /// Whether it has a container: itself, or one that it is linked to.
    pub has_container: bool,
    /// Whether building costs nothing there.
    pub is_free: bool,
}

/// The steps for a thing that goes without being scrapped. If the player does not build anywhere, there is no
/// `workbench`.
pub fn store(thing: &Leaving, manner: Manner, workbench: Option<Workbench>) -> Vec<Step> {
    let was_there = manner != Manner::NeverPlaced;
    let has_container = workbench.is_some_and(|workbench| workbench.has_container);
    let mut steps = Vec::new();
    if was_there && workbench.is_some() && !thing.can_be_carried && !thing.is_wire {
        steps.push(Step::Store);
    }
    steps.push(Step::Part);
    if was_there && has_container {
        if thing.has_contents && thing.holder.gives_when_stored() {
            steps.extend([Step::MoveContents, Step::RefillShared]);
        } else if thing.can_be_carried {
            steps.extend([Step::Keep, Step::RefillShared]);
        }
    }
    leave(thing, workbench, &mut steps);
    if was_there {
        if workbench.is_some() && (thing.is_wire || thing.has_power) {
            steps.push(Step::AddUpResources);
        }
        steps.extend([Step::TellDestroyed, Step::Shrink]);
    }
    steps.push(Step::Delete);
    steps
}

/// The steps for a thing that the player scraps.
pub fn scrap(thing: &Leaving, workbench: Option<Workbench>) -> Vec<Step> {
    let mut steps = Vec::new();
    let container = workbench.filter(|workbench| workbench.has_container);
    if container.is_some() && thing.has_contents && thing.holder.gives_when_scrapped() {
        steps.push(Step::MoveContents);
    }
    steps.extend([Step::Disable, Step::TellScrapped, Step::Part]);
    if let Some(workbench) = container {
        if !workbench.is_free {
            steps.push(Step::GiveScrap);
        }
        steps.push(Step::GiveHolotape);
    }
    leave(thing, workbench, &mut steps);
    if workbench.is_some() && (thing.is_wire || thing.has_power) {
        steps.push(Step::AddUpResources);
    }
    steps.extend([Step::Shrink, Step::TellDestroyed, Step::Delete, Step::RefillShared]);
    steps
}

fn leave(thing: &Leaving, workbench: Option<Workbench>, steps: &mut Vec<Step>) {
    if thing.is_in_settlement {
        steps.push(Step::LeaveSettlement);
        if workbench.is_some() && thing.has_role {
            steps.push(Step::LoseRole);
        }
    }
}

/// What has to be undone for [`Step::Part`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tie {
    /// Take it out of its grid with [`Network::remove`](super::power::Network::remove).
    Power,
    /// Forget the wire that the player was laying.
    WireInHand,
    /// Undo the connection that this wire makes, with [`Network::disconnect`](super::power::Network::disconnect).
    Connection,
    /// Take the wire off both of its ends.
    Ends,
    /// Take away what stands for it in the world of physics, before the wire itself goes.
    Body,
    /// Let all wires go that are fixed to it, each with [`Manner::WithOther`].
    Wires,
    /// Undo its connections with what it was snapped to.
    Snapped,
    /// Take it off what it stands on.
    Support,
    /// Let everything fall or go that stands on it.
    Load,
    /// Delete the place for echoes that belongs to it.
    Echoes,
    /// Wake everything up that touches it, so that it can fall.
    Neighbors,
}

/// A thing that is taken out of what it is connected to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parting {
    /// Whether it is a wire.
    pub is_wire: bool,
    /// Whether it has a model in the world now.
    pub has_model: bool,
    /// Whether it belongs to a settlement.
    pub is_in_settlement: bool,
    /// Whether wires can be fixed to it.
    pub takes_wires: bool,
    /// Whether it is a wire of something else that goes.
    pub goes_with_other: bool,
    /// Whether the player is laying a wire, and has chosen where it begins.
    pub is_laying_wire: bool,
    /// Whether the player builds in a settlement.
    pub has_workbench: bool,
    /// Whether both ends of it are in the world, if it is a wire.
    pub has_both_ends: bool,
}

/// What has to be undone for a thing that goes, in this order.
pub fn part(thing: &Parting) -> Vec<Tie> {
    let mut ties = Vec::new();
    if thing.is_wire {
        if thing.is_laying_wire {
            ties.push(Tie::WireInHand);
        }
        ties.push(Tie::Ends);
        if !thing.goes_with_other && thing.has_workbench && thing.has_both_ends {
            ties.push(Tie::Connection);
        }
        ties.push(Tie::Body);
    } else if thing.has_model && thing.is_in_settlement && thing.has_workbench {
        ties.push(Tie::Power);
    }
    if thing.takes_wires {
        ties.push(Tie::Wires);
    }
    ties.extend([Tie::Snapped, Tie::Support, Tie::Load, Tie::Echoes]);
    if thing.has_model {
        ties.push(Tie::Neighbors);
    }
    ties
}

/// What is done when a script or a plugin makes something a part of a settlement, or takes it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Belonging {
    /// Link it to the workbench.
    Link,
    /// Undo its link to any workbench.
    Unlink,
    /// Give it the role of its base in the location of the workbench.
    GiveRole,
    /// Take that role from it.
    LoseRole,
}

/// Makes something a part of a settlement, or no part of it. Without a workbench it can only leave. `has_role` is whether
/// its base has a role in locations.
pub fn set_belonging(joins: bool, has_workbench: bool, has_role: bool) -> Vec<Belonging> {
    let mut steps = vec![if joins && has_workbench { Belonging::Link } else { Belonging::Unlink }];
    if has_workbench && has_role {
        steps.push(if joins { Belonging::GiveRole } else { Belonging::LoseRole });
    }
    steps
}
