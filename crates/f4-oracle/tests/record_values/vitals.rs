//! Health, action points and other values of people.

use f4_core::random::Random;
use f4_forms::{
    FormId, Link,
    person::PersonStats,
    vitals::{KnownValues, VitalSettings},
};
use f4_oracle::game::game;

use crate::{
    draws::{LEVELS, with_player},
    numbered::forms,
    templates::{all_people, complete_people, our_people},
};

/// Where people have their flags and the health, which the action points follow.
const PERSON_FLAGS: usize = 0x70;
const HEALTH: usize = 0x238;

#[test]
#[ignore = "needs the game's executable and files"]
fn people_have_the_same_health() {
    const CALCULATE: usize = 0x1_405b_adf0;
    const ID: usize = 0x14;
    const PLAYER: FormId = FormId(7);
    const SEEDS: u32 = 10;

    let game_forms = complete_people();
    let (people, known) = (our_people(), KnownValues::new(forms()));
    let mut random = Random::new(1);
    let mut compared = 0;
    with_player(&mut game(), |game, set_level| {
        for seed in 0..SEEDS {
            let settings: VitalSettings = game.settings(seed);
            for person in all_people() {
                let mut ours = people.get(person.id).unwrap().clone();
                let theirs = game_forms.get(person.id.0).unwrap();
                // Everybody gets them for this test, and some are the player.
                ours.data.stats.flags |= PersonStats::HAS_AUTOMATIC_STATS;
                let is_player = random.below(4) == 0;
                if is_player {
                    ours.id = PLAYER;
                }
                let player_level = LEVELS[random.below(LEVELS.len() as u32) as usize];
                set_level(player_level);
                // SAFETY: the signature is that of the original, and the places are those of its class.
                let (calculated, before): ([i16; 2], [i16; 2]) = unsafe {
                    let before = theirs.get(HEALTH);
                    let id: u32 = theirs.get(ID);
                    let place = (theirs.address + ID) as *mut u32;
                    if is_player {
                        place.write(PLAYER.0);
                    }
                    game.function::<unsafe extern "win64" fn(usize)>(CALCULATE)(theirs.address);
                    place.write(id);
                    let calculated = theirs.get(HEALTH);
                    ((theirs.address + HEALTH) as *mut [i16; 2]).write(before);
                    (calculated, before)
                };
                let level = ours.data.stats.level_beside(player_level);
                let vitals = known.vitals(&ours, level, &settings, forms()).unwrap();
                let context = || format!("{} beside {player_level}, settings {seed}, before {before:?}", person.id);
                assert_eq!([vitals.health, vitals.action_points], calculated, "{}", context());
                compared += 1;
            }
        }
        game.settings::<VitalSettings>(0);
    });
    println!("{compared} compared");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_become_stronger_with_the_player() {
    /// What the game does with each person when the player gets to another level.
    const FOLLOW_PLAYER: usize = 0x1_405b_8d30;

    let game_forms = complete_people();
    let mut people = our_people();
    let mut changed = 0;
    for player_level in [1, 2, 31, 50, 200] {
        people.follow_player(player_level);
        with_player(&mut game(), |game, set_level| {
            set_level(player_level);
            for person in all_people() {
                let form = game_forms.get(person.id.0).unwrap();
                // SAFETY: the signature is that of the original, and the places are those of its class.
                let theirs: [i16; 2] = unsafe {
                    let old: [i16; 2] = form.get(HEALTH);
                    game.function::<unsafe extern "win64" fn(usize)>(FOLLOW_PLAYER)(form.address);
                    changed += u32::from(old != form.get::<[i16; 2]>(HEALTH));
                    form.get(HEALTH)
                };
                let ours = people.get(person.id).unwrap().data.stats;
                assert_eq!([ours.health, ours.action_points], theirs, "{} beside {player_level}", person.id);
            }
        });
    }
    println!("{changed} changes");
    assert_ne!(changed, 0);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_have_the_same_base_values() {
    /// The part of a person that answers for actor values, and its function that does.
    const OWNER: usize = 0x130;
    const BASE_VALUE: usize = 0x1_405b_b060;

    let game_forms = complete_people();
    let (people, known) = (our_people(), KnownValues::new(forms()));
    let game = game();
    // SAFETY: the signature is that of the original.
    let base_value = unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> f32>(BASE_VALUE) };
    let values: Vec<_> = game.actor_values();
    let mut differences = 0;
    for person in all_people() {
        let ours = &people.get(person.id).unwrap().data;
        let theirs = game_forms.get(person.id.0).unwrap();
        // SAFETY: people have their flags there.
        assert_eq!(ours.stats.flags, unsafe { theirs.get::<u32>(PERSON_FLAGS) });
        for value in &values {
            // SAFETY: all forms have their number there, and the other two are a person and an actor value.
            let (id, theirs) = unsafe { (FormId(value.get(0x14)), base_value(theirs.address + OWNER, value.address)) };
            let ours = known.base_value(ours, Link::new(id), forms());
            assert_eq!(ours.to_bits(), theirs.to_bits(), "{} {id}: {ours} or {theirs}", person.id);
            differences += u32::from(ours != 0.0);
        }
    }
    println!("{} values, {differences} of them not 0", values.len());
    assert!(differences > 0);
}
