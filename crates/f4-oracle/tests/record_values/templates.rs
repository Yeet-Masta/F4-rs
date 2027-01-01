//! What people take from their templates.

use std::{cell::RefCell, ffi::c_void, mem, slice};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Form, FormId, FormType, Link,
    class::Class,
    draw::{Challenge, ChallengeSettings, Conditions, Draw, DrawSettings},
    global::Global,
    inheritance::{Choice, Chosen, Part, People},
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
    draws::{conditions_at, first_value, link_lists, next_of_game, seed_game, with_player},
    labels::make_labels,
    number_field,
    numbered::{GameForms, LISTS, forms, records},
    people::same_person,
};

/// Where people have what `TESActorBaseData` has, and the places of links in a person.
const ACTOR_DATA: usize = 0x68;
const BASE_TEMPLATE: usize = 0x98;
const TEMPLATES: usize = 0xa0;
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
    let parts = (0..if parts.address == 0 { 0 } else { Part::COUNT }).map(|place| (parts.address, place * 8));
    let own = [BASE_TEMPLATE, LEGENDARY, RACE].map(|place| (person.address, place));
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
        let items = slice::from_raw_parts(theirs.get::<*const usize>(0xd8), theirs.get::<u32>(0xe0) as usize);
        let items = items.iter().map(|&address| GameForm { address }.get::<u32>(8));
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
    person: usize,
    templates: [usize; Part::COUNT],
    conditions: Option<Conditions>,
}

thread_local! {
    static APPEARED: RefCell<Appeared> = RefCell::default();
    static GAME_FORMS: RefCell<Option<GameForms>> = const { RefCell::new(None) };
    static PLACE_LEVEL: RefCell<u16> = const { RefCell::new(1) };
}

/// Cuts off what the game does to somebody in the world with the templates that it chose, and takes them instead.
fn watch_appearance(game: &mut Game) {
    extern "win64" fn nothing() {}
    extern "win64" fn is_in_no_save(_: usize, _form: usize, _changes: u32) -> bool {
        false
    }
    extern "win64" fn place_level(_: usize, _is_varied: bool) -> u16 {
        PLACE_LEVEL.with_borrow(|level| *level)
    }
    extern "win64" fn take_templates(_: usize, _original: usize, templates: *const [usize; Part::COUNT]) {
        // SAFETY: the game passes that many.
        APPEARED.with_borrow_mut(|appeared| appeared.templates = unsafe { *templates });
    }
    extern "win64" fn take_person(_: usize, person: usize) {
        APPEARED.with_borrow_mut(|appeared| appeared.person = person);
    }
    extern "win64" fn take_conditions(_: usize, conditions: usize, _are_none: bool) {
        // SAFETY: the game passes its `INSTANCE_FILTER`.
        let conditions = GAME_FORMS.with_borrow(|forms| unsafe { conditions_at(conditions, forms.as_ref().unwrap()) });
        APPEARED.with_borrow_mut(|appeared| appeared.conditions = Some(conditions));
    }

    let replacements: [(usize, *const c_void); 9] = [
        // `TESObjectREFR::GetCalcLevel`, `SetLeveledCreature`, `Actor::SetObjectReference`.
        (0x1_4047_f570, place_level as *const c_void),
        (0x1_4048_01f0, take_templates as *const c_void),
        (0x1_40d8_8870, take_person as *const c_void),
        // `BGSMod::Template::Items::CreateInstanceDataForReference`.
        (0x1_4005_1700, take_conditions as *const c_void),
        // `TESForm::ReserveUnloadedFormID`, `Actor::SwitchRace`, `Actor::ClearCachedActorValues`.
        (0x1_4015_2ef0, nothing as *const c_void),
        (0x1_40db_6ba0, nothing as *const c_void),
        (0x1_40df_7510, nothing as *const c_void),
        // `TESNPC::AutoCalcSkillsAttributes`, which the port does not have yet.
        (0x1_405b_adf0, nothing as *const c_void),
        // `BGSSaveLoadGame::GetChange`.
        (0x1_40cd_cf40, is_in_no_save as *const c_void),
    ];
    for (address, function) in replacements {
        // SAFETY: the signatures are those of the originals, or the results are not used. No other test needs these.
        unsafe { game.replace(address, function) };
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_take_the_same_from_templates() {
    const USES_MADE_HEADS: usize = 0x1_4373_3ce0;
    const COPY_FROM_TEMPLATES: usize = 0x1_405b_81b0;

    make_labels();
    let (records, forms) = (records(), forms());
    let mut game = game();
    // SAFETY: a byte, the value of a setting. With heads that were made before, the original leaves out most tints.
    unsafe { game.global::<u8>(USES_MADE_HEADS).write(0) };
    watch_appearance(&mut game);
    // Races only need to have attacks.
    let read = [Person::TAG, Global::TAG, Keyword::TAG, Tag(*b"WEAP")];
    let mut game_forms = GameForms::load(&game, |tag| LISTS.contains(&tag) || read.contains(&tag));
    link_lists(&mut game, &game_forms);
    link_people(&game, &game_forms);
    make_default_person(&game, &mut game_forms);

    let all = || records.iter().filter(|record| record.tag == Person::TAG);
    for person in all() {
        let form = game_forms.get(person.id).unwrap();
        // SAFETY: the signature is that of the original.
        game.with_actor_values(|| unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize)>(COPY_FROM_TEMPLATES)(form.address + ACTOR_DATA, 0);
        });
    }
    // Comparisons ask for the game themselves.
    drop(game);
    let people = People::new(forms);
    let mut with_templates = 0;
    let mut bad = 0;
    for person in all() {
        let ours = people.get(FormId(person.id)).unwrap();
        with_templates += u32::from(ours.data.looks.face_of.is_some());
        let t = game_forms.get(person.id).unwrap();
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| same_complete_person(ours, &t, &game_forms)))
            .is_err()
        {
            bad += 1;
            println!(
                "BAD {:x} {:?} {:?} {:x}",
                person.id, ours.name, ours.data.templates, ours.data.stats.from_templates
            );
            if bad > 200 {
                break;
            }
        }
    }
    println!("bad {bad}");
    println!("{} people, {with_templates} with the face of another", all().count());
}

/// Makes the person whom the original uses for templates that are missing.
fn make_default_person(game: &Game, game_forms: &mut GameForms) {
    const DEFAULT_PERSON: usize = 0x1_459d_acd0;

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
            println!("AV {:x} {}", value.get::<u32>(0x14), items.get::<f32>(place * 0x10 + 8));
            set(&items, place * 0x10, value.get::<u32>(0x14) as usize);
        }
    }
    game_forms.take_for_none(&person);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(DEFAULT_PERSON) = person.address };
}
