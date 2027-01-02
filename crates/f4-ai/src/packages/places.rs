//! Where a package takes place: near a thing, in a cell, in a box.
//!
//! A [`PackagePlace`] only says what is meant, such as "what I am linked to". A [`Finder`] knows who asks, and finds the
//! [`Area`] for it, or says whether somebody is there.

mod area;
mod bounds;
pub mod saves;
mod surroundings;
#[cfg(test)]
mod tests;

use f4_core::settings::settings;
use f4_forms::{
    Link,
    cell::Cell,
    package::{PackagePlace, PlaceChoice},
    quest::Quest,
};
use f4_world::ReferenceKey;

use self::area::is_within;
pub use self::{
    area::{Area, Around, Fixed, Trigger},
    surroundings::{Kind, Presence, Space, Spot, Surroundings},
};

settings! {
    /// How near somebody has to come to a place.
    pub struct Nearness {
        /// The smallest distance that counts as near, for most things.
        least: f32 = Game("fAIDistanceRadiusMinLocation", 100.0),
        /// A radius below this becomes the smallest distance.
        too_small: f32 = Game("fAIDistanceRadiusForceToMinLocation", 25.0),
        /// The smallest distance up or down.
        height: f32 = Game("fAIMinLocationHeight", 100.0),
        /// The smallest distance to markers.
        marker: f32 = Game("fAIMarkerDestinationRadius", 25.0),
        /// The smallest distance to furniture.
        furniture: f32 = Game("fAIFurnitureDestinationRadius", 25.0),
        /// How exactly somebody has to turn there, in degrees, for most things.
        angle: f32 = Game("fDefaultAngleTolerance", 5.0),
        /// The same for markers.
        marker_angle: f32 = Game("fHeadingMarkerAngleTolerance", 5.0),
        /// The same for furniture.
        furniture_angle: f32 = Game("fFurnitureMarkerAngleTolerance", 1.0),
    }
}

impl Nearness {
    /// The radius that is used for one that is asked for, and whether that was too small.
    fn reach(&self, radius: f32) -> (f32, bool) {
        let is_too_small = radius < self.too_small;
        (if is_too_small { self.least } else { radius }, is_too_small)
    }
}

/// Finds what the places and targets of a package mean for one person.
pub struct Finder<'a, W> {
    /// The person.
    pub person: ReferenceKey,
    /// The quest whose aliases are meant.
    pub quest: Option<Link<Quest>>,
    /// Gives the target of an input of the package, by the number of that.
    pub inputs: &'a dyn Fn(u8) -> Option<ReferenceKey>,
    /// Where all of it is.
    pub world: &'a W,
    /// How near is near.
    pub nearness: &'a Nearness,
}

/// How far around a place it reaches. Cells have no radius.
fn radius_of(place: &PackagePlace) -> u32 {
    match place.at {
        PlaceChoice::Cell(_) | PlaceChoice::StartCell | PlaceChoice::Nowhere => 0,
        _ => place.radius,
    }
}

impl<W: Surroundings> Finder<'_, W> {
    /// The area that a place stands for.
    ///
    /// An alias that stands for nothing means the person. Places of the older kinds have no area: objects of a kind, the
    /// first place, and why the package interrupts others.
    pub fn area(&self, place: &PackagePlace) -> Option<Area> {
        let radius = radius_of(place) as f32;
        let fixed = |spot: Spot, heading| {
            Area::Fixed(Fixed::new(spot.position, spot.space, heading, radius.max(self.nearness.least), self.nearness))
        };
        match place.at {
            PlaceChoice::Reference(_)
            | PlaceChoice::Linked(_)
            | PlaceChoice::Alias(_)
            | PlaceChoice::PlaceAlias(_)
            | PlaceChoice::Aliases(_) => self.area_of(self.middle(place)?, radius),
            PlaceChoice::Input(_) | PlaceChoice::Myself => self.area_around(self.middle(place)?, radius),
            PlaceChoice::Here => Some(fixed(self.world.package_start(self.person), None)),
            PlaceChoice::Start => self.origin().map(|(spot, _)| fixed(spot, Some(spot.heading))),
            PlaceChoice::Cell(cell) => {
                let cell = Link::new(cell?.id);
                self.world.space(cell).map(|_| self.area_of_cell(cell))
            }
            PlaceChoice::StartCell => self.origin().map(|(spot, space)| match space {
                Space::Room(cell) => self.area_of_cell(cell),
                Space::World(_) => fixed(spot, Some(spot.heading)),
            }),
            PlaceChoice::Object(_)
            | PlaceChoice::Kind(_)
            | PlaceChoice::First
            | PlaceChoice::Interrupt(_)
            | PlaceChoice::Nowhere => None,
        }
    }

    /// Whether a reference is at a place.
    ///
    /// This is not the same as [`Area::contains`]: a trigger counts as the position of its middle, and worlds that share
    /// their land count as one.
    pub fn is_at(&self, place: &PackagePlace, reference: ReferenceKey) -> bool {
        let radius = radius_of(place) as f32;
        let space = || self.world.presence(reference)?.space;
        match place.at {
            PlaceChoice::Reference(_)
            | PlaceChoice::Linked(_)
            | PlaceChoice::Alias(_)
            | PlaceChoice::PlaceAlias(_)
            | PlaceChoice::Aliases(_)
            | PlaceChoice::Input(_)
            | PlaceChoice::Myself => self.middle(place).is_some_and(|middle| self.is_near(reference, middle, radius)),
            PlaceChoice::Here => self.is_near_spot(reference, &self.world.package_start(self.person), radius),
            PlaceChoice::Start => self.origin().is_some_and(|(spot, _)| self.is_near_spot(reference, &spot, radius)),
            PlaceChoice::StartCell => self.origin().is_some_and(|(spot, start)| match start {
                Space::Room(_) => space() == Some(start),
                Space::World(_) => self.is_near_spot(reference, &spot, radius),
            }),
            PlaceChoice::Cell(cell) => cell.is_some_and(|cell| space() == Some(Space::Room(Link::new(cell.id)))),
            PlaceChoice::Object(_)
            | PlaceChoice::Kind(_)
            | PlaceChoice::First
            | PlaceChoice::Interrupt(_)
            | PlaceChoice::Nowhere => false,
        }
    }

    /// Whether the person is so near to a place, whatever radius that has.
    ///
    /// The game asks this for people who sell things.
    ///
    /// Here the distance counts in all directions. Where the package began only counts in rooms, and aliases and inputs
    /// never do. Both are so in the original.
    pub fn is_person_at(&self, place: &PackagePlace, radius: u32) -> bool {
        let Some(person) = self.world.presence(self.person) else { return false };
        let is_near = |spot: &Spot| {
            let reach = (radius as f32).max(self.nearness.least);
            person.space == spot.space && person.position.distance_squared(spot.position) <= reach * reach
        };
        match place.at {
            PlaceChoice::Reference(_) | PlaceChoice::Linked(_) => {
                // The original squares it as a whole number, which starts again from 0 if it gets too large.
                let reach_squared = radius.wrapping_mul(radius) as f32;
                let middle = self.middle(place).and_then(|middle| self.world.presence(middle));
                middle.is_some_and(|middle| {
                    !middle.is_absent
                        && self.share_land(middle.space, person.space)
                        && middle.position.distance_squared(person.position) <= reach_squared
                })
            }
            PlaceChoice::Here => {
                let start = self.world.package_start(self.person);
                matches!(start.space, Some(Space::Room(_))) && is_near(&start)
            }
            PlaceChoice::Start => self.origin().is_some_and(|(spot, _)| is_near(&spot)),
            PlaceChoice::StartCell => self.origin().is_some_and(|(spot, start)| match start {
                Space::Room(_) => person.space == Some(start),
                Space::World(_) => is_near(&spot),
            }),
            PlaceChoice::Cell(cell) => cell.is_some_and(|cell| person.cell == Some(Link::new(cell.id))),
            PlaceChoice::Myself => true,
            PlaceChoice::Object(_)
            | PlaceChoice::Kind(_)
            | PlaceChoice::First
            | PlaceChoice::Alias(_)
            | PlaceChoice::PlaceAlias(_)
            | PlaceChoice::Interrupt(_)
            | PlaceChoice::Input(_)
            | PlaceChoice::Aliases(_)
            | PlaceChoice::Nowhere => false,
        }
    }

    /// The reference that stands for a place in packages of the older kinds.
    ///
    /// For an object, or a kind of them, it is the one that was `chosen` for the person, or else the person. A link only
    /// counts without a keyword here, whatever the place says.
    pub fn reference_at(&self, place: &PackagePlace, chosen: Option<ReferenceKey>) -> Option<ReferenceKey> {
        match place.at {
            PlaceChoice::Reference(_) => self.middle(place).filter(|&it| self.world.presence(it).is_some()),
            PlaceChoice::Linked(_) => self.world.linked(self.person, None),
            PlaceChoice::Object(_) | PlaceChoice::Kind(_) => {
                chosen.filter(|&chosen| self.world.presence(chosen).is_some()).or(Some(self.person))
            }
            PlaceChoice::Here | PlaceChoice::Start | PlaceChoice::StartCell | PlaceChoice::Myself => Some(self.person),
            PlaceChoice::Cell(_)
            | PlaceChoice::First
            | PlaceChoice::Alias(_)
            | PlaceChoice::PlaceAlias(_)
            | PlaceChoice::Interrupt(_)
            | PlaceChoice::Input(_)
            | PlaceChoice::Aliases(_)
            | PlaceChoice::Nowhere => None,
        }
    }

    /// Whether a reference is in the trigger that is [at a place](Self::reference_at). There is no answer if what is
    /// there cannot be a trigger.
    pub fn is_in_trigger(
        &self,
        place: &PackagePlace,
        chosen: Option<ReferenceKey>,
        reference: ReferenceKey,
    ) -> Option<bool> {
        self.world.is_in_trigger(self.reference_at(place, chosen)?, reference)
    }

    /// The room that a place is, if it is a whole room.
    pub fn room(&self, place: &PackagePlace) -> Option<Link<Cell>> {
        let space = match place.at {
            PlaceChoice::Cell(cell) => self.world.space(Link::new(cell?.id))?,
            PlaceChoice::StartCell => self.origin()?.1,
            PlaceChoice::Reference(_)
            | PlaceChoice::Here
            | PlaceChoice::Start
            | PlaceChoice::Object(_)
            | PlaceChoice::Kind(_)
            | PlaceChoice::Linked(_)
            | PlaceChoice::First
            | PlaceChoice::Alias(_)
            | PlaceChoice::PlaceAlias(_)
            | PlaceChoice::Interrupt(_)
            | PlaceChoice::Input(_)
            | PlaceChoice::Myself
            | PlaceChoice::Aliases(_)
            | PlaceChoice::Nowhere => return None,
        };
        match space {
            Space::Room(cell) => Some(cell),
            Space::World(_) => None,
        }
    }

    /// The reference in the middle of a place, if it has one.
    fn middle(&self, place: &PackagePlace) -> Option<ReferenceKey> {
        let world = self.world;
        let by_alias = |find: &dyn Fn(Link<Quest>) -> Option<ReferenceKey>| {
            let found = self.quest.and_then(find).filter(|&found| world.presence(found).is_some());
            found.or(Some(self.person))
        };
        match place.at {
            PlaceChoice::Reference(reference) => world.reference(reference?.id),
            PlaceChoice::Linked(keyword) => world.linked(self.person, keyword.map(|keyword| Link::new(keyword.id))),
            PlaceChoice::Alias(alias) => by_alias(&|quest| world.alias(quest, alias)),
            PlaceChoice::PlaceAlias(alias) => by_alias(&|quest| world.alias_marker(quest, alias)),
            PlaceChoice::Aliases(alias) => {
                by_alias(&|quest| world.alias_member(quest, alias, place.place_in_collection))
            }
            PlaceChoice::Input(input) => (self.inputs)(input),
            PlaceChoice::Myself => Some(self.person),
            PlaceChoice::Cell(_)
            | PlaceChoice::Here
            | PlaceChoice::Start
            | PlaceChoice::StartCell
            | PlaceChoice::Object(_)
            | PlaceChoice::Kind(_)
            | PlaceChoice::First
            | PlaceChoice::Interrupt(_)
            | PlaceChoice::Nowhere => None,
        }
    }

    /// Where the editor put the person, and what that is in.
    fn origin(&self) -> Option<(Spot, Space)> {
        let spot = self.world.origin(self.person)?;
        Some((spot, spot.space?))
    }

    /// The area in a trigger, or around any other reference.
    pub(super) fn area_of(&self, reference: ReferenceKey, radius: f32) -> Option<Area> {
        if self.world.presence(reference)?.shape.is_some() {
            Some(Area::Trigger(Trigger::new(reference, self.world)))
        } else {
            self.area_around(reference, radius)
        }
    }

    /// The area around a reference, also if it is a trigger.
    pub(super) fn area_around(&self, reference: ReferenceKey, radius: f32) -> Option<Area> {
        let kind = self.world.presence(reference)?.kind;
        Some(Area::Around(Around::new(reference, kind, radius, self.nearness)))
    }

    fn area_of_cell(&self, cell: Link<Cell>) -> Area {
        Area::Cell { cell, entrance: self.world.entrance(cell) }
    }

    /// Whether a reference is near another one.
    ///
    /// What the first one is decides how near is near enough, and not what it has to come to, as in the original. So for
    /// people it makes no difference whether they come to a marker, to furniture or to anything else.
    pub(super) fn is_near(&self, reference: ReferenceKey, middle: ReferenceKey, radius: f32) -> bool {
        let (Some(other), Some(middle)) = (self.world.presence(reference), self.world.presence(middle)) else {
            return false;
        };
        let least = match other.kind {
            Kind::Marker | Kind::HeadingMarker => self.nearness.marker,
            Kind::Furniture => self.nearness.furniture,
            Kind::IdleMarker | Kind::Actor | Kind::Object => self.nearness.least,
        };
        self.share_land(other.space, middle.space)
            && is_within(other.position - middle.position, radius.max(least), radius.max(self.nearness.height))
    }

    /// Whether a reference is near a position.
    fn is_near_spot(&self, reference: ReferenceKey, spot: &Spot, radius: f32) -> bool {
        self.world.presence(reference).is_some_and(|other| {
            spot.space.is_some()
                && other.space == spot.space
                && is_within(other.position - spot.position, radius, radius.max(self.nearness.height))
        })
    }

    /// Whether two things are in the same space, or in worlds with the same land.
    fn share_land(&self, one: Option<Space>, other: Option<Space>) -> bool {
        match (one, other) {
            (Some(Space::World(one)), Some(Space::World(other))) => {
                one == other || self.world.land(one) == self.world.land(other)
            }
            _ => one == other,
        }
    }
}
