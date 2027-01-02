//! What plays on the radio, and for whom.

use std::collections::BTreeMap;

use f4_forms::{
    Link,
    sound::{Sound, SoundOutput},
};
use f4_world::ReferenceKey;

/// The number of a sound that was begun, given by whoever plays it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SoundKey(pub u32);

/// Plays the sounds of radios.
///
/// A sound that ended is not there any more, and nothing happens to it. Times are in milliseconds.
pub trait Sounds {
    /// Begins a sound and gives its number, or nothing if that is not possible.
    fn play(&mut self, play: &Play<'_>) -> Option<SoundKey>;

    /// Whether a sound is there: playing, paused, or about to begin.
    fn is_there(&self, sound: SoundKey) -> bool;

    /// Whether a sound is heard.
    fn is_playing(&self, sound: SoundKey) -> bool;

    /// Whether a sound is paused.
    fn is_paused(&self, sound: SoundKey) -> bool;

    /// How long a sound takes, or 0 if that is not known yet.
    fn length(&self, sound: SoundKey) -> u32;

    /// Lets a sound go on from another moment, counted from its start.
    fn seek(&mut self, sound: SoundKey, time: u32);

    /// Sets how loud a sound is, from 0 to 1.
    fn set_volume(&mut self, sound: SoundKey, volume: f32);

    /// Lets a sound begin that was made [`Beginning::Later`], and get louder for so long.
    fn fade_in(&mut self, sound: SoundKey, time: u32);

    /// Lets a sound get quieter for so long, and then ends it. If that is 0, it ends at once.
    fn end(&mut self, sound: SoundKey, time: u32);
}

/// A sound that should begin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play<'a> {
    /// What is heard.
    pub what: What<'a>,
    /// The radio in the world from which it comes, or nothing for the Pip-Boy. They have different categories.
    pub from: Option<ReferenceKey>,
    /// How it sounds.
    pub output: Output,
    /// When it begins.
    pub beginning: Beginning,
}

/// What is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What<'a> {
    /// A song or another sound of the plugins.
    Sound(Link<Sound>),
    /// A file with a voice.
    Voice(&'a str),
    /// The same as this sound, always at the same moment.
    Same(SoundKey),
    /// The noise between stations.
    Noise,
}

/// How a radio sounds. All but the first are default objects of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Output {
    /// As a record says.
    Of(Link<SoundOutput>),
    /// As radios in the world do.
    WorldRadio,
    /// As the Pip-Boy does, for everything but voices.
    PipBoy,
    /// As voices from the Pip-Boy do.
    PipBoyVoice,
}

/// When a sound begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beginning {
    /// At once.
    Now,
    /// When it is told to, by [`Sounds::fade_in`] or, for [`What::Same`], by the sound that it follows.
    Later,
}

/// What one radio plays of a [`Channel`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pair {
    pub(super) voice: Option<SoundKey>,
    pub(super) music: Option<SoundKey>,
}

/// What a scene sends over a transmitter.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Channel {
    /// The sounds of each radio that plays it.
    pub(super) radios: BTreeMap<ReferenceKey, Pair>,
    /// The radio whose sounds the others follow.
    pub(super) leader: Option<ReferenceKey>,
    /// The music that began last.
    pub(super) music: Option<Link<Sound>>,
    /// How many seconds of the music are left when it begins, or 0 if it begins from the start.
    pub(super) left: f32,
    /// Whether nothing was heard yet of music that should have begun.
    pub(super) is_beginning: bool,
}

/// What a scene's music is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MusicState {
    /// Whether there is music: about to begin, playing or paused.
    pub is_there: bool,
    /// Whether it is paused.
    pub is_paused: bool,
}

/// The sound if it is still there.
pub(super) fn alive(sounds: &impl Sounds, sound: Option<SoundKey>) -> Option<SoundKey> {
    sound.filter(|&sound| sounds.is_there(sound))
}

impl Channel {
    /// Ends what a radio plays of it.
    pub(super) fn leave(&mut self, radio: ReferenceKey, sounds: &mut impl Sounds, fade_time: u32) {
        if let Some(Pair { voice, music }) = self.radios.remove(&radio) {
            for sound in [music, voice] {
                if let Some(sound) = alive(sounds, sound) {
                    sounds.end(sound, fade_time);
                }
            }
        }
    }

    /// Ends everything.
    pub(super) fn end(mut self, sounds: &mut impl Sounds) {
        while let Some((&radio, _)) = self.radios.first_key_value() {
            self.leave(radio, sounds, 0);
        }
    }

    /// The music of the leader, or of another radio if the leader has left.
    fn music_sound(&self, sounds: &impl Sounds) -> Option<SoundKey> {
        let leader = self.leader.and_then(|leader| self.radios.get(&leader));
        let pair = leader.or_else(|| self.radios.values().next())?;
        alive(sounds, pair.music)
    }

    pub(super) fn music_state(&self, sounds: &impl Sounds) -> MusicState {
        if self.is_beginning {
            return MusicState { is_there: true, is_paused: false };
        }
        let Some(music) = self.music_sound(sounds) else { return MusicState::default() };
        let is_paused = sounds.is_paused(music);
        MusicState { is_there: is_paused || sounds.is_playing(music), is_paused }
    }

    /// Whether music is heard or paused.
    pub(super) fn has_music(&self, sounds: &impl Sounds) -> bool {
        self.music_sound(sounds).is_some_and(|music| sounds.is_playing(music) || sounds.is_paused(music))
    }

    /// Which music there is, also if it is not heard yet.
    pub(super) fn current_music(&self, sounds: &impl Sounds) -> Option<Link<Sound>> {
        self.music_sound(sounds).and(self.music)
    }

    /// How long the music takes, in milliseconds.
    pub(super) fn music_length(&self, sounds: &impl Sounds) -> u32 {
        self.music_sound(sounds).map_or(0, |music| sounds.length(music))
    }

    /// Goes to the right moment once the music is heard.
    pub(super) fn catch_up(&mut self, music: SoundKey, sounds: &mut impl Sounds) {
        if !sounds.is_playing(music) {
            return;
        }
        self.is_beginning = false;
        if self.left > 0.0 {
            // More than fits is longer than any music, which then begins from its start.
            let left = (self.left * 1000.0) as u32;
            let time = sounds.length(music).saturating_sub(left);
            if time > 0 {
                sounds.seek(music, time);
            }
            self.left = 0.0;
        }
    }

    /// Lets a radio join what another one plays, and tells whether another one does.
    pub(super) fn join(&mut self, listener: &Listener, sounds: &mut impl Sounds) -> bool {
        let others = self.radios.iter().filter(|&(&other, _)| other != listener.reference);
        let playing = others
            .map(|(&other, pair)| (other, Pair { voice: alive(sounds, pair.voice), music: alive(sounds, pair.music) }));
        let Some((other, pair)) = playing.into_iter().find(|(_, pair)| *pair != Pair::default()) else { return false };
        self.leader = Some(other);
        let mut follow = |sound: Option<SoundKey>, output| {
            let sound = sound?;
            let is_heard = sounds.is_playing(sound) || sounds.is_paused(sound);
            let beginning = if is_heard { Beginning::Now } else { Beginning::Later };
            sounds.play(&Play { what: What::Same(sound), from: listener.place(), output, beginning })
        };
        let music = follow(pair.music, listener.output);
        let voice = follow(pair.voice, listener.voice_output());
        self.radios.insert(listener.reference, Pair { voice, music });
        true
    }
}

/// Whose sounds these are.
#[derive(Clone, Copy, Debug)]
pub(super) struct Listener {
    pub(super) reference: ReferenceKey,
    pub(super) is_pip_boy: bool,
    pub(super) output: Output,
}

impl Listener {
    pub(super) fn place(&self) -> Option<ReferenceKey> {
        (!self.is_pip_boy).then_some(self.reference)
    }

    pub(super) fn voice_output(&self) -> Output {
        if self.is_pip_boy { Output::PipBoyVoice } else { self.output }
    }
}
