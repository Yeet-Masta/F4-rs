//! The radio of the Pip-Boy: turning it on, setting it, and the stations that it finds.

use f4_world::ReferenceKey;

use super::{
    Notice, Radio, Sounds, Surroundings,
    reception::{Heard, Meter},
};

/// Whether one hears the Pip-Boy's radio being turned on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// With a click, as when the player does it.
    Heard,
    /// Without one, as when a game is loaded.
    Silent,
}

impl Radio {
    /// Turns the Pip-Boy's radio on or off. Nothing happens if it already is.
    pub fn switch_pip_boy(
        &mut self,
        is_on: bool,
        click: Click,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) {
        if self.is_pip_boy_on() == is_on {
            return;
        }
        self.switch(self.player, is_on, world, sounds);
        if click == Click::Heard {
            self.notices.push(Notice::PipBoyClick { is_on });
        }
        self.notices.push(Notice::GameMusic { is_silent: is_on });
        let frequency = if is_on { self.pip_boy_frequency() } else { 0.0 };
        self.notices.push(Notice::PipBoyTuned { frequency, is_passing: false });
        if !is_on {
            self.has_lost_signal = false;
        }
    }

    /// Sets the Pip-Boy to a frequency. `is_passing` says that it is only on the way to another one.
    pub fn tune_pip_boy(
        &mut self,
        frequency: f32,
        is_passing: bool,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) {
        self.set_frequency(self.player, frequency, world, sounds);
        self.notices.push(Notice::PipBoyTuned { frequency, is_passing });
    }

    /// What the Pip-Boy is set to, or 0 if it never was. A save keeps this with the player.
    pub fn pip_boy_frequency(&self) -> f32 {
        self.receivers.get(self.player).map_or(0.0, |receiver| receiver.frequency)
    }

    /// Whether the Pip-Boy's radio is on. A save keeps this with the player.
    pub fn is_pip_boy_on(&self) -> bool {
        self.receivers.get(self.player).is_some_and(|receiver| receiver.is_on)
    }

    /// Whether the Pip-Boy is on and plays the station with a frequency.
    pub fn is_player_listening(&self, frequency: f32) -> bool {
        let receiver = self.receivers.get(self.player).filter(|receiver| receiver.is_on);
        receiver.and_then(|receiver| receiver.tuned_to).is_some_and(|station| is_same_station(station, frequency))
    }

    /// Whether the Pip-Boy can hear a station with a frequency where the player is.
    pub fn is_player_in_range(&self, frequency: f32) -> bool {
        let Some(receiver) = self.receivers.get(self.player) else { return false };
        self.transmitters.iter().any(|(key, transmitter)| {
            is_same_station(transmitter.frequency, frequency)
                && receiver.receptions.get(key).is_some_and(|reception| reception.best.is_in_range)
        })
    }

    /// How far the player is from the nearest transmitter with the program of this one, as last measured.
    pub fn player_distance(&self, transmitter: ReferenceKey) -> f32 {
        let receptions = self.receivers.get(self.player).map(|receiver| &receiver.receptions);
        receptions
            .and_then(|receptions| receptions.get(transmitter))
            .map_or(f32::MAX, |reception| reception.best.distance)
    }

    /// The transmitter that gives a station its name.
    pub fn transmitter_on(&self, frequency: f32) -> Option<ReferenceKey> {
        self.transmitters.iter().find(|(_, transmitter)| transmitter.frequency == frequency).map(|(key, _)| key)
    }

    /// The frequencies of all stations that the player ever found. A save keeps them.
    pub fn found_stations(&self) -> &[f32] {
        &self.found
    }

    /// Adds stations that the player found, as a save says.
    pub fn restore_found_stations(&mut self, frequencies: &[f32]) {
        for &frequency in frequencies {
            self.note_station(frequency);
        }
    }

    fn note_station(&mut self, frequency: f32) {
        if !self.found.contains(&frequency) {
            self.found.push(frequency);
        }
    }

    /// Finds out which stations the player hears in a room that they enter, through any of its doors to other places.
    ///
    /// As long as they are in it, walking around does not change that.
    pub fn enter_room(&mut self, doors: &[ReferenceKey], world: &impl Surroundings) {
        let Some(receiver) = self.receivers.get_mut(self.player) else { return };
        for transmitter in self.transmitters.keys() {
            let Some(station) = world.station(transmitter) else { continue };
            if station.is_everywhere || !self.settings.is_on_dial(station.frequency) {
                continue;
            }
            let is_near_door = doors
                .iter()
                .filter(|&&door| world.presence(door).is_some_and(|door| !door.is_disabled))
                .any(|&door| world.distance_to_door(transmitter, door, station.weak_to) <= station.weak_to);
            if let Some(reception) = receiver.receptions.entry(transmitter) {
                reception.or_default().is_near_door = is_near_door;
            }
        }
    }

    /// Finds all stations again after a game was loaded, without waiting. `doors` are those of the player's room, or
    /// nothing outdoors.
    pub fn after_loading(
        &mut self,
        doors: Option<&[ReferenceKey]>,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) {
        if let Some(doors) = doors {
            self.enter_room(doors, world);
        }
        let transmitters: Vec<_> = self.transmitters.keys().collect();
        for key in transmitters {
            self.searches = 0;
            if world.station(key).is_none_or(|station| !self.settings.is_on_dial(station.frequency)) {
                continue;
            }
            let receiver = self.receivers.get_mut(self.player);
            if let Some(reception) = receiver.and_then(|receiver| receiver.receptions.get_mut(key)) {
                reception.measure_soon();
            }
            if self.does_pip_boy_hear(key, world) == Some(true) {
                if let Some(transmitter) = self.transmitters.get_mut(key) {
                    transmitter.is_found = true;
                }
                self.find(key, world, sounds);
            }
        }
    }

    /// Whether the Pip-Boy hears a transmitter, or nothing if it cannot be set to it.
    fn does_pip_boy_hear(&mut self, key: ReferenceKey, world: &mut impl Surroundings) -> Option<bool> {
        let source = self.transmitters.get(key)?.source;
        let station = world.station(key).filter(|station| self.settings.is_on_dial(station.frequency))?;
        let receiver = self.receivers.get_mut(self.player)?;
        let mut meter = Meter {
            settings: &self.settings,
            repeaters: &self.repeaters,
            searches: &mut self.searches,
            world,
            player: self.player,
        };
        let heard = Heard { transmitter: key, source, station };
        Some(meter.measure(self.player, &mut receiver.receptions, &heard).is_in_range)
    }

    /// Notes if the Pip-Boy began or ceased to hear a transmitter.
    pub(super) fn look_for(&mut self, key: ReferenceKey, world: &mut impl Surroundings, sounds: &mut impl Sounds) {
        let Some(is_heard) = self.does_pip_boy_hear(key, world) else { return };
        let Some(transmitter) = self.transmitters.get_mut(key) else { return };
        let was_found = std::mem::replace(&mut transmitter.is_found, is_heard);
        match (was_found, is_heard) {
            (false, true) => self.find(key, world, sounds),
            (true, false) => self.lose(key, world, sounds),
            (true, true) | (false, false) => {}
        }
    }

    /// Notes that the Pip-Boy began to hear a transmitter.
    fn find(&mut self, key: ReferenceKey, world: &mut impl Surroundings, sounds: &mut impl Sounds) {
        let Some(&super::Transmitter { frequency, source, .. }) = self.transmitters.get(key) else { return };
        if !self.heard.iter().any(|&(heard, _)| heard == frequency) {
            self.announce(source.unwrap_or(key), frequency, true);
            self.note_station(frequency);
            if self.has_lost_signal && self.pip_boy_frequency() == frequency {
                self.switch_pip_boy(true, Click::Heard, world, sounds);
            }
            self.heard.push((frequency, 0));
        }
        if let Some((_, count)) = self.heard.iter_mut().find(|(heard, _)| *heard == frequency) {
            *count += 1;
        }
        if world.presence(key).is_some() {
            self.notices.push(Notice::Transmitter { transmitter: key, is_heard: true });
        }
        self.tell_of_source(key, source, world);
    }

    /// Notes that the Pip-Boy ceased to hear a transmitter.
    pub(super) fn lose(&mut self, key: ReferenceKey, world: &mut impl Surroundings, sounds: &mut impl Sounds) {
        let Some(&super::Transmitter { frequency, source, .. }) = self.transmitters.get(key) else { return };
        let Some(place) = self.heard.iter().position(|&(heard, _)| heard == frequency) else { return };
        self.heard[place].1 -= 1;
        if self.heard[place].1 == 0 {
            self.heard.swap_remove(place);
            self.announce(source.unwrap_or(key), frequency, false);
            if self.is_pip_boy_on() && self.pip_boy_frequency() == frequency {
                self.switch_pip_boy(false, Click::Heard, world, sounds);
                self.has_lost_signal = true;
            }
        }
        if world.presence(key).is_some() {
            self.notices.push(Notice::Transmitter { transmitter: key, is_heard: false });
        }
        self.tell_of_source(key, source, world);
    }

    fn announce(&mut self, named_after: ReferenceKey, frequency: f32, is_heard: bool) {
        if !self.is_quiet {
            self.notices.push(Notice::Message { named_after, is_found: is_heard });
        }
        self.notices.push(Notice::Frequency { frequency, is_heard });
    }

    /// Tells that the source of a repeater is not heard, if nothing else with its program is.
    fn tell_of_source(&mut self, repeater: ReferenceKey, source: Option<ReferenceKey>, world: &impl Surroundings) {
        let Some(source) = source.filter(|&source| world.presence(source).is_some()) else { return };
        let is_found = |key| self.transmitters.get(key).is_some_and(|transmitter| transmitter.is_found);
        let others = self.repeaters.get(source).into_iter().flatten().filter(|&&other| other != repeater);
        if !is_found(source) && !others.into_iter().any(|&other| is_found(other)) {
            self.notices.push(Notice::Transmitter { transmitter: source, is_heard: false });
        }
    }
}

/// Frequencies come from scripts and plugins, and may have been rounded.
fn is_same_station(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.01
}
