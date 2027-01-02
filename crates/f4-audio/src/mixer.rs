//! Many sounds at once, as one.

use std::{cmp::Reverse, collections::HashSet, sync::Arc, time::Duration};

use f4_forms::acoustics;
use glam::Vec3;
use slotmap::{SlotMap, new_key_type};

use crate::{
    Error,
    category::Categories,
    clip::Clip,
    effect::Frame,
    playing::{Moment, Playing, Start, Surroundings},
    reverb::Reverb,
    space::Listener,
    speakers::Speakers,
    voice::{Heard, Loudness, Mixed},
};

/// How many samples for each loudspeaker the mixer makes in a second.
pub const RATE: u32 = 48_000;

/// How many samples are made at once. All volumes and places are worked out once for that many.
const BLOCK: usize = 480;

/// How long [`BLOCK`] takes.
const BLOCK_TIME: Duration = Duration::from_millis(10);

new_key_type! {
    /// A sound that a [`Mixer`] plays. It stays valid until the sound is over.
    pub struct SoundKey;
}

/// Plays many sounds at once.
///
/// It knows no device and no clock: [`Self::render`] gives the samples that come next, and time goes by as they do.
#[derive(Debug)]
pub struct Mixer {
    /// The volumes of all categories.
    pub categories: Categories,
    /// The factor for the volume of everything.
    pub volume: f32,
    /// How fast sound is, in game units in a second. At first, this is what `fSpeedOfSoundDefault` says if no file
    /// changes it.
    pub speed_of_sound: f32,
    /// How many sounds can be heard at once. If there are more, those with a low priority number are kept, and of
    /// those with the same number the ones with the greatest volume. The others go on without being heard.
    pub limit: usize,
    speakers: Speakers,
    listener: Listener,
    /// How long ago the listener was put where they are.
    resting: Duration,
    sounds: SlotMap<SoundKey, Playing>,
    /// By [`Surroundings`].
    echoes: [Option<Reverb>; 2],
    /// Samples that are ready, and how many of them were taken.
    block: Vec<f32>,
    taken: usize,
    errors: Vec<Error>,
}

const _: () = {
    const fn is_send<T: Send>() {}
    // The thread that asks for samples can own it.
    is_send::<Mixer>();
};

impl Mixer {
    /// How many sounds can be heard at once if nobody changes [`Self::limit`].
    pub const USUAL_LIMIT: usize = 128;

    /// A mixer without sounds.
    pub fn new(speakers: Speakers, categories: Categories) -> Self {
        Self {
            categories,
            volume: 1.0,
            speed_of_sound: 10_000.0,
            limit: Self::USUAL_LIMIT,
            speakers,
            listener: Listener::default(),
            resting: Duration::ZERO,
            sounds: SlotMap::with_key(),
            echoes: [None, None],
            block: Vec::new(),
            taken: 0,
            errors: Vec::new(),
        }
    }

    /// The loudspeakers that it makes samples for.
    pub fn speakers(&self) -> Speakers {
        self.speakers
    }

    /// Begins a sound. It is heard with the next samples that are made.
    pub fn play(&mut self, clip: Arc<Clip>, start: Start) -> SoundKey {
        let playing = Playing::new(clip, start, &self.moment());
        self.sounds.insert(playing)
    }

    /// A sound that is not over yet.
    pub fn sound(&self, key: SoundKey) -> Option<&Playing> {
        self.sounds.get(key)
    }

    /// A sound that is not over yet, to change it.
    pub fn sound_mut(&mut self, key: SoundKey) -> Option<&mut Playing> {
        self.sounds.get_mut(key)
    }

    /// How a sound is heard now. One that gives way to others is heard as if it did not.
    pub fn heard(&self, key: SoundKey) -> Option<Heard> {
        self.sounds.get(key).map(|sound| sound.heard(&self.moment()))
    }

    /// How many sounds are not over yet.
    pub fn count(&self) -> usize {
        self.sounds.len()
    }

    /// Who hears the sounds.
    pub fn listener(&self) -> &Listener {
        &self.listener
    }

    /// Puts the listener somewhere. Their velocity follows from how long they were where they are. `front` and `top`
    /// are unit vectors.
    pub fn listen_from(&mut self, position: Vec3, front: Vec3, top: Vec3) {
        let velocity = if self.resting.is_zero() {
            self.listener.velocity
        } else {
            (position - self.listener.position) / self.resting.as_secs_f32()
        };
        self.listener = Listener { position, front, top, velocity };
        self.resting = Duration::ZERO;
    }

    /// Goes over to the echo of another place. The first one is there at once.
    pub fn set_echo(&mut self, surroundings: Surroundings, room: &acoustics::Reverb, duration: Duration) {
        match &mut self.echoes[surroundings as usize] {
            Some(echo) => echo.change_to(room, duration),
            echo => *echo = Some(Reverb::new(room)),
        }
    }

    /// What was wrong with sounds that ended too early since the last call.
    pub fn take_errors(&mut self) -> Vec<Error> {
        std::mem::take(&mut self.errors)
    }

    /// Makes the next samples, from -1 to 1. Those of all loudspeakers for one moment follow each other.
    ///
    /// It makes no difference whether one asks for many samples at once or for a few again and again, as long as
    /// nothing changes in between. What changes is heard after 10 milliseconds at most.
    pub fn render(&mut self, samples: &mut [f32]) {
        for sample in samples {
            if self.taken == self.block.len() {
                self.make_block();
            }
            *sample = self.block[self.taken];
            self.taken += 1;
        }
    }

    fn moment(&self) -> Moment<'_> {
        Moment {
            speakers: self.speakers,
            listener: &self.listener,
            categories: &self.categories,
            speed_of_sound: self.speed_of_sound,
        }
    }

    /// Makes [`BLOCK`] samples for each loudspeaker.
    fn make_block(&mut self) {
        let speakers = self.speakers.count();
        self.taken = 0;
        self.block.clear();
        self.block.resize(BLOCK * speakers, 0.0);
        self.categories.advance(BLOCK_TIME);
        self.resting += BLOCK_TIME;

        let mut wet: [Vec<Frame>; 2] = Default::default();
        wet.iter_mut().for_each(|frames| frames.resize(BLOCK, [0.0; 2]));
        self.add_sounds(&mut wet);
        self.sounds.retain(|_, sound| !sound.is_over());

        let mut echoes = vec![[0.0; 2]; BLOCK];
        for (echo, wet) in self.echoes.iter_mut().zip(&wet) {
            let Some(echo) = echo else { continue };
            echo.advance(BLOCK_TIME);
            if !echo.is_silent() || wet.iter().any(|frame| *frame != [0.0; 2]) {
                echo.add(wet, &mut echoes);
            }
        }
        for (samples, [left, right]) in self.block.chunks_exact_mut(speakers).zip(echoes) {
            match samples {
                [one] => *one += (left + right) * 0.5,
                [first, second, ..] => {
                    *first += left;
                    *second += right;
                }
                [] => {}
            }
        }
        for sample in &mut self.block {
            *sample = (*sample * self.volume).clamp(-1.0, 1.0);
        }
    }

    /// Adds the next samples of all sounds that are heard, and lets the others go on.
    fn add_sounds(&mut self, wet: &mut [Vec<Frame>; 2]) {
        let Self { sounds, block, errors, .. } = self;
        let moment = Moment {
            speakers: self.speakers,
            listener: &self.listener,
            categories: &self.categories,
            speed_of_sound: self.speed_of_sound,
        };

        let mut audible = Vec::new();
        for (key, sound) in &mut *sounds {
            if sound.advance(BLOCK_TIME, &moment) {
                audible.push((key, sound.heard(&moment)));
            }
        }
        let mut order: Vec<_> = audible.iter().filter(|(_, heard)| !heard.loudness.is_silent()).collect();
        let mut left_out = HashSet::new();
        if order.len() > self.limit {
            order.sort_by_key(|(key, heard)| {
                let priority = sounds.get(*key).map_or(u8::MAX, Playing::priority);
                // No volume is negative, so that the order of the bits is that of the numbers.
                (priority, Reverse(heard.loudness.greatest().to_bits()))
            });
            left_out.extend(order[self.limit..].iter().map(|(key, _)| *key));
        }

        for (key, mut heard) in audible {
            let Some(sound) = sounds.get_mut(key) else { continue };
            if left_out.contains(&key) {
                heard.loudness = Loudness::default();
            }
            let echo = &mut wet[sound.surroundings() as usize];
            let voice = sound.voice_mut();
            // One that was heard gets quiet before it goes on without a sound.
            if heard.loudness.is_silent() && voice.is_silent() {
                voice.pass(BLOCK, heard.step);
                continue;
            }
            let mixed = Mixed { speakers: self.speakers.count(), direct: block, echo };
            if let Err(error) = voice.add(&heard, mixed) {
                errors.push(error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::sound::{Coding, Sound};
    use f4_forms::{
        Link,
        form::FormId,
        sound::{DistanceCurve, SoundCategory, SoundOutput},
    };

    use super::*;
    use crate::{Repeat, Route, Samples, Then, category::Scope, space::Place};

    /// A mono sound in which all samples are the same, at the rate of the mixer.
    fn steady(level: f32, length: usize) -> Arc<Clip> {
        let data: Vec<u8> = (0..length).flat_map(|_| ((level * 32_768.0) as i16).to_le_bytes()).collect();
        let sound = Sound {
            coding: Coding::Plain(16),
            channels: 1,
            rate: RATE,
            bytes_per_second: RATE * 2,
            block: 2,
            repeat: None,
            marks: Vec::new(),
            data: &data,
        };
        Clip::from_samples(Samples::decode(&sound).unwrap(), Vec::new()).unwrap()
    }

    fn mixer() -> Mixer {
        Mixer::new(Speakers::Stereo, Categories::default())
    }

    /// The last sample on the left and on the right after a number of blocks.
    fn after(mixer: &mut Mixer, blocks: usize) -> [f32; 2] {
        let mut samples = vec![0.0; BLOCK * 2 * blocks];
        mixer.render(&mut samples);
        [samples[samples.len() - 2], samples[samples.len() - 1]]
    }

    fn is_close(heard: [f32; 2], expected: [f32; 2]) -> bool {
        heard.iter().zip(expected).all(|(heard, expected)| (heard - expected).abs() < 2e-3)
    }

    const REPEATING: Start = Start {
        category: None,
        route: None,
        place: None,
        volume: 1.0,
        attenuation: 0,
        speed: 1.0,
        priority: 128,
        repeat: Repeat::Plain,
        surroundings: Surroundings::Around,
        fade_in: Duration::ZERO,
    };

    #[test]
    fn sounds_add_up_from_the_first_sample_to_the_last() {
        let mut mixer = mixer();
        mixer.play(steady(0.25, 1000), Start::default());
        mixer.play(steady(0.5, 500), Start { attenuation: 602, ..Start::default() });
        let mut samples = [0.0; 2400];
        mixer.render(&mut samples);
        let at = |index: usize| [samples[index * 2], samples[index * 2 + 1]];
        assert!(is_close(at(0), [0.5; 2]) && is_close(at(498), [0.5; 2]), "{:?}", at(0));
        assert!(is_close(at(502), [0.25; 2]) && is_close(at(998), [0.25; 2]));
        assert_eq!(at(1002), [0.0; 2]);
        assert_eq!(mixer.count(), 0);
    }

    #[test]
    fn it_makes_no_difference_how_many_samples_one_asks_for() {
        let play = |sizes: &[usize]| {
            let mut mixer = mixer();
            mixer.play(steady(0.5, 3000), Start { fade_in: Duration::from_millis(30), ..Start::default() });
            let mut all = vec![0.0; 9600];
            let mut left = &mut all[..];
            for &size in sizes.iter().cycle() {
                let (now, later) = left.split_at_mut(size.min(left.len()));
                mixer.render(now);
                if later.is_empty() {
                    break;
                }
                left = later;
            }
            all
        };
        assert_eq!(play(&[9600]), play(&[1, 7, 1023, 960]));
    }

    #[test]
    fn too_loud_sounds_are_cut_off() {
        let mut mixer = mixer();
        for _ in 0..3 {
            mixer.play(steady(0.9, 1000), Start::default());
        }
        assert_eq!(after(&mut mixer, 1), [1.0; 2]);
    }

    #[test]
    fn a_sound_pauses_goes_on_and_stops() {
        let mut mixer = mixer();
        let key = mixer.play(steady(0.5, 100), REPEATING);
        assert_eq!(after(&mut mixer, 2), [0.5; 2]);
        mixer.sound_mut(key).unwrap().pause();
        // It takes one block to be quiet, so that one hears no crack.
        assert!(after(&mut mixer, 1)[0] < 0.01);
        assert_eq!(after(&mut mixer, 1), [0.0; 2]);
        let time = mixer.sound(key).unwrap().time();
        assert_eq!(after(&mut mixer, 1), [0.0; 2]);
        assert_eq!(mixer.sound(key).unwrap().time(), time);
        mixer.sound_mut(key).unwrap().resume();
        assert_eq!(after(&mut mixer, 2), [0.5; 2]);
        mixer.sound_mut(key).unwrap().stop();
        after(&mut mixer, 1);
        assert!(mixer.sound(key).is_none());
        // One that has not begun is never heard.
        let key = mixer.play(steady(0.5, 100), REPEATING);
        mixer.sound_mut(key).unwrap().stop();
        assert_eq!((after(&mut mixer, 1), mixer.count()), ([0.0; 2], 0));
    }

    /// A jump between two samples is heard as a crack.
    #[test]
    fn a_change_never_cracks() {
        let changes: [fn(&mut Playing); 4] =
            [|sound| sound.set_volume(0.1), Playing::pause, Playing::resume, Playing::stop];
        let mut mixer = mixer();
        let key = mixer.play(steady(0.5, 100), REPEATING);
        let mut last = after(&mut mixer, 1)[0];
        for change in changes {
            change(mixer.sound_mut(key).unwrap());
            let mut samples = [0.0; 2 * BLOCK * 2];
            mixer.render(&mut samples);
            for [left, _] in samples.as_chunks().0 {
                assert!((left - last).abs() < 0.002, "{last} and then {left}");
                last = *left;
            }
        }
        assert_eq!(last, 0.0);
    }

    #[test]
    fn sounds_fade_in_and_out() {
        let mut mixer = mixer();
        let key = mixer.play(steady(0.5, 100), Start { fade_in: Duration::from_millis(100), ..REPEATING });
        // Half of 40 decibels less, and then all.
        assert!(is_close(after(&mut mixer, 5), [0.05; 2]));
        assert!(is_close(after(&mut mixer, 6), [0.5; 2]));
        mixer.sound_mut(key).unwrap().fade_out(Duration::from_millis(100), Then::Pause);
        assert!(is_close(after(&mut mixer, 5), [0.05; 2]));
        assert_eq!(after(&mut mixer, 7), [0.0; 2]);
        assert!(mixer.sound(key).unwrap().is_paused());
        mixer.sound_mut(key).unwrap().resume();
        assert!(is_close(after(&mut mixer, 2), [0.5; 2]));
        mixer.sound_mut(key).unwrap().fade_out(Duration::from_millis(100), Then::Stop);
        after(&mut mixer, 12);
        assert_eq!(mixer.count(), 0);
    }

    #[test]
    fn a_sound_makes_room_and_comes_back() {
        let mut mixer = mixer();
        let key = mixer.play(steady(0.5, 100), REPEATING);
        let step = Duration::from_millis(50);
        mixer.sound_mut(key).unwrap().duck(0.1, step, step, step);
        assert!(is_close(after(&mut mixer, 7), [0.05; 2]));
        // Again before it is over: it still comes back to its first volume.
        mixer.sound_mut(key).unwrap().duck(0.2, step, step, step);
        assert!(is_close(after(&mut mixer, 7), [0.1; 2]));
        assert!(is_close(after(&mut mixer, 10), [0.5; 2]));
    }

    #[test]
    fn a_place_decides_from_where_and_how_loud() {
        let output = SoundOutput {
            flags: SoundOutput::DEPENDS_ON_DISTANCE | SoundOutput::IS_DELAYED,
            distance: Some(DistanceCurve {
                fade_in: [0.0; 2],
                fade_out: [0.0, 4000.0],
                fade_in_curve: [0; 4],
                fade_out_curve: [75, 50, 25, 0],
            }),
            ..SoundOutput::default()
        };
        let mut mixer = mixer();
        let east = Place::Point(Vec3::new(1000.0, 0.0, 0.0));
        let start = Start { route: Some(Arc::new(Route::new(&output, None))), place: Some(east), ..REPEATING };
        let key = mixer.play(steady(0.5, 100), start);
        // It takes a tenth of a second until it is here.
        assert_eq!(after(&mut mixer, 10), [0.0; 2]);
        assert!(is_close(after(&mut mixer, 2), [0.0, 0.375]));
        mixer.listen_from(Vec3::new(3000.0, 0.0, 0.0), Vec3::Y, Vec3::Z);
        assert!(is_close(after(&mut mixer, 2), [0.25, 0.0]));
        mixer.listen_from(Vec3::new(5000.0, 0.0, 0.0), Vec3::Y, Vec3::Z);
        assert_eq!(after(&mut mixer, 2), [0.0; 2]);
        mixer.sound_mut(key).unwrap().set_place(Place::Listener);
        let [left, right] = after(&mut mixer, 2);
        assert!(left > 0.24 && (left - right).abs() < 1e-3, "{left} {right}");
    }

    #[test]
    fn those_that_matter_least_give_way_and_go_on_unheard() {
        let mut mixer = mixer();
        mixer.limit = 2;
        let play = |mixer: &mut Mixer, volume: f32, priority| {
            mixer.play(steady(0.5, 4800), Start { volume: volume * 2.0, priority, ..Start::default() })
        };
        play(&mut mixer, 0.1, 128);
        play(&mut mixer, 0.2, 128);
        assert!(is_close(after(&mut mixer, 1), [0.3; 2]));
        // It matters more, though it is not loud. The quietest of the others gives way.
        let important = play(&mut mixer, 0.05, 1);
        after(&mut mixer, 1);
        assert!(is_close(after(&mut mixer, 1), [0.25; 2]));
        mixer.sound_mut(important).unwrap().stop();
        after(&mut mixer, 1);
        assert!(is_close(after(&mut mixer, 1), [0.3; 2]));
        // All end when they would have ended.
        after(&mut mixer, 5);
        assert_eq!(mixer.count(), 0);
    }

    #[test]
    fn a_category_changes_the_volume_and_lets_sounds_stand_still() {
        let category = Link::new(FormId(1));
        let record = SoundCategory { volume: u16::MAX / 2 + 1, ..SoundCategory::default() };
        let mut mixer = Mixer::new(Speakers::Stereo, Categories::new([(category, &record)]));
        let key = mixer.play(steady(0.5, 100), Start { category: Some(category), ..REPEATING });
        assert!(is_close(after(&mut mixer, 1), [0.25; 2]));
        mixer.categories.pause(category, Scope::WithParts, Duration::ZERO);
        assert_eq!(after(&mut mixer, 2), [0.0; 2]);
        mixer.sound_mut(key).unwrap().set_category(None, Duration::ZERO);
        assert!(is_close(after(&mut mixer, 2), [0.5; 2]));
    }

    #[test]
    fn a_sound_changes_its_route_and_its_echo() {
        let quiet = SoundOutput { attenuation: 602, reverb: 100, ..SoundOutput::default() };
        let mut cut = acoustics::EffectChain::default();
        cut.effects = vec![acoustics::SoundEffect::Filter { frequency: 5000.0, sharpness: 1.0, mode: 0 }];
        let mut mixer = mixer();
        let key = mixer.play(steady(0.5, 100), REPEATING);
        mixer.sound_mut(key).unwrap().set_route(Some(Arc::new(Route::new(&quiet, None))));
        assert!(is_close(after(&mut mixer, 2), [0.25; 2]));
        // What goes into an echo that is not there is not heard. In the helmet there is one.
        mixer.set_echo(
            Surroundings::Helmet,
            &acoustics::Reverb { filter: 0, high_filter: 0, ..Default::default() },
            Duration::ZERO,
        );
        mixer.sound_mut(key).unwrap().set_surroundings(Surroundings::Helmet);
        assert!((after(&mut mixer, 100)[0] - 0.25).abs() > 0.05);
        // A sound that never changes has only low frequencies.
        mixer.sound_mut(key).unwrap().set_route(Some(Arc::new(Route::new(&SoundOutput::default(), Some(&cut)))));
        mixer.sound_mut(key).unwrap().set_surroundings(Surroundings::Around);
        mixer.echoes = [None, None];
        assert!(is_close(after(&mut mixer, 10), [0.0; 2]));
        mixer.sound_mut(key).unwrap().set_route(None);
        mixer.volume = 0.5;
        assert!(is_close(after(&mut mixer, 2), [0.25; 2]));
    }

    #[test]
    fn a_sound_has_another_speed_and_another_time() {
        let mut mixer = mixer();
        let key = mixer.play(steady(0.5, 48_000), Start { speed: 0.5, ..Start::default() });
        after(&mut mixer, 10);
        let time = mixer.sound(key).unwrap().time();
        assert!((time.as_secs_f64() - 0.05).abs() < 1e-3, "{time:?}");
        let sound = mixer.sound_mut(key).unwrap();
        sound.set_speed(2.0);
        sound.seek(Duration::from_millis(500));
        after(&mut mixer, 10);
        let time = mixer.sound(key).unwrap().time();
        assert!((time.as_secs_f64() - 0.7).abs() < 1e-3, "{time:?}");
        after(&mut mixer, 16);
        assert_eq!(mixer.count(), 0);
    }

    /// The original takes the way north for the way up: there, one who runs north hears this as if it stood still.
    #[test]
    fn a_sound_is_higher_for_one_who_runs_towards_it() {
        let output = SoundOutput {
            flags: SoundOutput::DEPENDS_ON_DISTANCE | SoundOutput::HAS_DOPPLER,
            distance: Some(DistanceCurve {
                fade_in: [0.0; 2],
                fade_out: [4000.0, 5000.0],
                fade_in_curve: [0; 4],
                fade_out_curve: [75, 50, 25, 0],
            }),
            ..SoundOutput::default()
        };
        let mut mixer = mixer();
        let place = Some(Place::Point(Vec3::new(0.0, 1000.0, 0.0)));
        let start = Start { route: Some(Arc::new(Route::new(&output, None))), place, ..REPEATING };
        let key = mixer.play(steady(0.5, 100), start);
        after(&mut mixer, 10);
        mixer.listen_from(Vec3::new(0.0, 100.0, 0.0), Vec3::Y, Vec3::Z);
        // A tenth of the speed of sound.
        let step = mixer.heard(key).unwrap().step;
        assert!((step - 1.1).abs() < 1e-5, "{step}");
    }

    #[test]
    fn numbers_without_sense_are_silent_and_do_no_harm() {
        let output = SoundOutput {
            flags: SoundOutput::DEPENDS_ON_DISTANCE | SoundOutput::HAS_DOPPLER,
            reverb: 100,
            distance: Some(DistanceCurve {
                fade_in: [0.0; 2],
                fade_out: [0.0, 1000.0],
                fade_in_curve: [0; 4],
                fade_out_curve: [75, 50, 25, 0],
            }),
            ..SoundOutput::default()
        };
        let mut broken = acoustics::EffectChain::default();
        broken.effects = vec![acoustics::SoundEffect::Filter { frequency: f32::NAN, sharpness: 0.0, mode: 1 }];
        let mut mixer = mixer();
        mixer.set_echo(Surroundings::Around, &acoustics::Reverb::default(), Duration::ZERO);
        for (effects, place, speed) in [
            (None, Vec3::NAN, 1.0),
            (None, Vec3::INFINITY, 1.0),
            (Some(&broken), Vec3::X, 1.0),
            (Some(&broken), Vec3::X, f32::NAN),
        ] {
            let route = Some(Arc::new(Route::new(&output, effects)));
            mixer.play(steady(0.5, 100), Start { route, place: Some(Place::Point(place)), speed, ..REPEATING });
        }
        assert_eq!(after(&mut mixer, 20), [0.0; 2]);
        mixer.play(steady(0.5, 100), REPEATING);
        assert!(is_close(after(&mut mixer, 2), [0.5; 2]));
        // Nor does a listener who looks nowhere.
        mixer.listen_from(Vec3::ZERO, Vec3::NAN, Vec3::NAN);
        assert!(after(&mut mixer, 2).iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn an_echo_is_heard_after_the_sound() {
        let output = SoundOutput { reverb: 100, ..SoundOutput::default() };
        let room =
            acoustics::Reverb { filter: 0, high_filter: 0, reflection_delay: 50, ..acoustics::Reverb::default() };
        let mut mixer = mixer();
        mixer.set_echo(Surroundings::Around, &room, Duration::ZERO);
        let start = Start { route: Some(Arc::new(Route::new(&output, None))), ..Start::default() };
        mixer.play(steady(0.5, 480), start);
        after(&mut mixer, 2);
        assert_eq!((after(&mut mixer, 1), mixer.count()), ([0.0; 2], 0));
        let mut samples = vec![0.0; 9600];
        mixer.render(&mut samples);
        assert!(samples.iter().any(|sample| sample.abs() > 0.1));
    }
}
