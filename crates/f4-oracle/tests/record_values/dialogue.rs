//! What people say: topics and answers.

use std::{
    array, cell,
    collections::BTreeSet,
    ffi::{CStr, c_char, c_void},
    sync::{LazyLock, Mutex, Once},
};

use f4_formats::plugin::{self, Fields, Record, Tag};
use f4_forms::{
    Any, Form, FormId, FormType, Link,
    answer::{Answer, Response},
    dialogue::Topic,
    load_order::{Plugin, Slot},
    record::Origin,
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, compare_one,
    conditions::{conditions, same_conditions},
    each_record, field,
    labels::{OTHERS, PLACES, make_labels, same_place},
    linked, raw, shown, text, with_origin,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"INFO", b"TRDA") => {
            Some(8 + if version < 0x56 { 8 } else { 4 } + if version < 0x77 { 4 } else { 0 } + has(0x74, 8))
        }
        _ => None,
    }
}

/// Lets the game find a quest for the numbers that topics have for theirs, and gives these numbers.
fn make_quests() -> BTreeSet<u32> {
    make_labels();
    let mut numbers = BTreeSet::new();
    each_record(
        |tag| tag == Topic::TAG || tag == Tag(*b"QUST"),
        |record| {
            if record.tag == Topic::TAG {
                let data = record.data().unwrap();
                let quests = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag == Tag(*b"QNAM"));
                numbers.extend(quests.map(|part| u32::from_le_bytes(part.data.try_into().unwrap()) & 0xff_ffff));
            }
        },
    );
    let quest = game().create_form(Tag(*b"QUST")).unwrap();
    let quests = numbers.iter().map(|&number| (number, GameForm { address: quest.address }));
    OTHERS.with_borrow_mut(|others| others.extend(quests));
    numbers
}

/// The letters of all occasions.
static OCCASIONS: LazyLock<[[u8; 4]; 125]> = LazyLock::new(|| {
    /// Where the game says for each occasion what group it is in, and what letters it has. Each entry has 40 bytes.
    const PLACE: usize = 0x1_4371_6438;
    let occasions = game().global::<[u32; 10]>(PLACE);
    // SAFETY: the place and type are those of `TopicSubtypeData`.
    array::from_fn(|place| unsafe { occasions.add(place).read() }[1].to_le_bytes())
});

/// The number of the occasion with these letters. The one behind the last stands for none.
fn occasion(letters: [u8; 4]) -> u32 {
    OCCASIONS.iter().position(|other| *other == letters).unwrap_or(OCCASIONS.len()) as u32
}

fn same_topic(ours: &Form<Topic>, theirs: &GameForm, quests: &BTreeSet<u32>) {
    let ours = &ours.data;
    assert_eq!(shown(&ours.title), text(theirs, 0x28));
    // SAFETY: the places and types are those of `TESTopic`.
    unsafe {
        // Without an occasion, the number of the field `DATA` stays. All records of the game have one.
        if ours.occasion != Topic::CUSTOM {
            assert_eq!(occasion(ours.occasion.0), u32::from(theirs.get::<u16>(0x32)));
        }
        let numbers = u32::from(ours.priority) << 24 | u32::from(ours.journal_index);
        assert_eq!((ours.flags, numbers), (theirs.get(0x30), theirs.get(0x34)));
        assert_eq!(raw(ours.branch), theirs.get::<u64>(0x38));
        // The port keeps a quest that does not exist.
        let address: usize = theirs.get(0x40);
        if linked::is_linked() {
            // The original takes any form for a branch, and something in its memory for the quest.
            let has_odd_branch = ours
                .branch
                .is_some_and(|branch| linked::target(branch) == 0 && linked::target(Link::<Any>::new(branch.id)) != 0);
            if !has_odd_branch {
                assert_eq!(raw(ours.quest), address as u64);
            }
        } else {
            let quest = Some(raw(ours.quest) as u32 & 0xff_ffff).filter(|quest| quests.contains(quest));
            assert_eq!(quest, (address != 0).then(|| GameForm { address }.get(0x14)));
        }
        assert_eq!(raw(ours.occasion_label), theirs.get::<u64>(0x48));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn topics_mean_the_same() {
    let _turn = TOPICS.lock();
    let quests = make_quests();
    // With a great number in `TIFC`, the game would take gigabytes of memory for as many infos.
    compare::<Topic>(&[b"FULL", b"SNAM", b"TIFC"], &[b"XIDX"], false, |ours, theirs| same_topic(ours, theirs, &quests));
    // All real ones have a priority.
    compare_one(131, &[], |ours, theirs| same_topic(ours, theirs, &quests));
    for priority in [f32::NAN, -5.0, 0.0, 0.9, 1.0, 1.9, 99.9, 100.0, 100.1, 254.0, 300.0] {
        let data = field(Tag(*b"PNAM"), &priority.to_le_bytes());
        compare_one(131, &data, |ours, theirs| same_topic(ours, theirs, &quests));
    }
}

/// Where the game has the topic that the next answers belong to.
pub const LAST_TOPIC: usize = 0x1_459d_b480;

/// For the tests that change it.
static TOPICS: Mutex<()> = Mutex::new(());

fn same_answer(ours: &Form<Answer>, theirs: &GameForm) {
    /// Asks the game for something that it does not keep in the form itself.
    fn ask<T>(form: usize, function: usize) -> T {
        // SAFETY: the callers give functions of the type of that form, and what these return.
        unsafe { game().function::<unsafe extern "win64" fn(usize) -> T>(function)(form) }
    }

    let form = theirs.address;
    let ours = &ours.data;
    // SAFETY: the places and types are those of `TESTopicInfo` and `TESResponse`.
    unsafe {
        assert_eq!((raw(ours.reset_global), raw(ours.same_as)), theirs.get(0x28));
        same_conditions(&ours.conditions, &conditions(theirs, 0x38));
        assert_eq!(ours.subtitle_priority, theirs.get::<u8>(0x42));
        assert_eq!([ours.flags, ours.reset_time], theirs.get::<[u16; 2]>(0x44));
        let next = |address: usize| (address != 0).then_some(GameForm { address });
        let responses: Vec<_> = std::iter::successors(next(theirs.get(0x48)), |form| next(form.get(0x8))).collect();
        assert_eq!(ours.responses.len(), responses.len());
        for (ours, theirs) in ours.responses.iter().zip(&responses) {
            same_response(ours, theirs);
        }
        let mut stages = [0u16; 2];
        let [begin, end] = &mut stages;
        let read_stages = game().function::<unsafe extern "win64" fn(usize, &mut u16, &mut u16)>(0x1_4062_2ec0);
        read_stages(form, begin, end);
        assert_eq!(ours.quest_stages, stages);
        // The original would look at the group and at the other answer as well.
        if ours.group.is_none() || ours.prompt.as_ref().is_some_and(|prompt| !prompt.is_empty()) {
            let prompt = CStr::from_ptr(ask(form, 0x1_4062_1f00));
            assert_eq!(ours.prompt.as_deref().unwrap_or_default(), f4_formats::reader::text(prompt.to_bytes()));
        }
        if ours.flags & Answer::HAS_OUTPUT != 0 {
            assert_eq!(raw(ours.output), linked::number_of(ask(form, 0x1_4062_2bf0)));
        }
        let name: *const c_char = ask(form, 0x1_4062_1620);
        let name = (!name.is_null()).then(|| f4_formats::reader::text(CStr::from_ptr(name).to_bytes()));
        assert_eq!(ours.file_name.as_deref(), name.as_deref());
    }
    assert_eq!(ours.forced_alias.unwrap_or(u32::MAX), ask::<u32>(form, 0x1_4062_1840));
    assert_eq!(raw(ours.speaker), linked::number_of(ask(form, 0x1_4062_21e0)));
    assert_eq!((ours.challenge, ours.greet_distance), (ask(form, 0x1_4062_1a60), ask(form, 0x1_4062_2400)));
    assert_eq!(raw(ours.scene), linked::number_of(ask(form, 0x1_4062_2620)));
    assert_eq!(ours.scene_phase, ask::<u32>(form, 0x1_4062_26d0));
    assert_eq!(raw(ours.group), linked::number_of(ask(form, 0x1_4062_1400)));

    fn same_response(ours: &Response, theirs: &GameForm) {
        let form = theirs.address;
        assert_eq!(ours.text, text(theirs, 0));
        // SAFETY: the places and types are those of `TESResponse`.
        unsafe {
            assert_eq!(ours.percentage, theirs.get::<u16>(0x10));
            let [number, shows_emotion]: [u8; 2] = theirs.get(0x12);
            assert_eq!((ours.number, ours.shows_emotion), (number, shows_emotion != 0));
            let place = theirs.get::<u16>(0x14);
            if linked::is_linked() {
                same_place(ours.face, 15, place);
            } else {
                let face = PLACES.with_borrow(|places| places.get(usize::from(place)).copied());
                assert_eq!(ours.face.map(|link| (15, link.id.0)), face);
            }
        }
        assert_eq!(raw(ours.sound), linked::number_of(ask(form, 0x1_4061_2ac0)));
        assert_eq!(raw(ours.speaker_idle), linked::number_of(ask(form, 0x1_4061_2680)));
        assert_eq!(raw(ours.listener_idle), linked::number_of(ask(form, 0x1_4061_28a0)));
        assert_eq!(raw(ours.camera_path), linked::number_of(ask(form, 0x1_4061_2d40)));
        assert_eq!(ours.camera_target.unwrap_or(u32::MAX), ask::<u32>(form, 0x1_4061_2f60));
        assert_eq!(ours.camera_location.unwrap_or(u32::MAX), ask::<u32>(form, 0x1_4061_3180));
        assert_eq!(ours.stops_with_scene, ask::<bool>(form, 0x1_4061_33a0));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn answers_mean_the_same() {
    let _turn = TOPICS.lock();
    make_labels();
    let topic = game().create_form(Topic::TAG).unwrap();
    // SAFETY: the place and type are those of the original, which never frees topics.
    unsafe { game().global::<usize>(LAST_TOPIC).write(topic.address) };
    let texts = [b"CTDA", b"CIS1", b"CIS2", b"NAM1", b"NAM2", b"NAM3", b"NAM4", b"NAM0", b"RNAM", b"IOVR"];
    compare::<Answer>(&texts, &[], false, |ours, theirs| {
        same_answer(ours, theirs);
        // Another test compares the order. Here, the topic would only become long.
        // SAFETY: the number of answers in `TESTopic`.
        unsafe { (topic.address as *mut u32).byte_add(0x60).write(0) };
    });
    // No scene takes the part away as well, and that can also come first.
    for order in [[*b"TSCE", *b"INTV", *b"TSCE"], [*b"INTV", *b"TSCE", *b"INTV"]] {
        for scene in [0, 7] {
            let parts = order.iter().zip([5, 3, scene]).map(|(&tag, value)| field(Tag(tag), &u32::to_le_bytes(value)));
            compare_one(131, &parts.collect::<Vec<_>>().concat(), same_answer);
        }
    }
    // Groups are different.
    let parts =
        [[0u16, 0], [0x100, 0], [0x200, 0], [0x4000, 7], [0x6300, 7]].map(|part| part.map(u16::to_le_bytes).concat());
    for flags in [0, 0x40] {
        for part in &parts {
            for global in [0, 7] {
                let data = [field(Tag(*b"ENAM"), part), field(Tag(*b"MODQ"), &u32::to_le_bytes(global))].concat();
                let theirs = game().load_form_with(Answer::TAG, flags, 131, &data);
                let mut record = Record::new(Answer::TAG, 0x800, 131, &data);
                record.flags = flags;
                same_answer(&with_origin(|origin| Form::read(&record, origin, None).unwrap().0), &theirs);
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn faces_of_answers_can_be_of_any_plugin() {
    let _turn = TOPICS.lock();
    make_labels();
    let topic = game().create_form(Topic::TAG).unwrap();
    // SAFETY: the place and type are those of the original, which never frees topics.
    unsafe { game().global::<usize>(LAST_TOPIC).write(topic.address) };
    // The plugin is the sixth one and builds on the first. This face is its own.
    let data = field(Tag(*b"TRDA"), &[&0x0100_0007_u32.to_le_bytes()[..], &[0; 16]].concat());
    let theirs = game().load_form(Answer::TAG, 131, &data);
    let header = plugin::Header::default();
    let plugin = Plugin { name: String::new(), header, slot: Slot::Normal(5), masters: vec![Slot::Normal(0)] };
    let record = Record::new(Answer::TAG, 0x800, 131, &data);
    let ours = Form::<Answer>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0;
    assert_eq!(ours.data.responses[0].face.map(|face| face.id), Some(FormId(0x0500_0007)));
    // The game looks for the number of the file.
    // SAFETY: the places and types are those of `TESTopicInfo` and `TESResponse`.
    let place = unsafe { GameForm { address: theirs.get(0x48) }.get::<u16>(0x14) };
    let face = PLACES.with_borrow(|places| places[usize::from(place)]);
    assert_eq!(face, (15, 0x0100_0007));
}

/// Lets the game keep the letters of an occasion instead of looking for it, in this thread.
pub fn keep_letters_of_occasions() {
    /// `TESTopic_GetDialogueSubtypeFrom4CC`.
    const OCCASION: usize = 0x1_4061_95b0;
    static REPLACED: Once = Once::new();
    thread_local! {
        static KEEPS_LETTERS: cell::Cell<bool> = const { cell::Cell::new(false) };
    }
    /// Small numbers would be those of occasions, one of which stands for none.
    extern "win64" fn stand_in(letters: u32) -> u32 {
        if KEEPS_LETTERS.get() { !letters } else { occasion(letters.to_le_bytes()) }
    }

    KEEPS_LETTERS.set(true);
    REPLACED.call_once(|| {
        // The stand-in must not be the first to need them, as the game is in use then.
        let occasions = LazyLock::force(&OCCASIONS);
        let mut game = game();
        // SAFETY: the signature is that of the original.
        unsafe {
            let original = game.function::<unsafe extern "win64" fn(u32) -> u32>(OCCASION);
            for &letters in occasions.iter().chain([b"none"]) {
                assert_eq!(original(u32::from_le_bytes(letters)), occasion(letters));
            }
            game.replace(OCCASION, stand_in as *const c_void);
        }
    });
}
