//! What people take from their templates.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::c_void,
    mem,
};

use f4_core::{
    formulas::difficulty::{Difficulty, DifficultyFactors},
    name::Name,
    random::Random,
};
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Form, FormId, FormType, Link,
    added::AddedEntries,
    class::Class,
    draw::{ChallengeSettings, Conditions, Draw, DrawSettings, Levels},
    global::Global,
    inheritance::{Choice, Chosen, Encounters, People, PersonPart},
    legendary::{LegendaryOdds, LegendaryRules, LegendarySettings, difficulty_from_setting},
    levels::{LevelSettings, Place},
    person::{Attacks, Person, PersonStats},
    placed::PlacedPerson,
    race::Race,
    vitals::VitalSettings,
    zone::EncounterZone,
    zone_state::ZoneState,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};

use crate::{
    draws::{LEVELS, conditions_at, first_value, link_lists, next_of_game, seed_game, with_player},
    labels::{LABELS, PLACES, make_labels},
    number_field,
    numbered::{GameForms, LISTS, Numbered, forms, records},
    people::same_person,
    placed::prepare_for_placed,
    races::watch_animations,
};

mod arriving;

/// Where people have what `TESActorBaseData` has, and the places of links in a person.
const ACTOR_DATA: usize = 0x68;
const BASE_TEMPLATE: usize = 0x98;
const TEMPLATES: usize = 0xa0;
const LEGENDARY_CHANCE: usize = 0xa8;
const LEGENDARY: usize = 0xb0;
const ATTACKS: usize = 0x180;
const RACE: usize = 0x1b8;
const GIFTS: usize = 0x250;
const COMBAT_STYLE: usize = 0x258;
const SOUNDS: usize = 0x290;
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
    /// Those that have no list. The last ones are for clothes, power armor, packages and the faction for crimes.
    const OWN: [usize; 13] = [
        BASE_TEMPLATE,
        LEGENDARY_CHANCE,
        LEGENDARY,
        RACE,
        CLASS,
        GIFTS,
        COMBAT_STYLE,
        0x2a0,
        0x2a8,
        0x2b0,
        0x2b8,
        0x2c0,
        0x2c8,
    ];

    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let list = |address: usize, count: usize, step: usize| {
            (0..if address == 0 { 0 } else { count }).map(move |place| (address, place * step))
        };
        let parts = list(person.get(TEMPLATES), PersonPart::COUNT, 8);
        let head_data = list(person.get(0x248), 3, 8);
        let head_parts = list(person.get(0x2d0), person.get::<u8>(0x2e8).into(), 8);
        let has_own_sounds = person.get::<u32>(0x70) & PersonStats::HAS_OWN_SOUNDS != 0;
        let sounds: usize = person.get(SOUNDS);
        let loops = if has_own_sounds && sounds & !1 != 0 {
            let sounds = GameForm { address: sounds & !1 };
            list(sounds.get(0), sounds.get::<u32>(0x10) as usize * 2, 8)
        } else {
            list(0, 0, 0)
        };
        let sounds_of = (!has_own_sounds).then_some((person.address, SOUNDS));
        let own = OWN.map(|place| (person.address, place)).into_iter().chain(sounds_of);
        let all = own.chain(parts).chain(head_data).chain(head_parts).chain(loops).chain(properties(person, 0x1a0));
        all.map(|(address, place)| (GameForm { address }, place)).collect()
    }
}

/// The places of the links in the actor values that a `BGSPropertySheet` has.
///
/// # Safety
///
/// There must be one at the offset.
unsafe fn properties(form: &GameForm, offset: usize) -> impl Iterator<Item = (usize, usize)> {
    // SAFETY: the caller vouches for it, and it has the address of an array, or nothing.
    let (items, count) = unsafe {
        let array = GameForm { address: form.get(offset + 8) };
        if array.address == 0 { (0, 0) } else { (array.get(0), array.get::<u32>(0x10) as usize) }
    };
    (0..count).map(move |place| (items, place * 0x10))
}

/// Lets the game do what it does with all races and people when it has read all plugins, before it looks at templates.
fn finish_forms(game: &mut Game, game_forms: &GameForms) {
    const ALLOCATE_ATTACKS: usize = 0x1_4013_8380;
    const SET_ATTACKS: usize = 0x1_4013_8410;
    /// The place of `InitItemImpl` in the tables of virtual functions.
    const FINISH: usize = 22;
    const LINK_PROPERTIES: usize = 0x1_4005_4e70;
    /// Finds the default object for those who do not say how they fight.
    const DEFAULT_STYLE: usize = 0x1_4030_efa0;
    const LABEL_OF_PLACE: usize = 0x1_4056_9070;
    const SUBGRAPH: usize = 0x1_4003_07b0;
    const READ_FACE_REGIONS: usize = 0x1_4060_5ad0;

    /// Stands in for `BGSKeyword::GetTypedKeywordByIndex`.
    extern "win64" fn label_of_place(kind: i32, place: u16) -> usize {
        let label = PLACES.with_borrow(|places| places.get(usize::from(place)).copied());
        let Some((_, id)) = label.filter(|(other, _)| *other == kind) else { return 0 };
        // The list only has labels that exist.
        if forms().keywords.get(FormId(id)).is_none() {
            return 0;
        }
        LABELS.with_borrow(|labels| labels.as_ref().unwrap()[&id].as_ptr().expose_provenance())
    }
    extern "win64" fn no() -> bool {
        false
    }
    extern "win64" fn default_style() -> usize {
        DEFAULT_COMBAT_STYLE.get()
    }

    // SAFETY: the signatures are those of the originals, and nothing else needs these three: files with animations and
    // with regions of faces, which the test does not have, and the list of labels, which is that of `make_labels`.
    unsafe {
        game.replace(SUBGRAPH, no as *const c_void);
        game.replace(READ_FACE_REGIONS, no as *const c_void);
        game.replace(LABEL_OF_PLACE, label_of_place as *const c_void);
        game.replace(DEFAULT_STYLE, default_style as *const c_void);
    }
    DEFAULT_COMBAT_STYLE.set(game_forms.get(default_style_id().0).unwrap().address);
    let all = |tag| records().iter().filter(move |record| record.tag == tag);
    let form_of = |record: &Numbered| game_forms.get(record.id).unwrap();
    game_forms.with_numbers(game, |game| {
        // SAFETY: the signatures are those of the originals, and a place in a table has a function.
        unsafe {
            let finish = |form: &GameForm| {
                let function = GameForm { address: form.get(0) }.get(FINISH * 8);
                game.function::<unsafe extern "win64" fn(usize)>(function)(form.address);
            };
            let link_properties = |form: &GameForm, offset| {
                let link = game.function::<unsafe extern "win64" fn(usize, usize)>(LINK_PROPERTIES);
                link(form.address + offset, form.address);
            };
            all(Class::TAG).for_each(|record| link_properties(&form_of(record), 0x58));
            all(Tag(*b"HDPT")).for_each(|record| finish(&form_of(record)));
            for race in all(Race::TAG) {
                let race = form_of(race);
                // It does nothing if there are some.
                game.function::<unsafe extern "win64" fn(usize)>(ALLOCATE_ATTACKS)(race.address + RACE_ATTACKS - 8);
                link_properties(&race, 0xa8);
                finish(&race);
            }
            for person in all(Person::TAG) {
                let person = form_of(person);
                link_person(&person, game_forms);
                if person.get::<usize>(ATTACKS) == 0 {
                    let attacks = GameForm { address: person.get(RACE) }.get(RACE_ATTACKS);
                    let set_attacks = game.function::<unsafe extern "win64" fn(usize, usize)>(SET_ATTACKS);
                    set_attacks(person.address + ATTACKS - 8, attacks);
                }
                link_properties(&person, 0x1a0);
            }
            all(Person::TAG).for_each(|record| finish(&form_of(record)));
        }
    });
}

/// Links a person with templates, race and the global for legendary people, which the parts of a form do in the game.
fn link_person(person: &GameForm, game_forms: &GameForms) {
    // SAFETY: the place has the address of 13 links, or nothing.
    let parts: usize = unsafe { person.get(TEMPLATES) };
    let parts = (0..if parts == 0 { 0 } else { PersonPart::COUNT }).map(|place| (parts, place * 8));
    let own = [BASE_TEMPLATE, LEGENDARY_CHANCE, LEGENDARY, RACE].map(|place| (person.address, place));
    for (address, place) in own.into_iter().chain(parts) {
        let form = GameForm { address };
        // SAFETY: a number is there instead of an address until this.
        let id = FormId(unsafe { form.get(place) });
        let is_right = match place {
            LEGENDARY_CHANCE if address == person.address => forms().globals.get(id).is_some(),
            RACE if address == person.address => forms().races.get(id).is_some(),
            _ => is_template(Link::new(id)),
        };
        let form_there = game_forms.get(id.0).filter(|_| is_right);
        set(&form, place, form_there.map_or(0, |form| form.address));
    }
}

/// The style of those who do not say how they fight.
fn default_style_id() -> FormId {
    let objects = forms().default_object_lists.iter().next().unwrap();
    objects.data.forms[b"CSTY"].unwrap().id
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
    // The original forgets links to what does not exist, but for some that are only copied in this test.
    for link in [&mut templates.base, &mut templates.legendary].into_iter().chain(templates.parts.iter_mut().flatten())
    {
        *link = link.filter(|link| is_template(*link));
    }
    let data = &mut ours.data;
    let exists = |id: FormId, tags: &[&[u8; 4]]| forms().type_of(id).is_some_and(|tag| tags.contains(&&tag.0));
    data.gifts = data.gifts.filter(|link| exists(link.id, &[b"FLST"]));
    data.class = data.class.filter(|link| exists(link.id, &[b"CLAS"]));
    data.far_skin = data.far_skin.filter(|link| exists(link.id, &[b"ARMO"]));
    data.power_armor = data.power_armor.filter(|link| exists(link.id, &[b"FURN"]));
    data.crime_faction = data.crime_faction.filter(|link| exists(link.id, &[b"FACT"]));
    for outfit in [&mut data.outfit, &mut data.sleep_outfit] {
        *outfit = outfit.filter(|link| exists(link.id, &[b"OTFT"]));
    }

    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(ours.data.looks.face_of.map_or(FormId(0), |face| face.id), game_forms.id(theirs.get(FACE_OF)));
        assert_eq!(ours.bounds.unwrap_or_default(), theirs.get::<[[i16; 3]; 2]>(0x20));
        // Their order counts here.
        let items = GameForm { address: theirs.get(0xd8) };
        let items = (0..theirs.get::<u32>(0xe0) as usize).map(|place| GameForm { address: items.get(place * 8) });
        // Records can say that there are more items than they have. Then places stay empty.
        let items = items.filter(|item| item.address != 0).map(|item| item.get::<u32>(8));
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

thread_local! {
    static APPEARED: RefCell<Appeared> = RefCell::default();
    static GAME_FORMS: Cell<Option<&'static GameForms>> = const { Cell::new(None) };
    static DEFAULT_PERSON: Cell<usize> = const { Cell::new(0) };
    static DEFAULT_COMBAT_STYLE: Cell<usize> = const { Cell::new(0) };
}

/// Cuts off what the game does to somebody in the world with the templates that it chose, and takes them instead.
fn cut_off_world(game: &mut Game) {
    extern "win64" fn nothing() {}
    extern "win64" fn is_in_no_save(_: usize, _form: usize, _changes: u32) -> bool {
        false
    }
    extern "win64" fn take_conditions(_: usize, conditions: usize, _are_none: bool) {
        // SAFETY: the game passes its `INSTANCE_FILTER`.
        let conditions = unsafe { conditions_at(conditions, GAME_FORMS.get().unwrap()) };
        APPEARED.with_borrow_mut(|appeared| appeared.conditions = Some(conditions));
    }

    let replacements: [(usize, *const c_void); 7] = [
        // `TESObjectREFR::SetLeveledCreature`, `Actor::SetObjectReference`.
        (0x1_4048_01f0, nothing as *const c_void),
        (0x1_40d8_8870, nothing as *const c_void),
        // `BGSMod::Template::Items::CreateInstanceDataForReference`.
        (0x1_4005_1700, take_conditions as *const c_void),
        // `TESForm::ReserveUnloadedFormID`, `Actor::SwitchRace`, `Actor::ClearCachedActorValues`.
        (0x1_4015_2ef0, nothing as *const c_void),
        (0x1_40db_6ba0, nothing as *const c_void),
        (0x1_40df_7510, nothing as *const c_void),
        // `BGSSaveLoadGame::GetChange`.
        (0x1_40cd_cf40, is_in_no_save as *const c_void),
    ];
    for (address, function) in replacements {
        // SAFETY: the signatures are those of the originals, or the results are not used. No other test needs these.
        unsafe { game.replace(address, function) };
    }
}

/// The level of the player while the game reads everybody.
const PLAYER_LEVEL: u16 = 30;

/// Lets the game read all people, and take what comes from race, class and templates.
pub fn complete_people() -> &'static GameForms {
    const USES_MADE_HEADS: usize = 0x1_4373_3ce0;
    const COPY_FROM_TEMPLATES: usize = 0x1_405b_81b0;
    const READ: [&[u8; 4]; 8] = [b"NPC_", b"RACE", b"CLAS", b"HDPT", b"CLFM", b"GLOB", b"KYWD", b"WEAP"];

    make_labels();
    watch_animations();
    let mut game = game();
    // SAFETY: a byte, the value of a setting. With heads that were made before, the original leaves out most tints.
    unsafe { game.global::<u8>(USES_MADE_HEADS).write(0) };
    cut_off_world(&mut game);
    let mut game_forms = GameForms::load(&game, |tag| LISTS.contains(&tag) || READ.contains(&&tag.0));
    for value in game.actor_values() {
        // SAFETY: all forms have their number there.
        game_forms.replace(unsafe { value.get(0x14) }, &value);
    }
    link_lists(&mut game, &game_forms);
    with_player(&mut game, |game, set_level| {
        set_level(PLAYER_LEVEL);
        finish_forms(game, &game_forms);
        make_default_person(game, &mut game_forms);
        for person in all_people() {
            let form = game_forms.get(person.id.0).unwrap();
            // SAFETY: the signature is that of the original.
            game.with_actor_values(|| unsafe {
                let copy = game.function::<unsafe extern "win64" fn(usize, usize)>(COPY_FROM_TEMPLATES);
                copy(form.address + ACTOR_DATA, 0);
            });
        }
    });
    let game_forms = Box::leak(Box::new(game_forms));
    GAME_FORMS.set(Some(game_forms));
    game_forms
}

/// The same people in the port.
pub fn our_people() -> People<'static> {
    People::new(forms(), PLAYER_LEVEL, VitalSettings::default())
}

pub fn all_people() -> impl Iterator<Item = &'static Form<Person>> {
    forms().people.iter()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_take_the_same_from_templates() {
    let game_forms = complete_people();
    let people = our_people();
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

/// All settings that choices depend on.
struct ChoiceSettings {
    draw: DrawSettings,
    challenge: ChallengeSettings,
    level: LevelSettings,
    legendary: LegendarySettings,
    factors: DifficultyFactors,
}

impl ChoiceSettings {
    /// The same ones as the game has from now on. See [`Game::settings`].
    fn new(game: &Game, seed: u32) -> Self {
        let (draw, mut challenge) = (game.settings(seed), game.settings::<ChallengeSettings>(seed));
        let level: LevelSettings = game.settings(seed);
        // Both have this setting, and the game only has one value for it.
        challenge.easy = level.share_elsewhere;
        Self { draw, challenge, level, legendary: game.settings(seed), factors: game.settings(seed) }
    }
}

/// How hard people can be placed.
const DIFFICULTIES: [Option<u32>; 6] = [None, Some(0), Some(1), Some(2), Some(3), Some(5)];

/// Somebody for whom the game chooses templates, and how.
struct ChoiceInGame {
    person: usize,
    /// The place in [`DIFFICULTIES`].
    kind: usize,
    fallback: usize,
    since_legendary: u32,
    difficulty: i32,
    has_new_survival: bool,
    zone_level: u16,
}

/// People who stand in an area, one for each of [`DIFFICULTIES`]. Who they are is set for each choice.
struct PlacedInArea {
    places: [GameForm; DIFFICULTIES.len()],
    zone: GameForm,
}

impl PlacedInArea {
    fn new(game: &Game) -> Self {
        /// Where the extra data of a reference has the area.
        const ZONE: usize = 0x18;

        let places = DIFFICULTIES.map(|difficulty| {
            let difficulty = difficulty.map(|difficulty| number_field(b"XLCM", &[difficulty]));
            let fields = [number_field(b"NAME", &[7]), difficulty.unwrap_or_default(), number_field(b"XEZN", &[7])];
            game.load_form(PlacedPerson::TAG, 131, &fields.concat())
        });
        let zone = game.load_form(EncounterZone::TAG, 131, &[]);
        for place in &places {
            // SAFETY: the signature is that of the original, and references have their extra data there.
            let extra = unsafe {
                let find = game.function::<unsafe extern "win64" fn(usize, u8) -> usize>(0x1_4004_36a0);
                GameForm { address: find(place.get(0x100), 0x70) }
            };
            set(&extra, ZONE, zone.address);
        }
        Self { places, zone }
    }

    /// Lets the game choose. Gives what it chose, and how many people appeared since the last legendary one.
    fn choose(&self, game: &Game, choice: &ChoiceInGame) -> (Appeared, u32) {
        const CHOOSE: usize = 0x1_4014_8c40;
        const FALLBACK: usize = 0x1_458d_35b0;
        const SINCE_LEGENDARY: usize = 0x1_458d_35f0;
        const DIFFICULTY: usize = 0x1_4379_5c60;
        const HAS_NEW_SURVIVAL: usize = 0x1_4379_5de0;
        /// Where references have what they are made from, and areas their level.
        const BASE: usize = 0xe0;
        const ZONE_LEVEL: usize = 0x44;
        /// What the two settings are if no file changes them.
        const USUAL: (i32, bool) = (2, true);

        let place = &self.places[choice.kind];
        set(place, BASE, choice.person);
        APPEARED.take();
        // SAFETY: the signature is that of the original, and the game has a pointer and numbers there.
        let since_legendary = unsafe {
            *game.global::<usize>(FALLBACK) = choice.fallback;
            *game.global::<u32>(SINCE_LEGENDARY) = choice.since_legendary;
            *game.global::<i32>(DIFFICULTY) = choice.difficulty;
            *game.global::<bool>(HAS_NEW_SURVIVAL) = choice.has_new_survival;
            ((self.zone.address + ZONE_LEVEL) as *mut u16).write(choice.zone_level);
            let choose = game.function::<unsafe extern "win64" fn(usize, usize, bool)>(CHOOSE);
            choose(choice.person + ACTOR_DATA, place.address, true);
            (*game.global::<i32>(DIFFICULTY), *game.global::<bool>(HAS_NEW_SURVIVAL)) = USUAL;
            *game.global::<u32>(SINCE_LEGENDARY)
        };
        (APPEARED.take(), since_legendary)
    }
}

/// The count after which the next one is compared, which is often right where the next one can be legendary.
fn next_odds(old: LegendaryOdds, seed: u32, settings: &ChoiceSettings, difficulty: Difficulty) -> LegendaryOdds {
    match seed % 8 {
        0 => LegendaryOdds::after(1 << 30),
        4 => {
            let limit = settings.factors.legendary_rarity[difficulty as usize] * settings.legendary.rarity as f32;
            LegendaryOdds::after((limit as u32).wrapping_sub(seed / 8 % 2))
        }
        _ => old,
    }
}

/// Stands in for `TESActorBaseData::CreateTemplateActorBase`.
extern "win64" fn take_templates(original: usize, templates: *const [usize; PersonPart::COUNT]) -> usize {
    // SAFETY: the game passes that many.
    APPEARED.with_borrow_mut(|appeared| appeared.templates = unsafe { *templates });
    original
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_templates_are_chosen() {
    const CREATE: usize = 0x1_4014_9340;
    /// What goes on in the game from the level of one thing to that of the next.
    const VARIATION: usize = 0x1_459d_9630;
    const SEEDS: u32 = 10;
    /// One of so many is compared, or all if `F4_ALL_CHOICES` is set.
    const SAMPLE: usize = 3;
    /// Where globals have their value.
    const VALUE: usize = 0x30;
    const CHANCE: f32 = 5.0;

    let game_forms = complete_people();
    prepare_for_placed();
    let people = our_people();
    let with_lists = people_with_lists(&people);
    let fallback = all_people().next().unwrap().id;
    let address_of = |id: FormId| game_forms.get(id.0).unwrap().address;
    let nothing_added = AddedEntries::new();
    let are_all = std::env::var_os("F4_ALL_CHOICES").is_some();
    let mut counts = [0; 2];
    // A quest changes this one, which is 0 when a game starts.
    let changed = forms().named(Name::new("ChanceLegendary")).unwrap();
    let value_of = |global: Link<Global>| if global.id == changed { Some(CHANCE) } else { first_value(global) };
    // SAFETY: globals have their value there.
    unsafe { ((address_of(changed) + VALUE) as *mut f32).write(CHANCE) };
    let mut game = game();
    let placed = PlacedInArea::new(&game);
    let our_zone = EncounterZone::default();
    let mut encounters = Encounters::default();
    // SAFETY: the game has a number there.
    unsafe { *game.global::<u16>(VARIATION) = 0 };
    let mut compare = |game: &Game, person: &Form<Person>, settings: &ChoiceSettings, level: u16, seed: u32| {
        let kind = seed as usize % DIFFICULTIES.len();
        let fallback = (seed % 3 != 0).then_some(fallback);
        let (number, has_new_survival) = (seed as i32 % 9 - 1, seed.is_multiple_of(2));
        let difficulty = difficulty_from_setting(number, has_new_survival);
        encounters.legendary = next_odds(encounters.legendary, seed, settings, difficulty);
        let before = encounters.legendary.since_last();
        seed_game(game, seed);
        let choice_in_game = ChoiceInGame {
            person: address_of(person.id),
            kind,
            fallback: fallback.map_or(0, address_of),
            since_legendary: before,
            difficulty: number,
            has_new_survival,
            zone_level: level,
        };
        let (theirs, since_legendary) = placed.choose(game, &choice_in_game);

        let mut random = Random::new(seed);
        let draw = Draw {
            forms: forms(),
            added: &nothing_added,
            globals: &value_of,
            settings: settings.draw,
            special_keyword: None,
            player_level: player_level(seed),
            is_limited_to_player: true,
            levels: Levels::OfList,
        };
        let rules = LegendaryRules { difficulty, factors: &settings.factors, settings: &settings.legendary };
        let choice = Choice {
            draw: &draw,
            place: Place::Zone(&our_zone, ZoneState { level, ..ZoneState::default() }),
            level_settings: &settings.level,
            difficulty: DIFFICULTIES[kind],
            challenge_settings: &settings.challenge,
            legendary: Some(rules),
            fallback,
        };
        let ours = people.choose(&person.data, &choice, &mut encounters, &mut random);
        let theirs = theirs.conditions.map(|conditions| {
            let people = theirs.templates.map(|template| Some(game_forms.id(template)).filter(|id| *id != FormId(0)));
            Chosen { people, conditions }
        });
        let context = || format!("{} level {level} seed {seed} {difficulty:?} after {before}", person.id);
        assert_eq!(ours, theirs, "{}", context());
        if ours.is_some() {
            assert_eq!(random.number(), next_of_game(game), "{}", context());
            counts[0] += 1;
            counts[1] += u32::from(since_legendary == 0);
        }
        assert_eq!(encounters.legendary.since_last(), since_legendary, "{}", context());
    };
    with_player(&mut game, |game, set_level| {
        // SAFETY: both have the same signature.
        unsafe {
            game.with_replaced(CREATE, take_templates as *const c_void, |game| {
                for group in 0..10 {
                    let settings = ChoiceSettings::new(game, group);
                    for ((place, person), level) in
                        with_lists.iter().enumerate().flat_map(|it| LEVELS.map(|level| (it, level)))
                    {
                        for seed in group * SEEDS + 1..=(group + 1) * SEEDS {
                            if are_all || (place + usize::from(level) + seed as usize).is_multiple_of(SAMPLE) {
                                set_level(player_level(seed));
                                compare(game, person, &settings, level, seed);
                            }
                        }
                    }
                }
                ChoiceSettings::new(game, 0);
            });
        }
    });
    println!("{} people, {} choices, {} of them legendary", with_lists.len(), counts[0], counts[1]);
    assert!(counts.iter().all(|count| *count > 0));
}

/// The level of the player for a seed of the dice.
fn player_level(seed: u32) -> u16 {
    (seed % 50) as u16
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_appear_the_same() {
    const CREATE: usize = 0x1_4014_9340;
    /// Where the thread has whether new forms get no number.
    const HAS_NO_NUMBER: usize = 0x6fa;

    let game_forms = complete_people();
    let people = our_people();
    let nothing_added = AddedEntries::new();
    let mut random = Random::new(1);
    let mut seen = HashSet::new();
    for person in people_with_lists(&people) {
        for level in LEVELS {
            let draw = Draw {
                forms: forms(),
                added: &nothing_added,
                globals: &first_value,
                settings: DrawSettings::default(),
                special_keyword: None,
                player_level: level,
                is_limited_to_player: false,
                levels: Levels::AllBelow,
            };
            let choice = Choice {
                draw: &draw,
                place: Place::Anywhere,
                level_settings: &LevelSettings::default(),
                // An easy one, so that all levels below can be taken.
                difficulty: Some(0),
                challenge_settings: &ChallengeSettings { easy: 1.0, ..ChallengeSettings::default() },
                legendary: Some(LegendaryRules {
                    difficulty: Difficulty::TrueSurvival,
                    factors: &DifficultyFactors::default(),
                    settings: &LegendarySettings::default(),
                }),
                fallback: None,
            };
            let mut encounters =
                Encounters { legendary: LegendaryOdds::after(random.below(2) * 1000), ..Encounters::default() };
            let chosen = people.choose(&person.data, &choice, &mut encounters, &mut random);
            let Some(chosen) = chosen else { continue };
            if !seen.insert((person.id, chosen.people)) {
                continue;
            }
            let address = |id: Option<FormId>| id.map_or(0, |id| game_forms.get(id.0).unwrap().address);
            let templates = chosen.people.map(address);
            let theirs = {
                let mut game = game();
                use_default_person(&game);
                let original = address(Some(person.id));
                let has_no_number = game.thread_local::<u8>(HAS_NO_NUMBER);
                // SAFETY: the signature is that of the original, and the byte is the thread's own.
                with_player(&mut game, |game, set_level| unsafe {
                    set_level(level);
                    let create = game
                        .function::<unsafe extern "win64" fn(usize, *const [usize; PersonPart::COUNT]) -> usize>(
                            CREATE,
                        );
                    has_no_number.write(1);
                    let address = game.with_actor_values(|| create(original, &raw const templates));
                    has_no_number.write(0);
                    GameForm { address }
                })
            };
            same_complete_person(&people.appear(person, &chosen, level), &theirs, game_forms);
        }
    }
    println!("{} people appeared", seen.len());
    assert!(!seen.is_empty());
}

/// Makes the person whom the original uses for templates that are missing.
fn make_default_person(game: &Game, game_forms: &mut GameForms) {
    let first = |tag| records().iter().find(|record| record.tag == tag).unwrap().id;
    let person = game.create_form(Person::TAG).unwrap();
    set(&person, RACE, game_forms.get(first(Race::TAG)).unwrap().address);
    set(&person, CLASS, game_forms.get(first(Class::TAG)).unwrap().address);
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
