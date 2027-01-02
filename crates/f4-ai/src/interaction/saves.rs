//! Interactions in saves.
//!
//! A rider has theirs in the save, and a mount does not: it learns of it again when the rider
//! [goes on](super::Seating::resume). The seat of a passenger is not saved either.

use f4_forms::FormId;
use f4_formats::Error;
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey};

use super::{Interaction, InteractionKey, Interactions, Kind};

/// An interaction as a save has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedInteraction {
    /// Whether the rider is one of several passengers.
    pub is_passenger: bool,
    /// The rider. 0 if they are gone.
    pub user: FormId,
    /// The mount. 0 if it is gone.
    pub target: FormId,
    /// Whether the rider goes where the mount goes.
    pub is_joined: bool,
}

const RIDER: u32 = 0;
const PASSENGER: u32 = 1;

impl SavedInteraction {
    /// Reads it. Whoever reads a save of the original gets nothing for a kind that there is not.
    pub fn read(reader: &mut Reader<'_>) -> Result<Option<Self>, Error> {
        let kind = reader.read::<u32>()?;
        let (user, target) = (reader.form()?, reader.form()?);
        let is_joined = reader.read::<u8>()? != 0;
        let is_passenger = match kind {
            RIDER => false,
            PASSENGER => true,
            _ => return Ok(None),
        };
        Ok(Some(Self { is_passenger, user, target, is_joined }))
    }

    /// Writes it.
    pub fn write(&self, writer: &mut Writer<'_>) {
        writer.bytes(if self.is_passenger { PASSENGER } else { RIDER }.to_le_bytes());
        writer.form(self.user);
        writer.form(self.target);
        writer.bytes([u8::from(self.is_joined)]);
    }
}

impl Interactions {
    /// What a save keeps of the first interaction of somebody. `id` gives the number of a reference that is still there.
    pub fn save(&self, who: ActorKey, id: impl Fn(ReferenceKey) -> Option<FormId>) -> Option<SavedInteraction> {
        let (_, interaction) = self.first(who)?;
        Some(SavedInteraction {
            is_passenger: interaction.kind.is_passenger(),
            user: id(interaction.user.into()).unwrap_or_default(),
            target: id(interaction.target).unwrap_or_default(),
            is_joined: interaction.is_joined,
        })
    }

    /// Takes an interaction of a save. Nothing happens if one of both is not there, or if the rider has one already.
    /// [`resume`](super::Seating::resume) lets it go on.
    pub fn load(
        &mut self,
        saved: &SavedInteraction,
        rider: impl FnOnce(FormId) -> Option<ActorKey>,
        mount: impl FnOnce(FormId) -> Option<ReferenceKey>,
    ) -> Option<InteractionKey> {
        let (user, target) = (rider(saved.user)?, mount(saved.target)?);
        if self.first(user).is_some() {
            return None;
        }
        let kind = if saved.is_passenger { Kind::Passenger { seat: None } } else { Kind::Rider };
        let key = self.all.insert(Interaction { user, target, kind, is_joined: saved.is_joined });
        self.join(user.into(), key, false);
        Some(key)
    }
}
