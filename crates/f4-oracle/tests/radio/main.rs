//! Radios and stations: the game's own radio and ours hear the same stations as strongly, play the same sounds from
//! the same moments, and tell others the same.

mod original;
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
    original::{PLAYER, call, prepare, stage},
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
        cell => Some([0, 1, 2, 3][(cell % 4) as usize]),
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
        0 | 1 => both.add_transmitter(transmitter, sources[transmitter - RECEIVERS]),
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
            let left = [0.0, -1.0, 2.5, 100.0][random.below(4) as usize];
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

#[test]
#[ignore = "needs the game's executable"]
fn radios_play_the_same_in_a_made_up_world() {
    let cases = if cfg!(debug_assertions) { 120 } else { 600 };
    let (mut sounds, mut searches) = (0, 0);
    for seed in 0..cases {
        let random = &mut Random::new(seed);
        let game = prepare(COUNT, RECEIVERS);
        let mut both = Both::new(&game, if seed % 3 == 2 { seed } else { 0 }, [0, 0, 7][seed as usize % 3]);
        for place in 0..COUNT {
            both.put(place, any_spot(random));
        }
        let sources = set_stations(random);
        for frame in 0..150 {
            let what = disturb(&mut both, &sources, random);
            let context = format!("seed {seed}, frame {frame}, {what}");
            both.check(SCENES, &context);
            both.update([0.016, 0.1, 0.4, 2.0][random.below(4) as usize]);
            both.check(SCENES, &context);
            assert_eq!(sorted(both.saved_stations()), sorted(both.radio.found_stations().to_vec()), "{context}");
        }
        sounds += both.speakers.made.len();
        searches += both.ground.searches_done;
        both.reset();
        both.check(SCENES, "at the end");
    }
    assert!(sounds > 50 * cases as usize && searches > 5 * cases as usize, "{sounds} sounds, {searches} searches");
}
