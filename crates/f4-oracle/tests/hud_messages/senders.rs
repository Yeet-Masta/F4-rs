//! What the rest of the game sends: news of quests and places, and changes of the player's things.

use std::{
    ffi::{CString, c_char, c_void},
    sync::{Arc, Mutex},
};

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_ui::hud::{
    messages::{ItemChange, ItemTexts, Note, Removals},
    notifications::{Gain, Progress},
};

use super::{
    models::{self, Comes, Event, Models, PLACE, gain_data, quest_name},
    player::Replaced,
    world::{self, Address, Given, World, call, get, lock, memory, set, text, text_at},
};

/// A `HUDNotificationEvent` as plain values: its kind and title, its quest, what there is to count, and whether it is kept
/// back. Objectives and places are memory of their own here.
type Sent = (String, String, usize, Option<[u32; 4]>, bool);

static SENT: Mutex<Vec<Sent>> = Mutex::new(Vec::new());

fn read(event: Address) -> Sent {
    let gain = get::<bool>(event, 0x38).then(|| {
        let [level, before, points, comes_with_news]: [u32; 4] = get(event, 0x28);
        // The original leaves three bytes as they are.
        [level, before, points, comes_with_news & 0xff]
    });
    (text(get(event, 0)), text(get(event, 0x8)), get(event, 0x10), gain, get(event, 0x3c))
}

/// `BSTEventSource<HUDNotificationEvent>::Notify`
extern "win64" fn take_event(_: Address, event: Address) {
    lock(&SENT).push(read(event));
}

/// `TESFullName::GetFullName` of everything here, which has its text right behind its table.
extern "win64" fn full_name(named: Address) -> *const c_char {
    get(named, 0x8)
}

/// `BGSLocalizedString::QString`
extern "win64" fn localized(text: *const *const c_char) -> *const c_char {
    // SAFETY: the game gives the place of the text, which is an address here.
    unsafe { *text }
}

/// `BGSQuestInstanceText::ParseString`, which fills in names of people and places.
extern "win64" fn nothing() {}

fn c_text(text: &str) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

/// Something with a full name, at the beginning of `place`.
fn give_name(place: Address, name: &str) {
    let table = memory(0x80);
    set(table, 0x40, full_name as *const c_void);
    set(place, 0, table);
    set(place, 0x8, c_text(name));
}

#[test]
#[ignore = "needs the game's executable"]
fn quests_and_places_send_the_same_news() {
    let mut game = game();
    let _stand_ins = (world::stand_ins(&mut game), models::stand_ins(&mut game));
    // SAFETY: the signatures of the functions.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_40ae_42b0, take_event as *const c_void),
                (0x1_401b_2e10, localized as *const _),
                (0x1_4057_5430, nothing as *const _),
            ],
        )
    };
    let _world = World::new(Given::default());
    let models = Models::new();
    let compare = |event: &Event, send: &dyn Fn()| {
        lock(&SENT).clear();
        send();
        let expected: Vec<_> = models.event(event).into_iter().map(|(event, _)| read(event)).collect();
        assert_eq!(*lock(&SENT), expected, "{event:?}");
    };
    let gain = Gain { level: 3, before: 2100.0, points: 50.0, comes_with_news: true };
    for (number, quest) in models.quests.iter().copied().enumerate() {
        /// Where a quest has its name.
        const NAME: usize = 0x28;
        give_name(quest.wrapping_byte_add(NAME), quest_name(number));
        compare(&Event::QuestStarted(number), &|| call!(0x1_40ae_21f0, (Address), quest));
        compare(&Event::QuestFailed(number), &|| call!(0x1_40ae_2270, (Address), quest));
        compare(&Event::QuestCompleted(number, 0, gain, Comes::Before), &|| {
            call!(0x1_40ae_22f0, (Address, Address), quest, gain_data(&gain));
        });
        for (progress, flags, address) in [
            (Progress::Added { is_alternative: false }, 2_u32, 0x1_40ae_2370),
            (Progress::Added { is_alternative: true }, 3, 0x1_40ae_2370),
            (Progress::Failed, 1, 0x1_40ae_23f0),
            (Progress::Completed, 1, 0x1_40ae_2470),
        ] {
            for what in ["Find Nick", ""] {
                let objective = memory(0x40);
                set(objective, 0, c_text(what));
                set(objective, 0x8, quest);
                set(objective, 0x20, flags);
                compare(&Event::Objective(number, what, progress), &|| call!(address, (Address), objective));
            }
        }
        // What has no name is no news.
        give_name(quest.wrapping_byte_add(NAME), "");
        lock(&SENT).clear();
        call!(0x1_40ae_21f0, (Address), quest);
        call!(0x1_40ae_22f0, (Address, Address), quest, gain_data(&gain));
        assert_eq!(*lock(&SENT), []);
    }
    let place = memory(0x40);
    give_name(place, PLACE);
    compare(&Event::Place(0, gain, Comes::Before), &|| {
        call!(0x1_40ae_24f0, (Address, Address), place, gain_data(&gain));
    });
    give_name(place, "");
    lock(&SENT).clear();
    call!(0x1_40ae_24f0, (Address, Address), place, gain_data(&gain));
    assert_eq!(*lock(&SENT), []);
}

static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());

/// `SendHUDMessage::ShowHUDMessage`
extern "win64" fn take_note(text: *const c_char, sound: *const c_char, comes_once: bool, is_warning: bool) {
    assert!(sound.is_null());
    lock(&NOTES).push(Note { comes_once, is_warning, ..Note::new(text_at(text)) });
}

/// `BGSInventoryItem::GetDisplayFullName`. What is special about a thing is its name here.
extern "win64" fn name_of_thing(_: Address, special: *const c_char) -> *const c_char {
    special
}

#[test]
#[ignore = "needs the game's executable"]
fn changes_of_things_are_told_the_same() {
    let mut game = game();
    let _stand_ins = (world::stand_ins(&mut game), models::stand_ins(&mut game));
    // SAFETY: the signatures of the functions. The last two ask whether the game is to be silent.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_40ae_1e90, take_note as *const c_void),
                (0x1_401a_64c0, name_of_thing as *const _),
                (0x1_40ec_21d0, is_silent as *const _),
                (0x1_40ec_2200, is_silent as *const _),
            ],
        )
    };
    let world = World::new(Given::default());
    // `PlayerCharacter::PlayPickUpSound`
    set(get(world.player, 0), 0xc6 * 8, nothing as *const c_void);
    let _models = Models::new();
    let texts = ItemTexts { added: "Added".into(), removed: "Removed".into() };
    let long = "a very long name ".repeat(20);
    let names = ["Stimpak", "stimpak", "Fuse", &long].map(|name| (Arc::<str>::from(name), c_text(name)));
    let mut random = Random::new(11);
    lock(&NOTES).clear();
    for _ in 0..300 {
        let (name, special) = &names[random.below(4) as usize];
        let count = random.below(4);
        let thing = memory(0x40);
        call!(0x1_40ae_1160, (Address, *const c_char, u32), thing, *special, count);
        let change = ItemChange { name: Arc::clone(name), count, is_added: true };
        let expected = (count > 0).then(|| Note::item(&change, &texts));
        assert_eq!(std::mem::take(&mut *lock(&NOTES)), Vec::from_iter(expected));

        // More names than the original has room for in the object itself.
        let (helper, mut removals) = (memory(0x80), Removals::default());
        call!(0x1_40ae_1250, (Address, Address) -> Address, helper, thing);
        for _ in 0..random.below(9) {
            let (name, special) = &names[random.below(4) as usize];
            let count = random.below(4);
            call!(0x1_40ae_1380, (Address, *const c_char, u32), helper, *special, count);
            removals.add(name, count);
        }
        call!(0x1_40ae_1280, (Address), helper);
        let expected: Vec<_> = removals.into_changes().iter().map(|change| Note::item(change, &texts)).collect();
        assert_eq!(std::mem::take(&mut *lock(&NOTES)), expected);
    }
}

extern "win64" fn is_silent() -> bool {
    false
}
