//! How well a radio hears a station.

use std::collections::BTreeSet;

use f4_core::settings::settings;
use f4_forms::FormId;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SecondaryMap;

use super::{Presence, Search, Station, Surroundings};

settings! {
    /// What radios can hear, and how often that is found out.
    pub struct RadioSettings {
        /// How far beside a station on the dial one still hears it.
        fuzzy_range: f32 = Game("fRadioStationFuzzyRange", 0.5),
        /// How long noise takes to come and everything takes to go, in milliseconds.
        fade_time: u32 = Game("uiRadioStaticAttackTimeMS", 250),
        /// The lowest frequency of the Pip-Boy.
        lowest_frequency: f32 = Game("fPipboyRadioMinFrequency", 80.0),
        /// The highest frequency of the Pip-Boy.
        highest_frequency: f32 = Game("fPipboyRadioMaxFrequency", 110.0),
        /// Seconds until the way through doors is looked for again.
        search_interval: f32 = Ini("fRadioPathSearchInterval:General", 5.0),
        /// How many times longer that takes if no way was found.
        failed_search_factor: f32 = Ini("fRadioPathSearchFailTimeMult:General", 4.0),
        /// How many ways are looked for in a frame.
        searches_per_frame: u32 = Ini("uMaxRadioPathSearchesPerFrame:General", 1),
        /// Seconds until the distance is measured again.
        check_interval: f32 = Ini("fRadioRadiusCheckInterval:General", 0.5),
        /// Seconds until that is done if neither of the two has moved.
        unmoved_interval: f32 = Ini("fRadioStaleLocInterval:General", 1.0),
        /// The least strength of a station that is heard at all.
        min_strength: f32 = Ini("fRadioMinSignalLevel:General", 0.05),
    }
}

impl RadioSettings {
    /// How strong a station is from so far away, from 0 to 1.
    pub fn strength(&self, station: &Station, distance: f32) -> f32 {
        let nearness = (distance - station.weak_to) / (station.weak_from - station.weak_to);
        // A station without a range gives no number, and counts as not heard.
        let strength = if nearness > 0.0 { nearness.min(1.0) } else { 0.0 };
        if distance <= station.weak_to && strength < self.min_strength { self.min_strength } else { strength }
    }

    /// Whether the Pip-Boy can be set to a frequency.
    pub fn is_on_dial(&self, frequency: f32) -> bool {
        (self.lowest_frequency..=self.highest_frequency).contains(&frequency)
    }

    /// How much noise there is for a radio that is set so far beside its station, from 0 to 1.
    pub(super) fn noise_beside(&self, distance: f32) -> f32 {
        if distance < self.fuzzy_range { distance / self.fuzzy_range } else { 1.0 }
    }
}

/// How well something is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signal {
    /// The distance, through doors if need be.
    pub distance: f32,
    /// The strength, from 0 to 1.
    pub strength: f32,
    /// Whether it is heard at all.
    pub is_in_range: bool,
}

impl Signal {
    /// Of something that is not heard.
    const NOTHING: Self = Self { distance: f32::MAX, strength: 0.0, is_in_range: false };
    /// Of something that is heard everywhere.
    const EVERYWHERE: Self = Self { distance: 0.0, strength: 1.0, is_in_range: true };

    /// The better one of both in each respect.
    fn or(self, other: Self) -> Self {
        Self {
            distance: self.distance.min(other.distance),
            strength: self.strength.max(other.strength),
            is_in_range: self.is_in_range || other.is_in_range,
        }
    }
}

/// Where a transmitter and a receiver were when the distance was last measured.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Whereabouts {
    transmitter: Vec3,
    receiver: Vec3,
    /// The world or room of each.
    transmitter_space: Option<FormId>,
    receiver_space: Option<FormId>,
}

/// How a receiver hears a transmitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reception {
    /// What comes from this transmitter.
    own: Signal,
    /// The best that comes from it or any other transmitter with the same program.
    pub best: Signal,
    /// Whether the receiver joined in what the transmitter sends.
    pub(super) has_joined: bool,
    /// Whether a door of the room with the player is in range.
    pub(super) is_near_door: bool,
    measured_at: Whereabouts,
    /// Seconds until it is measured again.
    pub(super) next_check: f32,
    is_searching: bool,
}

impl Default for Reception {
    fn default() -> Self {
        Self {
            own: Signal::NOTHING,
            best: Signal::NOTHING,
            has_joined: false,
            is_near_door: false,
            measured_at: Whereabouts::default(),
            next_check: 0.0,
            is_searching: false,
        }
    }
}

impl Reception {
    /// Lets the distance be measured the next time, even if nothing moves.
    pub(super) fn measure_soon(&mut self) {
        self.next_check = 0.0;
        self.measured_at.transmitter_space = None;
    }
}

/// A transmitter, as a receiver is about to listen for it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Heard {
    pub(super) transmitter: ReferenceKey,
    /// The transmitter whose program it repeats.
    pub(super) source: Option<ReferenceKey>,
    pub(super) station: Station,
}

/// Measures how well receivers hear transmitters.
pub(super) struct Meter<'a, W> {
    pub(super) settings: &'a RadioSettings,
    /// The repeaters of each transmitter.
    pub(super) repeaters: &'a SecondaryMap<ReferenceKey, BTreeSet<ReferenceKey>>,
    /// How many ways were looked for in this frame.
    pub(super) searches: &'a mut u32,
    pub(super) world: &'a mut W,
    pub(super) player: ReferenceKey,
}

impl<W: Surroundings> Meter<'_, W> {
    /// Measures again if it is time to, and gives the best signal with the program of a transmitter.
    pub(super) fn measure(
        &mut self,
        receiver: ReferenceKey,
        receptions: &mut SecondaryMap<ReferenceKey, Reception>,
        heard: &Heard,
    ) -> Signal {
        let Some(entry) = receptions.entry(heard.transmitter) else {
            // The reference is gone, and another one took its place.
            return Signal::NOTHING;
        };
        let reception = entry.or_default();
        let has_changed = if reception.is_searching {
            self.finish_search(receiver, reception, heard)
        } else if reception.next_check > 0.0 {
            false
        } else {
            self.measure_own(receiver, reception, heard)
        };
        if has_changed {
            self.combine(receptions, heard.source.unwrap_or(heard.transmitter));
        }
        receptions.get(heard.transmitter).map_or(Signal::NOTHING, |reception| reception.best)
    }

    /// Measures what comes from one transmitter, and tells whether there is something new.
    fn measure_own(&mut self, receiver: ReferenceKey, reception: &mut Reception, heard: &Heard) -> bool {
        let there = |presence: &Presence| !presence.is_disabled;
        let is_source_gone =
            heard.source.and_then(|source| self.world.presence(source)).is_some_and(|source| source.is_disabled);
        let (Some(from), Some(to)) =
            (self.world.presence(heard.transmitter).filter(there), self.world.presence(receiver).filter(there))
        else {
            return Self::lose(reception);
        };
        if is_source_gone {
            return Self::lose(reception);
        }
        if from.is_in_deleted_cell || to.is_in_deleted_cell {
            reception.next_check = self.settings.unmoved_interval;
            return false;
        }
        if heard.station.is_everywhere {
            reception.own = Signal::EVERYWHERE;
            reception.next_check = f32::INFINITY;
            return true;
        }
        let now = Whereabouts {
            transmitter: from.position,
            receiver: to.position,
            transmitter_space: from.space,
            receiver_space: to.space,
        };
        if now == reception.measured_at {
            reception.next_check = self.settings.unmoved_interval;
            return false;
        }
        if let Some(distance) = self.world.distance(receiver, heard.transmitter) {
            reception.own = self.signal(&heard.station, distance);
            reception.measured_at = now;
            reception.next_check = self.settings.check_interval;
            return true;
        }
        if *self.searches < self.settings.searches_per_frame {
            *self.searches += 1;
            self.world.start_search(heard.transmitter, receiver);
            reception.is_searching = true;
            reception.measured_at = now;
            reception.next_check = f32::MAX;
        }
        false
    }

    fn lose(reception: &mut Reception) -> bool {
        reception.own = Signal::NOTHING;
        reception.measured_at.transmitter_space = None;
        reception.measured_at.receiver_space = None;
        reception.next_check = 0.0;
        true
    }

    /// Takes the length of a way through doors once it is found, and tells whether there is something new.
    fn finish_search(&mut self, receiver: ReferenceKey, reception: &mut Reception, heard: &Heard) -> bool {
        let limit = heard.station.weak_to;
        let mut distance = match self.world.search(heard.transmitter, receiver) {
            Search::GoesOn => return false,
            Search::Failed => {
                reception.is_searching = false;
                reception.next_check = self.settings.search_interval * self.settings.failed_search_factor;
                return false;
            }
            Search::Found(distance) => distance,
        };
        reception.is_searching = false;
        reception.next_check = self.settings.search_interval;
        // In a room, its doors have decided whether the player hears something. Walking around there changes nothing.
        if receiver == self.player && self.world.is_player_inside() {
            if reception.is_near_door && distance > limit {
                distance = limit - 1.0;
            } else if !reception.is_near_door && distance <= limit {
                distance = limit + 1.0;
            }
        }
        reception.own = self.signal(&heard.station, distance);
        true
    }

    fn signal(&self, station: &Station, distance: f32) -> Signal {
        let strength = self.settings.strength(station, distance);
        Signal { distance, strength, is_in_range: distance <= station.weak_to }
    }

    /// Gives all transmitters with the program of `source` the best signal of any of them.
    fn combine(&self, receptions: &mut SecondaryMap<ReferenceKey, Reception>, source: ReferenceKey) {
        let Some(first) = receptions.get(source) else { return };
        let repeaters = || self.repeaters.get(source).into_iter().flatten().copied();
        let others = repeaters().filter_map(|repeater| receptions.get(repeater));
        let best = others.fold(first.own, |best, other| best.or(other.own));
        for transmitter in repeaters().chain([source]) {
            if let Some(reception) = receptions.get_mut(transmitter) {
                reception.best = best;
            }
        }
    }
}
