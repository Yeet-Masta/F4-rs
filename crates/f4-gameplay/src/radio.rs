//! Radio stations, and the radios that play them.
//!
//! - A **transmitter** is a reference with a [`Station`]. A repeater sends the program of another transmitter.
//! - A **receiver** is a radio in the world, or the Pip-Boy, which goes with the player and is always there.
//! - A station's program is a scene of a quest. Each of its actions for the radio is a [`Broadcast`], which begins
//!   music or a voice over a transmitter.
//!
//! [`Radio`] connects them: which station a receiver hears and how strongly, which sounds play for it, and which
//! stations the player found. It knows neither how sounds are played nor where things are: it asks [`Sounds`] and
//! [`Surroundings`]. What others have to be told is in [`Radio::notices`].

mod broadcast;
mod pip_boy;
mod reception;
mod sounds;
#[cfg(test)]
mod tests;
mod transmitters;

use std::collections::{BTreeMap, BTreeSet};

use f4_forms::{FormId, Link, activator::RadioReceiver, scene::Scene, sound::Sound};
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SecondaryMap;

pub use self::{
    broadcast::{Broadcast, Part, Progress, Speech, Studio, Voices},
    pip_boy::Click,
    reception::{RadioSettings, Signal},
    sounds::{Beginning, MusicState, Output, Play, SoundKey, Sounds, What},
};
use self::{
    reception::{Heard, Meter, Reception},
    sounds::{Channel, Listener, alive},
};

/// How a transmitter sends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// Its number on the dial. For a repeater, that of the transmitter whose program it sends.
    pub frequency: f32,
    /// From how far away it begins to be weak.
    pub weak_from: f32,
    /// How far away one can hear it.
    pub weak_to: f32,
    /// Whether one can hear it everywhere.
    pub is_everywhere: bool,
    /// Whether it sends the program of another transmitter.
    pub is_repeater: bool,
}

/// What the radio has to know of a reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Presence {
    /// Where it is.
    pub position: Vec3,
    /// The world that it is in, or its cell if that is a room.
    pub space: Option<FormId>,
    /// Whether it is not there for now.
    pub is_disabled: bool,
    /// Whether its cell is being removed.
    pub is_in_deleted_cell: bool,
}

/// How far the search for a way is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Search {
    /// There is no result yet.
    GoesOn,
    /// The length of the way.
    Found(f32),
    /// There is no way.
    Failed,
}

/// Answers what the radio has to know of the world.
pub trait Surroundings {
    /// How a reference sends, if it does.
    fn station(&self, transmitter: ReferenceKey) -> Option<Station>;

    /// What is known of a reference, if it is still there.
    fn presence(&self, reference: ReferenceKey) -> Option<Presence>;

    /// How far two references are apart, or nothing if they are not in the same world or room.
    ///
    /// Worlds that share their land count as the same.
    fn distance(&self, receiver: ReferenceKey, transmitter: ReferenceKey) -> Option<f32>;

    /// Whether the player is in a room.
    fn is_player_inside(&self) -> bool;

    /// Begins to look for a way through doors. If there is none between the places where the two are, the original
    /// tries the markers that stand for their locations outdoors.
    ///
    /// A search between the same two begins anew, as the radio has forgotten the one before.
    fn start_search(&mut self, transmitter: ReferenceKey, receiver: ReferenceKey);

    /// The result of a search. It is not asked for again after one that is found or failed.
    fn search(&mut self, transmitter: ReferenceKey, receiver: ReferenceKey) -> Search;

    /// How long the way from a transmitter to a door is, with doors between them. Anything above `limit` means that
    /// it is farther than that, or that there is no way.
    fn distance_to_door(&self, transmitter: ReferenceKey, door: ReferenceKey, limit: f32) -> f32;
}

/// Something that others have to be told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    /// The player sees that a station is found (`sRadioStationDiscovered`) or lost (`sRadioSignalLost`).
    Message {
        /// The reference with its name. Without one, it is `sRadioStationDefaultName`.
        named_after: ReferenceKey,
        /// Whether it is found.
        is_found: bool,
    },
    /// The Pip-Boy began or ceased to hear a frequency.
    Frequency {
        /// Which one.
        frequency: f32,
        /// Whether it is heard now.
        is_heard: bool,
    },
    /// The Pip-Boy began or ceased to hear a transmitter. Scripts that wait for that are told.
    Transmitter {
        /// Which one.
        transmitter: ReferenceKey,
        /// Whether it is heard now. See [`Radio::update`] for a mistake in this.
        is_heard: bool,
    },
    /// The Pip-Boy was set to a frequency, or turned on or off.
    PipBoyTuned {
        /// Which one, or 0 if it was turned off.
        frequency: f32,
        /// Whether it is only on the way to another one.
        is_passing: bool,
    },
    /// The player hears the click of the Pip-Boy's radio being turned on or off.
    PipBoyClick {
        /// Whether it is on now.
        is_on: bool,
    },
    /// The music of the game has to be silent, or can go on.
    GameMusic {
        /// Whether it has to be silent.
        is_silent: bool,
    },
    /// A radio in the world was added, and looks as if it is on or off.
    ReceiverShown {
        /// Which one.
        receiver: ReferenceKey,
        /// Whether it is on.
        is_on: bool,
    },
}

/// Something that sends.
#[derive(Clone, Debug)]
struct Transmitter {
    frequency: f32,
    /// The transmitter whose program it repeats.
    source: Option<ReferenceKey>,
    /// How often it was added.
    uses: u16,
    /// Whether the Pip-Boy hears it.
    is_found: bool,
    /// What is sent, by scene.
    channels: BTreeMap<FormId, Channel>,
}

/// Something that plays what is sent.
#[derive(Clone, Debug)]
struct Receiver {
    /// Where it is set to on the dial.
    frequency: f32,
    volume: f32,
    is_on: bool,
    /// Whether it has no noise.
    is_clear: bool,
    output: Output,
    /// The station that it hears.
    tuned_to: Option<f32>,
    /// The noise from being set beside the station.
    noise_beside: f32,
    noise: Option<SoundKey>,
    noise_volume: f32,
    receptions: SecondaryMap<ReferenceKey, Reception>,
}

impl Receiver {
    fn new(output: Output) -> Self {
        Self {
            frequency: 0.0,
            volume: 1.0,
            is_on: false,
            is_clear: false,
            output,
            tuned_to: None,
            noise_beside: 1.0,
            noise: None,
            noise_volume: 1.0,
            receptions: SecondaryMap::new(),
        }
    }

    /// How far a station is from where the dial is set to.
    fn beside(&self, station: f32) -> f32 {
        (self.frequency - station).abs()
    }

    fn set_noise_beside(&mut self, settings: &RadioSettings) {
        self.noise_beside = self.tuned_to.map_or(1.0, |station| settings.noise_beside(self.beside(station)));
    }

    /// Whether it plays what a transmitter sends.
    fn hears(&self, key: ReferenceKey, transmitter: &Transmitter) -> bool {
        self.is_on
            && self.tuned_to == Some(transmitter.frequency)
            && self.receptions.get(key).is_some_and(|reception| reception.best.is_in_range)
    }

    fn stop_noise(&mut self, sounds: &mut impl Sounds) {
        if let Some(noise) = alive(sounds, self.noise.take()) {
            sounds.end(noise, 0);
        }
    }
}

/// All transmitters and receivers.
#[derive(Clone, Debug)]
pub struct Radio {
    settings: RadioSettings,
    player: ReferenceKey,
    transmitters: SecondaryMap<ReferenceKey, Transmitter>,
    /// The repeaters of each transmitter.
    repeaters: SecondaryMap<ReferenceKey, BTreeSet<ReferenceKey>>,
    receivers: SecondaryMap<ReferenceKey, Receiver>,
    /// The frequencies that the Pip-Boy hears, with the number of transmitters of each.
    heard: Vec<(f32, u32)>,
    found: Vec<f32>,
    /// How many ways were looked for in this frame.
    searches: u32,
    /// Whether stations are found without telling the player, as the game has just begun.
    is_quiet: bool,
    /// Whether the Pip-Boy was turned off because it lost the signal.
    has_lost_signal: bool,
    /// What others have to be told, in the order in which it happened. Whoever tells them takes it out.
    pub notices: Vec<Notice>,
}

impl Radio {
    /// A world without any radio but that of the player's Pip-Boy.
    pub fn new(settings: RadioSettings, player: ReferenceKey) -> Self {
        let mut receivers = SecondaryMap::new();
        receivers.insert(player, Receiver::new(Output::PipBoy));
        Self {
            settings,
            player,
            transmitters: SecondaryMap::new(),
            repeaters: SecondaryMap::new(),
            receivers,
            heard: Vec::new(),
            found: Vec::new(),
            searches: 0,
            is_quiet: true,
            has_lost_signal: false,
            notices: Vec::new(),
        }
    }

    /// Ends everything, before another game is loaded or begun.
    pub fn reset(&mut self, sounds: &mut impl Sounds) {
        self.notices.push(Notice::GameMusic { is_silent: false });
        for (_, transmitter) in self.transmitters.drain() {
            for channel in transmitter.channels.into_values() {
                channel.end(sounds);
            }
        }
        for (_, mut receiver) in self.receivers.drain() {
            receiver.stop_noise(sounds);
        }
        *self = Self {
            has_lost_signal: self.has_lost_signal,
            notices: std::mem::take(&mut self.notices),
            ..Self::new(self.settings, self.player)
        };
    }

    /// Adds a radio that is in the world, or changes one.
    pub fn add_receiver(
        &mut self,
        reference: ReferenceKey,
        radio: &RadioReceiver,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) {
        let Some(entry) = self.receivers.entry(reference) else { return };
        let receiver = entry.or_insert_with(|| Receiver::new(Output::WorldRadio));
        let was_on = receiver.is_on;
        receiver.frequency = radio.frequency;
        receiver.set_noise_beside(&self.settings);
        receiver.volume = radio.volume;
        receiver.is_on = radio.is_on;
        receiver.is_clear = radio.is_clear;
        receiver.output = radio.output.map_or(Output::WorldRadio, Output::Of);
        self.notices.push(Notice::ReceiverShown { receiver: reference, is_on: radio.is_on });
        if radio.is_on {
            self.retune(reference, world, sounds);
        } else if was_on {
            self.silence(reference, sounds);
        }
    }

    /// Takes a radio out of the world. That of the Pip-Boy only ends its sounds.
    pub fn remove_receiver(&mut self, reference: ReferenceKey, sounds: &mut impl Sounds) {
        self.leave_channels(reference, sounds);
        if let Some(receiver) = self.receivers.get_mut(reference) {
            receiver.stop_noise(sounds);
        }
        if reference != self.player {
            self.receivers.remove(reference);
        }
    }

    /// Turns a radio on or off. Gives false if there is no such radio, as do the next two.
    pub fn switch(
        &mut self,
        receiver: ReferenceKey,
        is_on: bool,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) -> bool {
        let Some(radio) = self.receivers.get_mut(receiver) else { return false };
        if radio.is_on != is_on {
            radio.is_on = is_on;
            if is_on {
                self.retune(receiver, world, sounds);
            } else {
                self.silence(receiver, sounds);
            }
        }
        true
    }

    /// Sets how loud a radio is, from 0 to 1.
    pub fn set_volume(&mut self, receiver: ReferenceKey, volume: f32) -> bool {
        let Some(radio) = self.receivers.get_mut(receiver) else { return false };
        // What is no number counts as 0.
        radio.volume = if volume >= 0.0 { volume.min(1.0) } else { 0.0 };
        true
    }

    /// Sets a radio to another frequency.
    pub fn set_frequency(
        &mut self,
        receiver: ReferenceKey,
        frequency: f32,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) -> bool {
        let Some(radio) = self.receivers.get_mut(receiver) else { return false };
        radio.frequency = frequency;
        radio.set_noise_beside(&self.settings);
        if radio.is_on {
            self.retune(receiver, world, sounds);
        }
        true
    }

    /// Plays music over a transmitter, on each radio that hears it, and tells whether one does.
    ///
    /// If `left` is more than 0, only so many seconds from the end are played. That is how somebody who turns a
    /// radio on hears the middle of a song.
    pub fn play_music(
        &mut self,
        scene: Link<Scene>,
        transmitter: ReferenceKey,
        music: Link<Sound>,
        left: f32,
        sounds: &mut impl Sounds,
    ) -> bool {
        let what = What::Sound(music);
        let Some(channel) = self.play(scene, transmitter, what, sounds) else { return false };
        channel.is_beginning = true;
        channel.left = left.max(0.0);
        channel.music = Some(music);
        true
    }

    /// Lets a voice speak over a transmitter, on each radio that hears it. Gives the sound that others follow.
    pub fn play_voice(
        &mut self,
        scene: Link<Scene>,
        transmitter: ReferenceKey,
        file: &str,
        sounds: &mut impl Sounds,
    ) -> Option<SoundKey> {
        let channel = self.play(scene, transmitter, What::Voice(file), sounds)?;
        channel.radios.get(&channel.leader?)?.voice
    }

    /// Plays something on each radio that hears a transmitter. Gives nothing if none does.
    fn play(
        &mut self,
        scene: Link<Scene>,
        key: ReferenceKey,
        what: What<'_>,
        sounds: &mut impl Sounds,
    ) -> Option<&mut Channel> {
        let transmitter = self.transmitters.get_mut(key)?;
        let listeners: Vec<_> = self
            .receivers
            .iter()
            .filter(|(_, receiver)| receiver.hears(key, transmitter))
            .map(|(reference, receiver)| Listener {
                reference,
                is_pip_boy: reference == self.player,
                output: receiver.output,
            })
            .collect();
        if listeners.is_empty() {
            return None;
        }
        let channel = transmitter.channels.entry(scene.id).or_default();
        let is_voice = matches!(what, What::Voice(_));
        let mut first = None;
        for listener in listeners {
            let pair = channel.radios.entry(listener.reference).or_default();
            let (slot, output) =
                if is_voice { (&mut pair.voice, listener.voice_output()) } else { (&mut pair.music, listener.output) };
            if let Some(old) = alive(sounds, *slot) {
                sounds.end(old, self.settings.fade_time);
            }
            let sound = Play {
                what: first.map_or(what, What::Same),
                from: listener.place(),
                output,
                beginning: Beginning::Now,
            };
            *slot = sounds.play(&sound);
            if first.is_none() {
                first = *slot;
                channel.leader = Some(listener.reference);
            }
        }
        Some(channel)
    }

    /// Ends all that a scene sends.
    pub fn stop_scene(&mut self, scene: Link<Scene>, sounds: &mut impl Sounds) {
        for transmitter in self.transmitters.values_mut() {
            if let Some(channel) = transmitter.channels.remove(&scene.id) {
                channel.end(sounds);
            }
        }
    }

    /// Whether any radio plays what a transmitter sends.
    pub fn is_heard(&self, transmitter: ReferenceKey) -> bool {
        self.transmitters
            .get(transmitter)
            .is_some_and(|sender| self.receivers.values().any(|receiver| receiver.hears(transmitter, sender)))
    }

    fn channel(&self, scene: Link<Scene>, transmitter: ReferenceKey) -> Option<&Channel> {
        self.transmitters.get(transmitter)?.channels.get(&scene.id)
    }

    /// Whether music of a scene is heard or paused.
    pub fn has_music(&self, scene: Link<Scene>, transmitter: ReferenceKey, sounds: &impl Sounds) -> bool {
        self.channel(scene, transmitter).is_some_and(|channel| channel.has_music(sounds))
    }

    /// What the music of a scene is doing, also if it is about to begin.
    pub fn music_state(&self, scene: Link<Scene>, transmitter: ReferenceKey, sounds: &impl Sounds) -> MusicState {
        self.channel(scene, transmitter).map_or_else(MusicState::default, |channel| channel.music_state(sounds))
    }

    /// The music of a scene, if it has any.
    pub fn music(&self, scene: Link<Scene>, transmitter: ReferenceKey, sounds: &impl Sounds) -> Option<Link<Sound>> {
        self.channel(scene, transmitter)?.current_music(sounds)
    }

    /// How long the music of a scene takes, in milliseconds, or 0 without any.
    pub fn music_length(&self, scene: Link<Scene>, transmitter: ReferenceKey, sounds: &impl Sounds) -> u32 {
        self.channel(scene, transmitter).map_or(0, |channel| channel.music_length(sounds))
    }

    /// Lets time go by, in seconds: what is heard gets louder or quieter, stations are found and lost, and noise comes
    /// and goes.
    ///
    /// If a repeater is found before its source, [`Notice::Transmitter`] tells of the source that it is *not* heard. The
    /// original does so too, and scripts may have got used to it.
    pub fn update(&mut self, seconds: f32, world: &mut impl Surroundings, sounds: &mut impl Sounds) {
        self.searches = 0;
        let receivers: Vec<_> = self.receivers.keys().collect();
        for receiver in receivers {
            self.update_receiver(receiver, seconds, world, sounds);
        }
        let transmitters: Vec<_> = self.transmitters.keys().collect();
        for transmitter in transmitters {
            self.look_for(transmitter, world, sounds);
            self.update_channels(transmitter, sounds);
        }
        self.is_quiet = false;
    }

    fn update_receiver(
        &mut self,
        key: ReferenceKey,
        seconds: f32,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) {
        let Some(receiver) = self.receivers.get_mut(key) else { return };
        for reception in receiver.receptions.values_mut() {
            reception.next_check -= seconds;
        }
        if !receiver.is_on {
            return;
        }
        let noise_of_distance = match self.retune(key, world, sounds) {
            Some(station) => self.follow(key, station, world, sounds),
            None => 1.0,
        };
        let Some(receiver) = self.receivers.get_mut(key) else { return };
        let noise = if receiver.is_clear { 0.0 } else { (noise_of_distance + receiver.noise_beside).clamp(0.0, 1.0) };
        let volume = noise * receiver.volume;
        self.set_noise(key, volume, sounds);
    }

    /// Joins or leaves the transmitters of a station as they come into range or go out of it. Gives the noise that
    /// comes from their distance.
    fn follow(
        &mut self,
        key: ReferenceKey,
        station: f32,
        world: &mut impl Surroundings,
        sounds: &mut impl Sounds,
    ) -> f32 {
        let mut noise = 1.0_f32;
        let listener = self.listener(key);
        let Some(receiver) = self.receivers.get_mut(key) else { return noise };
        let mut meter = Meter {
            settings: &self.settings,
            repeaters: &self.repeaters,
            searches: &mut self.searches,
            world,
            player: self.player,
        };
        for (sender, transmitter) in &mut self.transmitters {
            if transmitter.frequency != station {
                continue;
            }
            let Some(details) = meter.world.station(sender) else { continue };
            let has_joined = receiver.receptions.get(sender).is_some_and(|reception| reception.has_joined);
            let heard = Heard { transmitter: sender, source: transmitter.source, station: details };
            let signal = meter.measure(key, &mut receiver.receptions, &heard);
            if has_joined != signal.is_in_range {
                for channel in transmitter.channels.values_mut() {
                    if has_joined {
                        channel.leave(key, sounds, self.settings.fade_time);
                    } else if let Some(listener) = &listener {
                        channel.join(listener, sounds);
                    }
                }
                if let Some(reception) = receiver.receptions.get_mut(sender) {
                    reception.has_joined = !has_joined;
                }
            }
            noise = noise.min(1.0 - signal.strength);
        }
        noise
    }

    /// Lets noise begin, go on or end.
    fn set_noise(&mut self, key: ReferenceKey, volume: f32, sounds: &mut impl Sounds) {
        let listener = self.listener(key);
        let (Some(receiver), Some(listener)) = (self.receivers.get_mut(key), listener) else { return };
        let fade_time = self.settings.fade_time;
        let noise = alive(sounds, receiver.noise);
        if volume <= 0.0 {
            receiver.noise = None;
            if let Some(noise) = noise {
                sounds.end(noise, fade_time);
            }
            return;
        }
        let noise = noise.or_else(|| {
            sounds.play(&Play {
                what: What::Noise,
                from: listener.place(),
                output: receiver.output,
                beginning: Beginning::Later,
            })
        });
        receiver.noise = noise;
        let waiting = noise.filter(|&noise| !sounds.is_playing(noise) && !sounds.is_paused(noise));
        if waiting.is_none() && receiver.noise_volume == volume {
            return;
        }
        receiver.noise_volume = volume;
        if let Some(noise) = noise {
            sounds.set_volume(noise, volume);
        }
        if let Some(noise) = waiting {
            sounds.fade_in(noise, fade_time);
        }
    }

    /// Sets volumes, lets music go on from the right moment, and drops what has ended.
    fn update_channels(&mut self, key: ReferenceKey, sounds: &mut impl Sounds) {
        let Some(transmitter) = self.transmitters.get_mut(key) else { return };
        for channel in transmitter.channels.values_mut() {
            let mut first_music = None;
            channel.radios.retain(|&radio, pair| {
                let (voice, music) = (alive(sounds, pair.voice), alive(sounds, pair.music));
                if voice.or(music).is_none() {
                    return false;
                }
                let volume = self
                    .receivers
                    .get(radio)
                    .and_then(|receiver| Some(receiver.volume * receiver.receptions.get(key)?.best.strength));
                if let Some(volume) = volume {
                    for sound in [voice, music].into_iter().flatten() {
                        sounds.set_volume(sound, volume);
                    }
                    first_music = first_music.or(music);
                }
                true
            });
            if let Some(music) = first_music {
                channel.catch_up(music, sounds);
            }
        }
        transmitter.channels.retain(|_, channel| !channel.radios.is_empty());
    }

    fn listener(&self, reference: ReferenceKey) -> Option<Listener> {
        let output = self.receivers.get(reference)?.output;
        Some(Listener { reference, is_pip_boy: reference == self.player, output })
    }

    /// Lets a receiver hear the station that is nearest to where its dial is set to, among those in range. Gives its
    /// frequency.
    fn retune(&mut self, key: ReferenceKey, world: &mut impl Surroundings, sounds: &mut impl Sounds) -> Option<f32> {
        let receiver = self.receivers.get_mut(key)?;
        let mut meter = Meter {
            settings: &self.settings,
            repeaters: &self.repeaters,
            searches: &mut self.searches,
            world,
            player: self.player,
        };
        let mut nearest = None;
        let mut least = f32::MAX;
        for (sender, transmitter) in &self.transmitters {
            let beside = receiver.beside(transmitter.frequency);
            if beside > self.settings.fuzzy_range || beside >= least {
                continue;
            }
            let Some(station) = meter.world.station(sender) else { continue };
            let heard = Heard { transmitter: sender, source: transmitter.source, station };
            if meter.measure(key, &mut receiver.receptions, &heard).is_in_range {
                (nearest, least) = (Some(transmitter.frequency), beside);
            }
        }
        self.tune_to(key, nearest, sounds);
        nearest
    }

    /// Lets a receiver hear this station from now on. It joins what others already hear of it.
    fn tune_to(&mut self, key: ReferenceKey, station: Option<f32>, sounds: &mut impl Sounds) {
        if self.receivers.get(key).is_none_or(|receiver| receiver.tuned_to == station) {
            return;
        }
        self.leave_channels(key, sounds);
        let listener = self.listener(key);
        let (Some(receiver), Some(listener)) = (self.receivers.get_mut(key), listener) else { return };
        receiver.tuned_to = station;
        receiver.set_noise_beside(&self.settings);
        for (sender, transmitter) in &mut self.transmitters {
            if !receiver.hears(sender, transmitter) {
                continue;
            }
            for channel in transmitter.channels.values_mut() {
                channel.join(&listener, sounds);
            }
            if let Some(reception) = receiver.receptions.get_mut(sender) {
                reception.has_joined = true;
            }
        }
    }

    /// Ends all sounds of a receiver that was turned off.
    fn silence(&mut self, key: ReferenceKey, sounds: &mut impl Sounds) {
        if let Some(receiver) = self.receivers.get_mut(key) {
            receiver.stop_noise(sounds);
        }
        self.tune_to(key, None, sounds);
    }

    /// Ends all that a receiver plays of stations.
    fn leave_channels(&mut self, key: ReferenceKey, sounds: &mut impl Sounds) {
        let Some(receiver) = self.receivers.get_mut(key) else { return };
        for (sender, transmitter) in &mut self.transmitters {
            for channel in transmitter.channels.values_mut() {
                channel.leave(key, sounds, 0);
            }
            if let Some(reception) = receiver.receptions.get_mut(sender) {
                reception.has_joined = false;
            }
        }
    }
}

/// Jobs of a frame that run side by side can share it.
const _: () = {
    const fn can_be_shared<T: Send + Sync>() {}
    can_be_shared::<Radio>();
};
