//! Made-up loudspeakers, the same for the game and for us: they only count how long each sound has been playing, and
//! note what happens to it.

use f4_gameplay::radio::{Beginning, Output, Play, SoundKey, Sounds, What};
use f4_world::ReferenceKey;
use slotmap::SecondaryMap;

/// What a sound plays.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// A sound of the plugins, by its number.
    Sound(u32),
    /// A file with a voice.
    Voice(String),
    /// The same as another one.
    Same(u32),
    Noise,
}

/// How it sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    Of(u32),
    WorldRadio,
    PipBoy,
    PipBoyVoice,
}

/// What happened to a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Begun,
    FadedIn(u32),
    Volume(u32),
    Seek(u32),
    Ended(u32),
}

/// A sound, and all that happened to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub content: Content,
    /// The place of the radio, or nothing for the Pip-Boy.
    pub from: Option<usize>,
    pub model: Option<Model>,
    pub is_pip_boy: bool,
    pub events: Vec<Event>,
    is_there: bool,
    /// Frames until it is heard.
    delay: u32,
    /// In milliseconds.
    time: f32,
    length: u32,
}

/// All sounds of one side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Speakers {
    pub made: Vec<Made>,
    /// Whether all sounds are paused.
    pub are_paused: bool,
    /// Every so many sounds, one cannot be played. With 0, all can.
    pub failing: u32,
    asked: u32,
}

/// The number that the game has for no sound.
pub const NONE: u32 = u32::MAX;

impl Speakers {
    pub fn new(failing: u32) -> Self {
        Self { failing, ..Self::default() }
    }

    /// Makes a sound, which does not begin yet.
    pub fn make(&mut self, content: Content) -> Option<u32> {
        self.asked += 1;
        if self.failing != 0 && self.asked.is_multiple_of(self.failing) {
            return None;
        }
        let number = self.made.len() as u32;
        let (length, time) = match &content {
            // Those of the plugins are as long as songs are.
            Content::Sound(id) => (id.wrapping_mul(7919) % if *id < 0x800 { 9000 } else { 300_000 }, 0.0),
            Content::Voice(file) => (file.len() as u32 * 300, 0.0),
            Content::Same(other) => (self.made[*other as usize].length, self.made[*other as usize].time),
            Content::Noise => (u32::MAX, 0.0),
        };
        self.made.push(Made {
            content,
            from: None,
            model: None,
            is_pip_boy: false,
            events: Vec::new(),
            is_there: true,
            delay: number % 3,
            time,
            length,
        });
        Some(number)
    }

    fn sound(&self, number: u32) -> Option<&Made> {
        self.made.get(number as usize).filter(|sound| sound.is_there)
    }

    pub fn note(&mut self, number: u32, event: Event) {
        let Some(sound) = self.made.get_mut(number as usize).filter(|sound| sound.is_there) else { return };
        sound.events.push(event);
        match event {
            Event::Seek(time) => sound.time = time as f32,
            Event::Ended(_) => sound.is_there = false,
            Event::Begun | Event::FadedIn(_) | Event::Volume(_) => {}
        }
    }

    pub fn is_valid(&self, number: u32) -> bool {
        self.sound(number).is_some()
    }

    fn is_begun(&self, number: u32) -> bool {
        self.sound(number).is_some_and(|sound| {
            sound.delay == 0 && sound.events.iter().any(|event| matches!(event, Event::Begun | Event::FadedIn(_)))
        })
    }

    pub fn is_heard(&self, number: u32) -> bool {
        !self.are_paused && self.is_begun(number)
    }

    pub fn is_held(&self, number: u32) -> bool {
        self.are_paused && self.is_begun(number)
    }

    pub fn length_of(&self, number: u32) -> u32 {
        self.sound(number).map_or(0, |sound| sound.length)
    }

    /// Lets time go by.
    pub fn advance(&mut self, seconds: f32) {
        if self.are_paused {
            return;
        }
        for sound in self.made.iter_mut().filter(|sound| sound.is_there) {
            if !sound.events.iter().any(|event| matches!(event, Event::Begun | Event::FadedIn(_))) {
                continue;
            }
            if sound.delay > 0 {
                sound.delay -= 1;
                continue;
            }
            sound.time += seconds * 1000.0;
            sound.is_there = sound.time < sound.length as f32;
        }
    }
}

/// Our side of the loudspeakers, with the place of each reference.
pub struct Ours<'a> {
    pub speakers: &'a mut Speakers,
    pub places: &'a SecondaryMap<ReferenceKey, usize>,
}

impl Sounds for Ours<'_> {
    fn play(&mut self, play: &Play<'_>) -> Option<SoundKey> {
        let number = self.speakers.make(match play.what {
            What::Sound(sound) => Content::Sound(sound.id.0),
            What::Voice(file) => Content::Voice(file.to_owned()),
            What::Same(sound) => Content::Same(sound.0),
            What::Noise => Content::Noise,
        })?;
        let made = &mut self.speakers.made[number as usize];
        made.from = play.from.map(|from| self.places[from]);
        made.is_pip_boy = play.from.is_none();
        made.model = Some(match play.output {
            Output::Of(output) => Model::Of(output.id.0),
            Output::WorldRadio => Model::WorldRadio,
            Output::PipBoy => Model::PipBoy,
            Output::PipBoyVoice => Model::PipBoyVoice,
        });
        if play.beginning == Beginning::Now {
            self.speakers.note(number, Event::Begun);
        }
        Some(SoundKey(number))
    }

    fn is_there(&self, sound: SoundKey) -> bool {
        self.speakers.is_valid(sound.0)
    }

    fn is_playing(&self, sound: SoundKey) -> bool {
        self.speakers.is_heard(sound.0)
    }

    fn is_paused(&self, sound: SoundKey) -> bool {
        self.speakers.is_held(sound.0)
    }

    fn length(&self, sound: SoundKey) -> u32 {
        self.speakers.length_of(sound.0)
    }

    fn seek(&mut self, sound: SoundKey, time: u32) {
        self.speakers.note(sound.0, Event::Seek(time));
    }

    fn set_volume(&mut self, sound: SoundKey, volume: f32) {
        self.speakers.note(sound.0, Event::Volume(volume.to_bits()));
    }

    fn fade_in(&mut self, sound: SoundKey, time: u32) {
        self.speakers.note(sound.0, Event::FadedIn(time));
    }

    fn end(&mut self, sound: SoundKey, time: u32) {
        self.speakers.note(sound.0, Event::Ended(time));
    }
}
