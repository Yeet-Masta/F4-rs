//! The sounds of a weapon that somebody holds.
//!
//! A shot is heard with its echo. Shots that follow each other fast have one sound that goes on until the last one.

use f4_forms::{Link, sound::Sound, sound::SoundMapping};

/// What plays sounds. They follow the muzzle.
pub trait Speaker {
    /// Something that is played.
    type Voice: Copy + PartialEq;

    /// Gets a sound ready that is this far from whoever hears it. Nothing if it cannot be heard.
    fn prepare(&mut self, sound: Link<Sound>, distance: f32) -> Option<Self::Voice>;
    /// Plays a sound that is ready.
    fn play(&mut self, voice: Self::Voice);
    /// Lets a sound get silent within half a second, and ends it.
    fn fade_out(&mut self, voice: Self::Voice);
    /// Ends a sound at once.
    fn stop(&mut self, voice: Self::Voice);
    /// Forgets a sound, which ends it.
    fn release(&mut self, voice: Self::Voice);
    /// Whether the sound is still known.
    fn is_known(&self, voice: Self::Voice) -> bool;
    /// Whether one hears it now.
    fn is_playing(&self, voice: Self::Voice) -> bool;
    /// Whether it goes on until somebody ends it.
    fn is_endless(&self, voice: Self::Voice) -> bool;
}

/// What the sounds of a weapon depend on at a place and in a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hearing {
    /// How far the muzzle is from whoever hears it. 0 for the player's own weapon.
    pub distance: f32,
    /// How fast the time goes for whoever shoots: 1 is as usual.
    pub pace: f32,
    /// What kind of echo the place has.
    pub echo: u32,
    /// Whether the place is outdoors.
    pub is_outdoors: bool,
}

/// What is heard after a shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Echo {
    sound: Link<Sound>,
    /// Whether it is the one for outdoors. That comes only once the shots are over.
    is_tail: bool,
}

/// The sounds of the shots of one weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Firing<V> {
    shot: Option<V>,
    echo: Option<V>,
    last_shot: Option<V>,
    last_echo: Option<V>,
    /// Whether the echo waits until the shots are over.
    waits_for_end: bool,
}

impl<V> Default for Firing<V> {
    fn default() -> Self {
        Self { shot: None, echo: None, last_shot: None, last_echo: None, waits_for_end: false }
    }
}

/// The sound of a shot, and whether it is the one for slow time, which has no echo.
fn sound_of_shot(sounds: &SoundMapping, pace: f32) -> Option<(Link<Sound>, bool)> {
    match sounds.vats_sound {
        // A pace that is no number counts as slow.
        Some(slow) if pace.partial_cmp(&sounds.vats_threshold).is_none_or(|order| order.is_le()) => Some((slow, true)),
        _ => sounds.sound.map(|sound| (sound, false)),
    }
}

fn echo_of_shot(sounds: &SoundMapping, hearing: &Hearing) -> Option<Echo> {
    let here = sounds.indoor_tails.iter().find(|(kind, _)| *kind == hearing.echo).and_then(|(_, sound)| *sound);
    if let Some(sound) = here {
        return Some(Echo { sound, is_tail: false });
    }
    let sound = sounds.outdoor_tail.filter(|_| hearing.is_outdoors)?;
    Some(Echo { sound, is_tail: true })
}

impl<V: Copy + PartialEq> Firing<V> {
    /// Plays the sounds of one shot. `is_endless` says whether a sound goes on by its record.
    pub fn play<S: Speaker<Voice = V>>(
        &mut self,
        sounds: &SoundMapping,
        hearing: &Hearing,
        is_endless: impl FnOnce(Link<Sound>) -> bool,
        speaker: &mut S,
    ) {
        let Some((sound, is_slow)) = sound_of_shot(sounds, hearing.pace) else { return };
        let echo = if is_slow { None } else { Some(echo_of_shot(sounds, hearing)) };
        if is_endless(sound) {
            if !self.shot.is_some_and(|shot| speaker.is_known(shot)) {
                self.shot = speaker.prepare(sound, hearing.distance);
            }
            if let Some(echo) = echo
                && !self.echo.is_some_and(|echo| speaker.is_known(echo))
            {
                self.prepare_echo(echo, hearing, speaker);
            }
            if !self.shot.is_some_and(|shot| speaker.is_playing(shot)) {
                self.play_shot(speaker);
            }
            if is_slow {
                self.end_last_echo(speaker);
            } else if !self.waits_for_end && !self.echo.is_some_and(|echo| speaker.is_playing(echo)) {
                self.play_echo(speaker);
            }
            return;
        }

        self.shot = speaker.prepare(sound, hearing.distance);
        if let Some(echo) = echo {
            self.prepare_echo(echo, hearing, speaker);
        }
        self.play_shot(speaker);
        if is_slow {
            self.end_last_echo(speaker);
        } else {
            self.play_echo(speaker);
        }
        self.shot = None;
        self.echo = None;
    }

    /// Ends the sound of shots that follow each other. Their echo outdoors begins then.
    pub fn stop<S: Speaker<Voice = V>>(&mut self, speaker: &mut S) {
        let Some(shot) = self.shot.filter(|&shot| speaker.is_playing(shot) && speaker.is_endless(shot)) else { return };
        speaker.stop(shot);
        self.shot = None;
        let Some(echo) = self.echo.take() else { return };
        if self.waits_for_end {
            if let Some(last) = self.last_echo {
                speaker.fade_out(last);
            }
            speaker.play(echo);
            self.last_echo = Some(echo);
        } else {
            speaker.stop(echo);
        }
    }

    fn prepare_echo<S: Speaker<Voice = V>>(&mut self, echo: Option<Echo>, hearing: &Hearing, speaker: &mut S) {
        self.waits_for_end = echo.is_some_and(|echo| echo.is_tail);
        if let Some(echo) = echo {
            self.echo = speaker.prepare(echo.sound, hearing.distance);
        }
    }

    fn play_shot<S: Speaker<Voice = V>>(&mut self, speaker: &mut S) {
        replace(self.shot, &mut self.last_shot, speaker);
    }

    fn play_echo<S: Speaker<Voice = V>>(&mut self, speaker: &mut S) {
        replace(self.echo, &mut self.last_echo, speaker);
    }

    /// Ends the echo of an earlier shot, which goes on by itself otherwise.
    fn end_last_echo<S: Speaker<Voice = V>>(&mut self, speaker: &mut S) {
        if let Some(echo) = self.last_echo.take() {
            speaker.fade_out(echo);
        }
    }
}

/// Plays a sound, and ends the one before it.
fn replace<S: Speaker>(voice: Option<S::Voice>, last: &mut Option<S::Voice>, speaker: &mut S) {
    let Some(voice) = voice else { return };
    if let Some(last) = *last {
        speaker.fade_out(last);
    }
    speaker.play(voice);
    *last = Some(voice);
}

/// The sound of a weapon that is out while nothing happens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hum<V>(Option<V>);

impl<V> Default for Hum<V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<V: Copy + PartialEq> Hum<V> {
    /// Begins to hum if the weapon does not do so already.
    pub fn start<S: Speaker<Voice = V>>(&mut self, sound: Link<Sound>, distance: f32, speaker: &mut S) {
        let voice = match self.0.filter(|&voice| speaker.is_known(voice)) {
            Some(voice) => Some(voice),
            None => speaker.prepare(sound, distance),
        };
        if voice.is_some_and(|voice| speaker.is_playing(voice)) {
            return;
        }
        if let Some(voice) = voice {
            speaker.play(voice);
        }
        self.0 = voice;
    }

    /// Begins anew, as the sound can depend on how many rounds there are.
    pub fn renew<S: Speaker<Voice = V>>(&mut self, sound: Option<Link<Sound>>, distance: f32, speaker: &mut S) {
        if let Some(voice) = self.0.take() {
            speaker.release(voice);
        }
        if let Some(sound) = sound {
            self.start(sound, distance, speaker);
        }
    }

    /// Ends it, at once or within half a second.
    pub fn stop<S: Speaker<Voice = V>>(&mut self, at_once: bool, speaker: &mut S) {
        let Some(voice) = self.0.take() else { return };
        if speaker.is_playing(voice) && !at_once {
            speaker.fade_out(voice);
        } else {
            speaker.release(voice);
        }
    }
}
