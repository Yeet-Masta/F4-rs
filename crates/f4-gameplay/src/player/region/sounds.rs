//! The sounds of regions around the player: wind that goes on, and birds now and then.

use f4_core::{random::Random, settings::settings};
use f4_forms::{Link, region::RegionSound, sound::Sound};
use glam::Vec3;

settings! {
    /// How the sounds of regions are played.
    pub struct SoundSettings {
        /// Whether there are any.
        are_on: bool = Ini("bRegionSoundsEnabled:Audio", true),
        /// How many begin at a time at most.
        most_at_once: u32 = Ini("uRegionSoundsAllowedPerUpdate:Audio", 1),
        /// How far from the listener they are at least, to the east or west and to the north or south.
        distance: f32 = Ini("fRegionRandomSoundPlacementBase:Audio", 100.0),
        /// How far to the east or west they are at most.
        greatest_distance: f32 = Ini("fRegionSoundPlacementRandomOffset:Audio", 650.0),
        /// How far above the listener they are.
        height: f32 = Ini("fRegionSoundPlacementZOffset:Audio", 256.0),
        /// How many seconds a lasting sound needs to become as loud as it is.
        fade_in: f32 = Ini("fRegionLoopFadeInTime:Audio", 6.0),
        /// How many seconds it needs to end.
        fade_out: f32 = Ini("fRegionLoopFadeOutTime:Audio", 8.0),
    }
}

/// What the player of sounds has to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundOrder {
    /// A lasting sound begins, and becomes louder.
    Begin {
        /// Which one.
        sound: Link<Sound>,
        /// For so many seconds.
        seconds: f32,
    },
    /// A lasting sound becomes quieter and ends.
    End {
        /// Which one.
        sound: Link<Sound>,
        /// After so many seconds.
        seconds: f32,
    },
    /// A sound is heard once from a place.
    Play {
        /// Which one.
        sound: Link<Sound>,
        /// From where.
        from: Vec3,
    },
}

/// Who knows what can be heard.
pub trait Speaker {
    /// Whether a sound could be played so far from the listener.
    fn can_play(&self, sound: Link<Sound>, distance: f32) -> bool;
    /// Whether a lasting sound can be heard now.
    fn is_playing(&self, sound: Link<Sound>) -> bool;
    /// Where the listener is.
    fn listener(&self) -> Vec3;
}

/// The lasting sounds of regions that are played.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionSounds {
    lasting: Vec<Link<Sound>>,
    /// When the sounds were chosen last, in milliseconds.
    last: u64,
}

impl RegionSounds {
    /// The lasting sounds that are played.
    pub fn lasting(&self) -> &[Link<Sound>] {
        &self.lasting
    }

    /// Looks what is heard now, twice a second.
    ///
    /// `sounds` are those of the region that the acoustic space around the player names, or else those of the
    /// [regions](super::PlayerRegions) that they are in. `weather` has the flags of the weather, and `now` is in
    /// milliseconds since any moment.
    pub fn go_on(
        &mut self,
        now: u64,
        sounds: &[RegionSound],
        weather: Option<u8>,
        settings: &SoundSettings,
        speaker: &impl Speaker,
        dice: &mut Random,
    ) -> Vec<SoundOrder> {
        /// How many milliseconds are between two looks.
        const PAUSE: u64 = 500;
        /// How long the sounds need to end if the player comes to where there are none.
        const SHORT_FADE: f32 = 0.3;

        if !settings.are_on {
            return Vec::new();
        }
        if sounds.is_empty() {
            return self.lasting.drain(..).map(|sound| SoundOrder::End { sound, seconds: SHORT_FADE }).collect();
        }
        if now.wrapping_sub(self.last) <= PAUSE {
            return Vec::new();
        }
        self.last = now;

        let mut orders = Vec::new();
        let mut left = settings.most_at_once;
        for entry in sounds {
            let Some(sound) = entry.sound else { continue };
            let can_play = speaker.can_play(sound, settings.distance) && is_heard_in(entry, weather);
            let place = self.lasting.iter().position(|&lasting| lasting == sound);
            if entry.chance >= 1.0 {
                match place {
                    None if can_play && left > 0 => {
                        self.lasting.push(sound);
                        orders.push(SoundOrder::Begin { sound, seconds: settings.fade_in });
                        left -= 1;
                    }
                    Some(place) if !can_play && speaker.is_playing(sound) => {
                        self.lasting.remove(place);
                        orders.push(SoundOrder::End { sound, seconds: settings.fade_out });
                    }
                    _ => {}
                }
            } else if can_play && left > 0 && is_chosen(entry, dice) {
                orders.push(SoundOrder::Play { sound, from: somewhere_near(speaker.listener(), settings, dice) });
                left -= 1;
            }
        }
        let is_here = |sound: &Link<Sound>| sounds.iter().any(|entry| entry.sound == Some(*sound));
        let gone = self.lasting.extract_if(.., |sound| !is_here(sound));
        orders.extend(gone.map(|sound| SoundOrder::End { sound, seconds: settings.fade_out }));
        orders
    }
}

/// Whether a sound fits to the weather. In weather of no kind, every sound does.
fn is_heard_in(entry: &RegionSound, weather: Option<u8>) -> bool {
    /// The flags of a sound that stand for kinds of weather: pleasant, cloudy, rainy and snow.
    const WEATHERS: u32 = 0xf;
    weather.is_none_or(|weather| weather == 0 || u32::from(weather) & entry.flags & WEATHERS != 0)
}

/// Whether a sound that is heard now and then is heard now. Its chance is for a second.
fn is_chosen(entry: &RegionSound, dice: &mut Random) -> bool {
    const SECONDS_BETWEEN_LOOKS: f32 = 0.5;
    dice.unit() <= SECONDS_BETWEEN_LOOKS * entry.chance
}

/// A place around the listener.
///
/// The original chooses how far it is to the east or west, but it is always as far to the north or south as it has to be
/// at least. That is most likely a mistake, as it gives the same number twice.
fn somewhere_near(listener: Vec3, settings: &SoundSettings, dice: &mut Random) -> Vec3 {
    let mut offset = |greatest: f32| {
        let distance = dice.between_any_order(settings.distance, greatest);
        if dice.number() < u32::MAX / 2 { -distance } else { distance }
    };
    let (east, north) = (offset(settings.greatest_distance), offset(settings.distance));
    listener + Vec3::new(east, north, settings.height)
}
