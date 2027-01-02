//! Puts what records place in cells into the world.

use std::f32::consts::TAU;

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType, Forms, Link,
    cell::Cell,
    furnishing,
    placed::{LinkedObject, Placed, PlacedPerson},
};

use crate::{
    Reference, ReferenceKey, References, Scale,
    actor::Actor,
    door::{Door, finite},
    extra::{Extra, MapMarker, Role},
    item::Item,
    lock::Lock,
    ownership::Ownership,
    references::NumberTaken,
};

impl References {
    /// Puts something into the world as its record says, and gives it what the game gives all of them.
    ///
    /// Only what can change is taken over. The rest stays in the record, such as the shape of a trigger. If what it is
    /// only there with is in the world, it is there or not as that says, and so is what is only there with it.
    ///
    /// # Errors
    ///
    /// If one with its number is there.
    pub fn place<const TAG: u32>(
        &mut self,
        record: &Form<Placed<TAG>>,
        cell: Option<Link<Cell>>,
        forms: &Forms,
    ) -> Result<ReferenceKey, NumberTaken> {
        let placed = &record.data;
        let id = record.id;
        let is_actor = Tag(TAG.to_le_bytes()) == PlacedPerson::TAG;
        let mut angle = finite(placed.angle);
        angle.z = angle.z.rem_euclid(TAU);
        let mut reference = if is_actor { Reference::actor(id) } else { Reference::object(id) };
        reference.flags = record.flags;
        reference.base = placed.base;
        reference.cell = cell;
        reference.position = finite(placed.position);
        reference.angle = angle;
        reference.scale = Scale::from_hundredths(placed.scale);
        reference.actions = placed.actions;
        let key = self.add(reference)?;

        self.extra.take_over(key, placed, forms);
        if let Some(actor) = self.actor(key)
            && placed.level_choice.is_some()
        {
            self.extra.actors.insert(actor, Actor { level_choice: placed.level_choice, ..Actor::default() });
        }
        let linked: Vec<LinkedObject> = placed.linked.iter().copied().filter(|link| link.object.is_some()).collect();
        self.extra.links.add_all(key, id, &linked);
        self.follow_enable_parent(key, placed.enable_parent.map(Into::into));
        Ok(key)
    }
}

impl Extra {
    /// Takes over what only some references have and nothing else has to know of.
    fn take_over<const TAG: u32>(&mut self, key: ReferenceKey, placed: &Placed<TAG>, forms: &Forms) {
        let ownership = Ownership::from_record(placed.owner.as_ref(), placed.owner_rank);
        if ownership != Ownership::default() {
            self.ownerships.insert(key, ownership);
        }
        let door = placed.base.and_then(|base| forms.doors.get(base.id));
        if let Some(lock) = placed.lock.filter(|_| door.is_none_or(can_be_locked)) {
            self.locks.insert(key, Lock::from(lock));
        }
        if let Some(teleport) = &placed.teleport {
            self.doors.insert(key, Door::from(&**teleport));
        }
        let mut item = Item::default();
        item.rounds = placed.ammo;
        // Records can have more than 32,767, which the original counts as less than none.
        item.set_count(placed.count.unwrap_or(1) as i16);
        item.set_health(placed.health.unwrap_or(1.0));
        if item != Item::default() {
            self.items.insert(key, item);
        }
        let role = Role {
            location: placed.location,
            encounter_zone: placed.encounter_zone,
            kinds: placed.location_types.clone(),
        };
        if role != Role::default() {
            self.roles.insert(key, role);
        }
        if let Some(marker) = &placed.marker {
            self.map_markers.insert(key, MapMarker::from_record(marker.flags));
        }
        if let Some(object) = placed.attached_to {
            self.attached_to.insert(key, object);
        }
        if let Some(radius) = placed.radius {
            self.radii.insert(key, radius);
        }
        if let Some(station) = &placed.radio {
            self.stations.insert(key, **station);
        }
        if let Some(container) = placed.spawn_container {
            self.spawn_containers.insert(key, container);
        }
        if let Some(parent) = placed.acoustic_parent {
            self.acoustic_parents.insert(key, parent);
        }
        if !placed.power_links.is_empty() {
            self.power_links.insert(key, placed.power_links.clone());
        }
    }
}

/// Whether doors of this kind keep the locks that records give them.
pub(crate) fn can_be_locked(door: &Form<furnishing::Door>) -> bool {
    const OPENS_BY_ITSELF: u8 = 1 << 1;
    door.data.flags & OPENS_BY_ITSELF == 0
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        Any, Form, FormId, Forms, Link,
        cell::Ownership,
        placed::{EnableParent, LinkedObject, Lock, PlacedObject, PlacedPerson, Teleport},
    };
    use f4_save::ReferenceChanges;

    use crate::{
        Reference, ReferenceKey, References,
        ownership::{Around, Who},
    };

    fn link(id: u32) -> Link<Any> {
        Link::new(FormId(id))
    }

    fn record(id: u32) -> Form<PlacedObject> {
        Form { id: FormId(id), ..Form::default() }
    }

    fn place(references: &mut References, record: &Form<PlacedObject>) -> ReferenceKey {
        references.place(record, None, &Forms::default()).unwrap()
    }

    /// Two doors that lead to each other.
    fn doors(references: &mut References, change: impl FnOnce(&mut PlacedObject)) -> [ReferenceKey; 2] {
        let [mut here, mut there] = [record(1), record(2)];
        here.data.teleport = Some(Box::new(Teleport { door: Some(link(2)), ..Teleport::default() }));
        there.data.teleport = Some(Box::new(Teleport { door: Some(link(1)), ..Teleport::default() }));
        change(&mut there.data);
        [here, there].map(|record| place(references, &record))
    }

    #[test]
    fn two_doors_have_one_lock() {
        let mut references = References::default();
        let lock = Lock { level: 50, key: None, flags: 1 };
        let [here, there] = doors(&mut references, |there| there.lock = Some(lock));
        assert_eq!(references.lock(here).map(|lock| (lock.level, lock.is_locked())), Some((50, true)));
        assert_eq!(references.set_locked(here, false), Some(there));
        assert_eq!(references.lock(there).map(|lock| lock.is_locked()), Some(false));

        references.remove(there);
        assert_eq!(references.lock(here), None);
        assert_eq!(references.set_locked(here, true), None);
    }

    #[test]
    fn two_doors_have_one_owner() {
        const FACTION: u32 = 7;
        let mut references = References::default();
        let owner = Ownership { owner: Some(link(FACTION)), reference: 0, is_no_crime: false };
        let [here, there] = doors(&mut references, |there| there.owner = Some(owner));
        let owner = |references: &References, key| references.owner(key, Around::default(), &Forms::default());
        assert_eq!(owner(&references, here), Some(Who::Base(link(FACTION))));

        references.set_owner(here, Some(Who::Actor(FormId(9))));
        assert_eq!([here, there].map(|key| owner(&references, key)), [Some(Who::Actor(FormId(9))); 2]);
        assert_eq!(references.extra.ownerships[there].owner, None);
    }

    #[test]
    fn links_are_known_at_both_ends() {
        let mut references = References::default();
        let mut chair = record(1);
        chair.data.linked = vec![LinkedObject { keyword: None, object: Some(link(2)) }];
        let chair = place(&mut references, &chair);
        // The other end need not be in the world.
        let children = |references: &References, id| references.extra.links.children(FormId(id)).len();
        assert_eq!((references.linked(chair, None), children(&references, 2)), (Some(link(2)), 1));

        references.set_linked(chair, None, Some(link(3)));
        assert_eq!([2, 3].map(|id| children(&references, id)), [0, 1]);
        assert!(references.get(chair).unwrap().changes.contains(ReferenceChanges::LINKS));
        references.remove(chair);
        assert_eq!(children(&references, 3), 0);
    }

    fn only_with(id: u32, parent: u32, flags: u8) -> Form<PlacedObject> {
        let mut record = record(id);
        record.data.enable_parent = Some(EnableParent { object: link(parent), flags });
        record
    }

    #[test]
    fn references_follow_one_that_comes_later() {
        const OPPOSITE: u8 = 1;
        let mut references = References::default();
        let [lamp, moth] =
            [only_with(1, 3, OPPOSITE), only_with(2, 1, 0)].map(|record| place(&mut references, &record));
        let switch = place(&mut references, &record(3));
        let are_disabled = |references: &References| {
            [switch, lamp, moth].map(|key| references.get(key).is_some_and(Reference::is_disabled))
        };
        assert_eq!(are_disabled(&references), [false, true, true]);

        references.get_mut(switch).unwrap().set_disabled(true);
        assert_eq!(references.update_enabled_with(switch), [lamp, moth]);
        assert_eq!(are_disabled(&references), [true, false, false]);
    }

    #[test]
    fn a_circle_ends_at_the_lowest_number() {
        for order in [[1, 2, 3], [3, 1, 2], [2, 3, 1]] {
            let mut references = References::default();
            for id in order {
                place(&mut references, &only_with(id, id % 3 + 1, 0));
            }
            let parent = |id| references.extra.enabling.parent(references.key(FormId(id)).unwrap());
            assert_eq!([1, 2, 3].map(|id| parent(id).map(|parent| parent.parent.id.0)), [None, Some(3), Some(1)]);
        }
        let mut references = References::default();
        let alone = place(&mut references, &only_with(1, 1, 1));
        assert!(!references.get(alone).unwrap().is_disabled());
    }

    #[test]
    fn angles_and_places_are_put_right() {
        let mut references = References::default();
        let mut chair = record(1);
        chair.data.angle.z = -1.0;
        chair.data.position.x = f32::INFINITY;
        chair.data.position.y = 5.0;
        let chair = place(&mut references, &chair);
        let chair = references.get(chair).unwrap();
        assert_eq!((chair.angle.z, chair.position), (std::f32::consts::TAU - 1.0, glam::Vec3::ZERO));
    }

    #[test]
    fn nothing_is_left_of_what_goes() {
        let mut references = References::default();
        let mut person = Form::<PlacedPerson> { id: FormId(1), ..Form::default() };
        person.data.level_choice = Some(2);
        person.data.count = Some(40_000);
        let key = references.place(&person, None, &Forms::default()).unwrap();
        let actor = references.actor(key).unwrap();
        // 40,000 as 16 bits with a sign.
        assert_eq!(references.count(key), -25_536);
        assert_eq!(references.extra.actors[actor].level_choice, Some(2));

        references.remove(key);
        assert!(references.extra.actors.is_empty() && references.extra.items.is_empty());
    }
}
