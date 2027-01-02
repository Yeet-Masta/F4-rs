//! A sound that plays, and what can be done with it.

use std::{sync::Arc, time::Duration};

use f4_forms::{
    Link,
    acoustics::EffectChain,
    sound::{SoundCategory, SoundFiles, SoundOutput},
};
use glam::Vec3;

use crate::{
    RATE,
    category::{Categories, MUTED},
    clip::{Clip, Tape},
    effect::Effect,
    fade::{AttenuationFade, VolumeFade, between},
    falloff::Falloff,
    loudness::{SILENCE, attenuation_of, total},
    space::{Listener, Place, brightness, directions, doppler},
    speakers::{Matrix, Speakers},
    voice::{Heard, Loudness, Voice},
};

/// How slow and how fast a sound can be.
const LIMITS: [f32; 2] = [1.0 / 1024.0, 2.0];

/// How a sound gets to the loudspeakers, as a [`SoundOutput`] says.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    output: SoundOutput,
    falloff: Option<Falloff>,
    effects: EffectChain,
}

impl Route {
    /// Prepares an output and the effects that it names.
    pub fn new(output: &SoundOutput, effects: Option<&EffectChain>) -> Self {
        let depends = output.flags & SoundOutput::DEPENDS_ON_DISTANCE != 0;
        Self {
            falloff: output.distance.as_ref().filter(|_| depends).map(Falloff::new),
            output: output.clone(),
            effects: effects.cloned().unwrap_or_default(),
        }
    }

    /// Whether it comes from where it is, and not from loudspeakers that the output names.
    fn has_direction(&self) -> bool {
        self.output.mode == 0
    }

    fn has(&self, flag: u32) -> bool {
        self.output.flags & flag != 0
    }
}

/// Whether a sound begins again, and how it ends then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    /// It plays once.
    #[default]
    Never,
    /// It repeats, and ends at once.
    Plain,
    /// It repeats. To end, it jumps to what is behind the part that repeats.
    JumpToEnding,
    /// It repeats. To end, it plays up to the end of that part, and then what is behind it.
    PlayToEnding,
}

impl Repeat {
    /// What the flags of [`SoundFiles`] say.
    pub fn from_flags(flags: u32) -> Self {
        match flags & SoundFiles::LOOPS {
            0x800 => Self::Plain,
            0x1000 => Self::JumpToEnding,
            0x2000 => Self::PlayToEnding,
            _ => Self::Never,
        }
    }
}

/// Which echo a sound has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surroundings {
    /// That of the place.
    #[default]
    Around,
    /// That inside a helmet, for the voice of the player.
    Helmet,
}

/// How a sound begins.
#[derive(Clone, Debug)]
pub struct Start {
    /// Whose volume it has.
    pub category: Option<Link<SoundCategory>>,
    /// How it gets to the loudspeakers. Without one it has no place and no echo.
    pub route: Option<Arc<Route>>,
    /// Where it is. Without a place, it is as loud everywhere.
    pub place: Option<Place>,
    /// Its volume, from 0 to 1.
    pub volume: f32,
    /// How much quieter it is, in hundredths of a decibel.
    pub attenuation: u16,
    /// How fast it is. Twice as fast is an octave higher.
    pub speed: f32,
    /// What decides if there are too many sounds. Those with a low number are kept.
    pub priority: u8,
    /// Whether it begins again at its end.
    pub repeat: Repeat,
    /// Its echo.
    pub surroundings: Surroundings,
    /// How long it takes until it has its volume.
    pub fade_in: Duration,
}

impl Default for Start {
    fn default() -> Self {
        Self {
            category: None,
            route: None,
            place: None,
            volume: 1.0,
            attenuation: 0,
            speed: 1.0,
            priority: 128,
            repeat: Repeat::Never,
            surroundings: Surroundings::Around,
            fade_in: Duration::ZERO,
        }
    }
}

/// What happens when a sound has faded out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// It is over.
    Stop,
    /// It waits until it is to go on.
    Pause,
}

/// A sound that plays, waits or stands still.
#[derive(Debug)]
pub struct Playing {
    voice: Voice,
    start: Start,
    /// How long it takes until the sound has come from where it is.
    delay: Duration,
    is_paused: bool,
    has_begun: bool,
    is_stopped: bool,
    volume_fade: Option<VolumeFade>,
    /// How much quieter it is because it fades in or out.
    faded: u16,
    fade: Option<(AttenuationFade, Option<Then>)>,
    category_change: Option<CategoryChange>,
    /// How fast it is because of its category.
    category_speed: f32,
    velocity: Vec3,
    /// How long ago it was put where it is.
    resting: Duration,
}

/// The way from the category that a sound had before.
#[derive(Clone, Copy, Debug)]
struct CategoryChange {
    before: Option<Link<SoundCategory>>,
    duration: Duration,
    elapsed: Duration,
}

/// What is the same for all sounds at one moment.
pub(crate) struct Moment<'a> {
    pub speakers: Speakers,
    pub listener: &'a Listener,
    pub categories: &'a Categories,
    pub speed_of_sound: f32,
}

/// What the way from a sound to the listener does to it.
struct Way {
    direct: Matrix,
    echo: f32,
    brightness: f32,
    attenuation: [u16; 2],
    doppler: f32,
}

impl Default for Way {
    /// Nothing is heard, and nothing else changes.
    fn default() -> Self {
        Self { direct: Matrix::default(), echo: 0.0, brightness: 1.0, attenuation: [0; 2], doppler: 1.0 }
    }
}

impl Playing {
    pub(crate) fn new(clip: Arc<Clip>, start: Start, moment: &Moment<'_>) -> Self {
        let delay = match (&start.route, start.place) {
            (Some(route), Some(place)) if route.has(SoundOutput::IS_DELAYED) => {
                let distance = place.heard_from(moment.listener).distance(moment.listener.position);
                Duration::try_from_secs_f32(distance / moment.speed_of_sound).unwrap_or_default()
            }
            _ => Duration::ZERO,
        };
        let fades_in = !start.fade_in.is_zero();
        let mut playing = Self {
            voice: Voice::new(Tape::new(clip, start.repeat != Repeat::Never)),
            delay,
            is_paused: false,
            has_begun: false,
            is_stopped: false,
            volume_fade: None,
            faded: if fades_in { MUTED } else { 0 },
            fade: fades_in.then(|| (AttenuationFade::new(MUTED, 0, start.fade_in), None)),
            category_change: None,
            category_speed: 1.0,
            velocity: Vec3::ZERO,
            resting: Duration::ZERO,
            start,
        };
        playing.prepare_effects();
        playing.follow_category(moment.categories);
        playing
    }

    fn prepare_effects(&mut self) {
        let channels = self.voice.tape().clip().channels();
        let effects = self.start.route.iter().flat_map(|route| &route.effects.effects);
        let effects = effects.map(|effect| Effect::new(effect, channels)).collect();
        self.voice.set_effects(effects);
    }

    /// Lets it stand still until [`Self::resume`].
    pub fn pause(&mut self) {
        self.is_paused = true;
    }

    /// Lets it go on. One that has faded out to pause is as loud as before.
    pub fn resume(&mut self) {
        self.is_paused = false;
        if self.fade.is_none() {
            self.faded = 0;
        }
    }

    /// Ends it at once.
    pub fn stop(&mut self) {
        self.is_stopped = true;
    }

    /// Ends it as its [`Repeat`] says. One that does not repeat any more, or has not begun, ends at once.
    pub fn finish(&mut self) {
        let at_once = match self.start.repeat {
            Repeat::Never | Repeat::Plain => return self.stop(),
            Repeat::JumpToEnding => true,
            Repeat::PlayToEnding => false,
        };
        if self.has_begun && !self.is_paused && self.voice.tape().repeats() {
            self.voice.stop_repeating(at_once);
        } else {
            self.stop();
        }
    }

    /// Makes it quieter and quieter, and then stops or pauses it.
    pub fn fade_out(&mut self, duration: Duration, then: Then) {
        self.fade = Some((AttenuationFade::new(self.faded, MUTED, duration), Some(then)));
    }

    /// Lets it go on and get louder up to its volume.
    pub fn fade_in(&mut self, duration: Duration) {
        self.is_paused = false;
        self.fade = Some((AttenuationFade::new(self.faded, 0, duration), None));
    }

    /// Its volume, from 0 to 1, without everything else that makes it quieter.
    pub fn volume(&self) -> f32 {
        self.start.volume
    }

    /// Changes its volume, and ends [`Self::fade_volume`].
    pub fn set_volume(&mut self, volume: f32) {
        self.volume_fade = None;
        self.start.volume = volume.clamp(SILENCE, 1.0);
    }

    /// Changes its volume slowly.
    pub fn fade_volume(&mut self, volume: f32, duration: Duration) {
        self.volume_fade = Some(VolumeFade::new(self.start.volume, volume.clamp(0.0, 1.0), duration));
    }

    /// Changes its volume slowly, leaves it there for a time, and goes back to what it was. If it does that already, it
    /// goes back to what it was before both.
    pub fn duck(&mut self, volume: f32, duration: Duration, stay: Duration, returning: Duration) {
        let before = self.volume_fade.as_ref().map_or(self.start.volume, VolumeFade::last_volume);
        let fade = VolumeFade::new(self.start.volume, volume.clamp(0.0, 1.0), duration);
        self.volume_fade = Some(fade.and_back(stay, returning, before));
    }

    /// Changes how much quieter it is, in hundredths of a decibel.
    pub fn set_attenuation(&mut self, attenuation: u16) {
        self.start.attenuation = attenuation;
    }

    /// Changes how fast it is.
    pub fn set_speed(&mut self, speed: f32) {
        self.start.speed = speed;
    }

    /// Changes which sounds it gives way to.
    pub fn set_priority(&mut self, priority: u8) {
        self.start.priority = priority;
    }

    /// Changes its echo.
    pub fn set_surroundings(&mut self, surroundings: Surroundings) {
        self.start.surroundings = surroundings;
    }

    pub(crate) fn surroundings(&self) -> Surroundings {
        self.start.surroundings
    }

    pub(crate) fn priority(&self) -> u8 {
        self.start.priority
    }

    /// Where it is.
    pub fn place(&self) -> Option<Place> {
        self.start.place
    }

    /// Puts it somewhere else. Its velocity follows from how long it was where it is.
    pub fn set_place(&mut self, place: Place) {
        if let (Some(Place::Point(from)), Place::Point(to)) = (self.start.place, place)
            && !self.resting.is_zero()
        {
            // The mean with the velocity before, as the original has it, so that it does not jump.
            self.velocity = ((to - from) / self.resting.as_secs_f32() + self.velocity) * 0.5;
        }
        self.start.place = Some(place);
        self.resting = Duration::ZERO;
    }

    /// Puts it into another category. Until the time is over, it is between the fades of both.
    pub fn set_category(&mut self, category: Option<Link<SoundCategory>>, duration: Duration) {
        if category != self.start.category {
            let before = self.start.category;
            self.category_change = Some(CategoryChange { before, duration, elapsed: Duration::ZERO });
            self.start.category = category;
        }
    }

    /// Whose volume it has.
    pub fn category(&self) -> Option<Link<SoundCategory>> {
        self.start.category
    }

    /// Changes how it gets to the loudspeakers.
    pub fn set_route(&mut self, route: Option<Arc<Route>>) {
        let is_same = match (&route, &self.start.route) {
            (Some(new), Some(old)) => new.effects == old.effects,
            (new, old) => new.is_none() && old.is_none(),
        };
        self.start.route = route;
        // The same effects go on, with the echoes that they have.
        if !is_same {
            self.prepare_effects();
        }
    }

    /// Goes to a time of the sound.
    pub fn seek(&mut self, time: Duration) {
        let rate = self.voice.tape().clip().rate();
        self.voice.go_to((time.as_secs_f64() * f64::from(rate)) as usize);
    }

    /// The time of the sound that is heard now.
    pub fn time(&self) -> Duration {
        Duration::from_secs_f64(self.voice.place() as f64 / f64::from(self.voice.tape().clip().rate()))
    }

    /// Whether it stands still because of [`Self::pause`] or a fade that ended with a pause.
    pub fn is_paused(&self) -> bool {
        self.is_paused
    }

    fn follow_category(&mut self, categories: &Categories) {
        if let Some(category) = self.start.category
            && !(self.has_begun && categories.keeps_speed(category))
        {
            self.category_speed = categories.speed(category);
        }
    }

    /// Lets time go by. Gives whether it is heard during that time if it has not ended.
    pub(crate) fn advance(&mut self, time: Duration, moment: &Moment<'_>) -> bool {
        self.resting += time;
        if self.is_still(moment.categories) {
            return !self.voice.is_silent();
        }
        if !self.delay.is_zero() {
            self.delay = self.delay.saturating_sub(time);
            return false;
        }
        self.follow_category(moment.categories);
        self.has_begun = true;
        if let Some(fade) = &mut self.volume_fade {
            fade.advance(time);
            self.start.volume = fade.volume();
            self.volume_fade = self.volume_fade.filter(|fade| !fade.is_over());
        }
        if let Some((fade, then)) = &mut self.fade {
            fade.advance(time);
            self.faded = fade.attenuation();
            if fade.is_over() {
                match then {
                    Some(Then::Stop) => self.is_stopped = true,
                    Some(Then::Pause) => self.is_paused = true,
                    None => {}
                }
                self.fade = None;
            }
        }
        if let Some(change) = &mut self.category_change {
            change.elapsed += time;
            if change.elapsed >= change.duration {
                self.category_change = None;
            }
        }
        true
    }

    /// Whether it does not go on now.
    fn is_still(&self, categories: &Categories) -> bool {
        self.is_paused || self.start.category.is_some_and(|category| categories.is_paused(category))
    }

    /// Whether nothing more of it is heard.
    pub(crate) fn is_over(&self) -> bool {
        self.voice.is_finished() || self.is_stopped && (self.voice.is_silent() || !self.has_begun)
    }

    pub(crate) fn voice_mut(&mut self) -> &mut Voice {
        &mut self.voice
    }

    /// How it is heard now.
    pub(crate) fn heard(&self, moment: &Moment<'_>) -> Heard {
        let clip = self.voice.tape().clip();
        let (channels, rate) = (clip.channels(), clip.rate());
        let Way { direct, echo, brightness, attenuation, doppler } = match &self.start.route {
            Some(route) => self.way(route, moment),
            None => Way { direct: moment.speakers.usual(channels), ..Way::default() },
        };

        let category = self.start.category.map_or(1.0, |category| moment.categories.volume(category));
        let category_attenuation = self.category_attenuation(moment.categories);
        let volume = total(
            self.start.volume * category,
            [self.start.attenuation, self.faded, category_attenuation].into_iter().chain(attenuation),
        );
        // The quietest that there is means nothing at all.
        let is_silent = self.is_stopped || self.is_still(moment.categories) || volume <= SILENCE;
        let volume = if is_silent { 0.0 } else { volume };
        // A place that is no number is heard from nowhere.
        let scaled = |level: f32| if level.is_finite() { level * volume } else { 0.0 };
        let speed = self.category_speed * self.start.speed * doppler;
        let speed = if speed.is_nan() { LIMITS[0] } else { speed.clamp(LIMITS[0], LIMITS[1]) };
        Heard {
            loudness: Loudness { direct: direct.map(|channel| channel.map(scaled)), echo: scaled(echo) },
            brightness,
            step: f64::from(rate) / f64::from(RATE) * f64::from(speed),
        }
    }

    /// What its route and its place do to it.
    fn way(&self, route: &Route, moment: &Moment<'_>) -> Way {
        const PERCENT: f32 = 0.01;
        let &Moment { speakers, listener, speed_of_sound, .. } = moment;
        let channels = self.voice.tape().clip().channels();
        let mut way = Way {
            direct: if route.has_direction() {
                speakers.usual(channels)
            } else {
                speakers.chosen(channels, &route.output)
            },
            echo: f32::from(route.output.reverb) * PERCENT,
            attenuation: [route.output.attenuation, 0],
            ..Way::default()
        };
        let (Some(falloff), Some(place)) = (&route.falloff, self.start.place) else { return way };

        let point = place.heard_from(listener);
        let distance = point.distance(listener.position);
        let volume = if distance < falloff.reach() { falloff.volume_at(distance) } else { 0.0 };
        if !route.has_direction() {
            way.attenuation[1] = attenuation_of(volume);
            return way;
        }
        let share = (distance / falloff.reach()).min(1.0);
        way.direct[..channels].fill(directions(speakers, listener, point).map(|level| level * volume));
        way.echo *= 1.0 - share;
        way.brightness = brightness(share);
        if route.has(SoundOutput::HAS_DOPPLER) {
            way.doppler = doppler(listener, point, self.velocity, speed_of_sound);
        }
        way
    }

    fn category_attenuation(&self, categories: &Categories) -> u16 {
        let of = |category: Option<_>| category.map_or(0, |category| categories.attenuation(category));
        let now = of(self.start.category);
        match self.category_change {
            Some(CategoryChange { before, duration, elapsed }) => {
                between(of(before).into(), now.into(), elapsed.div_duration_f32(duration)) as u16
            }
            None => now,
        }
    }
}
