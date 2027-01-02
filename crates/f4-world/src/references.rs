//! References: the objects and people that are in the world now.
//!
//! Three things name a reference, and each has its place:
//!
//! - **A [`ReferenceKey`]** is how the running game holds on to one. It is small, finding the reference costs next
//!   to nothing, and if the reference is gone, it finds nothing, even if another one took its place.
//! - **An [`ActorKey`]** does the same for somebody of whom it is known that they are an actor.
//! - **A [`FormId`]** is how plugins, saves and scripts name one. It stays the same when the cell is left and
//!   entered again, while the key does not.
//!
//! [`References`] is the only place where numbers and keys meet. A number becomes a key where something from a file
//! or a script comes in, and a key becomes a number where something is saved or given to a script. Nothing that is
//! saved has a key in it.

mod extra;

use std::collections::HashMap;

use f4_core::maths::{AngleOrder, Transform, rotation};
use f4_forms::{Any, FormId, Link, cell::Cell, placed::PlacedObject};
use f4_save::{ObjectChanges, ReferenceChanges};
use glam::Vec3;
use slotmap::{Key, SlotMap};

pub use extra::Lit;

use crate::{Extra, Scale};

slotmap::new_key_type! {
    /// Holds on to a reference for as long as it is there.
    pub struct ReferenceKey;

    /// Holds on to an actor for as long as they are there.
    ///
    /// What only actors have is kept under this key, in a [`slotmap::SecondaryMap`] of whoever needs it.
    pub struct ActorKey;
}

impl From<ActorKey> for ReferenceKey {
    fn from(actor: ActorKey) -> Self {
        actor.data().into()
    }
}

/// Something that is in the world.
///
/// Its record, a [`Placed`](f4_forms::placed::Placed), stays as it was read. What can become different stands here,
/// next to [`changes`](Self::changes), which says what of it has to be saved. What only some references have is in
/// [`References::extra`].
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    id: FormId,
    is_actor: bool,
    /// What is different than the record says.
    pub changes: ReferenceChanges,
    /// The flags of its record, such as [`DISABLED`](Self::DISABLED). Most of them never change.
    pub flags: u32,
    /// What it is one of.
    pub base: Option<Link<Any>>,
    /// The cell that it is in.
    pub cell: Option<Link<Cell>>,
    /// Where it is.
    pub position: Vec3,
    /// How it is turned around each axis, in radians.
    pub angle: Vec3,
    /// How large it is.
    pub scale: Scale,
    /// What happens when somebody uses it, as in [`Placed::actions`](f4_forms::placed::Placed::actions).
    pub actions: u8,
}

impl Reference {
    /// The flag of something that is not there for now.
    pub const DISABLED: u32 = 1 << 11;

    /// Where it is, how it is turned and how large it is, as what is drawn or collides takes it.
    pub fn place(&self) -> Transform {
        let rotation = rotation::from_angles(AngleOrder::Xyz, self.angle);
        Transform { rotation, translation: self.position, scale: self.scale.factor() }
    }

    /// An object that nothing is known about but its number.
    pub fn object(id: FormId) -> Self {
        Self {
            id,
            is_actor: false,
            changes: ReferenceChanges::empty(),
            flags: 0,
            base: None,
            cell: None,
            position: Vec3::ZERO,
            angle: Vec3::ZERO,
            scale: Scale::default(),
            actions: PlacedObject::USE_DEFAULT,
        }
    }

    /// An actor of whom nothing is known but their number.
    pub fn actor(id: FormId) -> Self {
        Self { is_actor: true, ..Self::object(id) }
    }

    /// Its number, in the plugin or, for what the game made, beginning with `FF`.
    pub fn id(&self) -> FormId {
        self.id
    }

    /// Whether it is not there for now.
    pub fn is_disabled(&self) -> bool {
        self.flags & Self::DISABLED != 0
    }

    /// Takes it away for now, or brings it back. What is [only there with it](References::update_enabled_with) does
    /// not follow by itself.
    pub fn set_disabled(&mut self, is_disabled: bool) {
        if self.is_disabled() != is_disabled {
            self.flags ^= Self::DISABLED;
            self.changes |= ReferenceChanges::FORM_FLAGS;
        }
    }

    /// Makes it larger or smaller.
    ///
    /// The original does not do this to markers, which only its base knows.
    pub fn set_scale(&mut self, scale: Scale) {
        if self.scale != scale {
            self.scale = scale;
            self.changes |= ReferenceChanges::SCALE;
        }
    }

    /// Notes that something has to be saved that only objects have.
    pub fn note_change(&mut self, changes: ObjectChanges) {
        self.changes |= ReferenceChanges::from_bits_retain(changes.bits());
    }
}

/// All references that are in the world now.
#[derive(Clone, Debug, Default)]
pub struct References {
    references: SlotMap<ReferenceKey, Reference>,
    keys: HashMap<FormId, ReferenceKey>,
    /// What only some of them have.
    pub extra: Extra,
}

/// There already is a reference with this number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("there already is a reference {0}")]
pub struct NumberTaken(pub FormId);

impl References {
    /// Puts a reference into the world.
    ///
    /// # Errors
    ///
    /// If one with its number is there.
    pub fn add(&mut self, reference: Reference) -> Result<ReferenceKey, NumberTaken> {
        let id = reference.id;
        if self.keys.contains_key(&id) {
            return Err(NumberTaken(id));
        }
        let key = self.references.insert(reference);
        self.keys.insert(id, key);
        Ok(key)
    }

    /// Takes a reference out of the world, and gives what it was. What [`extra`](Self::extra) had about it is gone.
    pub fn remove(&mut self, key: ReferenceKey) -> Option<Reference> {
        let reference = self.references.remove(key)?;
        self.keys.remove(&reference.id);
        self.extra.remove(key, reference.id);
        Some(reference)
    }

    /// The reference, if it is still there.
    pub fn get(&self, key: ReferenceKey) -> Option<&Reference> {
        self.references.get(key)
    }

    /// The reference to change, if it is still there.
    pub fn get_mut(&mut self, key: ReferenceKey) -> Option<&mut Reference> {
        self.references.get_mut(key)
    }

    /// All of them, in no order that means something.
    pub fn iter(&self) -> impl Iterator<Item = (ReferenceKey, &Reference)> {
        self.references.iter()
    }

    /// The reference with a number, if it is in the world now.
    pub fn key(&self, id: FormId) -> Option<ReferenceKey> {
        self.keys.get(&id).copied()
    }

    /// The actor that a reference is, if it is one and still there.
    pub fn actor(&self, key: ReferenceKey) -> Option<ActorKey> {
        self.get(key)?.is_actor.then(|| key.data().into())
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::{NumberTaken, Reference, ReferenceKey, References};

    const CHAIR: FormId = FormId(0x0001_0000);
    const PLAYER: FormId = FormId(0x14);

    #[test]
    fn a_key_of_what_is_gone_finds_nothing() {
        let mut references = References::default();
        let chair = references.add(Reference::object(CHAIR)).unwrap();
        assert_eq!(references.get(chair).map(Reference::id), Some(CHAIR));

        assert!(references.remove(chair).is_some());
        // Takes the place of the chair in memory.
        let player = references.add(Reference::actor(PLAYER)).unwrap();

        assert_ne!(chair, player);
        assert_eq!(references.get(chair), None);
        assert_eq!(references.actor(chair), None);
        assert_eq!(references.remove(chair), None);
        assert_eq!(references.key(CHAIR), None);
        assert_eq!(references.get(player).map(Reference::id), Some(PLAYER));
    }

    #[test]
    fn a_number_finds_the_new_key_after_coming_back() {
        let mut references = References::default();
        let before = references.add(Reference::object(CHAIR)).unwrap();
        let chair = references.remove(before).unwrap();
        let after = references.add(chair).unwrap();
        assert_ne!(before, after);
        assert_eq!(references.key(CHAIR), Some(after));
    }

    #[test]
    fn only_actors_have_a_key_as_one() {
        let mut references = References::default();
        let chair = references.add(Reference::object(CHAIR)).unwrap();
        let player = references.add(Reference::actor(PLAYER)).unwrap();
        assert_eq!(references.actor(chair), None);
        assert_eq!(references.actor(player).map(ReferenceKey::from), Some(player));
    }

    #[test]
    fn a_number_is_there_once() {
        let mut references = References::default();
        let chair = references.add(Reference::object(CHAIR)).unwrap();
        assert_eq!(references.add(Reference::actor(CHAIR)), Err(NumberTaken(CHAIR)));
        assert_eq!(references.key(CHAIR), Some(chair));
    }
}
