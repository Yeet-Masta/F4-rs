//! What may stand where, as far as it does not take physics: inside the settlement, on dirt, in or out of water, and how
//! far wires reach.

use f4_core::settings::settings;
use glam::Vec3;

settings! {
    /// Where one can build around a workbench that has neither borders nor a location.
    pub struct AreaLimits {
        /// The radius around the workbench.
        radius: f32 = Ini("fItemPlacementRadius:Workshop", 5000.0),
    }

    /// How much room things keep clear around them, if their model is larger.
    pub struct ClearLimits {
        /// Around turrets.
        turret: f32 = Game("fWorkshopRestrictedBuildMaxTurretRadius", 70.0),
        /// Around things with the keyword for it.
        marked: f32 = Game("fWorkshopRestrictedBuildMaxKeywordRadius", 50.0),
        /// Around plants.
        plant: f32 = Game("fWorkshopRestrictedBuildMaxFloraRadius", 50.0),
    }

    /// How long wires may be, and how much they sag.
    pub struct WireLimits {
        /// The greatest distance between both ends.
        length: f32 = Game("fWorkshopWireMaxLength", 1100.0),
        /// How much the shortest wires sag.
        least_slack: f32 = Ini("fWorkshopSplineMinSlack:Workshop", 0.05),
        /// How much the longest wires sag.
        most_slack: f32 = Ini("fWorkshopSplineMaxSlack:Workshop", 0.15),
    }
}

/// Why something cannot be where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A wire does not lead to a second thing.
    NoSecondEnd,
    /// A wire goes through something.
    GoesThroughThings,
    /// It has to stand on dirt.
    NeedsDirt,
    /// It has to stand in water, or must not.
    Water,
    /// A wire is too long.
    TooLong,
    /// It is outside of the settlement.
    Outside,
    /// There is a wire between both things already.
    AlreadyWired,
}

/// A shape that nobody sees, and inside which one can build.
pub trait Border {
    /// Whether it is switched off for now.
    fn is_disabled(&self) -> bool;
    /// Whether this place is inside.
    fn contains(&self, place: Vec3) -> bool;
}

/// The location that a settlement is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocationArea {
    /// How far it reaches.
    pub radius: f32,
    /// Where its marker is, if it has one.
    pub marker: Option<Vec3>,
}

impl AreaLimits {
    /// Whether one can build at `place`. Only the borders of the workbench count if it has any, even if they are all
    /// disabled. Without them it is a ball around the marker of the location or around the workbench.
    pub fn contains(
        &self,
        place: Vec3,
        borders: impl IntoIterator<Item = impl Border>,
        workbench: Vec3,
        location: Option<LocationArea>,
    ) -> bool {
        /// Things that stand on the lower edge are inside, even if the ground is a little uneven.
        const ABOVE_GROUND: Vec3 = Vec3::new(0.0, 0.0, 3.0);
        let mut borders = borders.into_iter().peekable();
        if borders.peek().is_some() {
            return borders.any(|border| !border.is_disabled() && border.contains(place + ABOVE_GROUND));
        }
        let radius = location.map_or(self.radius, |location| location.radius);
        let middle = location.and_then(|location| location.marker).unwrap_or(workbench);
        let away = middle - place;
        radius * radius >= away.y * away.y + away.x * away.x + away.z * away.z
    }
}

/// What something has to stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Anything but water.
    Dry,
    /// Water, such as for large purifiers.
    Water,
    /// Anything.
    Any,
    /// Dirt, such as for plants.
    Dirt,
}

/// What is where something would stand.
#[derive(Clone, Copy, Debug)]
pub struct Spot<'a> {
    /// How high it is.
    pub height: f32,
    /// How high the water of the cell is, or that which the thing is in.
    pub water: Option<f32>,
    /// Bodies that touch the place, out of those that water is among: how high it is, or nothing for something else.
    pub touching: &'a [Option<f32>],
    /// Whether there is dirt.
    pub is_dirt: bool,
    /// Whether the thing reaches into the ground, and there is some below it.
    pub is_sunk: bool,
}

impl Ground {
    /// What a thing needs, by its actor values for this. Wires need nothing of their own.
    pub fn of_thing(is_wire: bool, only_dirt: f32, only_water: f32, allows_water: f32) -> Self {
        if is_wire {
            Self::Dry
        } else if only_dirt != 0.0 {
            Self::Dirt
        } else if only_water != 0.0 {
            Self::Water
        } else if allows_water != 0.0 {
            Self::Any
        } else {
            Self::Dry
        }
    }

    /// Says what is wrong with a place inside the settlement.
    pub fn check(self, spot: &Spot<'_>) -> Result<(), Problem> {
        let is_above = spot.water.is_none_or(|water| spot.height > water);
        let fits = match self {
            Self::Any => true,
            Self::Dirt => return if spot.is_dirt { Ok(()) } else { Err(Problem::NeedsDirt) },
            Self::Water => {
                let is_below = |water: &Option<f32>| water.is_some_and(|water| spot.height <= water);
                !is_above || spot.touching.iter().any(is_below)
            }
            Self::Dry => {
                let is_dry = match spot.water {
                    Some(_) => is_above,
                    None => spot.touching.iter().all(|water| water.is_some_and(|water| spot.height > water)),
                };
                is_dry || spot.is_sunk
            }
        };
        if fits { Ok(()) } else { Err(Problem::Water) }
    }
}

/// Things around which more room stays clear than what they take up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepsClear {
    /// A turret.
    Turret,
    /// Something with the keyword for it.
    Marked,
    /// A plant.
    Plant,
}

impl ClearLimits {
    /// The radius around something with a model of `model_radius` where nothing else may stand.
    pub fn radius(&self, kind: KeepsClear, model_radius: f32) -> f32 {
        model_radius.min(match kind {
            KeepsClear::Turret => self.turret,
            KeepsClear::Marked => self.marked,
            KeepsClear::Plant => self.plant,
        })
    }
}

/// A wire that is being laid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewWire {
    /// Whether both things are wired to each other already.
    pub is_double: bool,
    /// Whether it leads from one thing to another.
    pub has_ends: bool,
}

impl WireLimits {
    /// Whether a wire can go from one point to another.
    pub fn reaches(&self, from: Vec3, to: Vec3) -> bool {
        from.distance_squared(to) <= self.length * self.length
    }

    /// How much a wire sags if its ends are that far from each other: the distance squared.
    pub fn slack(&self, distance_squared: f32) -> f32 {
        let most = self.length * self.length;
        let part = if most == 0.0 { 1.0 } else { 1.0 - (most - distance_squared.min(most)) / most };
        (self.most_slack - self.least_slack) * part + self.least_slack
    }

    /// Says what is wrong with a wire. `half_size` is that of a box around it, and `new` is for the one being laid.
    pub fn check(&self, half_size: Vec3, goes_through_things: bool, new: Option<NewWire>) -> Result<(), Problem> {
        if goes_through_things {
            Err(Problem::GoesThroughThings)
        } else if new.is_some_and(|wire| wire.is_double) {
            Err(Problem::AlreadyWired)
        } else if half_size.length_squared() * 4.0 > self.length * self.length {
            Err(Problem::TooLong)
        } else if new.is_some_and(|wire| !wire.has_ends) {
            Err(Problem::NoSecondEnd)
        } else {
            Ok(())
        }
    }
}
