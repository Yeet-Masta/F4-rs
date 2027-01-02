//! Using things: random people use random things of all kinds, in all states, here and in the game. What comes of it has
//! to be the same: the answer, what changes, what has to happen and in which order, and what the crosshair says.
//!
//! The game runs its own functions for each kind of thing, for locks, for what is used together, and for crimes. What
//! they ask the rest of the world comes from stand-ins that both sides ask, and what they do to it is written down.

#[path = "using_things/answers.rs"]
mod answers;
#[path = "using_things/stage.rs"]
mod stage;
#[path = "using_things/stand_ins.rs"]
mod stand_ins;
#[path = "using_things/themselves.rs"]
mod themselves;

use std::collections::{BTreeMap, HashMap};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Forms, Link,
    activator::Terminal,
    load_order::{Plugin, Slot},
};
use f4_gameplay::activate::{Arrival, Labels, Outcome, Refusal, Remark, Request, Use, Word};
use f4_oracle::game::{Game, game, text};
use f4_world::{ReferenceKey, events::Event};
use proptest::prelude::*;

use answers::{Question, log, one_in};
use stage::{COMPANION, Kinds, NEIGHBOR, Object, PLAYER, SEAT, Stage, THING, alone, call, read, zeroed};

/// Settings of a test whose cases make things, which the game never frees: 4,000 of them, or as many as
/// `PROPTEST_CASES` says.
fn few_cases() -> ProptestConfig {
    let config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_some() { config } else { ProptestConfig { cases: 4_000, ..config } }
}

/// Our requests in the words of the [log](answers::log).
struct Translation<'a> {
    ids: &'a HashMap<ReferenceKey, u32>,
    kinds: &'a Kinds,
}

impl Translation<'_> {
    fn id(&self, key: impl Into<ReferenceKey>) -> u32 {
        self.ids[&key.into()]
    }

    fn of(&self, request: &Request) -> Vec<String> {
        let id = |key: ReferenceKey| self.id(key);
        let maybe = |key: Option<ReferenceKey>| key.map_or(0, id);
        let form = |form: Option<Link<f4_forms::Any>>| form.map_or(0, |form| form.id.0);
        let camera = |thing: ReferenceKey, is_workbench: bool| {
            let workbench = is_workbench.then(|| format!("workbench {:x}", id(thing)));
            workbench.into_iter().chain([format!("camera {:x}", id(thing))])
        };
        vec![match *request {
            Request::Tell(Event::Activated { thing, by }) => {
                format!("activated {:x} {:x}", thing.0, by.map_or(0, |by| by.0))
            }
            Request::Tell(Event::FurnitureLeft { furniture, by }) => {
                format!("left {:x} {:x}", furniture.0, by.map_or(0, |by| by.0))
            }
            Request::Tell(Event::LockChanged { thing }) => format!("lock {:x}", thing.0),
            Request::Tell(ref event) => panic!("nobody sends {event:?}"),
            Request::TellGuards { thing, by } => format!("guards {:x} {:x}", id(thing), maybe(by)),
            Request::Used { who, thing, item, count, only_scripts } => {
                format!("used {:x} {:x} {:x} {count} {only_scripts}", self.id(who), id(thing), form(item))
            }
            Request::CheckQuestTargets { who } => format!("quests {:x}", self.id(who)),
            Request::Finish { thing, by } => {
                let actor = by.map(id).filter(|by| [PLAYER, NEIGHBOR, COMPANION].contains(by));
                let dispel = actor.map(|who| format!("dispel {who:x}"));
                return dispel.into_iter().chain([format!("finish {:x}", id(thing)), "look".to_owned()]).collect();
            }
            Request::LookAgain => "look".to_owned(),
            Request::Command { thing } => format!("command {:x}", id(thing)),
            Request::Say { remark, about } => {
                let number = match remark {
                    Remark::DoorOrContainer => 0x77,
                    Remark::Terminal => 0x78,
                    Remark::Furniture => 0x79,
                    Remark::Activator => 0x7a,
                };
                format!("say {number:x} {:x}", id(about))
            }
            Request::Show(notice) => format!("show {}", notice.text(&self.kinds.forms)),
            Request::Trespass { who, thing } => format!("trespass {:x} {:x}", self.id(who), id(thing)),
            Request::Steal { who, from, item, count } => {
                format!("steal {:x} {:x} {:x} {count}", self.id(who), id(from), form(item))
            }
            Request::Sound { sound, at } => format!("sound {:x} {:x}", sound.id.0, id(at)),
            Request::MenuSound(sound) => format!("menu sound {:x}", sound.id.0),
            Request::HarvestSound { own, .. } => {
                let sound = own.map_or(stage::HARVEST_SOUND, |sound| sound.id.0 as usize);
                format!("menu sound {sound:x}")
            }
            // Without a model, there is no place for it to come from.
            Request::DoorSound { door, .. } if answers::movement(id(door)).is_none() => return Vec::new(),
            Request::DoorSound { sound, .. } => format!("door sound {:x}", sound.id.0),
            Request::Swing { thing, by } => format!("swing {:x} {:x}", id(thing), maybe(by)),
            Request::SetOpen { thing, is_open, at_once } => format!("open {:x} {is_open} {at_once}", id(thing)),
            Request::OpenContainer { thing, waits } => format!("container {:x} {waits}", id(thing)),
            Request::PickLock { thing } => format!("pick {:x}", id(thing)),
            Request::TakeOut { from, item, count, .. } => format!("take out {:x} {:x} {count}", id(from), item.id.0),
            Request::Take { who, thing, count } => format!("take {:x} {:x} {count}", self.id(who), id(thing)),
            Request::Read { book } => format!("read {:x}", id(book)),
            Request::TakeNote { note } => format!("note {:x}", id(note)),
            Request::Give { who, item, count, stolen_from } => {
                let (who, item) = (self.id(who), item.id.0);
                if self.kinds.forms.leveled_items.get(FormId(item)).is_some() {
                    // The stand-in draws a single thing.
                    let drawn = self.kinds.item;
                    let theft = stolen_from.map(|from| format!("steal {PLAYER:x} {:x} {drawn:x} {count}", id(from)));
                    return [format!("give list {who:x}")].into_iter().chain(theft).collect();
                }
                let give = format!("give {who:x} {item:x} {count} {}", stolen_from.is_some());
                let theft = stolen_from.map(|from| format!("steal {PLAYER:x} {:x} {item:x} {count}", id(from)));
                return [give].into_iter().chain(theft).collect();
            }
            Request::Harvested { who, plant, product } => {
                format!("harvest {:x} {:x} {:x}", self.id(who), id(plant), product.id.0)
            }
            Request::Redraw { thing } => format!("redraw {:x}", id(thing)),
            Request::CastWater { thing, by, .. } => format!("water {:x} {:x}", id(thing), maybe(by)),
            Request::SetRadio { radio, is_on } => {
                let sound = if is_on { stand_ins::RADIO_ON } else { stand_ins::RADIO_OFF };
                return vec![format!("sound {sound:x} {:x}", id(radio)), format!("radio {:x} {is_on}", id(radio))];
            }
            Request::Hush { thing } | Request::Address { thing } => format!("hush {:x}", id(thing)),
            Request::FaceTalker { thing } => format!("face {:x}", id(thing)),
            Request::Talk { thing } => format!("talk {:x}", id(thing)),
            Request::SitDown { furniture, is_workbench } => {
                let sits = one_in(2, Question::SitsDown, id(furniture), 0);
                let then = camera(furniture, is_workbench).filter(|_| sits);
                return [format!("sit {:x}", id(furniture))].into_iter().chain(then).collect();
            }
            Request::StopWaiting => "stop waiting".to_owned(),
            Request::GetUp { who } => format!("get up {:x}", self.id(who)),
            Request::ShowAtFurniture { furniture, is_workbench } => return camera(furniture, is_workbench).collect(),
            Request::Sleep { bed } => format!("sleep {:x}", id(bed)),
            Request::AskToServeTime => "jail".to_owned(),
            Request::Animate { .. } => "animate".to_owned(),
            Request::GoThrough { who, .. } => format!("through {:x}", self.id(who)),
            Request::FadeOut { who, door } => format!("fade {:x} {:x}", self.id(who), id(door)),
            Request::ShowWay { door } | Request::LeaveWay { door } => format!("way {:x}", id(door)),
            Request::PlacePlayer(Arrival { door, can_save, walks_out, .. }) => {
                format!("place {:x} {can_save}", if walks_out { id(door) } else { 0 })
            }
            Request::Escape { is_over } => format!("escape {is_over}"),
        }]
    }

    fn all(&self, requests: &[Request]) -> Vec<String> {
        let mut lines: Vec<_> = requests.iter().flat_map(|request| self.of(request)).collect();
        // For what it draws from a list, the game plays the sound before it asks who saw the theft.
        if let Some(place) = lines.iter().position(|line| line.starts_with("give list"))
            && let [_, theft, sound, ..] = &mut lines[place..]
            && theft.starts_with("steal")
        {
            std::mem::swap(theft, sound);
        }
        lines
    }
}

/// Text of the game that grows as needed.
fn text_in_game(game: &Game, thing: Object) -> Option<String> {
    let string = zeroed(0x10);
    let is_there = call!(game, 0x1_4040_bb30, fn(Object, Object) -> bool, thing, string);
    let letters: *const u8 = read(string, 0);
    // SAFETY: the game gives text that ends with a zero, or nothing.
    is_there.then(|| if letters.is_null() { String::new() } else { unsafe { text(letters) } })
}

/// Random people around a random thing, and who uses it how.
fn any_use(stage: &Stage<'_>, random: &mut Random) -> Use {
    let users =
        [None, Some(PLAYER), Some(PLAYER), Some(PLAYER), Some(NEIGHBOR), Some(NEIGHBOR), Some(COMPANION), Some(SEAT)];
    let by = users[random.below(8) as usize].map(|id| stage.keys[&id]);
    Use {
        by,
        item: (random.below(3) == 0).then(|| Link::new(FormId(stage.kinds.item))),
        count: 1 + random.below(3) as i32,
        only_usual: random.below(10) == 0,
        from_script: random.below(6) == 0,
        is_repeated: random.below(6) == 0,
    }
}

/// Lets both use the thing.
fn use_in_both(stage: &mut Stage<'_>, how: &Use) -> (Vec<Request>, Outcome, bool) {
    log().clear();
    let mut requests = Vec::new();
    let key = stage.keys[&THING];
    let outcome = stage.with(&mut requests, |rules| rules.activate(key, how));
    let by = how.by.map_or(0, |by| stage.theirs[&stage.answers.id(by)]);
    let item = how.item.map_or(0, |item| stage.kinds.get(item.id.0).form());
    let is_done = call!(
        stage.game,
        0x1_4040_c750,
        fn(Object, Object, Object, i32, bool, bool, bool) -> bool,
        stage.theirs[&THING],
        by,
        item,
        how.count,
        how.only_usual,
        how.from_script,
        how.is_repeated,
    );
    (requests, outcome, is_done)
}

fn compare_use(seed: u32, counts: &mut BTreeMap<String, u32>) {
    let (game, kinds) = alone();
    let random = &mut Random::new(seed);
    answers::begin(random.number());
    let kind = kinds.any(random);
    let mut stage = Stage::new(&game, kinds, kind, random);
    let mut how = any_use(&stage, random);
    if kind.tag == Terminal::TAG && how.by == Some(stage.keys[&SEAT]) {
        // The original takes whatever uses a terminal for a person, and looks into its pockets for the key.
        how.by = Some(stage.keys[&NEIGHBOR]);
    }

    let (requests, outcome, is_done) = use_in_both(&mut stage, &how);
    let translation = Translation { ids: &stage.answers.ids, kinds };
    let ours = translation.all(&requests);
    let theirs = log().clone();
    assert_eq!(ours, theirs, "{kind:?} {how:?}");
    assert_eq!(outcome == Outcome::Done, is_done, "{kind:?} {how:?}");
    let [our_state, their_state] = stage.states();
    assert_eq!(our_state, their_state, "{kind:?} {how:?}");

    let places = requests.iter().filter_map(|request| match request {
        Request::PlacePlayer(Arrival { position, angle, .. }) => Some([position.to_array(), angle.to_array()].concat()),
        _ => None,
    });
    for (ours, theirs) in places.zip(stage::take_arrivals()) {
        for (ours, theirs) in ours.into_iter().zip(theirs) {
            // The game turns matrices with other instructions. The places are up to 2,500 units away.
            assert!((ours - theirs).abs() < 0.002, "{ours} {theirs}");
        }
    }
    for line in ours {
        let what = line.split(' ').take_while(|word| u32::from_str_radix(word, 16).is_err()).collect::<Vec<_>>();
        *counts.entry(format!("{} {}", kind.tag, what.join(" "))).or_default() += 1;
    }
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn using_things_does_the_same(seed: u32) {
        compare_use(seed, &mut BTreeMap::new());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_crosshair_says_the_same(seed: u32) {
        let (game, kinds) = alone();
        let random = &mut Random::new(seed);
        answers::begin(random.number());
        let kind = kinds.any(random);
        let mut stage = Stage::new(&game, kinds, kind, random);
        let (key, theirs) = (stage.keys[&THING], stage.theirs[&THING]);
        let (ours, is_crime) = stage.with(&mut Vec::new(), |rules| (rules.text(key, None), rules.is_crime(key)));
        prop_assert_eq!(is_crime, call!(game, 0x1_4041_0140, fn(Object) -> bool, theirs), "{:?}", kind);
        prop_assert_eq!(ours, text_in_game(&game, theirs), "{:?} {:x?}", kind, stage::body());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn companions_refuse_the_same(seed: u32, is_owned: bool, honesty in 0.0_f32..4.0) {
        /// Where the table of a form has the function.
        const REFUSAL: usize = 0x308;
        let (game, kinds) = alone();
        let random = &mut Random::new(seed);
        answers::begin(random.number());
        let kind = kinds.any(random);
        let mut stage = Stage::new(&game, kinds, kind, random);
        let who = stage.references.actor(stage.keys[&COMPANION]).unwrap();
        let key = stage.keys[&THING];
        let skill = stage::skill(COMPANION);
        let (ours, can_open) = stage.with(&mut Vec::new(), |rules| {
            let refusal = rules.refusal(who, key, is_owned, honesty, skill);
            (refusal, [false, true].map(|can_pick| rules.can_open_container(who, key, can_pick)))
        });
        let ours = match ours {
            None => 0,
            Some(Refusal::LeadsElsewhere) => 1,
            Some(Refusal::Impossible | Refusal::NoDoors | Refusal::OthersBed) => 2,
            Some(Refusal::Crime) => 3,
        };
        let (companion, thing) = (stage.theirs[&COMPANION], stage.theirs[&THING]);
        // The game would say something, for which a companion needs a mind.
        stage::write(companion, 0x300, zeroed(0x100));
        let function: usize = read(read(kind.form(), 0), REFUSAL);
        let theirs = call!(
            game, function, fn(Object, Object, bool, Object, f32) -> u32,
            kind.form(), companion, is_owned, thing, honesty,
        );
        prop_assert_eq!(ours, theirs, "{:?}", kind);
        for (can_pick, ours) in [false, true].into_iter().zip(can_open) {
            let theirs = call!(
                game, 0x1_4033_9720, fn(Object, Object, Object, bool) -> bool, kind.form(), thing, companion, can_pick,
            );
            prop_assert_eq!(ours, theirs);
        }
    }
}

/// The forms that the rules look for are those to which the game gives these names, in the game's own plugin.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn labels_are_the_default_objects_of_the_game() {
    /// Where a default object of the executable has its name, and its form, which the rules read.
    const NAME: usize = 0x30;
    const FORM: usize = 0x20;
    /// Where the list of other default objects begins that plugins fill, and the places that the rules read.
    const LIST: usize = 0x20;
    const NO_SEAT: usize = 221;
    const NOT_FOR_PLAYER: usize = 224;
    /// The number with which the game asks for its lockpick as it starts.
    const LOCKPICK: FormId = FormId(0xA);

    let data = std::fs::read(f4_oracle::data::folder().join("Fallout4.esm")).unwrap();
    let plugin = Plugin {
        name: "Fallout4.esm".to_owned(),
        header: f4_formats::plugin::read(&data).unwrap().0,
        slot: Slot::Normal(0),
        masters: vec![],
    };
    let mut forms = Forms::default();
    forms.load(&plugin, &data, None).unwrap();
    let (game, _) = alone();
    let labels = Labels::new(&forms);

    for (address, name, ours) in [
        (stage::IS_ASH_PILE, "IsAshPile_DO", labels.ash_pile),
        (stage::BLOCKS_USE, "ActivationBlockedKeywordObject", labels.blocks_use),
        (stage::NO_WORKBENCH, "IgnoreWorkbenchDataKeyword_DO", labels.is_no_workbench),
        (stage::FEATURED, "FeaturedItem_DO", labels.is_featured),
        (stage::ALLOWED_IN_COMBAT, "CanUseThisFurnitureForCombat_DO", labels.allowed_in_combat),
        (stage::POWER_ARMOR, "PowerArmorKeyword_DO", labels.power_armor),
    ] {
        // SAFETY: a default object has its name there.
        assert_eq!(unsafe { game.text(address - FORM + NAME) }, name);
        let form = forms.default_objects.get(forms.named(Name::new(name)).unwrap()).unwrap().data.form;
        assert_eq!(ours.map(|label| label.id), form.map(|form| form.id), "{name}");
        assert!(ours.is_some(), "{name}");
    }

    assert_eq!(labels.lockpick.map(|item| item.id), Some(LOCKPICK));

    // Not every plugin names all of the others, so the letters are compared with a list of our own.
    let listed: [(&[u8; 4], usize, u32); 2] = [(b"SPFK", NO_SEAT, 0x101), (b"AFNP", NOT_FOR_PLAYER, 0x102)];
    let record: Vec<u8> = listed.iter().flat_map(|(letters, _, id)| [**letters, id.to_le_bytes()]).flatten().collect();
    let record = [&b"DNAM"[..], &(record.len() as u16).to_le_bytes(), &record].concat();
    let header = |tag: &[u8; 4], size: usize, id: u32| {
        let numbers = [size as u32, 0, id, 0, 131].into_iter().flat_map(u32::to_le_bytes);
        tag.iter().copied().chain(numbers).collect::<Vec<u8>>()
    };
    let made_up = [header(b"TES4", 0, 0), header(b"DOBJ", record.len(), 0x800), record.clone()].concat();
    forms.load(&plugin, &made_up, None).unwrap();
    let labels = Labels::new(&forms);
    let ours = [labels.is_no_seat, labels.not_for_player].map(|label| label.map(|label| label.id));
    let loaded = game.load_form(Tag(*b"DOBJ"), 131, &record).address;
    for ((_, place, id), ours) in listed.into_iter().zip(ours) {
        assert_eq!(read::<u32>(loaded, LIST + 8 * place), id, "{place}");
        assert_eq!(ours, Some(FormId(id)), "{place}");
    }
}

/// Every word is in the game, with the same text.
#[test]
#[ignore = "needs the game's executable"]
fn words_are_those_of_the_game() {
    /// The variables of the game, and the table of functions with which a setting of this kind begins.
    const VARIABLES: std::ops::Range<usize> = 0x1_436c_b000..0x1_4673_7000;
    const SETTING: usize = 0x1_42c4_a918;
    let game = game();
    let mut words = HashMap::new();
    for address in VARIABLES.step_by(8) {
        // SAFETY: the variables can be read, and what begins with the table is a setting: its value and name come next.
        unsafe {
            if *game.global::<usize>(address) == SETTING {
                let name = text(*game.global(address + 16));
                if name.starts_with('s') {
                    words.insert(name, text(*game.global(address + 8)));
                }
            }
        }
    }
    for word in Word::ALL {
        assert_eq!(words.get(word.setting).map(String::as_str), Some(word.default), "{}", word.setting);
    }
}

/// What has to happen with things of each type, in the words of the lines that are compared.
const EXPECTED: [(&str, &[&str]); 12] = [
    ("ACTI", &["activated", "left", "guards", "used", "quests", "dispel", "trespass", "swing", "water", "command"]),
    (
        "CONT",
        &[
            "container",
            "open",
            "pick",
            "lock",
            "take out",
            "steal",
            "show No bobby pins.",
            "show Only Old Key can unlock.",
            "show This cannot",
            "show This is opened with",
            "show This is unlocked elsewhere.",
            "show Unlocked with Old Key.",
            "show Your perception is too low.",
        ],
    ),
    ("DOOR", &["through", "place", "way", "menu sound", "door sound", "escape true", "escape false"]),
    (
        "FURN",
        &[
            "sit",
            "get up",
            "stop waiting",
            "sleep",
            "jail",
            "camera",
            "workbench",
            "animate",
            "show You cannot use this while in combat.",
            "show No pieces equipped on Power Armor to modify.",
            "show You have no armor to modify.",
            "show You have no weapons to modify.",
        ],
    ),
    (
        "TERM",
        &[
            "sit",
            "show Old Key needed for terminal.",
            "show Password Required",
            "show This object is already in use by someone else.",
            "show This terminal has locked you out.",
            "show Your intelligence is too low.",
        ],
    ),
    ("FLOR", &["give", "give list", "harvest", "steal", "redraw", "menu sound"]),
    ("TREE", &["give", "give list", "harvest"]),
    ("TACT", &["hush", "talk"]),
    ("BOOK", &["read", "take"]),
    ("NOTE", &["note"]),
    ("LIGH", &["take", "swing"]),
    ("MISC", &["take"]),
];

/// What the tests ask for happens often enough to be worth something: every kind of thing does what it can do.
#[test]
#[ignore = "needs the game's executable"]
fn everything_happens() {
    let mut counts = BTreeMap::new();
    for seed in 0..20_000 {
        compare_use(seed, &mut counts);
    }
    for (tag, lines) in EXPECTED {
        for line in lines {
            let count = counts.get(&format!("{tag} {line}")).copied().unwrap_or(0);
            assert!(count > 0, "{tag} {line}");
        }
    }
    if std::env::var_os("F4_SHOW").is_some() {
        println!("{counts:#?}");
    }
}
