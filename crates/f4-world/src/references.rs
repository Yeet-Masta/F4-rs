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

use std::collections::HashMap;

use f4_forms::FormId;
use f4_save::ReferenceChanges;
use slotmap::{Key, SlotMap};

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
/// Its record, a [`Placed`](f4_forms::placed::Placed), stays as it was read. What is different now stands here, next
/// to [`changes`](Self::changes), which says what of it has to be saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    id: FormId,
    is_actor: bool,
    /// What is different than the record says.
    pub changes: ReferenceChanges,
}

impl Reference {
    /// An object as its record says.
    pub fn object(id: FormId) -> Self {
        Self { id, is_actor: false, changes: ReferenceChanges::empty() }
    }

    /// An actor as their record says.
    pub fn actor(id: FormId) -> Self {
        Self { is_actor: true, ..Self::object(id) }
    }

    /// Its number, in the plugin or, for what the game made, beginning with `FF`.
    pub fn id(&self) -> FormId {
        self.id
    }
}

/// All references that are in the world now.
#[derive(Clone, Debug, Default)]
pub struct References {
    references: SlotMap<ReferenceKey, Reference>,
    keys: HashMap<FormId, ReferenceKey>,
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

    /// Takes a reference out of the world, and gives what it was.
    pub fn remove(&mut self, key: ReferenceKey) -> Option<Reference> {
        let reference = self.references.remove(key)?;
        self.keys.remove(&reference.id);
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
