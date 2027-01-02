//! Adding and removing transmitters.

use f4_world::ReferenceKey;

use super::{
    BTreeMap, Radio, Sounds, Surroundings, Transmitter,
    reception::{Heard, Meter},
};

impl Radio {
    /// Adds something that sends, such as when a quest begins to use it. What was added twice has to be removed twice.
    ///
    /// With `source`, it repeats the program of that transmitter, which may be added later. Radios that are set to its
    /// frequency begin to hear it.
    pub fn add_transmitter(
        &mut self,
        key: ReferenceKey,
        source: Option<ReferenceKey>,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) {
        if !self.register(key, source, world) {
            return;
        }
        // Repeaters can have repeaters, and nothing keeps mods from building a circle of them.
        let mut registered = vec![key];
        let mut next = 0;
        while let Some(&sender) = registered.get(next) {
            next += 1;
            for repeater in self.repeaters.get(sender).cloned().unwrap_or_default() {
                if !registered.contains(&repeater) && self.register(repeater, Some(sender), world) {
                    registered.push(repeater);
                }
            }
        }
        let receivers: Vec<_> = self.receivers.keys().collect();
        for receiver in receivers {
            self.try_new_transmitter(receiver, key, world, sounds);
        }
    }

    /// Notes a transmitter, and tells whether it can send.
    fn register(&mut self, key: ReferenceKey, source: Option<ReferenceKey>, world: &impl Surroundings) -> bool {
        let Some(station) = world.station(key).filter(|station| station.frequency > 0.0) else { return false };
        if let Some(source) = source {
            if world.station(source).is_none_or(|station| station.is_repeater) {
                return false;
            }
            let Some(repeaters) = self.repeaters.entry(source) else { return false };
            repeaters.or_default().insert(key);
            if !self.transmitters.contains_key(source) {
                // It is added together with its source.
                return false;
            }
        }
        let Some(entry) = self.transmitters.entry(key) else { return false };
        let transmitter = entry.or_insert_with(|| Transmitter {
            frequency: station.frequency,
            source: None,
            uses: 0,
            is_found: false,
            channels: BTreeMap::new(),
        });
        let old_source = std::mem::replace(&mut transmitter.source, source);
        transmitter.uses = if source.is_some() { 1 } else { transmitter.uses.saturating_add(1) };
        if let Some(old_source) = old_source.filter(|_| old_source != source)
            && let Some(repeaters) = self.repeaters.get_mut(old_source)
        {
            repeaters.remove(&key);
        }
        if let Some(source) = source.filter(|_| !self.repeaters.contains_key(key)) {
            self.measure_source_soon(source);
        }
        true
    }

    /// What the Pip-Boy hears of a source changes with its repeaters.
    fn measure_source_soon(&mut self, source: ReferenceKey) {
        let receiver = self.receivers.get_mut(self.player);
        if let Some(reception) = receiver.and_then(|receiver| receiver.receptions.get_mut(source)) {
            reception.measure_soon();
        }
    }

    /// Lets a receiver hear a new transmitter if that is nearer to where its dial is set to than what it hears.
    fn try_new_transmitter(
        &mut self,
        key: ReferenceKey,
        new: ReferenceKey,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) {
        let Some(source) = self.transmitters.get(new).map(|new| new.source) else { return };
        let (Some(station), Some(receiver)) = (world.station(new), self.receivers.get_mut(key)) else { return };
        let beside = receiver.beside(station.frequency);
        let beside_now = receiver.tuned_to.map_or(f32::MAX, |now| receiver.beside(now));
        if !receiver.is_on || beside > self.settings.fuzzy_range || beside >= beside_now {
            return;
        }
        let mut meter = Meter {
            settings: &self.settings,
            repeaters: &self.repeaters,
            searches: &mut self.searches,
            world,
            player: self.player,
        };
        let heard = Heard { transmitter: new, source, station };
        if meter.measure(key, &mut receiver.receptions, &heard).is_in_range {
            self.tune_to(key, Some(station.frequency), sounds);
        }
    }

    /// Removes a transmitter, with its repeaters, unless it was added more often than removed.
    pub fn remove_transmitter(&mut self, key: ReferenceKey, world: &mut impl Surroundings, sounds: &mut impl Sounds) {
        let Some(transmitter) = self.transmitters.get_mut(key) else { return };
        if transmitter.uses == 0 {
            // It is being removed already, and is a repeater of its own repeater.
            return;
        }
        transmitter.uses -= 1;
        if transmitter.uses > 0 {
            return;
        }
        let Transmitter { frequency, source, is_found, .. } = *transmitter;
        if let Some(repeaters) = self.repeaters.get(key) {
            for repeater in repeaters.clone() {
                self.remove_transmitter(repeater, world, sounds);
            }
        } else if let Some(source) = source
            && let Some(repeaters) = self.repeaters.get_mut(source)
        {
            repeaters.remove(&key);
            self.measure_source_soon(source);
        }
        if is_found {
            self.lose(key, world, sounds);
        }
        if let Some(transmitter) = self.transmitters.remove(key) {
            for channel in transmitter.channels.into_values() {
                channel.end(sounds);
            }
        }
        let listeners: Vec<_> = self
            .receivers
            .iter()
            .filter(|(_, receiver)| receiver.is_on && receiver.tuned_to == Some(frequency))
            .map(|(key, _)| key)
            .collect();
        for receiver in listeners {
            self.retune(receiver, world, sounds);
        }
    }
}
