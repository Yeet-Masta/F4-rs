//! Objects that somebody found for a package, such as something to eat.

use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{Any, Link};
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use crate::packages::places::{
    Area, Finder, Kind, Nearness, Surroundings,
    saves::{load_count, load_link, save_count, save_link},
};

/// An object that somebody found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// The object, or who or what has it.
    pub reference: ReferenceKey,
    /// What it is, if it is inside of the reference.
    pub item: Option<Link<Any>>,
    /// How many there are.
    pub count: i32,
    /// What somebody has to do to get it.
    pub access: Access,
    /// How far away it was.
    pub distance: f32,
    /// How near somebody has to come. If this is 0, it depends on what it is.
    pub radius: f32,
}

/// What somebody has to do to get something. What comes first here is taken first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Access {
    /// Nothing, as they have it.
    Own = 0,
    /// Pick it up or use it.
    Free = 1,
    /// Take it out of a container or from somebody dead.
    FreeInside = 2,
    /// Steal it.
    Theft = 3,
    /// Steal it out of a container or from somebody's pocket.
    TheftInside = 4,
    /// Steal what somebody wears.
    TheftWorn = 5,
    /// Nobody has looked yet.
    Unknown = u32::MAX,
}

impl Access {
    pub(crate) fn from_number(number: u32) -> Self {
        [Self::Own, Self::Free, Self::FreeInside, Self::Theft, Self::TheftInside, Self::TheftWorn]
            .into_iter()
            .find(|&access| access as u32 == number)
            .unwrap_or(Self::Unknown)
    }
}

impl Found {
    /// What it is: the item inside of the reference, or else what the reference is one of.
    pub fn object(&self, world: &impl Surroundings) -> Option<Link<Any>> {
        self.item.or_else(|| world.presence(self.reference)?.base)
    }

    /// Whether another reference would do as well, as it is one of the same.
    pub fn is_like(&self, reference: ReferenceKey, world: &impl Surroundings) -> bool {
        world.presence(reference).is_some_and(|other| other.base == self.object(world))
    }
}

/// The objects that somebody found for a package, the best one first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoundObjects {
    objects: Vec<Found>,
    /// How near somebody has to come to them. If this is 0, it depends on what they are.
    radius: f32,
}

impl FoundObjects {
    /// An empty list for objects to which somebody has to come so near.
    pub fn new(radius: f32) -> Self {
        Self { objects: Vec::new(), radius }
    }

    /// The objects, in the order in which they are taken.
    pub fn objects(&self) -> &[Found] {
        &self.objects
    }

    /// How near somebody has to come to them. If this is 0, it depends on what they are.
    pub fn radius(&self) -> f32 {
        self.radius
    }

    /// Adds an object behind those that are easier to get or nearer. Its radius becomes that of the list.
    ///
    /// Among those that are just as good, its place depends on how many there are, as in the original.
    pub fn add(&mut self, object: Found, nearness: &Nearness) {
        let radius = if self.radius == 0.0 { nearness.least } else { self.radius };
        let (mut start, mut end) = (0, self.objects.len());
        while start < end {
            // The original counts the last place and not the one behind it.
            let middle = start + (end - 1 - start) / 2;
            let other = &self.objects[middle];
            if (object.access, object.distance) > (other.access, other.distance) {
                start = middle + 1;
            } else if (object.access, object.distance) < (other.access, other.distance) {
                end = middle;
            } else {
                start = middle;
                break;
            }
        }
        self.objects.insert(start, Found { radius, ..object });
    }

    /// Mixes the objects, but for those at the beginning that the person has already.
    ///
    /// The distances do not move with them, as in the original.
    pub fn shuffle(&mut self, random: &mut Random) {
        let first = self.objects.iter().take_while(|object| object.access == Access::Own).count();
        for last in (first + 1..self.objects.len()).rev() {
            let other = random.integer_between(first as i32, last as i32) as usize;
            let (one, two) = (self.objects[last], self.objects[other]);
            self.objects[last] = Found { distance: one.distance, ..two };
            self.objects[other] = Found { distance: two.distance, ..one };
        }
    }

    /// Goes on with the next object.
    pub fn drop_first(&mut self) {
        if !self.objects.is_empty() {
            self.objects.remove(0);
        }
    }

    /// Forgets all objects.
    pub fn clear(&mut self) {
        self.objects.clear();
    }

    /// Whether one of them is this reference, or is inside of it.
    pub fn contains(&self, reference: ReferenceKey) -> bool {
        self.objects.iter().any(|object| object.reference == reference)
    }

    /// Whether at least one of them is still there.
    pub fn is_valid(&self, world: &impl Surroundings) -> bool {
        self.objects.iter().any(|object| world.id(object.reference).is_some())
    }

    /// Writes the objects. The radius is that of the package.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        save_count(self.objects.len(), writer);
        for object in &self.objects {
            writer.form(world.id(object.reference).unwrap_or_default());
            save_link(object.item, writer);
            writer.bytes(object.count.to_le_bytes());
            writer.bytes((object.access as u32).to_le_bytes());
            writer.bytes(object.distance.to_le_bytes());
            writer.bytes(object.radius.to_le_bytes());
        }
    }

    /// Reads the objects instead of those that are there.
    ///
    /// # Errors
    ///
    /// If the data ends too early or names a form that the save does not know.
    pub fn load(&mut self, world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<()> {
        self.objects.clear();
        for _ in 0..load_count(reader)? {
            self.objects.push(Found {
                // The key that no reference has stands for one that is gone.
                reference: world.reference(reader.form()?).unwrap_or_default(),
                item: load_link(reader)?,
                count: reader.read()?,
                access: Access::from_number(reader.read()?),
                distance: reader.read()?,
                radius: reader.read()?,
            });
        }
        Ok(())
    }
}

impl<W: Surroundings> Finder<'_, W> {
    /// The area where a package goes for the objects that were found: at the first one. If that is gone, it is around
    /// the person.
    pub fn area_of_found(&self, found: &FoundObjects) -> Option<Area> {
        let first = found.objects.first()?.reference;
        self.area_of(first, self.reach(first, found.radius)).or_else(|| self.area_around_person(first, found.radius))
    }

    /// The area around one object that was found, or around the person if it is gone.
    pub fn area_of_object(&self, object: &Found) -> Option<Area> {
        let reference = object.reference;
        self.area_around(reference, self.reach(reference, object.radius))
            .or_else(|| self.area_around_person(reference, object.radius))
    }

    /// Whether a reference is at an object that was found, or at the person if it is gone.
    pub fn is_at_object(&self, object: &Found, reference: ReferenceKey) -> bool {
        let middle = if self.world.presence(object.reference).is_some() { object.reference } else { self.person };
        self.is_near(reference, middle, self.reach(middle, object.radius))
    }

    /// Whether a reference is at the first object that was found.
    pub fn is_at_found(&self, found: &FoundObjects, reference: ReferenceKey) -> bool {
        found.objects.first().is_some_and(|object| self.is_at_object(object, reference))
    }

    fn area_around_person(&self, gone: ReferenceKey, radius: f32) -> Option<Area> {
        self.area_around(self.person, self.reach(gone, radius))
    }

    /// A radius, or if there is none, the smallest one. Around somebody, their own size is added to that.
    fn reach(&self, reference: ReferenceKey, radius: f32) -> f32 {
        if radius > 0.0 {
            return radius;
        }
        let person = self.world.presence(reference).filter(|presence| presence.kind == Kind::Actor);
        self.nearness.least + person.map_or(0.0, |presence| presence.radius)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_world::ReferenceKey;

    use super::{Access, Found, FoundObjects};
    use crate::packages::places::Nearness;

    fn found(access: Access, distance: f32) -> Found {
        Found { reference: ReferenceKey::default(), item: None, count: 1, access, distance, radius: 0.0 }
    }

    #[test]
    fn what_is_easy_to_get_comes_first() {
        let mut list = FoundObjects::default();
        for object in [(Access::Theft, 1.0), (Access::Free, 300.0), (Access::Own, 0.0), (Access::Free, 20.0)] {
            list.add(found(object.0, object.1), &Nearness::default());
        }
        let order: Vec<_> = list.objects().iter().map(|object| (object.access, object.distance)).collect();
        assert_eq!(order, [(Access::Own, 0.0), (Access::Free, 20.0), (Access::Free, 300.0), (Access::Theft, 1.0)]);
        assert!(list.objects().iter().all(|object| object.radius == 100.0));

        for seed in 1..20 {
            let mut mixed = list.clone();
            mixed.shuffle(&mut Random::new(seed));
            // What they have already stays first, and the distances stay where they are.
            assert_eq!(mixed.objects()[0].access, Access::Own);
            let distances: Vec<_> = mixed.objects().iter().map(|object| object.distance).collect();
            assert_eq!(distances, [0.0, 20.0, 300.0, 1.0]);
        }
    }
}
