//! What has to be done when something is taken up, put back or built, besides moving it.
//!
//! These functions only say what has to be done, in the order of the original. Whoever has the world does it.

use glam::Vec3;

use super::Price;

/// Something that has to be done with a thing, or for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// The door is no longer in the way of those who look for a way through the settlement.
    OpenWay,
    /// The door is in the way again if it is closed.
    CloseWay,
    /// Look for wires that touch the thing, or for the ends of the wire, as the plugin does not say that they belong
    /// together.
    AdoptWires,
    /// Undo what the wire connects, and take it out of the power of the settlement.
    Disconnect,
    /// Let its wires follow it.
    MoveWires,
    /// Show all things to which a wire can lead.
    ShowConnections,
    /// Sounds are not as in a room there any more, if it is one.
    RemoveSoundRoom,
    /// Sounds are as in a room there.
    AddSoundRoom,
    /// Take its bodies out of the world.
    RemoveBodies,
    /// Put its bodies into the world, as a group of their own.
    AddBodies,
    /// Let what lay on it or beside it fall, as it is not there any more.
    WakeNeighbors,
    /// Let it stand upright, and only keep its heading.
    Straighten,
    /// Let it move although it is a part of the world that never does, and save that.
    AllowMoves,
    /// Let everybody get up from it, and nobody sit down.
    CloseSeats,
    /// Everybody can use it again.
    OpenSeats,
    /// Let the person stand still, without hearing, seeing or being hurt.
    Freeze,
    /// Let the person live again. It stays [`unconscious`](Self::Thaw::is_awake) as long as it has no power.
    Thaw {
        /// Whether it wakes up too.
        is_awake: bool,
    },
    /// It is not put in the middle of where it was made any more.
    ForgetCentering,
    /// Take away bullet holes and blood from it, and around it.
    RemoveDecals,
    /// Undo the connections to things that it was snapped to and shared power with.
    StopSharingPower,
    /// Connect it with what it [shares power](super::Settled::shares_power) with now, and take away the
    /// [wires](super::redundant_wires) that are of no use any more.
    SharePower,
    /// Take the same thing out of the store of the workshop.
    TakeStored,
    /// Nothing can be built for a moment.
    Wait,
    /// Add it to the [size](crate::settlement::building::Size) of the settlement.
    Grow,
    /// Give the player experience for it.
    Reward,
    /// Take its components out of the workshop, tell the player about each, and put back what was left of the things
    /// that were taken apart for it.
    Pay,
    /// It belongs to the settlement from now on, with the role that its base has in locations. For a wire, the same goes
    /// for what is at its ends.
    JoinSettlement,
    /// Let its scripts begin, and tell them that it is loaded.
    StartScripts,
    /// Show it with power or without.
    ShowPower,
    /// Ask again whether something gives it power without a wire.
    FindPower,
    /// Let it [belong](super::Settled::on) to what it stands on, or to nothing.
    ChangeSupport,
    /// Put the piece of the navigation mesh that it has to where it is now.
    MoveNavigation,
    /// Add its navigation mesh to that of the settlement, and cut out where it stands.
    AddNavigation,
    /// People can walk again where it was before, if it has always been there.
    FreeOldPlace,
    /// Make it known to the power of the settlement.
    AddToPower,
    /// Connect both ends of the wire.
    Connect,
    /// Look which terminal opens which door.
    LinkTerminals,
    /// Add up the power and all resources at once.
    AddUpResources,
    /// Remember that the settlement has something without a connection that needs power.
    NoteUnpowered,
    /// People walk around it.
    AddObstacle,
    /// Look for roofs over all beds.
    CheckBeds,
    /// Take up what stands on it, each with [`take_along`], and hide the rest.
    TakeAlong,
    /// Put down what [went along](super::Group), or what was moved together, each with [`settle_carried`].
    SettleCarried,
    /// Put back what went along to where it was, and open its seats.
    ReturnCarried,
    /// Scrap or delete what is [hidden](super::Load::hidden).
    RemoveHidden,
    /// Show it again.
    ShowHidden,
    /// Tell the scripts of the workshop that it was taken up.
    TellGrabbed,
    /// Tell them that it was moved.
    TellMoved,
    /// Tell them that it was built.
    TellPlaced,
}

/// A thing, as far as it decides what has to be done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handled {
    /// Whether it is a door.
    pub is_door: bool,
    /// Whether it is a wire.
    pub is_wire: bool,
    /// Whether it is an actor, such as a turret.
    pub is_person: bool,
    /// Whether wires can lead to it.
    pub takes_wires: bool,
    /// Whether it is known where its wires lead: it was built by the player, or somebody has looked already. For a
    /// wire, whether both of its ends are known is enough.
    pub knows_wires: bool,
    /// Whether it belongs to the settlement already.
    pub is_member: bool,
    /// Whether the game lets it move.
    pub can_move: bool,
    /// Whether it is still to be put in the middle of where it was made.
    pub is_centered: bool,
    /// Whether it is scrap, or could be built.
    pub is_removable: bool,
    /// Whether it gives power.
    pub gives_power: bool,
    /// Whether it only does something with power.
    pub uses_power: bool,
    /// Whether it has power now.
    pub is_powered: bool,
    /// Whether it needs a connection to get power, and has none.
    pub lacks_connection: bool,
    /// Whether it is a room for sounds.
    pub is_sound_room: bool,
    /// Whether people have to walk around it.
    pub is_obstacle: bool,
}

/// The steps when the player takes up a thing that stands in the settlement. `is_group` is for a thing that is moved with
/// everything that it touches.
pub fn take_up(thing: &Handled, is_group: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    if thing.is_door {
        steps.push(Step::OpenWay);
    }
    if (thing.is_wire || thing.takes_wires) && !thing.knows_wires {
        steps.push(Step::AdoptWires);
    }
    if thing.is_wire {
        steps.extend([Step::Disconnect, Step::ShowConnections]);
    }
    steps.extend([Step::RemoveSoundRoom, Step::RemoveBodies]);
    if !thing.is_member {
        steps.push(Step::Straighten);
    }
    loosen(thing, &mut steps);
    if !is_group {
        steps.push(Step::TakeAlong);
    }
    quiet(thing, &mut steps);
    steps.push(Step::RemoveDecals);
    if !is_group {
        steps.push(Step::StopSharingPower);
    }
    steps.push(Step::TellGrabbed);
    steps
}

/// The steps for something that goes along.
pub fn take_along(thing: &Handled) -> Vec<Step> {
    let mut steps = vec![Step::RemoveSoundRoom, Step::RemoveBodies];
    loosen(thing, &mut steps);
    quiet(thing, &mut steps);
    if thing.is_door {
        steps.push(Step::OpenWay);
    }
    steps
}

fn loosen(thing: &Handled, steps: &mut Vec<Step>) {
    if !thing.can_move {
        steps.push(Step::AllowMoves);
    }
    steps.push(Step::CloseSeats);
}

fn quiet(thing: &Handled, steps: &mut Vec<Step>) {
    if thing.is_person {
        steps.push(Step::Freeze);
    }
    if thing.is_centered {
        steps.push(Step::ForgetCentering);
    }
}

/// The steps that make a thing a part of the world again. `is_carried` is for one that went along.
fn settle(thing: &Handled, is_new: bool, is_carried: bool, steps: &mut Vec<Step>) {
    if !thing.is_person {
        steps.push(Step::AddBodies);
    }
    if is_new {
        steps.extend([Step::StartScripts, Step::ShowPower]);
    }
    if thing.is_person {
        steps.push(Step::Thaw { is_awake: !thing.uses_power || thing.is_powered });
    }
    if !is_carried {
        steps.push(Step::FindPower);
    }
    if thing.is_door {
        steps.push(Step::CloseWay);
    }
    if thing.is_sound_room {
        steps.push(Step::AddSoundRoom);
    }
}

/// The steps when the player puts down something that was taken up. Without `has_moved`, it is where it
/// [was](super::Origin::has_moved).
pub fn put_down(thing: &Handled, is_group: bool, has_moved: bool) -> Vec<Step> {
    let mut steps = vec![Step::WakeNeighbors];
    if !is_group {
        settle(thing, false, false, &mut steps);
    }
    if has_moved {
        steps.extend([Step::RemoveHidden, Step::SettleCarried]);
    } else {
        steps.extend([Step::ShowHidden, Step::ReturnCarried]);
    }
    steps.extend([Step::ChangeSupport, Step::SharePower]);
    if is_group {
        return steps;
    }
    if !thing.is_person {
        if thing.is_member {
            steps.push(Step::MoveNavigation);
        } else {
            steps.extend([Step::JoinSettlement, Step::AddNavigation]);
            if thing.is_removable {
                steps.push(Step::FreeOldPlace);
            }
        }
    }
    steps.push(Step::OpenSeats);
    if !thing.is_wire {
        steps.push(Step::CheckBeds);
    }
    steps.push(Step::TellMoved);
    steps
}

/// The steps when the player puts something back that was taken up, and lets go of it. In the next picture, when it is drawn
/// there again, the steps of [`settle_carried`] follow up to where the seats are opened.
///
/// For a wire, [`build`] comes before this, with both of the old ends.
pub fn put_back(thing: &Handled, is_group: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    if !is_group && !thing.is_wire {
        steps.extend([Step::MoveWires, Step::SharePower]);
    }
    steps.extend([Step::ShowHidden, Step::ReturnCarried, Step::MoveNavigation, Step::OpenSeats, Step::TellMoved]);
    steps
}

/// The steps for something that went along, once it is left where it is.
pub fn settle_carried(thing: &Handled) -> Vec<Step> {
    let mut steps = Vec::new();
    settle(thing, false, true, &mut steps);
    steps.push(Step::OpenSeats);
    if !thing.is_person {
        steps.push(Step::MoveNavigation);
    }
    steps.extend([Step::TellMoved, Step::FindPower]);
    steps
}

/// The steps when the player puts down something new, or the other end of a wire. Without `is_new`, the wire was taken up
/// before.
pub fn build(thing: &Handled, price: Price, is_new: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    if price == Price::Stored {
        steps.push(Step::TakeStored);
    }
    steps.push(Step::Wait);
    if is_new {
        steps.push(Step::Grow);
    }
    if !thing.is_wire {
        steps.push(Step::CheckBeds);
    }
    if price == Price::Components {
        steps.extend([Step::Reward, Step::Pay]);
    }
    if !thing.is_member {
        steps.push(Step::JoinSettlement);
    }
    if thing.is_wire {
        steps.push(Step::Connect);
    }
    settle(thing, is_new, false, &mut steps);
    steps.push(Step::OpenSeats);
    if is_new {
        steps.push(Step::ChangeSupport);
    }
    steps.push(Step::SharePower);
    if !thing.is_person {
        steps.push(Step::AddNavigation);
    }
    steps.extend([Step::AddToPower, Step::LinkTerminals]);
    if thing.is_wire || thing.gives_power {
        steps.push(Step::AddUpResources);
    } else if thing.lacks_connection {
        steps.push(Step::NoteUnpowered);
    }
    if thing.is_obstacle {
        steps.push(Step::AddObstacle);
    }
    steps.push(Step::TellPlaced);
    steps
}

/// Which end of a wire stays where it is when the player takes up the wire: the one that is further away from the eyes.
/// Both are given by the places of the things there.
pub fn end_that_stays(eyes: Vec3, ends: [Vec3; 2]) -> usize {
    usize::from(eyes.distance_squared(ends[0]) < eyes.distance_squared(ends[1]))
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Handled, Step, build, end_that_stays};
    use crate::settlement::placing::Price;

    #[test]
    fn components_are_taken_before_anything_stands_there() {
        let steps = build(&Handled::default(), Price::Components, true);
        let place = |step| steps.iter().position(|other| *other == step);
        assert!(place(Step::Pay) < place(Step::AddBodies) && place(Step::Pay).is_some());
        assert_eq!(steps.last(), Some(&Step::TellPlaced));
    }

    #[test]
    fn the_near_end_of_a_wire_comes_along() {
        assert_eq!(end_that_stays(Vec3::ZERO, [Vec3::X, Vec3::Y * 2.0]), 1);
        assert_eq!(end_that_stays(Vec3::ZERO, [Vec3::X * 3.0, Vec3::Y * 2.0]), 0);
    }
}
