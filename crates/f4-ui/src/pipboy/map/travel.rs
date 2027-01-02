//! Whether the player can travel with the map now, and why not.

use f4_forms::FormId;
use f4_world::{
    ReferenceKey,
    cell::CellStates,
    world::{Worldspace, cell::CellNow},
};

use super::Guide;

/// Why the player cannot travel now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Obstacle {
    /// Somebody hostile is near.
    Enemies,
    /// Guards are after the player.
    Guards,
    /// The player loses health, such as by fire.
    Wounds,
    /// A script does not want it.
    Scripts,
    /// The player carries too much.
    Load,
    /// The player jumps or falls.
    InAir,
    /// The player cannot do anything by themselves now, or is carried by something that does not go there.
    Helpless,
    /// Nobody can travel from this cell or world.
    Cell,
    /// What the player flies with cannot land there.
    Landing,
}

impl Obstacle {
    /// The game setting with the text that the player reads.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Enemies => "sNoFastTravelHostileActorsNear",
            Self::Guards => "sNoFastTravelAlarm",
            Self::Wounds => "sFastTravelNoTravelHealthDamage",
            Self::Scripts => "sNoFastTravelScriptBlock",
            Self::Load => "sNoFastTravelOverencumbered",
            Self::InAir => "sNoFastTravelInAir",
            Self::Helpless => "sNoFastTravelDefault",
            Self::Cell => "sNoFastTravelCell",
            Self::Landing => "sNoFastTravelVertibirdExterior",
        }
    }
}

/// What the player is carried by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ride {
    /// Something that they steer, or that flies where they want.
    Mount,
    /// Something that carries passengers.
    Passenger {
        /// Whether its keywords have `PassengerMountCanFastTravel_DO`, or it is not known what it is.
        can_travel: bool,
    },
}

/// What there is to know of somebody who wants to travel.
pub trait Traveler: Guide {
    /// What became of cells.
    fn cells(&self) -> &CellStates;
    /// What carries the player.
    fn ride(&self) -> Option<Ride>;
    /// Whether somebody hostile is near.
    fn has_enemies_near(&self) -> bool;
    /// Whether somebody is after the player because of a crime.
    fn is_pursued(&self) -> bool;
    /// Whether an effect takes health from the player.
    fn loses_health(&self) -> bool;
    /// Whether scripts let the player travel.
    fn is_allowed(&self) -> bool;
    /// Whether the player carries too much, and the actor value `FastTravelSkipEncumberanceTest_DO` is 0.
    fn is_overloaded(&self) -> bool;
    /// Whether the player jumps or falls.
    fn is_in_air(&self) -> bool;
    /// Whether the player is unconscious, bound, part of an animation with others, or kept from traveling otherwise.
    fn is_helpless(&self) -> bool;
    /// Whether what the player flies with can land at a marker.
    fn can_land_at(&self, marker: ReferenceKey) -> bool;
    /// What survival mode allows, if the player plays with it.
    fn survival(&self) -> Option<Survival<'_>>;
}

/// Where one may travel in survival mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Survival<'a> {
    /// Whether one may travel anyway: the global `HardcoreAllowFastTravelGlobal_DO` is 0.
    pub allows_all: bool,
    /// The markers that one may always travel to: the list `HardcoreAllowFastTravelList_DO`.
    pub allowed: &'a [FormId],
}

/// Why the player cannot travel to a marker, or anywhere at all without one. If there are several reasons, it is the one
/// that the original tells.
pub fn obstacle(to: Option<ReferenceKey>, traveler: &impl Traveler) -> Option<Obstacle> {
    let ride = traveler.ride();
    let is_passenger = matches!(ride, Some(Ride::Passenger { .. }));
    if !is_passenger && traveler.has_enemies_near() {
        Some(Obstacle::Enemies)
    } else if traveler.is_pursued() {
        Some(Obstacle::Guards)
    } else if traveler.loses_health() {
        Some(Obstacle::Wounds)
    } else if !traveler.is_allowed() {
        Some(Obstacle::Scripts)
    } else if traveler.is_overloaded() {
        Some(Obstacle::Load)
    } else if !is_passenger && traveler.is_in_air() {
        Some(Obstacle::InAir)
    } else if traveler.is_helpless() || ride == Some(Ride::Passenger { can_travel: false }) {
        Some(Obstacle::Helpless)
    } else if !can_leave(traveler) {
        Some(Obstacle::Cell)
    } else if let Some(marker) = to
        && ride == Some(Ride::Mount)
        && !traveler.can_land_at(marker)
    {
        Some(Obstacle::Landing)
    } else {
        None
    }
}

/// Whether the cell and the world of the player let them travel away.
fn can_leave(traveler: &impl Traveler) -> bool {
    let (known, player) = (traveler.known(), traveler.player().key);
    let cell = known.references.get(player).and_then(|player| player.cell);
    let allows_cell = cell
        .and_then(|cell| Some((cell, known.forms.get(cell)?)))
        .is_none_or(|(cell, form)| CellNow::new(form, traveler.cells().get(cell), known.forms).allows_travel());
    let world = known.world_of(player).and_then(|world| Worldspace::new(world, known.forms));
    allows_cell && world.is_none_or(|world| world.allows_travel())
}

/// Whether survival mode lets the player travel to a marker. Whoever rides may go everywhere.
pub fn survival_allows(to: Option<ReferenceKey>, traveler: &impl Traveler) -> bool {
    let Some(Survival { allows_all, allowed }) = traveler.survival() else { return true };
    let marker = to.and_then(|marker| traveler.known().references.get(marker));
    allows_all || traveler.ride() == Some(Ride::Mount) || marker.is_some_and(|marker| allowed.contains(&marker.id()))
}
