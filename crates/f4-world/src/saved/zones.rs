//! What a save says about areas with enemies.

use std::collections::BTreeMap;

use f4_forms::{FormId, Forms, Link};
use f4_save::{
    location::{ChangedEncounterZone, EncounterZoneChanges, Visits},
    reference::FormFlags,
};

use crate::cells::{Zones, reset::ZoneTimes};

/// A changed area with enemies of a save.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedZone {
    /// Its number.
    pub id: FormId,
    /// What changed.
    pub changes: EncounterZoneChanges,
    /// What the save has about that.
    pub contents: ChangedEncounterZone,
}

/// What a save says about areas with enemies and is not in [`Zones`].
#[derive(Clone, Debug, Default)]
pub struct SavedZones {
    rests: BTreeMap<FormId, Rest>,
    /// Areas whose plugin is gone.
    unknown: BTreeMap<FormId, SavedZone>,
}

#[derive(Clone, Debug, PartialEq)]
struct Rest {
    changes: EncounterZoneChanges,
    form_flags: Option<FormFlags>,
    never_resets: Option<bool>,
    level: u16,
    unused: [u8; 2],
}

impl Default for Rest {
    fn default() -> Self {
        let changes = EncounterZoneChanges::empty();
        Self { changes, form_flags: None, never_resets: None, level: 0, unused: [0; 2] }
    }
}

impl SavedZones {
    /// Takes over when the player was where. To do before the next cells are loaded, as this decides which are as at first
    /// again.
    pub fn load(saved: impl IntoIterator<Item = SavedZone>, zones: &mut Zones, forms: &Forms) -> Self {
        let mut this = Self::default();
        for zone in saved {
            let SavedZone { id, changes, contents } = zone;
            if forms.encounter_zones.get(id).is_none() {
                this.unknown.insert(id, SavedZone { id, changes, contents });
                continue;
            }
            let ChangedEncounterZone { form_flags, never_resets, visits } = contents;
            let mut rest = Rest { changes, form_flags, never_resets, ..Rest::default() };
            if let Some(Visits { left, entered, reset, level, unused }) = visits {
                zones.set_times(Link::new(id), ZoneTimes { entered, left, reset });
                (rest.level, rest.unused) = (level, unused);
            }
            this.rests.insert(id, rest);
        }
        this
    }

    /// How hard the enemies of an area are, if the player was there. It stays the same until the area is reset.
    pub fn level(&self, zone: FormId) -> Option<u16> {
        self.rests.get(&zone).map(|rest| rest.level).filter(|&level| level != 0)
    }

    /// Notes how hard the enemies of an area are. The original takes an area without that for one in which the player
    /// never was, and resets it.
    pub fn set_level(&mut self, zone: FormId, level: u16) {
        self.rests.entry(zone).or_default().level = level;
    }

    /// All changed areas for a save, by their numbers.
    pub fn saved(&self, zones: &Zones) -> Vec<SavedZone> {
        let mut saved = self.unknown.clone();
        let nothing = Rest::default();
        let of_zone = |id: FormId, times: Option<&ZoneTimes>| {
            let rest = self.rests.get(&id).unwrap_or(&nothing);
            let &Rest { mut changes, ref form_flags, never_resets, level, unused } = rest;
            changes.set(EncounterZoneChanges::VISITS, times.is_some());
            let visits =
                times.map(|&ZoneTimes { entered, left, reset }| Visits { left, entered, reset, level, unused });
            let contents = ChangedEncounterZone { form_flags: form_flags.clone(), never_resets, visits };
            SavedZone { id, changes, contents }
        };
        // Some have only changed flags.
        for &id in self.rests.keys().filter(|id| zones.times(Link::new(**id)).is_none()) {
            saved.insert(id, of_zone(id, None));
        }
        saved.extend(zones.all_times().map(|(zone, times)| (zone.id, of_zone(zone.id, Some(times)))));
        saved.into_values().filter(|zone| !zone.changes.is_empty()).collect()
    }
}
