//! One reference of a save.

use f4_formats::plugin::Record;
use f4_forms::{FormId, Forms};
use f4_save::{
    ChangedActor, ChangedForm, ChangedObject, ChangedReference, Extra, LongList, ReferenceChanges, SavedPlugins,
    actor::{Attention, OnlyActor},
    cell::SkyCell,
    extra::LeveledActor,
    inventory,
    reference::{
        ACTOR_EXTRA, Block, ChangedPlace, CreatedFlags, CreatedReference, FarPlace, FormFlags, OBJECT_EXTRA,
        Place as SavedPlace, Position, Unread,
    },
};
use glam::Vec3;

use super::{
    order::Order,
    player::{location_of, place_at},
};
use crate::{
    Reference, ReferenceKey, References, Scale,
    cells::{CellRecords, Place, reset::is_created},
};

/// The flags of a record that a save changes, if it has any: among others whether something is deleted or disabled. What
/// most of them mean is not known.
const CHANGING_FLAGS: u32 = Record::DELETED | Reference::DISABLED | ONLY_COMES | 0x0091_2040;

/// The one of them that only comes and never goes. What it means is not known.
const ONLY_COMES: u32 = 1 << 22;

/// Where a save has its references: those that are somewhere else than their records say, or that the game made.
const ELSEWHERE: ReferenceChanges = ReferenceChanges::CELL.union(ReferenceChanges::PROMOTED);

/// What a save says about a reference and the world does not know.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Rest {
    form_flags: Option<FormFlags>,
    order: Order,
    /// What it carries. Whoever has the inventories takes it from here.
    pub inventory: Option<LongList<inventory::Item>>,
    animation: Option<Block>,
    physics: Option<Block>,
    unread: Option<Unread>,
    /// The cell for what is in the sky of its world, if it is there.
    sky: Option<SkyCell>,
    /// The world or room of its record, and the square there.
    home: Option<(FormId, [i16; 2])>,
    /// What the game made it as.
    created: Option<(CreatedFlags, FormId)>,
    actor: Option<RestOfActor>,
}

/// What a save says about somebody and the world does not know.
#[derive(Clone, Debug, PartialEq)]
struct RestOfActor {
    attention: Option<Attention>,
    flags: u32,
    only: Option<OnlyActor>,
}

impl Rest {
    /// What the save says about how somebody is, if it is somebody.
    pub fn person(&self) -> Option<&OnlyActor> {
        self.actor.as_ref()?.only.as_ref()
    }

    /// The same to change.
    pub fn person_mut(&mut self) -> Option<&mut OnlyActor> {
        self.actor.as_mut()?.only.as_mut()
    }

    /// Who was chosen for somebody from leveled lists.
    pub fn leveled(&self) -> Option<&LeveledActor> {
        self.order.kept().find_map(|extra| match extra {
            Extra::LeveledActor(leveled) => Some(&**leveled),
            _ => None,
        })
    }
}

/// The parts that a changed object and a changed actor share.
pub(super) fn parts(contents: &ChangedForm) -> Option<(&ChangedPlace, &ChangedReference)> {
    match contents {
        ChangedForm::Object(object) => Some((&object.place, &object.reference)),
        ChangedForm::Actor(actor) => Some((&actor.place, &actor.reference)),
        _ => None,
    }
}

/// Where a save has a reference now, with the flags of one that the game made.
fn position(place: &SavedPlace) -> (&Position, CreatedFlags) {
    match place {
        SavedPlace::Near(position) => (position, CreatedFlags::empty()),
        SavedPlace::Far(place) => (&place.now, CreatedFlags::empty()),
        SavedPlace::Created(reference) => (&reference.position, reference.flags),
    }
}

/// The cell that a save has a reference in, if it says one. Nothing if that is gone.
pub(super) fn cell_now(contents: &ChangedForm, sky: &[SkyCell], forms: &Forms) -> Option<Place> {
    let (place, _) = position(parts(contents)?.0.place.as_ref()?);
    let location = sky_at(place.location, sky).map_or(place.location, |sky| sky.world);
    place_at(location, place.position.into(), forms)
}

/// The cell of a sky with this number.
fn sky_at(location: FormId, sky: &[SkyCell]) -> Option<&SkyCell> {
    sky.iter().find(|sky| sky.cell == location)
}

/// Whether the original does not believe where a save has something: it says that this is in the cell of its record, and
/// it is not. That does not go for what is always there.
pub(super) fn is_astray(
    contents: &ChangedForm,
    reference: &Reference,
    here: Option<Place>,
    now: Option<Place>,
) -> bool {
    let is_near = parts(contents).is_some_and(|(place, _)| matches!(place.place, Some(SavedPlace::Near(_))));
    is_near && now != here && reference.flags & CellRecords::IS_ALWAYS_THERE == 0
}

/// The cell that has the record of a reference which is somewhere else now, or has to be there always.
pub(super) fn home(contents: &ChangedForm, forms: &Forms) -> Option<Place> {
    let Some(SavedPlace::Far(FarPlace { original, original_cell, .. })) = &parts(contents)?.0.place else {
        return None;
    };
    match place_at(*original, Vec3::ZERO, forms)? {
        Place::Square(world, _) => Some(Place::Square(world, *original_cell)),
        room @ Place::Room(_) => Some(room),
    }
}

/// What the game made, with its base and what it says itself about where it is.
pub(super) fn created(id: FormId, contents: &ChangedForm) -> Option<Reference> {
    let SavedPlace::Created(created) = parts(contents)?.0.place.as_ref()? else { return None };
    let mut reference = match contents {
        ChangedForm::Actor(_) => Reference::actor(id),
        _ => Reference::object(id),
    };
    reference.base = created.base.link();
    Some(reference)
}

impl References {
    /// Changes a reference in the world to how a save has it, and gives what the world does not know. The cell that it
    /// is in stays. One that [is astray](is_astray) keeps its place.
    pub(super) fn change(
        &mut self,
        key: ReferenceKey,
        changes: ReferenceChanges,
        contents: ChangedForm,
        is_astray: bool,
        (sky, plugins): (&[SkyCell], &SavedPlugins),
    ) -> Rest {
        let (place, saved, actor) = match contents {
            ChangedForm::Object(object) => (object.place, object.reference, None),
            ChangedForm::Actor(actor) => {
                let ChangedActor { place, attention, flags, reference, actor: only } = *actor;
                (place, reference, Some(RestOfActor { attention, flags, only }))
            }
            _ => return Rest::default(),
        };
        let ChangedReference { form_flags, base, scale, extra, inventory, animation, unread } = saved;
        let order = extra.map(|extra| self.take_over(key, &extra, changes, plugins)).unwrap_or_default();
        let (mut home, mut created) = (None, None);
        let sky = place.place.as_ref().and_then(|place| sky_at(position(place).0.location, sky)).cloned();
        if let Some(reference) = self.get_mut(key) {
            reference.changes = changes;
            if let Some(flags) = &form_flags {
                reference.flags = reference.flags & (!CHANGING_FLAGS | ONLY_COMES) | flags.record & CHANGING_FLAGS;
            }
            if let Some(place) = &place.place {
                let (position, flags) = position(place);
                let (at, angle) = (Vec3::from(position.position), Vec3::from(position.angles));
                if !is_astray && at.is_finite() {
                    (reference.position, reference.angle) = (at, angle);
                }
                if changes.contains(ReferenceChanges::PROMOTED) || flags.contains(CreatedFlags::PERSISTENT) {
                    reference.flags |= CellRecords::IS_ALWAYS_THERE;
                }
            }
            match place.place {
                Some(SavedPlace::Far(place)) => home = Some((place.original, place.original_cell)),
                Some(SavedPlace::Created(reference)) => created = Some((reference.flags, reference.base)),
                Some(SavedPlace::Near(_)) | None => {}
            }
            if let Some(base) = base {
                reference.base = base.link();
            }
            if let Some(scale) = scale {
                reference.scale = Scale::from_factor(scale);
            }
        }
        Rest { form_flags, order, inventory, animation, physics: place.physics, unread, sky, home, created, actor }
    }

    /// What a save has about a reference that is in this cell, with the bits that say so. `home` is the cell that has
    /// its record, and `inventory` what it carries, if somebody knows.
    ///
    /// Gives nothing for somebody of whom no save has said anything yet: how they are and what they think is not in the
    /// world.
    pub(super) fn saved(
        &self,
        key: ReferenceKey,
        (now, home): (Option<Place>, Option<(FormId, [i16; 2])>),
        rest: &Rest,
        inventory: Option<LongList<inventory::Item>>,
    ) -> Option<(ReferenceChanges, ChangedForm)> {
        let reference = self.get(key)?;
        let id = reference.id();
        if self.actor(key).is_some() && rest.actor.is_none() {
            return None;
        }
        let inventory = inventory.or_else(|| rest.inventory.clone());
        let has_inventory = inventory.is_some() || rest.unread.is_some();
        let changes = writable(reference.changes, rest, has_inventory);
        let has = |change| changes.contains(change);

        let now = now.map(|now| Position {
            // Here, a square has what is above it. Something stays in the sky for as long as it is in that world.
            location: match &rest.sky {
                Some(sky) if sky.world == location_of(now) => sky.cell,
                _ => location_of(now),
            },
            position: reference.position.into(),
            angles: reference.angle.into(),
        });
        let place = if is_created(id) {
            let as_it_is = || {
                let stays = reference.flags & CellRecords::IS_ALWAYS_THERE != 0;
                let flags = if stays { CreatedFlags::PERSISTENT } else { CreatedFlags::empty() };
                (CreatedFlags::CREATED | flags, reference.base.map_or(FormId(0), |base| base.id))
            };
            let (flags, base) = rest.created.unwrap_or_else(as_it_is);
            SavedPlace::Created(CreatedReference { position: now?, flags, base }).into()
        } else if changes.intersects(ELSEWHERE) {
            let (original, original_cell) = rest.home.or(home)?;
            SavedPlace::Far(FarPlace { now: now?, original, original_cell }).into()
        } else if changes.intersects(ReferenceChanges::MOVED | ReferenceChanges::MOVED_BY_PHYSICS) {
            SavedPlace::Near(now?).into()
        } else {
            None
        };
        let physics = rest.physics.clone().filter(|_| has(ReferenceChanges::MOVED_BY_PHYSICS));
        let place = ChangedPlace { place, physics };

        let extra = || {
            let now = self.extra_data(key).into_iter().filter(|extra| super::extra::is_saved_for(extra, id, changes));
            rest.order.arrange(now.collect())
        };
        let is_unread =
            |bits: ReferenceChanges| rest.unread.as_ref().is_some_and(|unread| unread.changes.intersects(bits));
        let with_extra = if self.actor(key).is_some() { ACTOR_EXTRA } else { OBJECT_EXTRA };
        let form_flags = has(ReferenceChanges::FORM_FLAGS).then(|| {
            let old = rest.form_flags.clone().unwrap_or(FormFlags { record: reference.flags, game: 0 });
            let record = old.record & !CHANGING_FLAGS | reference.flags & CHANGING_FLAGS;
            FormFlags { record, game: old.game }
        });
        let changed = ChangedReference {
            form_flags,
            base: has(ReferenceChanges::BASE).then(|| reference.base.map_or(FormId(0), |base| base.id)),
            scale: has(ReferenceChanges::SCALE).then(|| reference.scale.factor()),
            extra: (changes.intersects(with_extra) && !is_unread(with_extra)).then(extra),
            inventory: inventory.filter(|_| changes.intersects(INVENTORY) && !is_unread(INVENTORY)),
            animation: rest.animation.clone().filter(|_| has(ReferenceChanges::ANIMATION)),
            unread: rest.unread.clone(),
        };
        let contents = match &rest.actor {
            None => ChangedForm::Object(Box::new(ChangedObject { place, reference: changed })),
            Some(RestOfActor { attention, flags, only }) => ChangedForm::Actor(Box::new(ChangedActor {
                place,
                attention: *attention,
                flags: *flags,
                reference: changed,
                actor: only.clone(),
            })),
        };
        Some((changes, contents))
    }
}

/// The bits that say that there is an inventory.
const INVENTORY: ReferenceChanges = ReferenceChanges::INVENTORY.union(ReferenceChanges::LEVELED_INVENTORY);

/// The changes without those of which nobody knows what they are: each bit needs its part in the save.
fn writable(mut changes: ReferenceChanges, rest: &Rest, has_inventory: bool) -> ReferenceChanges {
    if !has_inventory {
        changes -= INVENTORY;
    }
    if rest.animation.is_none() && rest.unread.is_none() {
        changes -= ReferenceChanges::ANIMATION;
    }
    if rest.physics.is_none() && changes.contains(ReferenceChanges::MOVED_BY_PHYSICS) {
        // Where it is can be saved, but not yet how it moves.
        changes -= ReferenceChanges::MOVED_BY_PHYSICS;
        changes |= ReferenceChanges::MOVED;
    }
    changes
}
