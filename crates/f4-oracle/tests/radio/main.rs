//! Radios and stations: the game's own radio and ours hear the same stations as strongly, play the same sounds from
//! the same moments, and tell others the same.

mod broadcasts;
mod original;
mod owned;
mod speakers;
mod world;

use f4_core::random::Random;
use f4_forms::{FormId, Link, activator::RadioReceiver};
use f4_gameplay::radio::{Click, RadioSettings, Station};
use f4_oracle::{
    game::game,
    numbers::{many_cases, number, same},
};
use glam::Vec3;
use proptest::prelude::*;

use self::{
    original::{PLAYER, Told, call, prepare, stage},
    owned::{Sender, owned},
    speakers::{Content, Event},
    world::{Both, Spot, any_way},
};

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn stations_are_as_strong(seed: u32, distance in number(), weak_from in number(), weak_to in number()) {
        let game = game();
        let settings: RadioSettings = game.settings(seed);
        let station = Station { frequency: 0.0, weak_from, weak_to, is_everywhere: false, is_repeater: false };
        let theirs = call!(game, 0x1_40cc_5dd0, fn(f32, f32, f32) -> f32, distance, weak_from, weak_to);
        let ours = settings.strength(&station, distance);
        prop_assert!(same(ours, theirs), "{ours} and {theirs}");
    }
}

const RECEIVERS: usize = 6;
const TRANSMITTERS: usize = 8;
const DOORS: usize = 2;
const COUNT: usize = RECEIVERS + TRANSMITTERS + DOORS;
const SCENES: u32 = 3;

/// Frequencies near each other, and some that the Pip-Boy does not reach.
const FREQUENCIES: [f32; 8] = [95.0, 95.0, 95.01, 95.2, 95.7, 80.0, 110.5, 0.0];

fn any_transmitter(random: &mut Random) -> usize {
    RECEIVERS + random.below(TRANSMITTERS as u32) as usize
}

fn any_radio(random: &mut Random) -> usize {
    1 + random.below(RECEIVERS as u32 - 1) as usize
}

fn any_frequency(random: &mut Random) -> f32 {
    FREQUENCIES[random.below(8) as usize] + [0.0, 0.0, 0.1, -0.3][random.below(4) as usize]
}

fn any_spot(random: &mut Random) -> Spot {
    let mut number = || random.between(-2500.0, 2500.0);
    let position = Vec3::new(number(), number(), number());
    let cell = match random.below(12) {
        0 => None,
        // Most are in the same world, as they would rarely hear each other.
        cell => Some([0, 1, 2, 2, 2, 3][(cell % 6) as usize]),
    };
    Spot { position, cell, is_disabled: random.below(10) == 0 }
}

/// Gives each transmitter a station. The last four repeat what one of the first four sends, unless they have a station
/// of their own.
fn set_stations(random: &mut Random) -> [Option<usize>; TRANSMITTERS] {
    let mut sources = [None; TRANSMITTERS];
    stage(|stage| {
        for (place, source) in sources.iter_mut().enumerate() {
            let weak_from = random.between(0.0, 2000.0);
            let mut station = Station {
                frequency: FREQUENCIES[random.below(8) as usize],
                weak_from,
                weak_to: weak_from + [0.0, 1.0, 1500.0, 4000.0][random.below(4) as usize],
                is_everywhere: random.below(6) == 0,
                is_repeater: false,
            };
            if place >= 4 && random.below(4) != 0 {
                let other = random.below(4) as usize;
                if let Some(repeated) = stage.stations[RECEIVERS + other] {
                    station.frequency = repeated.frequency;
                    station.is_repeater = true;
                    *source = Some(RECEIVERS + other);
                }
            }
            stage.stations[RECEIVERS + place] = (random.below(12) != 0).then_some(station);
        }
        for from in 0..COUNT {
            for to in 0..COUNT {
                stage.ways.insert((from, to), any_way(random));
                stage.door_distances.insert((from, to), random.between(0.0, 5000.0));
            }
        }
        for place in 0..COUNT {
            if random.below(3) == 0 {
                stage.markers.insert(place, COUNT - 1);
            }
        }
    });
    sources
}

/// Lets something happen, and says what.
fn disturb(both: &mut Both<'_>, sources: &[Option<usize>; TRANSMITTERS], random: &mut Random) -> String {
    let transmitter = any_transmitter(random);
    let radio = any_radio(random);
    let kind = random.below(20);
    match kind {
        0 | 1 => {
            // Repeaters change what they repeat now and then.
            let other = RECEIVERS + random.below(4) as usize;
            let source =
                sources[transmitter - RECEIVERS].map(|source| [source, source, other][random.below(3) as usize]);
            both.add_transmitter(transmitter, source);
        }
        2 => both.remove_transmitter(transmitter),
        3 | 4 => {
            let receiver = RadioReceiver {
                output: (random.below(2) == 0).then(|| Link::new(FormId(0x700))),
                frequency: any_frequency(random),
                volume: random.unit(),
                is_on: random.below(4) != 0,
                is_clear: random.below(3) == 0,
            };
            both.add_receiver(radio, &receiver);
        }
        5 => both.remove_receiver(radio),
        6 => both.switch([PLAYER, radio][random.below(2) as usize], random.below(3) != 0),
        7 => both.set_volume([PLAYER, radio][random.below(2) as usize], random.between(-0.5, 1.5)),
        8 => both.set_frequency([PLAYER, radio][random.below(2) as usize], any_frequency(random)),
        9 => {
            let click = if random.below(2) == 0 { Click::Heard } else { Click::Silent };
            both.switch_pip_boy(random.below(4) != 0, click);
        }
        10 => both.tune_pip_boy(any_frequency(random), random.below(3) == 0),
        11 | 12 => {
            let left = [0.0, -1.0, 2.5, 1.0][random.below(4) as usize];
            both.play_music(1 + random.below(SCENES), transmitter, 0x600 + random.below(5), left);
        }
        13 => {
            let file = ["a.fuz", "what is said.fuz"][random.below(2) as usize];
            both.play_voice(1 + random.below(SCENES), transmitter, file);
        }
        14 => both.stop_scene(1 + random.below(SCENES)),
        15 | 16 => {
            let place = [PLAYER, PLAYER, transmitter, radio, COUNT - 1][random.below(5) as usize];
            both.put(place, any_spot(random));
        }
        17 => both.enter(vec![COUNT - 1, COUNT - 2][..random.below(3) as usize].to_vec(), false),
        18 => match random.below(4) {
            0 => both.enter(vec![COUNT - 1], true),
            1 => both.delete_cell((random.below(2) == 0).then_some(random.below(4) as usize)),
            2 => both.pause(random.below(3) == 0),
            _ => both.load_stations(&[any_frequency(random), 95.0]),
        },
        _ => {}
    }
    format!("{kind} with {transmitter} and {radio}")
}

fn sorted(mut numbers: Vec<f32>) -> Vec<f32> {
    numbers.sort_by(f32::total_cmp);
    numbers
}

/// How often something happened, so that the tests cannot pass without it.
#[derive(Debug, Default)]
struct Seen {
    voices: usize,
    music: usize,
    followers: usize,
    sought: usize,
    faded: usize,
    clicks: usize,
    lost: usize,
    searches: usize,
}

impl Seen {
    fn count(&mut self, both: &Both<'_>) {
        for made in &both.speakers.made {
            match made.content {
                Content::Sound(_) => self.music += 1,
                Content::Voice(_) => self.voices += 1,
                Content::Same(_) => self.followers += 1,
                Content::Noise => {}
            }
            let has = |wanted: fn(&Event) -> bool| usize::from(made.events.iter().any(wanted));
            self.sought += has(|event| matches!(event, Event::Seek(_)));
            self.faded += has(|event| matches!(event, Event::Ended(1..)));
        }
        self.clicks += both.told.iter().filter(|told| matches!(told, Told::Click(_))).count();
        self.lost += both.told.iter().filter(|told| matches!(told, Told::Message { is_found: false, .. })).count();
        self.searches += both.ground.searches_done;
    }

    fn least(&self) -> usize {
        let Self { voices, music, followers, sought, faded, clicks, lost, searches } = *self;
        [voices, music, followers, sought, faded, clicks, lost, searches].into_iter().min().unwrap()
    }
}

/// How many worlds are tried: `F4_ALL_RADIOS` takes many more.
fn worlds(few: u32) -> u32 {
    if std::env::var_os("F4_ALL_RADIOS").is_some() { few * 20 } else { few }
}

#[test]
#[ignore = "needs the game's executable"]
fn radios_play_the_same_in_a_made_up_world() {
    let mut seen = Seen::default();
    for seed in 0..worlds(300) {
        let random = &mut Random::new(seed);
        let game = prepare(COUNT, RECEIVERS);
        let mut both = Both::new(&game, if seed % 3 == 2 { seed } else { 0 }, [0, 0, 7][seed as usize % 3]);
        for place in 0..COUNT {
            both.put(place, any_spot(random));
        }
        let sources = set_stations(random);
        for (place, source) in (RECEIVERS..).zip(sources) {
            if random.below(3) != 0 {
                both.add_transmitter(place, source);
            }
        }
        both.tune_pip_boy(95.0, false);
        both.switch_pip_boy(random.below(3) != 0, Click::Silent);
        for frame in 0..150 {
            let what = disturb(&mut both, &sources, random);
            let context = format!("seed {seed}, frame {frame}, {what}");
            both.check(SCENES, &context);
            both.update([0.016, 0.1, 0.4, 2.0][random.below(4) as usize]);
            both.check(SCENES, &context);
            assert_eq!(sorted(both.saved_stations()), sorted(both.radio.found_stations().to_vec()), "{context}");
        }
        seen.count(&both);
        both.reset();
        both.check(SCENES, "at the end");
    }
    assert!(seen.least() > 100, "{seen:?}");
}

/// The player walks from station to station, with five radios standing around.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_owners_stations_are_heard_alike() {
    let owned = owned();
    let count = RECEIVERS + owned.senders.len();
    let game = prepare(count, RECEIVERS);
    let mut cells: Vec<_> = owned.senders.iter().map(|sender| (sender.cell, sender.world)).collect();
    cells.sort();
    cells.dedup();
    let mut heard = 0;
    let rounds = worlds(1);
    for round in 0..rounds {
        let random = &mut Random::new(round);
        let mut both = Both::with_cells(&game, 0, 0, &cells);
        let cell_of = |sender: &Sender| cells.iter().position(|&(cell, _)| cell == sender.cell);
        for (place, sender) in (RECEIVERS..).zip(&owned.senders) {
            both.put(place, Spot { position: sender.position, cell: cell_of(sender), is_disabled: false });
            stage(|stage| {
                stage.stations[place] = Some(sender.station);
                for receiver in 0..RECEIVERS {
                    stage.ways.insert((place, receiver), any_way(random));
                }
            });
        }
        for place in RECEIVERS..count {
            both.add_transmitter(place, None);
        }
        both.switch_pip_boy(true, Click::Silent);

        for visit in 0..1200 {
            let place = visit % owned.senders.len();
            let (sender, radio) = (owned.senders[place], random.below(RECEIVERS as u32) as usize);
            // From beside it to where nothing is heard any more.
            let distance = sender.station.weak_to.min(200_000.0) * random.between(0.0, 1.2);
            let angle = random.between(0.0, 6.0);
            let position = sender.position + Vec3::new(distance * angle.cos(), distance * angle.sin(), 0.0);
            both.put(radio, Spot { position, cell: cell_of(&sender), is_disabled: false });
            let frequency = sender.station.frequency + [0.0, 0.0, 0.2, -0.45][random.below(4) as usize];
            if radio == PLAYER {
                both.tune_pip_boy(frequency, false);
            } else {
                let receiver =
                    RadioReceiver { output: None, frequency, volume: random.unit(), is_on: true, is_clear: false };
                both.add_receiver(radio, &receiver);
            }
            let context = format!("visit {visit} to {place}");
            both.play_music(1, RECEIVERS + place, 0x900 + visit as u32, 0.0);
            for _ in 0..4 {
                both.update(random.between(0.01, 2.0));
            }
            heard += usize::from(both.radio.is_heard(both.key(RECEIVERS + place)));
            both.check(1, &context);
        }
        assert!(!both.radio.found_stations().is_empty());
        both.reset();
    }
    assert!(heard > 100 * rounds as usize, "only {heard} were heard");
}
