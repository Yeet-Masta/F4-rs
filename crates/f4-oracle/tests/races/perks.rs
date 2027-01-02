//! Entries of perks: where they are asked, for whom they work, and what they answer.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    fs, mem,
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Record};
use f4_forms::{
    Form, FormType,
    load_order::{Plugin, Slot},
    perk::{
        Operand, Perk, PerkChange, PerkEffect, PerkOperation,
        answer::{PerkAnswer, PerkChoice},
        place::{PerkPlace, Question, Subject},
    },
    record::Origin,
};
use f4_oracle::{
    data,
    game::{self, Game, game},
    records::GameForm,
};

/// The table of places in the game, and the size of each.
const PLACES: usize = 0x1_4371_1fc0;
const PLACE_SIZE: usize = 0x20;
const PLACE_COUNT: u8 = 158;

#[test]
#[ignore = "needs the game's executable"]
fn places_ask_for_the_same() {
    drop(game());
    for number in 0..PLACE_COUNT {
        let ours = PerkPlace::new(number).unwrap();
        let theirs = GameForm { address: PLACES + usize::from(number) * PLACE_SIZE };
        // SAFETY: the game is there, and has a name, a number of subjects, a list of these and a question for each.
        unsafe {
            assert_eq!(ours.name, game::text(theirs.get(0)));
            let list: usize = theirs.get(0x10);
            let subjects = (0..usize::from(theirs.get::<u8>(8))).map(|place| {
                let subject = GameForm { address: list + place * 16 };
                (game::text(subject.get(0)), subject.get::<u8>(8) != 0)
            });
            let ours_subjects = ours.subjects.iter().map(|subject| (name_of(*subject).to_owned(), subject.is_thing()));
            assert_eq!(ours_subjects.collect::<Vec<_>>(), subjects.collect::<Vec<_>>(), "{}", ours.name);
            assert_eq!(number_of(ours.question), theirs.get::<u8>(0x18), "{}", ours.name);
        }
    }
    assert_eq!(PerkPlace::new(PLACE_COUNT), None);
}

/// What the original calls a subject.
fn name_of(subject: Subject) -> &'static str {
    match subject {
        Subject::Owner => "Perk Owner",
        Subject::Target => "Target",
        Subject::Attacker => "Attacker",
        Subject::Caster => "Caster",
        Subject::Weapon => "Weapon",
        Subject::AttackerWeapon => "Attacker Weapon",
        Subject::Item => "Item",
        Subject::Spell => "Spell",
        Subject::Enchantment => "Enchantment",
        Subject::LockedObject => "Locked Ref",
        Subject::DamageType => "Damage Type",
    }
}

fn number_of(question: Question) -> u8 {
    match question {
        Question::Number => 0,
        Question::Items => 1,
        Question::Choices => 2,
        Question::Spell => 4,
        Question::GraphVariable => 5,
        Question::Text => 6,
    }
}

fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(value.len()).unwrap().to_le_bytes(), value].concat()
}

/// The versions and data of the perks of the owner, and of some with entries that these do not have.
fn records() -> Vec<(u16, Vec<u8>)> {
    let mut all = Vec::new();
    for path in data::files("esm") {
        let contents = fs::read(path).unwrap();
        for item in plugin::read(&contents).unwrap().1 {
            let Item::Group(group) = item.unwrap() else { continue };
            if !matches!(group.kind, GroupKind::Type(Perk::TAG)) {
                continue;
            }
            for item in group.items {
                let Item::Record(record) = item.unwrap() else { continue };
                let data = record.data().unwrap();
                // Scripts need a machine to run them.
                let fields = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag.0 != *b"VMAD");
                all.push((record.version, fields.flat_map(|part| field(&part.tag.0, part.data)).collect()));
            }
        }
    }
    let mut random = Random::new(7);
    all.extend((0..3000).map(|_| (131, any_perk(&mut random))));
    all
}

/// A perk with entries that mostly fit their places.
fn any_perk(random: &mut Random) -> Vec<u8> {
    // Places that ask for something other than a number, which are few.
    const SPECIAL: [u8; 13] = [9, 14, 51, 52, 53, 54, 67, 69, 81, 136, 155, 158, 255];
    // What the operations of the original take, from the first one on.
    const OPERANDS: [u8; 16] = [0, 1, 1, 1, 2, 8, 0, 0, 3, 4, 5, 6, 8, 8, 8, 7];

    let mut data = Vec::new();
    for _ in 0..random.below(5) {
        let place = if random.below(2) == 0 { SPECIAL[random.below(13) as usize] } else { random.below(158) as u8 };
        let question = PerkPlace::new(place).map(|place| place.question);
        let fitting = match question {
            Some(Question::Items) => 8,
            Some(Question::Choices) => 9,
            Some(Question::Spell) => 10,
            Some(Question::GraphVariable) => 11,
            Some(Question::Text) => 15,
            Some(Question::Number) | None => 1 + random.below(4),
        };
        let operation = if random.below(4) == 0 { random.below(16) } else { fitting } as usize;
        let operand = if random.below(8) == 0 { 1 + random.below(8) as u8 } else { OPERANDS[operation] };
        let count = PerkPlace::new(place).map_or(1, |place| place.subjects.len() as u8);
        let count = if random.below(8) == 0 { random.below(4) as u8 } else { count };
        data.extend(field(b"PRKE", &[2, 0, 0]));
        data.extend(field(b"DATA", &[place, operation as u8, count]));
        for list in 0..count {
            if random.below(3) > 0 {
                data.extend(field(b"PRKC", &[list]));
                data.extend(field(b"CTDA", &[0; 32]));
            }
        }
        if operand > 0 {
            data.extend(field(b"EPFT", &[operand]));
            let id = [0xffff, random.below(9) as u16][random.below(2) as usize];
            data.extend(field(b"EPFB", &id.to_le_bytes()));
            let numbers = [random.below(900) as f32, random.below(9) as f32].map(f32::to_le_bytes);
            let form = (0x800 + random.below(99)).to_le_bytes();
            let name = [&b"bVariable\0"[..], b"\0"][random.below(2) as usize];
            match operand {
                1 => data.extend(field(b"EPFD", &numbers[0])),
                2 => data.extend(field(b"EPFD", numbers.as_flattened())),
                3 | 5 => data.extend(field(b"EPFD", &form)),
                4 => {
                    data.extend(field(b"EPF2", b"Title\0"));
                    data.extend(field(b"EPF3", &[random.below(4) as u8, 0]));
                    data.extend(field(b"EPFD", &form));
                }
                6 | 7 => data.extend(field(b"EPFD", name)),
                _ => data.extend(field(b"EPFD", &[form, numbers[1]].concat())),
            }
        }
        data.extend(field(b"PRKF", &[]));
    }
    data
}

fn read(version: u16, data: &[u8]) -> Form<Perk> {
    let masters = (0..=0xff).map(Slot::Normal).collect();
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0xff), masters };
    let origin = Origin { plugin: &plugin, texts: None };
    Form::read(&Record::new(Perk::TAG, 0x800, version, data), origin, None).unwrap().0
}

/// What the game does because of an entry.
#[derive(Debug, Default, PartialEq)]
struct Done {
    /// The lists of conditions that were asked, with the numbers of their subjects.
    asked: Vec<(usize, usize)>,
    /// The subjects that all conditions can ask about.
    things: Vec<usize>,
    /// What scripts of the perk were told.
    told: Vec<u16>,
    /// The leveled list that items were taken from, and for whom.
    list: Option<(usize, usize)>,
    /// What was added to somebody, with the numbers of them.
    added: Vec<(usize, i32)>,
    /// The entry of a choice that was put into the list.
    choice: Option<usize>,
    /// The spell that was cast at once.
    cast: Option<usize>,
    /// The variable that became true.
    variable: Option<String>,
}

/// What the functions below need while the game runs.
struct Scene {
    /// The entry of the game, and where its lists of conditions begin.
    entry: usize,
    lists: usize,
    /// Which lists are true, as bits.
    truth: u32,
    subjects: Vec<usize>,
    items: [usize; 2],
    done: Done,
}

thread_local! {
    static SCENE: RefCell<Scene> = const {
        let done = Done {
            asked: Vec::new(),
            things: Vec::new(),
            told: Vec::new(),
            list: None,
            added: Vec::new(),
            choice: None,
            cast: None,
            variable: None,
        };
        RefCell::new(Scene { entry: 0, lists: 0, truth: 0, subjects: Vec::new(), items: [0; 2], done })
    };
}

/// An object with functions that only say what this test needs.
#[repr(C, align(16))]
struct Actor {
    functions: *const [usize; 320],
    rest: [usize; 63],
}

impl Actor {
    /// Somebody in the world, or an object that can be carried.
    fn new(is_object: bool) -> &'static mut Self {
        extern "win64" fn no() -> usize {
            0
        }
        extern "win64" fn yes() -> usize {
            1
        }
        extern "win64" fn itself(this: usize) -> usize {
            this
        }
        extern "win64" fn add_object(_: usize, object: usize, _: usize, count: i32) {
            SCENE.with_borrow_mut(|scene| {
                let item = scene.items.iter().position(|item| *item == object).unwrap();
                scene.done.added.push((item, count));
            });
        }
        /// Shows the entry to the visitor of the original.
        extern "win64" fn visit(_: usize, _place: u8, visitor: usize) {
            let entry = SCENE.with_borrow(|scene| scene.entry);
            // SAFETY: the function of `HandleEntryPointVisitor`. The test has the game.
            unsafe {
                let look: unsafe extern "win64" fn(usize, usize) -> u32 = mem::transmute(0x1_4056_1220_usize);
                look(visitor, entry);
            }
        }
        let mut functions = [no as *const () as usize; 320];
        // `IsBoundObject`, `IsReference`, `AddObjectToContainer`, `HasPerkEntries` and `ForEachPerkEntry`.
        functions[0x170 / 8] = if is_object { yes } else { no } as *const () as usize;
        functions[0x198 / 8] = itself as *const () as usize;
        functions[0x3d0 / 8] = add_object as *const () as usize;
        functions[0x858 / 8] = yes as *const () as usize;
        functions[0x860 / 8] = visit as *const () as usize;
        let actor = Box::leak(Box::new(Self { functions: Box::leak(Box::new(functions)), rest: [0; 63] }));
        // Its number at 0x14, and how often it is used at 0x28.
        actor.rest[1] = 0x14 << 32;
        actor.rest[4] = 99;
        actor
    }

    fn address(&self) -> usize {
        std::ptr::from_ref(self).expose_provenance()
    }
}

/// Cuts off what entries change in the world, and remembers it.
fn watch(game: &mut Game) {
    extern "win64" fn nothing() -> usize {
        0
    }
    extern "win64" fn is_true(list: usize, parameters: &[usize; 14]) -> bool {
        SCENE.with_borrow_mut(|scene| {
            let list = (list - scene.lists) / 8;
            let place = |form: usize| scene.subjects.iter().position(|subject| *subject == form).unwrap();
            scene.done.asked.push((list, place(parameters[0])));
            // Their number is behind the five places for them.
            scene.done.things =
                parameters[7..12][..parameters[12] as u32 as usize].iter().map(|form| place(*form)).collect();
            scene.truth & 1 << list != 0
        })
    }
    extern "win64" fn tell(_perk: u32, id: u16, _target: usize, _owner: usize) {
        SCENE.with_borrow_mut(|scene| scene.done.told.push(id));
    }
    extern "win64" fn take_items(list: usize, whose: usize, taken: usize, _: bool) {
        /// The size of `CALCED_OBJECT`, which begins with the object and has the number at 0x10.
        const SIZE: usize = 0x58;
        SCENE.with_borrow_mut(|scene| {
            scene.done.list = Some((list, whose));
            // SAFETY: the original has made room for 16 of them.
            unsafe {
                let first = ((taken + 8) as *const usize).read();
                for (place, item) in scene.items.into_iter().enumerate() {
                    let address = first + place * SIZE;
                    (address as *mut u8).write_bytes(0, SIZE);
                    (address as *mut usize).write(item);
                    ((address + 0x10) as *mut i32).write(place as i32 + 3);
                }
                ((taken + 0x18) as *mut u32).write(2);
            }
        });
    }
    extern "win64" fn add_choice(_: usize, entry: &usize) -> u32 {
        SCENE.with_borrow_mut(|scene| scene.done.choice = Some(*entry));
        0
    }
    extern "win64" fn cast(_player: usize, spell: usize, _target: usize, _: usize) {
        SCENE.with_borrow_mut(|scene| scene.done.cast = Some(spell));
    }
    extern "win64" fn set_variable(_: usize, name: usize, value: bool) -> bool {
        assert!(value);
        // SAFETY: the original passes a `BSFixedString`, for which this gives the text.
        let name = unsafe {
            let text: unsafe extern "win64" fn(usize) -> *const c_char = mem::transmute(0x1_41b4_1fe0_usize);
            CStr::from_ptr(text(name)).to_str().unwrap().to_owned()
        };
        SCENE.with_borrow_mut(|scene| scene.done.variable = Some(name));
        true
    }
    let functions = [
        // `ExtraDataList::GetInstanceData`, and `Script::ClearCachedValues`.
        (0x1_4008_a430, nothing as *const c_void),
        (0x1_404d_a5c0, nothing as *const c_void),
        (0x1_4072_afe0, is_true as *const c_void),
        (0x1_4043_6d00, tell as *const c_void),
        (0x1_4015_c590, take_items as *const c_void),
        (0x1_4056_3750, add_choice as *const c_void),
        (0x1_4040_2290, cast as *const c_void),
        (0x1_4162_6a00, set_variable as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals. No other test of this program needs them.
        unsafe { game.replace(address, function) };
    }
}

/// Whether the original runs with this entry. With an operation that has nothing to work with, it reads at address 0.
fn can_run(entry: &PerkChange) -> bool {
    use PerkOperation as Do;
    // What works with values of the owner needs somebody who has some.
    !matches!(
        entry.operation,
        Some(
            Do::AddActorValueTimes
                | Do::SetToActorValueTimes
                | Do::MultiplyByActorValueTimes
                | Do::MultiplyByOnePlusActorValueTimes
        )
    ) && (entry.operand.is_some() || matches!(entry.operation, Some(Do::Nothing | Do::MakePositive | Do::MakeNegative)))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn entries_work_for_the_same_and_answer_alike() {
    const HANDLE: usize = 0x1_4056_0d00;
    const SET_PARENT: usize = 0x1_4057_0230;
    const LIST: usize = 0x68;
    const ASK_WHEN_GAINED: usize = 0x1_4056_2780;

    let records = records();
    let mut game = game();
    watch(&mut game);
    let owner = Actor::new(false);
    // An empty list of extra data.
    owner.rest[0x100 / 8 - 1] = vec![0_usize; 32].leak().as_ptr().expose_provenance();
    let owner = owner.address();
    let subjects: Vec<_> =
        [owner, Actor::new(false).address(), Actor::new(false).address(), Actor::new(false).address()].into();
    let items = [Actor::new(true).address(), Actor::new(false).address()];
    let instances: Vec<[usize; 2]> = subjects.iter().map(|subject| [*subject, 0]).collect();
    let instance = |place: usize| instances[place].as_ptr().expose_provenance();

    let mut random = Random::new(11);
    let mut counts = [0; 9];
    for (version, data) in &records {
        let ours = read(*version, data);
        let perk = game.load_form(Perk::TAG, *version, data);
        // SAFETY: perks have a list of their entries there, in the same order.
        let entries: Vec<usize> = unsafe { perk.array(0x68) };
        for (entry, address) in ours.data.entries.iter().zip(entries) {
            let PerkEffect::Change(change) = &entry.effect else { continue };
            if !can_run(change) {
                continue;
            }
            let theirs = GameForm { address };
            // SAFETY: the signature is that of the original, and the places are those of its class.
            let (lists, operand) = unsafe {
                game.function::<unsafe extern "win64" fn(usize, usize)>(SET_PARENT)(address, perk.address);
                (theirs.get::<usize>(0x20), GameForm { address: theirs.get(0x18) })
            };
            let place = PerkPlace::new(change.place);
            let truth = random.number() | random.number() | random.number();
            SCENE.with_borrow_mut(|scene| {
                let subjects = subjects.clone();
                *scene = Scene { entry: address, lists, truth, subjects, items, done: Done::default() };
            });

            // The subjects but for the owner, and then where the answer goes.
            let (mut number, mut spell, mut text) = (2.5_f32, 1_usize, [0_usize; 2]);
            let mut replaces = 0_f32;
            let question = place.map(|place| place.question);
            let answers = match question {
                Some(Question::Number) | None => vec![(&raw mut number).expose_provenance()],
                Some(Question::Items | Question::GraphVariable) => vec![subjects[1]],
                Some(Question::Choices) => vec![8, subjects[1], (&raw mut replaces).expose_provenance()],
                Some(Question::Spell) => vec![(&raw mut spell).expose_provenance()],
                Some(Question::Text) => vec![text.as_mut_ptr().expose_provenance()],
            };
            let others = place.map_or(1, |place| place.subjects.len()) - 1;
            let mut arguments = [0; 6];
            let given = (1..=others).map(instance).chain(answers);
            arguments.iter_mut().zip(given).for_each(|(argument, given)| *argument = given);
            // SAFETY: the original takes as many as the place needs, which are passed like these.
            let is_asked = unsafe {
                type Handle = unsafe extern "win64" fn(i32, usize, usize, usize, usize, usize, usize, usize) -> bool;
                let [a, b, c, d, e, f] = arguments;
                game.function::<Handle>(HANDLE)(change.place.into(), owner, a, b, c, d, e, f)
            };
            assert_eq!(is_asked, place.is_some());
            let mut done = SCENE.with_borrow_mut(|scene| mem::take(&mut scene.done));
            let Some(place) = place else {
                assert_eq!(done, Done::default());
                continue;
            };

            let mut expected = Done::default();
            let given: Vec<_> = (0..place.subjects.len()).collect();
            let mut list = 0;
            let holds = change.holds(&given, |_, subject| {
                expected.asked.push((list, *subject));
                list += 1;
                truth & 1 << (list - 1) != 0
            });
            if !expected.asked.is_empty() {
                expected.things = place.things(&given).copied().collect();
            }
            counts[usize::from(holds)] += 1;
            let answer = change.answer().filter(|_| holds);
            let mut expected_spell = 1;
            let mut expected_text = None;
            match answer {
                Some(PerkAnswer::Items(link)) => {
                    // What a list has is a part of its form, which begins there.
                    expected.list = Some((link.id.0 as usize + LIST, owner));
                    expected.added = vec![(0, 3)];
                    counts[2] += 1;
                }
                Some(PerkAnswer::Choice(PerkChoice { title, spell, id, is_automatic, replaces_usual })) => {
                    if is_automatic {
                        expected.told.extend(id);
                        expected.cast = spell.map(|spell| spell.id.0 as usize);
                    } else {
                        expected.choice = Some(operand.address);
                    }
                    // SAFETY: the original has the text there.
                    assert_eq!(title.unwrap_or_default(), unsafe { game.text(operand.address + 0x18) });
                    assert_eq!(replaces, if replaces_usual { 1.0 } else { 0.0 });
                    counts[3] += 1;
                }
                Some(PerkAnswer::Spell(spell)) => {
                    expected_spell = spell.map_or(0, |spell| spell.id.0 as usize);
                    counts[4] += 1;
                }
                Some(PerkAnswer::GraphVariable(name)) => {
                    expected.variable = Some(name.to_lowercase());
                    counts[5] += 1;
                }
                Some(PerkAnswer::Text(text)) => {
                    expected_text = Some(text.to_owned());
                    counts[6] += 1;
                }
                None => {
                    let changes_number = matches!(
                        (change.operation, &change.operand),
                        (
                            Some(PerkOperation::Set | PerkOperation::Add | PerkOperation::Multiply),
                            Some(Operand::Number(_))
                        ) | (Some(PerkOperation::AddRange), Some(Operand::Range(..)))
                    );
                    if holds && changes_number && place.question == Question::Number {
                        expected.told.extend(change.id_for_scripts());
                        counts[7] += 1;
                    }
                }
            }
            done.variable = done.variable.map(|name| name.to_lowercase());
            if done != expected {
                for (e, a) in ours.data.entries.iter().zip(unsafe { perk.array::<usize>(0x68) }) {
                    let t = GameForm { address: a };
                    if let PerkEffect::Change(c) = &e.effect {
                        println!(
                            "DBG {} {:?} {:?} | {:?} {:x}",
                            c.place,
                            c.operation,
                            c.operand,
                            unsafe { t.get::<[u8; 3]>(0x10) },
                            unsafe {
                                let o = t.get::<usize>(0x18);
                                if o == 0 { 0 } else { GameForm { address: o }.get::<u64>(0x18) }
                            }
                        );
                    }
                }
            }
            assert_eq!(done, expected, "{change:?}");
            assert_eq!(spell, expected_spell, "{change:?}");
            // SAFETY: a `BSStringT` begins with a pointer to its text.
            let text = (text[0] != 0).then(|| unsafe { game::text(text[0] as *const u8) });
            assert_eq!(text.unwrap_or_default(), expected_text.unwrap_or_default(), "{change:?}");
            // What an operand does when somebody gets the perk is a function of its class.
            // SAFETY: an operand begins with the table of these functions.
            let when_gained = (operand.address != 0)
                .then(|| unsafe { GameForm { address: operand.get::<usize>(0) }.get::<usize>(0x18) });
            assert_eq!(change.works_when_gained(), when_gained == Some(ASK_WHEN_GAINED), "{change:?}");
            counts[8] += usize::from(change.works_when_gained());
        }
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|count| *count > 20));
}

#[test]
#[ignore = "needs the game's executable"]
fn old_records_name_values_alike() {
    const CONVERT: usize = 0x1_4056_23c0;

    let game = game();
    let mut random = Random::new(13);
    let mut converted = 0;
    for operation in 0..16_u8 {
        for round in 0..400 {
            let number = match round {
                0 => f32::NAN,
                1 => -0.5,
                2 => 3e9,
                3 => -1.0,
                _ => random.below(1200) as f32 / 4.0,
            };
            let factor = random.below(100) as f32 / 8.0;
            let data = [
                field(b"PRKE", &[2, 0, 0]),
                field(b"DATA", &[0, operation, 1]),
                field(b"EPFT", &[2]),
                field(b"EPFD", &[number.to_le_bytes(), factor.to_le_bytes()].concat()),
                field(b"PRKF", &[]),
            ]
            .concat();
            let ours = read(131, &data);
            let PerkEffect::Change(change) = &ours.data.entries[0].effect else { panic!("no change") };
            let perk = game.load_form(Perk::TAG, 131, &data);
            // SAFETY: the signature is that of the original, which gives a new operand or nothing. That has the number of
            // the form and the factor.
            let theirs = unsafe {
                let entry = GameForm { address: perk.array::<usize>(0x68)[0] };
                let convert = game.function::<unsafe extern "win64" fn(usize, u8) -> usize>(CONVERT);
                let operand = game.with_actor_values(|| convert(entry.get(0x18), operation));
                let operand = GameForm { address: operand };
                (operand.address != 0).then(|| (operand.get::<u64>(0x18), operand.get::<f32>(0x20)))
            };
            let ours = match change.works_with().unwrap().into_owned() {
                Operand::ActorValue(value, factor) => Some((value.map_or(0, |value| value.id.0.into()), factor)),
                operand => {
                    assert!(matches!(operand, Operand::Range(..)));
                    None
                }
            };
            assert_eq!(ours, theirs, "{operation} {number}");
            converted += usize::from(theirs.is_some_and(|(value, _)| value != 0));
        }
    }
    assert!(converted > 400);
}
