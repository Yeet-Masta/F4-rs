//! All crimes that the game remembers.

use f4_forms::{Link, faction::Faction};
use f4_world::{ActorKey, ReferenceKey};
use slotmap::SlotMap;

use super::{Crime, CrimeKind};

slotmap::new_key_type! {
    /// Holds on to a crime for as long as somebody remembers it.
    pub struct CrimeKey;
}

/// The crimes that the game remembers. Only those of the player are listed, which is what most questions are about.
#[derive(Clone, Debug, Default)]
pub struct Crimes {
    crimes: SlotMap<CrimeKey, Crime>,
    /// Those of the player, by kind. The last one comes first.
    listed: [Vec<CrimeKey>; CrimeKind::ALL.len()],
    /// The number of the next crime.
    next_number: u32,
}

impl Crimes {
    /// Remembers a crime, and gives it a number.
    pub fn add(&mut self, mut crime: Crime) -> CrimeKey {
        crime.number = self.next_number;
        self.next_number = self.next_number.wrapping_add(1);
        self.crimes.insert(crime)
    }

    /// The crimes of a save, which have numbers already, and the number of the next one.
    pub(super) fn restore(crimes: impl IntoIterator<Item = Crime>, next_number: u32) -> Self {
        let mut restored = Self { next_number, ..Self::default() };
        for crime in crimes {
            let kind = crime.kind as usize;
            let key = restored.crimes.insert(crime);
            restored.listed[kind].insert(0, key);
        }
        restored
    }

    /// Puts a crime into the list, if the player did it and it is not there yet.
    pub fn list(&mut self, key: CrimeKey, player: ActorKey) {
        let Some(crime) = self.crimes.get(key).filter(|crime| crime.criminal == Some(player)) else { return };
        let list = &mut self.listed[crime.kind as usize];
        if !list.contains(&key) {
            list.insert(0, key);
        }
    }

    /// The crime, if it is not forgotten.
    pub fn get(&self, key: CrimeKey) -> Option<&Crime> {
        self.crimes.get(key)
    }

    /// The crime to change, if it is not forgotten.
    pub fn get_mut(&mut self, key: CrimeKey) -> Option<&mut Crime> {
        self.crimes.get_mut(key)
    }

    /// Forgets a crime, and gives what it was.
    pub(super) fn remove(&mut self, key: CrimeKey) -> Option<Crime> {
        self.unlist(key);
        self.crimes.remove(key)
    }

    /// Takes a crime out of the list. It is not forgotten.
    pub(super) fn unlist(&mut self, key: CrimeKey) {
        for list in &mut self.listed {
            list.retain(|&other| other != key);
        }
    }

    /// Whether a crime is in the list.
    pub fn is_listed(&self, key: CrimeKey) -> bool {
        self.listed.iter().any(|list| list.contains(&key))
    }

    /// The listed crimes of a kind. Saves name one by its place in here.
    pub fn of_kind(&self, kind: CrimeKind) -> &[CrimeKey] {
        &self.listed[kind as usize]
    }

    /// All listed crimes, in the order of their kinds.
    pub fn listed(&self) -> impl Iterator<Item = (CrimeKey, &Crime)> {
        self.listed.iter().flatten().filter_map(|&key| Some((key, self.crimes.get(key)?)))
    }

    /// The listed crimes of a kind with what they are.
    pub fn details(&self, kind: CrimeKind) -> impl Iterator<Item = (CrimeKey, &Crime)> {
        self.of_kind(kind).iter().filter_map(|&key| Some((key, self.crimes.get(key)?)))
    }

    /// The listed crime with this number.
    pub fn numbered(&self, kind: CrimeKind, number: u32) -> Option<CrimeKey> {
        self.details(kind).find(|(_, crime)| crime.number == number).map(|(key, _)| key)
    }

    /// The last listed crime of somebody against a person or thing.
    pub fn against(
        &self,
        kind: CrimeKind,
        criminal: Option<ActorKey>,
        target: Option<ReferenceKey>,
    ) -> Option<CrimeKey> {
        let mut crimes = self.details(kind);
        crimes.find(|(_, crime)| crime.criminal == criminal && crime.target == target).map(|(key, _)| key)
    }

    /// Whether a witness knows that somebody committed a crime of this kind, against `target` if there is one.
    pub fn is_known_to(
        &self,
        kind: CrimeKind,
        criminal: ActorKey,
        target: Option<ReferenceKey>,
        witness: ActorKey,
    ) -> bool {
        self.details(kind).any(|(_, crime)| {
            let is_meant = crime.criminal == Some(criminal) && (target.is_none() || crime.target == target);
            is_meant && crime.witnesses.contains(&witness)
        })
    }

    /// Whether another attack or murder than this one made the player an enemy of a faction.
    pub fn has_other_violence(&self, faction: Link<Faction>, except: CrimeKey) -> bool {
        let violent = [CrimeKind::Attack, CrimeKind::Murder].into_iter().flat_map(|kind| self.details(kind));
        let mut others = violent.filter(|&(key, _)| key != except);
        others.any(|(_, crime)| crime.faction == Some(faction))
    }

    /// Lets nobody think any more that somebody knows of a listed crime.
    pub(super) fn forget_witness(&mut self, who: ReferenceKey) {
        for key in self.listed.iter().flatten() {
            if let Some(crime) = self.crimes.get_mut(*key) {
                crime.witnesses.retain(|&witness| ReferenceKey::from(witness) != who);
            }
        }
    }
}
