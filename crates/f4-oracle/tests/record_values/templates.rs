//! What people take from their templates.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::c_void,
    mem,
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Form, FormId, FormType, Link,
    class::Class,
    draw::{Challenge, ChallengeSettings, Conditions, Draw, DrawSettings, Levels},
    global::Global,
    inheritance::{Choice, Chosen, People, PersonPart},
    keyword::Keyword,
    person::{Attacks, Person, PersonStats},
    placed::PlacedPerson,
    race::Race,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{
    draws::{LEVELS, conditions_at, first_value, link_lists, next_of_game, seed_game, with_player},
    labels::make_labels,
    number_field,
    numbered::{GameForms, LISTS, forms, records},
    people::same_person,
    placed::prepare_for_placed,
};

/// Where people have what `TESActorBaseData` has, and the places of links in a person.
const ACTOR_DATA: usize = 0x68;
const BASE_TEMPLATE: usize = 0x98;
const TEMPLATES: usize = 0xa0;
const LEGENDARY_CHANCE: usize = 0xa8;
const LEGENDARY: usize = 0xb0;
const ATTACKS: usize = 0x180;
const PROPERTIES: usize = 0x1a8;
const RACE: usize = 0x1b8;
/// Where people have the bits for what is from templates.
const FROM_TEMPLATES: usize = 0x7e;
const CLASS: usize = 0x240;
const FACE_OF: usize = 0x270;
/// Where races have their attacks.
const RACE_ATTACKS: usize = 0xa0;

/// Writes an address or a number into a form.
fn set(form: &GameForm, offset: usize, value: usize) {
    // SAFETY: the callers name places of the original's class that hold one.
    unsafe { ((form.address + offset) as *mut usize).write(value) };
}

/// The places in a person that link to the forms of [`GameForms`], instead of having a number as they are in the file.
fn places(person: &GameForm) -> Vec<(GameForm, usize)> {
    // SAFETY: the place has the address of 13 links, or nothing.
    let parts = GameForm { address: unsafe { person.get(TEMPLATES) } };
    let parts = (0..if parts.address == 0 { 0 } else { PersonPart::COUNT }).map(|place| (parts.address, place * 8));
    let own = [BASE_TEMPLATE, LEGENDARY_CHANCE, LEGENDARY, RACE].map(|place| (person.address, place));
    own.into_iter().chain(parts).map(|(address, place)| (GameForm { address }, place)).collect()
}

/// Links people with their templates and races, as the game does when it has read all plugins. The rest stays as it is
/// in the file, since it is only copied.
fn link_people(game: &Game, game_forms: &GameForms) {
    const ALLOCATE_ATTACKS: usize = 0x1_4013_8380;
    const SET_ATTACKS: usize = 0x1_4013_8410;

    let all = |tag| records().iter().filter(move |record| record.tag == tag);
    for race in all(Race::TAG) {
        let race = game_forms.get(race.id).unwrap();
        // SAFETY: the signature is that of the original, which does nothing if there are some.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(ALLOCATE_ATTACKS)(race.address + RACE_ATTACKS - 8) };
    }
    for person in all(Person::TAG) {
        let person = game_forms.get(person.id).unwrap();
        for (form, place) in places(&person) {
            // SAFETY: a number is there instead of an address until this.
            let id = FormId(unsafe { form.get(place) });
            let is_right = match place {
                LEGENDARY_CHANCE if form.address == person.address => forms().globals.get(id).is_some(),
                RACE if form.address == person.address => forms().races.get(id).is_some(),
                _ => is_template(Link::new(id)),
            };
            let form_there = game_forms.get(id.0).filter(|_| is_right);
            set(&form, place, form_there.map_or(0, |form| form.address));
        }
        // SAFETY: the race is linked, and the signature is that of the original.
        unsafe {
            if person.get::<usize>(ATTACKS) == 0 {
                let attacks = GameForm { address: person.get(RACE) }.get(RACE_ATTACKS);
                let set_attacks = game.function::<unsafe extern "win64" fn(usize, usize)>(SET_ATTACKS);
                set_attacks(person.address + ATTACKS - 8, attacks);
            }
        }
    }
}

fn is_template(link: Link<Any>) -> bool {
    [Person::TAG, LISTS[1]].map(Some).contains(&forms().type_of(link.id))
}

/// Compares a person who has all from the templates.
fn same_complete_person(ours: &Form<Person>, theirs: &GameForm, game_forms: &GameForms) {
    let mut ours = ours.clone();
    // The game notes here who is complete, which is undone below for the time of the comparison.
    ours.data.stats.from_templates &= !PersonStats::IS_COMPLETE;
    let templates = &mut ours.data.templates;
    // The original forgets links to what does not exist.
    for link in [&mut templates.base, &mut templates.legendary].into_iter().chain(templates.parts.iter_mut().flatten())
    {
        *link = link.filter(|link| is_template(*link));
    }

    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(ours.data.looks.face_of.map_or(FormId(0), |face| face.id), game_forms.id(theirs.get(FACE_OF)));
        assert_eq!(ours.bounds.unwrap_or_default(), theirs.get::<[[i16; 3]; 2]>(0x20));
        // Their order counts here.
        let items = GameForm { address: theirs.get(0xd8) };
        let items = (0..theirs.get::<u32>(0xe0) as usize).map(|place| GameForm { address: items.get(place * 8) });
        let items = items.map(|item| item.get::<u32>(8));
        let our_items = ours.data.contents.items.iter().map(|item| item.item.map_or(0, |item| item.id.0));
        assert!(our_items.eq(items), "{:x?}", ours.data.contents);
    }

    // For the time of the comparison, links are numbers again.
    let places = places(theirs);
    // SAFETY: as above.
    let links: Vec<usize> = places.iter().map(|(form, place)| unsafe { form.get(*place) }).collect();
    for ((form, place), link) in places.iter().zip(&links) {
        set(form, *place, game_forms.id(*link).0 as usize);
    }
    // SAFETY: as above.
    let attacks: usize = unsafe { theirs.get(ATTACKS) };
    // SAFETY: as above.
    let has_those_of =
        |race: &&Form<Race>| unsafe { game_forms.get(race.id.0).unwrap().get::<usize>(RACE_ATTACKS) } == attacks;
    if let Some(race) = forms().races.iter().find(has_those_of) {
        let link = Link::new(race.id);
        let mut expected = Attacks::default();
        expected.default_race = Some(link).filter(|link| Some(*link) != ours.data.race);
        assert_eq!(ours.data.attacks, expected);
        ours.data.attacks = Attacks::default();
        set(theirs, ATTACKS, 0);
    }
    // SAFETY: as above.
    let from_templates = unsafe { &mut *((theirs.address + FROM_TEMPLATES) as *mut u16) };
    let bits = mem::replace(from_templates, *from_templates & !PersonStats::IS_COMPLETE);
    same_person(&ours, theirs);
    *from_templates = bits;
    set(theirs, ATTACKS, attacks);
    for ((form, place), link) in places.iter().zip(links) {
        set(form, *place, link);
    }
}

/// What the game chose, until the test looks at it.
#[derive(Default)]
struct Appeared {
    templates: [usize; PersonPart::COUNT],
    conditions: Option<Conditions>,
}

/// What the chance of legendary people is multiplied by, instead of by what the difficulty says.
const CHANCE_MULTIPLIER: f32 = 10.0;

thread_local! {
    static APPEARED: RefCell<Appeared> = RefCell::default();
    static GAME_FORMS: Cell<Option<&'static GameForms>> = const { Cell::new(None) };
    static DEFAULT_PERSON: Cell<usize> = const { Cell::new(0) };
    static PLACE_LEVEL: Cell<u16> = const { Cell::new(1) };
}

/// Cuts off what the game does to somebody in the world with the templates that it chose, and takes them instead.
fn cut_off_world(game: &mut Game) {
    extern "win64" fn nothing() {}
    extern "win64" fn is_in_no_save(_: usize, _form: usize, _changes: u32) -> bool {
        false
    }
    extern "win64" fn place_level(_: usize, _is_varied: bool) -> u16 {
        PLACE_LEVEL.get()
    }
    extern "win64" fn multipliers(_difficulty: u32, chance: &mut f32, rarity: &mut f32) {
        [*chance, *rarity] = [CHANCE_MULTIPLIER, 1.0];
    }
    extern "win64" fn take_conditions(_: usize, conditions: usize, _are_none: bool) {
        // SAFETY: the game passes its `INSTANCE_FILTER`.
        let conditions = unsafe { conditions_at(conditions, GAME_FORMS.get().unwrap()) };
        APPEARED.with_borrow_mut(|appeared| appeared.conditions = Some(conditions));
    }

    let replacements: [(usize, *const c_void); 10] = [
        // `TESObjectREFR::GetCalcLevel`, `SetLeveledCreature`, `Actor::SetObjectReference`.
        (0x1_4047_f570, place_level as *const c_void),
        (0x1_4048_01f0, nothing as *const c_void),
        (0x1_40d8_8870, nothing as *const c_void),
        // `BGSMod::Template::Items::CreateInstanceDataForReference`.
        (0x1_4005_1700, take_conditions as *const c_void),
        // `TESForm::ReserveUnloadedFormID`, `Actor::SwitchRace`, `Actor::ClearCachedActorValues`.
        (0x1_4015_2ef0, nothing as *const c_void),
        (0x1_40db_6ba0, nothing as *const c_void),
        (0x1_40df_7510, nothing as *const c_void),
        // `TESNPC::AutoCalcSkillsAttributes`, which the port does not have yet.
        (0x1_405b_adf0, nothing as *const c_void),
        // `GamePlayFormulas::GetDifficultyLegendaryMultipliers`.
        (0x1_4066_4d10, multipliers as *const c_void),
        // `BGSSaveLoadGame::GetChange`.
        (0x1_40cd_cf40, is_in_no_save as *const c_void),
    ];
    for (address, function) in replacements {
        // SAFETY: the signatures are those of the originals, or the results are not used. No other test needs these.
        unsafe { game.replace(address, function) };
    }
}

/// Lets the game read all people and take what comes from their templates.
fn complete_people() -> &'static GameForms {
    const USES_MADE_HEADS: usize = 0x1_4373_3ce0;
    const COPY_FROM_TEMPLATES: usize = 0x1_405b_81b0;

    make_labels();
    let mut game = game();
    // SAFETY: a byte, the value of a setting. With heads that were made before, the original leaves out most tints.
    unsafe { game.global::<u8>(USES_MADE_HEADS).write(0) };
    cut_off_world(&mut game);
    // Races only need to have attacks.
    let read = [Person::TAG, Global::TAG, Keyword::TAG, Tag(*b"WEAP")];
    let mut game_forms = GameForms::load(&game, |tag| LISTS.contains(&tag) || read.contains(&tag));
    link_lists(&mut game, &game_forms);
    link_people(&game, &game_forms);
    make_default_person(&game, &mut game_forms);
    for person in all_people() {
        let form = game_forms.get(person.id.0).unwrap();
        // SAFETY: the signature is that of the original.
        game.with_actor_values(|| unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize)>(COPY_FROM_TEMPLATES)(form.address + ACTOR_DATA, 0);
        });
    }
    let game_forms = Box::leak(Box::new(game_forms));
    GAME_FORMS.set(Some(game_forms));
    game_forms
}

fn all_people() -> impl Iterator<Item = &'static Form<Person>> {
    forms().people.iter()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_take_the_same_from_templates() {
    let game_forms = complete_people();
    let people = People::new(forms());
    let mut with_faces = 0;
    for person in all_people() {
        let ours = people.get(person.id).unwrap();
        with_faces += u32::from(ours.data.looks.face_of.is_some());
        same_complete_person(ours, &game_forms.get(person.id.0).unwrap(), game_forms);
    }
    println!("{} people, {with_faces} with the face of another", forms().people.len());
    assert_ne!(with_faces, 0);
}

/// People who have leveled lists as templates, each kind of choice once.
fn people_with_lists<'a>(people: &'a People<'_>) -> Vec<&'a Form<Person>> {
    let mut seen = HashSet::new();
    let all = all_people().map(|person| people.get(person.id).unwrap());
    all.filter(|person| {
        let Person { templates, stats, .. } = &person.data;
        let links = [templates.base, templates.legendary].into_iter().chain(templates.parts.into_iter().flatten());
        let links: Vec<_> = links.collect();
        let is_each_anew = stats.flags & PersonStats::CHOOSES_FOR_EACH_PART != 0;
        let has_list = links.iter().flatten().any(|link| forms().leveled_characters.get(link.id).is_some());
        has_list && seen.insert((links, templates.legendary_chance, stats.from_templates, is_each_anew))
    })
    .collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_templates_are_chosen() {
    const CREATE: usize = 0x1_4014_9340;
    const CHOOSE: usize = 0x1_4014_8c40;
    const FALLBACK: usize = 0x1_458d_35b0;
    /// How many people appeared since the last legendary one.
    const SINCE_LEGENDARY: usize = 0x1_458d_35f0;
    /// Where references have what they are made from.
    const BASE: usize = 0xe0;
    const SEEDS: u32 = 10;
    /// Where globals have their value.
    const VALUE: usize = 0x30;
    const CHANCE: f32 = 5.0;

    /// Stands in for `TESActorBaseData::CreateTemplateActorBase`.
    extern "win64" fn take_templates(original: usize, templates: *const [usize; PersonPart::COUNT]) -> usize {
        // SAFETY: the game passes that many.
        APPEARED.with_borrow_mut(|appeared| appeared.templates = unsafe { *templates });
        original
    }

    let game_forms = complete_people();
    prepare_for_placed();
    let forms = forms();
    let people = People::new(forms);
    let with_lists = people_with_lists(&people);
    let fallback = all_people().next().unwrap().id;
    let mut counts = [0; 2];
    // A quest changes this one, which is 0 when a game starts.
    let changed = forms.named(Name::new("ChanceLegendary")).unwrap();
    let value_of = |global: Link<Global>| if global.id == changed { Some(CHANCE) } else { first_value(global) };
    // SAFETY: globals have their value there.
    unsafe { ((game_forms.get(changed.0).unwrap().address + VALUE) as *mut f32).write(CHANCE) };
    let mut game = game();
    let difficulties = [None, Some(0), Some(1), Some(2), Some(3), Some(5)];
    let places = difficulties.map(|difficulty| {
        // The base is set for each choice.
        let base = number_field(b"NAME", &[7]);
        let difficulty = difficulty.map(|difficulty| number_field(b"XLCM", &[difficulty]));
        let data = [base, difficulty.unwrap_or_default()].concat();
        game.load_form(PlacedPerson::TAG, 131, &data)
    });
    let mut compare = |game: &Game, set_level: &dyn Fn(u16), person: &Form<Person>, settings, level: u16, seed: u32| {
        let (settings, challenges): (DrawSettings, ChallengeSettings) = settings;
        let address = game_forms.get(person.id.0).unwrap().address;
        let kind = seed as usize % difficulties.len();
        let can_be_legendary = seed.is_multiple_of(4);
        let fallback = (seed % 3 != 0).then_some(fallback);
        let player_level = (seed % 50) as u16;
        PLACE_LEVEL.set(level);
        set_level(player_level);
        set(&places[kind], BASE, address);
        APPEARED.take();
        seed_game(game, seed);
        // SAFETY: the signature is that of the original, and the game has a pointer and a number there.
        unsafe {
            let fallback = fallback.map_or(0, |id| game_forms.get(id.0).unwrap().address);
            *game.global::<usize>(FALLBACK) = fallback;
            *game.global::<u32>(SINCE_LEGENDARY) = if can_be_legendary { 1 << 30 } else { 0 };
            let choose = game.function::<unsafe extern "win64" fn(usize, usize, bool)>(CHOOSE);
            choose(address + ACTOR_DATA, places[kind].address, true);
        }
        let theirs = APPEARED.take();

        let mut random = Random::new(seed);
        let templates = &person.data.templates;
        let chance = templates.legendary_chance.and_then(value_of);
        let is_legendary = can_be_legendary
            && templates.legendary.is_some_and(is_template)
            && chance.is_some_and(|chance| (random.index_between(0, 100) as f32) < chance * CHANCE_MULTIPLIER);
        let challenge = Challenge::new(level, difficulties[kind].filter(|_| !is_legendary), &challenges);
        let draw = Draw {
            forms,
            globals: &value_of,
            settings,
            special_keyword: None,
            player_level,
            is_limited_to_player: true,
            levels: challenge.levels,
        };
        let choice = Choice { draw: &draw, level: challenge.level, is_legendary, fallback };
        let ours = people.choose(&person.data, choice, &mut random);
        let theirs = theirs.conditions.map(|conditions| {
            let people = theirs.templates.map(|template| Some(game_forms.id(template)).filter(|id| *id != FormId(0)));
            Chosen { people, conditions }
        });
        let context = || format!("{} level {level} seed {seed} legendary {is_legendary}", person.id);
        assert_eq!(ours, theirs, "{}", context());
        if ours.is_some() {
            assert_eq!(random.number(), next_of_game(game), "{}", context());
            counts[0] += 1;
            counts[1] += u32::from(is_legendary);
        }
    };
    with_player(&mut game, |game, set_level| {
        // SAFETY: both have the same signature.
        unsafe {
            game.with_replaced(CREATE, take_templates as *const c_void, |game| {
                for group in 0..10 {
                    let settings = (game.settings(group), game.settings(group));
                    for person in &with_lists {
                        for level in LEVELS {
                            for seed in group * SEEDS + 1..=(group + 1) * SEEDS {
                                compare(game, set_level, person, settings, level, seed);
                            }
                        }
                    }
                }
                game.settings::<DrawSettings>(0);
                game.settings::<ChallengeSettings>(0);
            });
        }
    });
    println!("{} people, {} choices, {} of them legendary", with_lists.len(), counts[0], counts[1]);
    assert!(counts.iter().all(|count| *count > 0));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_appear_the_same() {
    const CREATE: usize = 0x1_4014_9340;
    /// Where the thread has whether new forms get no number.
    const HAS_NO_NUMBER: usize = 0x6fa;

    let game_forms = complete_people();
    let people = People::new(forms());
    let mut random = Random::new(1);
    let mut seen = HashSet::new();
    for person in people_with_lists(&people) {
        for level in LEVELS {
            let draw = Draw {
                forms: forms(),
                globals: &first_value,
                settings: DrawSettings::default(),
                special_keyword: None,
                player_level: level,
                is_limited_to_player: false,
                levels: Levels::AllBelow,
            };
            let is_legendary = random.below(4) == 0;
            let choice = Choice { draw: &draw, level, is_legendary, fallback: None };
            let Some(chosen) = people.choose(&person.data, choice, &mut random) else { continue };
            if !seen.insert((person.id, chosen.people)) {
                continue;
            }
            let address = |id: Option<FormId>| id.map_or(0, |id| game_forms.get(id.0).unwrap().address);
            let templates = chosen.people.map(address);
            let theirs = {
                let game = game();
                use_default_person(&game);
                let original = address(Some(person.id));
                let has_no_number = game.thread_local::<u8>(HAS_NO_NUMBER);
                // SAFETY: the signature is that of the original, and the byte is the thread's own.
                unsafe {
                    let create = game
                        .function::<unsafe extern "win64" fn(usize, *const [usize; PersonPart::COUNT]) -> usize>(
                            CREATE,
                        );
                    has_no_number.write(1);
                    let address = game.with_actor_values(|| create(original, &raw const templates));
                    has_no_number.write(0);
                    GameForm { address }
                }
            };
            same_complete_person(&people.appear(person, &chosen), &theirs, game_forms);
        }
    }
    println!("{} people appeared", seen.len());
    assert!(!seen.is_empty());
}

/// Makes the person whom the original uses for templates that are missing.
fn make_default_person(game: &Game, game_forms: &mut GameForms) {
    let first = |tag| records().iter().find(|record| record.tag == tag).unwrap().id;
    let person = game.create_form(Person::TAG).unwrap();
    // The class stays a number, as for others.
    set(&person, RACE, game_forms.get(first(Race::TAG)).unwrap().address);
    set(&person, CLASS, first(Class::TAG) as usize);
    // So do its actor values, which it got when it was made.
    // SAFETY: there is an array of pairs of a form and a number, and all forms have their number there.
    unsafe {
        let values = GameForm { address: person.get(PROPERTIES) };
        let items = GameForm { address: values.get(0) };
        for place in 0..values.get::<u32>(0x10) as usize {
            let value = GameForm { address: items.get(place * 0x10) };
            set(&items, place * 0x10, value.get::<u32>(0x14) as usize);
        }
    }
    game_forms.take_for_none(&person);
    DEFAULT_PERSON.set(person.address);
    use_default_person(game);
}

/// Gives the game the default person of this test. Others that run beside it have their own.
fn use_default_person(game: &Game) {
    const PLACE: usize = 0x1_459d_acd0;
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(PLACE) = DEFAULT_PERSON.get() };
}
