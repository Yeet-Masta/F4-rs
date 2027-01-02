//! Keywords: what kind they are, which forms have them, and what they do with models.

use std::{
    collections::BTreeSet,
    ffi::{CString, c_char, c_void},
    sync::Mutex,
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Forms, Link,
    keyword::{Keyword, KeywordKind, call::ModelCall},
};

use super::{Object, alone, call, locked, memory, read, samples::SAMPLES, shared, write};

/// `BGSDefaultObjectManager::QInstance`.
const DEFAULT_OBJECTS: usize = 0x1_4006_b2a0;

/// What the samples need of the objects that the game's own code asks for: where the game has each one.
fn give_needed(game: &f4_oracle::game::Game, forms: &Forms, letters: [u8; 4], offset: usize) -> FormId {
    let form = forms.needed::<Keyword>(letters).unwrap_or_else(|| panic!("{} is missing", Tag(letters))).id;
    let objects = call!(game, DEFAULT_OBJECTS, fn() -> Object);
    // Links in the samples are numbers as well.
    write(objects, offset, u64::from(form.0));
    form
}

#[test]
#[ignore = "needs the game's executable and files"]
fn forms_have_the_same_keywords() {
    const KEYWORDS: usize = 0x1_4014_14e0;
    const HAS: usize = 0x1_4014_1320;
    const PLACE: usize = 0x1_4014_2070;
    const COLLECT: usize = 0x1_4014_13c0;
    /// What the game asks for whether something has a keyword is behind the start of the part with keywords.
    const QUESTIONS: usize = 8;
    /// The first function of what an object made of parts has: its own keywords. They are instead of those of the form.
    const KEYWORDS_OF_OBJECT: usize = 1;
    /// The usual keywords, and where the game has them.
    const USUAL: [([u8; 4], usize); 8] = [
        (*b"TKAM", 0x750),
        (*b"TKAR", 0x758),
        (*b"TKBK", 0x760),
        (*b"TKIG", 0x768),
        (*b"TKKY", 0x770),
        (*b"TKMS", 0x778),
        (*b"TKWP", 0x788),
        (*b"TKPT", 0x790),
    ];
    /// What an object made of parts has for keywords.
    static INSTEAD: Mutex<Object> = Mutex::new(0);

    extern "win64" fn instead(_: Object) -> Object {
        *locked(&INSTEAD)
    }

    let samples = &*SAMPLES;
    let game = alone();
    let usual = USUAL.map(|(letters, offset)| give_needed(&game, &samples.forms, letters, offset));
    let functions = Box::leak(Box::new([0_usize; 8]));
    functions[KEYWORDS_OF_OBJECT] = instead as *const () as usize;
    let object = memory(8);
    write(object, 0, functions.as_ptr().expose_provenance());

    let mut random = Random::new(7);
    let mut with_usual = BTreeSet::new();
    // The part with keywords of the form before, if it is of the same type.
    let mut before: Option<(Tag, Object, FormId)> = None;
    for raw in samples.of(|tag| !matches!(&tag.0, b"DOBJ" | b"NAVI")) {
        let form = raw.load(&game);
        let part = call!(game, KEYWORDS, fn(Object) -> Object, form);
        if part == 0 {
            assert_eq!(samples.forms.keywords(raw.id, None).count(), 0);
            continue;
        }
        let other = before.filter(|(tag, ..)| *tag == raw.tag).map(|(_, part, id)| (part, id));
        before = Some((raw.tag, part, raw.id));
        let other_keywords: Option<&[_]> = other.map(|(_, id)| samples.forms.parts(id).unwrap().keywords.unwrap());
        for (object, instead) in [(0, None), (object, None), (object, other_keywords)] {
            *locked(&INSTEAD) = if instead.is_some() { other.unwrap().0 } else { 0 };
            let ours: Vec<_> = samples.forms.keywords(raw.id, instead).map(|keyword| u64::from(keyword.id.0)).collect();
            let list = memory(0x20);
            call!(game, COLLECT, fn(Object, Object, Object), part + QUESTIONS, list, object);
            let theirs: Vec<u64> =
                (0..read::<u32>(list, 0x18) as usize).map(|at| read(read(list, 8), at * 8)).collect();
            assert_eq!(ours, theirs, "{} {}", raw.tag, raw.id);

            let mut wanted: Vec<_> = ours.iter().map(|&id| id as u32).chain(usual.map(|id| id.0)).collect();
            wanted.extend((0..4).map(|_| random.below(0x100_0000)));
            for keyword in wanted.into_iter().filter(|&id| id != 0) {
                let has = samples.forms.has_keyword(raw.id, Link::new(FormId(keyword)), instead);
                let theirs =
                    call!(game, HAS, fn(Object, u64, Object) -> bool, part + QUESTIONS, keyword.into(), object);
                assert_eq!(has, theirs, "{} {} {keyword:#x}", raw.tag, raw.id);
                if object == 0 {
                    // For this one, the usual keyword is the last.
                    let place = call!(game, PLACE, fn(Object, u64) -> i32, part, keyword.into());
                    assert_eq!(has, place != -1);
                }
            }
        }
        if samples.forms.usual_keyword(raw.tag).is_some() {
            with_usual.insert(raw.tag.0);
        }
    }
    assert_eq!(with_usual.len(), USUAL.len(), "{with_usual:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn keywords_are_of_the_same_kind() {
    const IS_KIND: usize = 0x1_4056_8cd0;
    const ATTRACTION: usize = 0x1_4056_8f70;
    const TITLE: usize = 0x1_4056_8f60;
    const KINDS: i32 = 19;

    let samples = &*SAMPLES;
    let game = alone();
    let (mut kinds, mut attractions) = (BTreeSet::new(), 0);
    for raw in samples.of(|tag| tag == Keyword::TAG) {
        let form = raw.load(&game);
        let ours = &samples.forms.keywords.get(raw.id).unwrap().data;
        // The first kind is none, which no keyword is said to be.
        for kind in 1..KINDS {
            let is_kind = call!(game, IS_KIND, fn(Object, i32) -> bool, form, kind);
            assert_eq!(ours.kind as i32 == kind, is_kind, "{} {kind}", raw.id);
        }
        kinds.insert(ours.kind as i32);
        let rule = call!(game, ATTRACTION, fn(Object) -> u64, form);
        assert_eq!(ours.attraction.map_or(0, |rule| u64::from(rule.id.0)), rule, "{}", raw.id);
        attractions += usize::from(rule != 0);
        let title = shared::text(call!(game, TITLE, fn(Object) -> *const c_char, form));
        assert_eq!(ours.title.as_deref().unwrap_or_default(), title);
    }
    println!("{kinds:?}, {attractions} attractions");
    assert!(kinds.len() >= 8, "{kinds:?}");
}

/// What the game passes to the function that a keyword names: the words of its name.
static WORDS: Mutex<Option<Vec<String>>> = Mutex::new(None);

pub const STAND_INS: [(usize, *const c_void); 1] = [(0x1_401b_14f0, move_node as *const c_void)];

/// Stands in for what moves a node of a model.
extern "win64" fn move_node(words: Object) {
    /// The list of words begins with the heap that it is from.
    const LIST: usize = 8;
    const COUNT: usize = 0x18;
    let texts = (0..read::<u32>(words, COUNT) as usize).map(|place| {
        // SAFETY: a name of the game is a pointer to an entry of its table, whose text is behind three numbers.
        let entry: Object = read(read(words, LIST), place * 8);
        shared::text((entry + NAME_TEXT) as *const c_char)
    });
    *locked(&WORDS) = Some(texts.collect());
}

/// Where an entry of the game's table of names has the text.
const NAME_TEXT: usize = 0x18;

#[test]
#[ignore = "needs the game's executable and files"]
fn keywords_do_the_same_with_models() {
    const CARRY_OUT: usize = 0x1_401b_1290;
    const SET_NAME: usize = 0x1_4038_d680;

    let samples = &*SAMPLES;
    let game = alone();
    let model = memory(0x200);
    let check = |ours: Option<ModelCall>, form: Object| {
        *locked(&WORDS) = None;
        call!(game, CARRY_OUT, fn(Object, Object), model, form);
        let words = locked(&WORDS).clone();
        // Without words, the function takes the usual ones. They are in the function itself, which is replaced here.
        let theirs = words.map(|words| {
            let word = |place: usize, usual: &str| Name::new(words.get(place).map_or(usual, String::as_str));
            ModelCall::MoveNode { node: word(1, "ProjectileNode"), to: word(2, "P-ProjectileNode") }
        });
        assert_eq!(ours, theirs);
        theirs.is_some()
    };
    let mut count = 0;
    for raw in samples.of(|tag| tag == Keyword::TAG) {
        let form = raw.load(&game);
        count += usize::from(check(ModelCall::of(samples.forms.keywords.get(raw.id).unwrap()), form));
    }
    println!("{count} move nodes");

    // Made-up names for a keyword of the right kind.
    let mut ours = f4_forms::Form::<Keyword>::default();
    ours.data.kind = KeywordKind::FunctionCall;
    let kind = [&b"TNAM\x04\0"[..], &(KeywordKind::FunctionCall as u32).to_le_bytes()].concat();
    let theirs = game.load_form(Keyword::TAG, 131, &kind).address;
    let mut random = Random::new(8);
    let parts = ["remapNode", "REMAPNODE", "remapnodes", "_", "__", "CMuzzle", "P-Muzzle", " ", "x"];
    let mut count = 0;
    for _ in 0..3_000 {
        let name: String = (0..random.below(7)).map(|_| parts[random.below(parts.len() as u32) as usize]).collect();
        ours.name = Some(Name::new(&name));
        let c_name = CString::new(name).unwrap();
        call!(game, SET_NAME, fn(Object, *const c_char) -> bool, theirs, c_name.as_ptr());
        count += usize::from(check(ModelCall::of(&ours), theirs));
    }
    assert!(count > 100, "{count}");
}
