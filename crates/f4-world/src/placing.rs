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
        if !placed.power_links.is_empty() {
            self.power_links.insert(key, placed.power_links.clone());
        }
    }
}

/// Whether doors of this kind keep the locks that records give them.
fn can_be_locked(door: &Form<furnishing::Door>) -> bool {
    const OPENS_BY_ITSELF: u8 = 1 << 1;
    door.data.flags & OPENS_BY_ITSELF == 0
}
