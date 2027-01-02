use std::collections::HashMap;

use f4_forms::{
    FormId, Link, activator::RadioReceiver, answer::Answer, dialogue::Topic, keyword::Keyword, scene, scene::Scene,
    sound::Sound, sound::SoundOutput,
};
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SlotMap;

use super::{
    Broadcast, Click, MusicState, Notice, Part, Play, Presence, Progress, Radio, RadioSettings, Search, SoundKey,
    Sounds, Speech, Station, Studio, Surroundings, Voices, What,
};

fn program() -> Link<Scene> {
    Link::new(FormId(0x10))
}

fn song() -> Link<Sound> {
    Link::new(FormId(0x20))
}

/// How long the song takes, in milliseconds.
const LENGTH: u32 = 180_000;

/// A flat world without doors.
struct Flat {
    places: HashMap<ReferenceKey, (f32, Option<Station>)>,
}

impl Surroundings for Flat {
    fn station(&self, transmitter: ReferenceKey) -> Option<Station> {
        self.places[&transmitter].1
    }

    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        let position = Vec3::X * self.places.get(&reference)?.0;
        Some(Presence { position, space: Some(FormId(1)), is_disabled: false, is_in_deleted_cell: false })
    }

    fn distance(&self, receiver: ReferenceKey, transmitter: ReferenceKey) -> Option<f32> {
        Some((self.places[&receiver].0 - self.places[&transmitter].0).abs())
    }

    fn is_player_inside(&self) -> bool {
        false
    }

    fn start_search(&mut self, _: ReferenceKey, _: ReferenceKey) {}

    fn search(&mut self, _: ReferenceKey, _: ReferenceKey) -> Search {
        Search::Failed
    }

    fn distance_to_door(&self, _: ReferenceKey, _: ReferenceKey, limit: f32) -> f32 {
        limit * 2.0
    }
}

/// A sound, whether it goes on, and the moment to which it was set.
struct Playing {
    what: String,
    is_there: bool,
    time: u32,
}

#[derive(Default)]
struct Loudspeaker {
    sounds: Vec<Playing>,
}

impl Loudspeaker {
    fn playing(&self) -> Vec<&str> {
        self.sounds.iter().filter(|sound| sound.is_there).map(|sound| sound.what.as_str()).collect()
    }
}

impl Sounds for Loudspeaker {
    fn play(&mut self, play: &Play<'_>) -> Option<SoundKey> {
        let what = match play.what {
            What::Sound(sound) => format!("sound {}", sound.id),
            What::Voice(file) => file.to_owned(),
            What::Same(sound) => format!("same as {}", sound.0),
            What::Noise => "noise".to_owned(),
        };
        self.sounds.push(Playing { what, is_there: true, time: 0 });
        Some(SoundKey(self.sounds.len() as u32 - 1))
    }

    fn is_there(&self, sound: SoundKey) -> bool {
        self.sounds[sound.0 as usize].is_there
    }

    fn is_playing(&self, sound: SoundKey) -> bool {
        self.is_there(sound)
    }

    fn is_paused(&self, _: SoundKey) -> bool {
        false
    }

    fn length(&self, _: SoundKey) -> u32 {
        LENGTH
    }

    fn seek(&mut self, sound: SoundKey, time: u32) {
        self.sounds[sound.0 as usize].time = time;
    }

    fn set_volume(&mut self, _: SoundKey, _: f32) {}

    fn fade_in(&mut self, _: SoundKey, _: u32) {}

    fn end(&mut self, sound: SoundKey, _: u32) {
        self.sounds[sound.0 as usize].is_there = false;
    }
}

const STATION: Station =
    Station { frequency: 95.0, weak_from: 1000.0, weak_to: 2000.0, is_everywhere: false, is_repeater: false };
const REPEATER: Station = Station { is_repeater: true, ..STATION };

/// The player at 0, and others at these places.
fn world<const N: usize>(others: [(f32, Option<Station>); N]) -> (Flat, Radio, ReferenceKey, [ReferenceKey; N]) {
    let mut keys = SlotMap::with_key();
    let player = keys.insert(());
    let mut places = HashMap::from([(player, (0.0, None))]);
    let others = others.map(|other| {
        let key = keys.insert(());
        places.insert(key, other);
        key
    });
    (Flat { places }, Radio::new(RadioSettings::default(), player), player, others)
}

#[test]
fn stations_get_weaker_from_one_distance_to_another() {
    let settings = RadioSettings::default();
    let strengths = [0.0, 1000.0, 1500.0, 2000.0, 2000.5].map(|distance| settings.strength(&STATION, distance));
    // At the very end it is as weak as it can be and still be heard.
    assert_eq!(strengths, [1.0, 1.0, 0.5, 0.05, 0.0]);
}

#[test]
fn the_pip_boy_goes_off_with_the_signal_and_comes_back_with_it() {
    let (mut world, mut radio, player, [sender]) = world([(500.0, Some(STATION))]);
    let mut sounds = Loudspeaker::default();
    radio.add_transmitter(sender, None, &mut world, &mut sounds);
    radio.tune_pip_boy(95.0, false, &mut world, &mut sounds);
    radio.switch_pip_boy(true, Click::Silent, &mut world, &mut sounds);
    radio.update(1.0, &mut world, &mut sounds);
    assert_eq!(radio.found_stations(), [95.0]);
    assert!(radio.is_heard(sender) && radio.is_player_listening(95.0));
    let messages = |radio: &mut Radio| {
        let notices = std::mem::take(&mut radio.notices).into_iter();
        notices.filter(|notice| matches!(notice, Notice::Message { .. })).collect::<Vec<_>>()
    };
    // Nothing is said about stations that were there from the beginning.
    assert_eq!(messages(&mut radio), []);

    for (place, is_found) in [(9000.0, false), (100.0, true)] {
        world.places.get_mut(&player).unwrap().0 = place;
        radio.update(1.0, &mut world, &mut sounds);
        assert_eq!(radio.is_pip_boy_on(), is_found);
        assert_eq!(messages(&mut radio), [Notice::Message { named_after: sender, is_found }]);
    }
}

#[test]
fn a_second_radio_joins_the_first() {
    let (mut world, mut radio, player, [sender, other]) = world([(500.0, Some(STATION)), (10.0, None)]);
    let mut sounds = Loudspeaker::default();
    radio.add_transmitter(sender, None, &mut world, &mut sounds);
    let receiver = RadioReceiver { frequency: 95.0, volume: 1.0, is_on: true, is_clear: true, output: None };
    radio.add_receiver(other, &receiver, &mut world, &mut sounds);
    assert!(radio.play_music(program(), sender, song(), 0.0, &mut sounds));
    radio.tune_pip_boy(95.0, false, &mut world, &mut sounds);
    radio.switch_pip_boy(true, Click::Silent, &mut world, &mut sounds);
    assert_eq!(sounds.playing(), ["sound 00000020", "same as 0"]);

    // The one that was first can go, and the music stays.
    radio.remove_receiver(other, &mut sounds);
    assert_eq!(sounds.playing(), ["same as 0"]);
    assert_eq!(radio.music(program(), sender, &sounds), Some(song()));
    // The Pip-Boy is never taken away.
    radio.remove_receiver(player, &mut sounds);
    assert!(sounds.playing().is_empty() && radio.is_pip_boy_on());
}

#[test]
fn a_repeater_is_heard_where_its_source_is_not() {
    let (mut world, mut radio, _, [source, repeater]) = world([(9000.0, Some(STATION)), (200.0, Some(REPEATER))]);
    let mut sounds = Loudspeaker::default();
    // It waits for its source.
    radio.add_transmitter(repeater, Some(source), &mut world, &mut sounds);
    radio.update(1.0, &mut world, &mut sounds);
    assert!(!radio.is_player_in_range(95.0));
    radio.add_transmitter(source, None, &mut world, &mut sounds);
    radio.update(1.0, &mut world, &mut sounds);
    radio.update(1.0, &mut world, &mut sounds);
    assert_eq!(radio.player_distance(source), 200.0);

    radio.remove_transmitter(source, &mut world, &mut sounds);
    assert_eq!(radio.transmitter_on(95.0), None);
}

#[test]
fn a_circle_of_repeaters_ends() {
    let (mut world, mut radio, _, [first, second]) = world([(1.0, Some(STATION)), (2.0, Some(STATION))]);
    let mut sounds = Loudspeaker::default();
    radio.add_transmitter(first, Some(second), &mut world, &mut sounds);
    radio.add_transmitter(second, Some(first), &mut world, &mut sounds);
    for sender in [first, second] {
        radio.add_transmitter(sender, None, &mut world, &mut sounds);
    }
    assert!(radio.transmitter_on(95.0).is_some());
    for sender in [first, second, first, second] {
        radio.remove_transmitter(sender, &mut world, &mut sounds);
    }
    assert_eq!(radio.transmitter_on(95.0), None);
}

/// Somebody with nothing to say.
#[derive(Default)]
struct Mute {
    speech: Option<Speech>,
    skipped: Vec<Link<Topic>>,
}

impl Voices for Mute {
    fn choose(&mut self, _: Option<ReferenceKey>, _: Option<Link<Keyword>>) -> Option<(Link<Topic>, Link<Answer>)> {
        None
    }

    fn say(&mut self, _: ReferenceKey, _: Link<Topic>, _: Option<Link<SoundOutput>>) -> Option<Part> {
        None
    }

    fn note_voice(&mut self, _: ReferenceKey, _: Option<SoundKey>) {}

    fn skip(&mut self, _: ReferenceKey, topic: Link<Topic>, _: Option<Link<Answer>>) {
        self.skipped.push(topic);
    }

    fn has_answers(&self, _: Link<Topic>) -> bool {
        true
    }

    fn can_send(&self, _: ReferenceKey) -> bool {
        true
    }

    fn interrupt(&mut self, _: ReferenceKey) {
        self.speech = None;
    }

    fn speech(&self, _: ReferenceKey) -> Option<Speech> {
        self.speech
    }

    fn note_music(&mut self, _: ReferenceKey, music: Option<Link<Sound>>) {
        self.speech = Some(Speech { topic: None, music });
    }

    fn finish_part(&mut self, _: ReferenceKey) {}

    fn forget_topic(&mut self, _: ReferenceKey, _: Option<Link<Topic>>) {}

    fn go_on(&mut self, _: ReferenceKey) -> Option<Part> {
        None
    }

    fn say_from_tape(&mut self, _: Link<Topic>, _: Option<Link<SoundOutput>>) -> bool {
        false
    }

    fn play_tape(&mut self, _: Link<Sound>, _: Option<Link<SoundOutput>>) {}

    fn is_tape_there(&self) -> bool {
        false
    }
}

/// Who turns the radio off for two minutes misses two minutes of the song.
#[test]
fn a_song_goes_on_while_nobody_listens() {
    let (mut world, mut radio, _, [sender]) = world([(500.0, Some(STATION))]);
    let (mut sounds, mut voices, mut was_heard) = (Loudspeaker::default(), Mute::default(), false);
    radio.add_transmitter(sender, None, &mut world, &mut sounds);
    radio.tune_pip_boy(95.0, false, &mut world, &mut sounds);
    radio.switch_pip_boy(true, Click::Silent, &mut world, &mut sounds);

    let content = scene::Radio { sound: Some(song()), ..scene::Radio::default() };
    let mut action = Broadcast::default();
    let mut step = |radio: &mut Radio, sounds: &mut Loudspeaker, seconds: Option<f32>| {
        let mut studio = Studio {
            scene: program(),
            speaker: Some(sender),
            flags: 0,
            content: &content,
            was_heard: &mut was_heard,
            radio,
            voices: &mut voices,
            sounds,
        };
        match seconds {
            Some(seconds) => action.update(seconds, &mut studio),
            None => action.start(&mut studio),
        }
    };
    // The first step only finds out how long the song is.
    assert_eq!(step(&mut radio, &mut sounds, None), Progress::GoesOn);
    for _ in 0..11 {
        radio.update(1.0, &mut world, &mut sounds);
        assert_eq!(step(&mut radio, &mut sounds, Some(1.0)), Progress::GoesOn);
    }
    radio.switch_pip_boy(false, Click::Silent, &mut world, &mut sounds);
    assert_eq!(radio.music_state(program(), sender, &sounds), MusicState::default());
    for _ in 0..120 {
        radio.update(1.0, &mut world, &mut sounds);
        assert_eq!(step(&mut radio, &mut sounds, Some(1.0)), Progress::GoesOn);
    }
    radio.switch_pip_boy(true, Click::Silent, &mut world, &mut sounds);
    assert_eq!(step(&mut radio, &mut sounds, Some(1.0)), Progress::GoesOn);
    radio.update(1.0, &mut world, &mut sounds);
    let last = sounds.sounds.iter().rfind(|sound| sound.what == "sound 00000020").unwrap();
    assert!(last.is_there);
    assert_eq!(last.time, 130_000);

    // With nobody there, the next one is over at once.
    radio.switch_pip_boy(false, Click::Silent, &mut world, &mut sounds);
    assert_eq!(step(&mut radio, &mut sounds, None), Progress::IsOver);
}
