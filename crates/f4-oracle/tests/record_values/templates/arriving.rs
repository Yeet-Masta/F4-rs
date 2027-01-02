//! Who comes into the world of the port becomes who the game makes of them, with the same dice.

use std::sync::Arc;

use f4_forms::{instance::Buildable, list::DefaultObject};
use f4_gameplay::Engine;
use f4_world::{Reference, actor::Actor};

use super::*;
use crate::numbered::forms_of;

#[test]
#[ignore = "needs the game's executable and files"]
fn people_become_the_same_when_they_come() {
    /// What goes on in the game from the level of one thing to that of the next.
    const VARIATION: usize = 0x1_459d_9630;
    /// What makes the person who appears, of the templates that were chosen.
    const CREATE: usize = 0x1_4014_9340;
    const SEEDS: u32 = 4;
    /// Where globals have their value.
    const VALUE: usize = 0x30;
    const CHANCE: f32 = 5.0;
    /// The first number of somebody who was made while playing.
    const FIRST: u32 = 0xff00_0000;

    let game_forms = complete_people();
    prepare_for_placed();
    let people = our_people();
    // Those who are made of parts throw more dice before that, which the test of parts compares.
    let has_parts = |person: &&Form<Person>| !Buildable::from(*person).templates.is_empty();
    let (with_parts, with_lists): (Vec<_>, Vec<_>) = people_with_lists(&people).into_iter().partition(has_parts);
    // The game in this test has no default objects, such as the label for special loot.
    let kept = records().iter().filter(|record| record.tag != DefaultObject::TAG);
    let contents: Vec<_> = kept.flat_map(Numbered::bytes).collect();
    let mut engine = Engine { forms: Arc::new(forms_of(&contents)), ..Engine::default() };
    engine.begin_with_people(1);
    let address_of = |id: FormId| game_forms.get(id.0).unwrap().address;

    // A quest raises this one, which is 0 when a game starts.
    let chance = forms().named(Name::new("ChanceLegendary")).unwrap();
    engine.globals.set(Link::new(chance), CHANCE, &mut engine.calendar);
    // SAFETY: globals have their value there.
    unsafe { ((address_of(chance) + VALUE) as *mut f32).write(CHANCE) };

    let mut game = game();
    let placed = PlacedInArea::new(&game);
    // The game and the port begin with the same variation of levels.
    // SAFETY: the game has a number there.
    unsafe { *game.global::<u16>(VARIATION) = 0 };
    let (mut compared, mut number) = (0, FIRST);
    with_player(&mut game, |game, set_level| {
        // SAFETY: both have the same signature.
        unsafe {
            game.with_replaced(CREATE, take_templates as *const c_void, |game| {
                ChoiceSettings::new(game, 0);
                // Both have those that the plugins want.
                let settings = &engine.forms.settings;
                game.set_settings::<DrawSettings>(settings.group());
                game.set_settings::<ChallengeSettings>(settings.group());
                game.set_settings::<LevelSettings>(settings.group());
                game.set_settings::<LegendarySettings>(settings.group());
                game.set_settings::<DifficultyFactors>(settings.group());
                for (place, level) in LEVELS.into_iter().filter(|&level| level > 0).enumerate() {
                    set_level(level);
                    engine.set_player_level(level);
                    for (index, person) in with_lists.iter().enumerate().skip(place % 2).step_by(2) {
                        for seed in 1..=SEEDS {
                            let kind = (index + seed as usize) % DIFFICULTIES.len();
                            let number_of_difficulty = (seed as i32 + index as i32) % 6;
                            engine.people.difficulty = difficulty_from_setting(number_of_difficulty, true);
                            let since_legendary = if seed == 1 { 1 << 30 } else { 0 };
                            engine.people.encounters.legendary = LegendaryOdds::after(since_legendary);
                            seed_game(game, seed);
                            let (theirs, since_legendary) = placed.choose(
                                game,
                                &ChoiceInGame {
                                    person: address_of(person.id),
                                    kind,
                                    fallback: 0,
                                    since_legendary,
                                    difficulty: number_of_difficulty,
                                    has_new_survival: true,
                                    zone_level: level,
                                },
                            );

                            number += 1;
                            let mut reference = Reference::actor(FormId(number));
                            reference.base = person.id.link();
                            let key = engine.references.add(reference).unwrap();
                            let who = engine.references.actor(key).unwrap();
                            let level_choice = DIFFICULTIES[kind];
                            engine.references.extra.actors.insert(who, Actor { level_choice, ..Actor::default() });
                            engine.people.random = Random::new(seed);
                            engine.let_come(&[key]);

                            let context = || format!("{} level {level} seed {seed} kind {kind}", person.id);
                            let templates = theirs.conditions.as_ref().map(|_| {
                                let id = |template| Some(game_forms.id(template)).filter(|id| *id != FormId(0));
                                theirs.templates.map(id)
                            });
                            let ours = engine.people.appeared.get(who).map(|appeared| &appeared.chosen);
                            assert_eq!(ours.map(|chosen| chosen.people), templates, "{}", context());
                            assert_eq!(
                                ours.map(|chosen| &chosen.conditions),
                                theirs.conditions.as_ref(),
                                "{}",
                                context()
                            );
                            assert_eq!(
                                engine.people.encounters.legendary.since_last(),
                                since_legendary,
                                "{}",
                                context()
                            );
                            compared += 1;
                            engine.forget_person(key);
                            engine.references.remove(key).unwrap();
                        }
                    }
                }
            });
        }
    });
    println!("{} people, {compared} arrivals, {} with parts left out", with_lists.len(), with_parts.len());
    assert!(compared > 1000, "only {compared}");
}
