//! The same random changes to the game's tree and to ours.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::{CString, c_char, c_void},
};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, text};
use f4_ui::pipboy::{
    Pipboy,
    data::{Entry, Group, New, Source, Tree, Value},
    pages::Page,
};

use super::original::{Address, call, field, fixed, name_at, nothing, set_field, with_replaced};

/// The constructors of the eleven groups, in their order.
const SOURCES: [usize; 11] = [
    0x1_40c4_05b0,
    0x1_40c3_f890,
    0x1_40c3_3450,
    0x1_40c0_b7d0,
    0x1_40c3_50a0,
    0x1_40c4_7d90,
    0x1_40c1_db40,
    0x1_40c2_3490,
    0x1_40c4_b8a0,
    0x1_40c3_ae40,
    0x1_40c4_4370,
];

thread_local! {
    /// The values of the groups that the game said are different.
    static CHANGED: RefCell<Vec<usize>> = RefCell::default();
}

/// Makes what all groups have in common, as what they read from the game is not there.
unsafe extern "win64" fn make_group(group: usize, throttle: usize, value: usize) -> usize {
    type Make = unsafe extern "win64" fn(usize, usize, usize) -> usize;
    // SAFETY: the signature of the constructor of `PipboyDataGroup`, and the game gives it what it gives to groups.
    unsafe { std::mem::transmute::<usize, Make>(0x1_40c0_5010)(group, throttle, value) }
}

/// `BSTEventSource<PipboyValueChangedEvent>::Notify`. The source is a part of its group.
unsafe extern "win64" fn changed(source: usize, _: usize) {
    const SOURCE: usize = 8;
    const VALUE: usize = 0x90;
    // SAFETY: the game gives one of its groups.
    CHANGED.with_borrow_mut(|changed| changed.push(unsafe { field(source - SOURCE, VALUE) }));
}

fn replacements() -> Vec<(usize, *const c_void)> {
    let mut all = SOURCES.map(|source| (source, make_group as *const c_void)).to_vec();
    all.extend([
        (0x1_40c0_56c0, changed as *const c_void),
        // `UI::BeginMenuStateChange` and its end, and `PipboyStatusData::Update`.
        (0x1_4204_3b70, nothing as *const c_void),
        (0x1_4204_3cc0, nothing as *const c_void),
        (0x1_40c4_52b0, nothing as *const c_void),
    ]);
    all
}

/// The kinds of values that the game's tree has, as one wants to add them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Bool,
    Integer,
    Unsigned,
    Byte,
    Number,
    Text,
    /// Text that the game does not share with others.
    OwnText,
    /// A number that the app on a phone gets to know only now and then.
    SlowNumber,
    List,
    Object,
}

impl Kind {
    const MEMBERS: [Self; 10] = [
        Self::Bool,
        Self::Integer,
        Self::Unsigned,
        Self::Byte,
        Self::Number,
        Self::Text,
        Self::OwnText,
        Self::SlowNumber,
        Self::List,
        Self::Object,
    ];
    /// Nothing else is put into lists.
    const ITEMS: [Self; 5] = [Self::Bool, Self::Unsigned, Self::Number, Self::List, Self::Object];
    /// Nothing else is put between other items.
    const BETWEEN: [Self; 2] = [Self::Unsigned, Self::Object];
}

/// What `PipboyThrottleSettings<float>` is without a condition: a time, and a function that is not there.
#[repr(C)]
struct Throttle {
    milliseconds: f32,
    condition: [usize; 4],
}

/// In its own texts, the game does not notice if only the last one's letters become capital ones. We do.
const TEXTS: [&str; 5] = ["", "Stimpak", "Stimpak (2)", "Nuka-Cola", "NUKA-COLA"];
const NUMBERS: [f32; 7] = [0.0, -0.0, 1.5, 1.500_000_1, f32::NAN, f32::INFINITY, -7.25];

/// A value for an entry that is not a list or an object.
fn any_value(kind: Kind, random: &mut Random) -> Value {
    match kind {
        Kind::Bool => (random.below(2) == 1).into(),
        Kind::Integer => ([0, -1, i32::MIN][random.below(3) as usize]).into(),
        Kind::Unsigned => ([0, 7, u32::MAX][random.below(3) as usize]).into(),
        Kind::Byte => ([0_u32, 7, 255][random.below(3) as usize]).into(),
        Kind::Number | Kind::SlowNumber => NUMBERS[random.below(7) as usize].into(),
        Kind::Text => TEXTS[random.below(5) as usize].into(),
        Kind::OwnText => TEXTS[random.below(4) as usize].into(),
        Kind::List | Kind::Object => unreachable!("these have no value"),
    }
}

/// The game's tree, and where it has what ours has.
struct Theirs<'a> {
    game: &'a Game,
    /// `PipboyDataManager`, which is never freed.
    manager: usize,
    places: HashMap<Entry, (usize, Kind)>,
}

impl<'a> Theirs<'a> {
    const ROOT: usize = 8;
    const THROTTLE: usize = 0xd18;
    const ID: usize = 8;
    const IS_CHANGED: usize = 0xc;
    const VALUE: usize = 0x18;

    fn new(game: &'a Game, ours: &Tree) -> Self {
        /// The number that the next value gets.
        const NEXT: usize = 0x1_45a6_9d70;
        // SAFETY: a number of the game.
        unsafe { *game.global::<u32>(NEXT) = 0 };
        let manager = Box::leak(Box::new([0_u64; 0x200])).as_mut_ptr() as usize;
        call!(game, 0x1_40c0_5b80, (usize) -> usize, manager);
        let mut theirs = Self { game, manager, places: HashMap::new() };
        theirs.places.insert(ours.root(), (manager + Self::ROOT, Kind::Object));
        for (name, entry) in ours.members(ours.root()) {
            let value = theirs.member(manager + Self::ROOT, name).expect("the game has this group");
            let kind = if theirs.kind(value) == 7 { Kind::List } else { Kind::Object };
            theirs.places.insert(*entry, (value, kind));
        }
        theirs
    }

    /// The number of the kind of a value. 7 is a list, and 8 an object.
    fn kind(&self, value: usize) -> u8 {
        // SAFETY: the table of functions of `PipboyValue`.
        let function = unsafe { field::<usize>(field(value, 0), 4 * 8) };
        call!(self.game, function, (usize) -> u8, value)
    }

    fn member(&self, object: usize, name: &str) -> Option<usize> {
        let name = fixed(self.game, name);
        let member = call!(self.game, 0x1_40b9_9210, (usize, *const usize) -> usize, object, &name);
        (member != 0).then_some(member)
    }

    fn members(object: usize) -> Vec<(String, usize)> {
        // SAFETY: the table in a `PipboyObject`: its size, where it is, and whether an entry is used.
        unsafe {
            let (size, table) = (field::<u32>(object, 0x24), field::<usize>(object, 0x40));
            let entries = (0..if table == 0 { 0 } else { size as usize }).map(|index| table + index * 24);
            let used = entries.filter(|entry| field::<usize>(*entry, 16) != 0);
            used.map(|entry| (name_at(entry), field(entry, 8))).collect()
        }
    }

    fn items(&self, list: usize) -> Vec<usize> {
        let count = call!(self.game, 0x1_40c0_4260, (usize) -> u32, list);
        // SAFETY: the array in a `PipboyArray`.
        unsafe {
            let items = field::<usize>(list, 0x18);
            (0..count as usize).map(|index| field(items, index * 8)).collect()
        }
    }

    fn value(&self, entry: usize, kind: u8) -> Value {
        let place = entry + Self::VALUE;
        // SAFETY: the kind says what is there.
        unsafe {
            match kind {
                0 => field::<bool>(place, 0).into(),
                2 => u32::from(field::<u8>(place, 0)).into(),
                3 => field::<i32>(place, 0).into(),
                4 => field::<u32>(place, 0).into(),
                5 => field::<f32>(place, 0).into(),
                6 => text(self.chars(entry)).as_str().into(),
                other => panic!("a value of kind {other}"),
            }
        }
    }

    /// Where the letters of a text are. Two kinds of text say the same about what they are.
    fn chars(&self, entry: usize) -> *const u8 {
        const OWN_TEXT: usize = 0x1_40c2_e810;
        let place = entry + Self::VALUE;
        // SAFETY: the table of functions tells which of them it is.
        let (function, own) = unsafe { (field::<usize>(field(entry, 0), 4 * 8), field::<*const u8>(place, 0)) };
        match function {
            OWN_TEXT if own.is_null() => c"".as_ptr().cast(),
            OWN_TEXT => own,
            _ => call!(self.game, 0x1_41b4_2900, (usize) -> *const u8, place),
        }
    }

    fn shared_text(&self, text: &str) -> usize {
        let text = CString::new(text).expect("no zero bytes");
        let mut made = 0;
        call!(self.game, 0x1_41b4_2740, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
        made
    }

    fn own_text(&self, text: &str) -> [usize; 2] {
        let text = CString::new(text).expect("no zero bytes");
        let mut made = [0; 2];
        call!(self.game, 0x1_4004_4040, (*mut usize, *const c_char, u32), made.as_mut_ptr(), text.as_ptr(), 0);
        made
    }

    fn insert(&mut self, entry: Entry, object: usize, name: &str, kind: Kind, new: &New) {
        let game = self.game;
        let name = fixed(game, name);
        let create = |function, value: *const c_void| call!(game, function, (usize, *const usize, *const c_void) -> usize, object, &name, value);
        let made = match (kind, new) {
            (Kind::Bool, New::Value(Value::Bool(value))) => create(0x1_40c1_5760, (&raw const *value).cast()),
            (Kind::Integer, New::Value(Value::Integer(value))) => create(0x1_40c1_54b0, (&raw const *value).cast()),
            (Kind::Unsigned, New::Value(Value::Unsigned(value))) => create(0x1_40c1_5550, (&raw const *value).cast()),
            (Kind::Byte, New::Value(Value::Unsigned(value))) => create(0x1_40c2_97f0, (&raw const *value).cast()),
            (Kind::Number, New::Value(Value::Number(value))) => create(0x1_40c1_55f0, (&raw const *value).cast()),
            (Kind::Text, New::Value(Value::Text(value))) => {
                let text = self.shared_text(value);
                create(0x1_40c1_56a0, (&raw const text).cast())
            }
            (Kind::OwnText, New::Value(Value::Text(value))) => {
                create(0x1_40c2_99f0, self.own_text(value).as_ptr().cast())
            }
            (Kind::SlowNumber, New::Value(Value::Number(value))) => {
                let throttle = Throttle { milliseconds: 500.0, condition: [0; 4] };
                let manager = self.manager + Self::THROTTLE;
                call!(
                    game,
                    0x1_40c2_9940,
                    (usize, *const usize, *const f32, usize, *const Throttle) -> usize,
                    object,
                    &name,
                    value,
                    manager,
                    &throttle
                )
            }
            (Kind::List, New::List) => create(0x1_40c0_6960, std::ptr::null()),
            (Kind::Object, New::Object) => create(0x1_40c0_69e0, std::ptr::null()),
            other => panic!("not made: {other:?}"),
        };
        self.places.insert(entry, (made, kind));
    }

    fn push(&mut self, entry: Entry, list: usize, kind: Kind, new: &New) {
        let game = self.game;
        let made = match (kind, new) {
            (Kind::Bool, New::Value(Value::Bool(value))) => {
                call!(game, 0x1_40c1_5360, (usize, bool) -> usize, list, *value)
            }
            (Kind::Unsigned, New::Value(Value::Unsigned(value))) => {
                call!(game, 0x1_40c1_5260, (usize, u32) -> usize, list, *value)
            }
            (Kind::Number, New::Value(Value::Number(value))) => {
                call!(game, 0x1_40c4_6630, (usize, f32) -> usize, list, *value)
            }
            (Kind::List, New::List) => call!(game, 0x1_40c3_dd50, (usize) -> usize, list),
            (Kind::Object, New::Object) => call!(game, 0x1_40c1_52f0, (usize) -> usize, list),
            other => panic!("not made: {other:?}"),
        };
        self.places.insert(entry, (made, kind));
    }

    fn insert_at(&mut self, entry: Entry, list: usize, index: u32, kind: Kind, new: &New) {
        let game = self.game;
        let made = match (kind, new) {
            (Kind::Unsigned, New::Value(Value::Unsigned(value))) => {
                call!(game, 0x1_40c1_53f0, (usize, u32, u32, bool) -> usize, list, index, *value, false)
            }
            (Kind::Object, New::Object) => {
                call!(game, 0x1_40c3_8900, (usize, u32, bool) -> usize, list, index, false)
            }
            other => panic!("not made: {other:?}"),
        };
        self.places.insert(entry, (made, kind));
    }

    fn set(&self, entry: usize, kind: Kind, value: &Value) {
        let game = self.game;
        match (kind, value) {
            (Kind::Bool, Value::Bool(value)) => {
                call!(game, 0x1_40c1_8bc0, (usize, bool) -> usize, entry, *value);
            }
            (Kind::Integer, Value::Integer(value)) => {
                call!(game, 0x1_40c1_8b10, (usize, i32) -> usize, entry, *value);
            }
            (Kind::Unsigned, Value::Unsigned(value)) => {
                call!(game, 0x1_40c1_8b30, (usize, u32) -> usize, entry, *value);
            }
            (Kind::Byte, Value::Unsigned(value)) => {
                call!(game, 0x1_40c2_d210, (usize, u32) -> usize, entry, *value);
            }
            (Kind::Number | Kind::SlowNumber, Value::Number(value)) => {
                call!(game, 0x1_40c1_8b50, (usize, f32) -> usize, entry, *value);
            }
            (Kind::Text, Value::Text(value)) => {
                let mut value = self.shared_text(value);
                call!(game, 0x1_40c1_8b80, (usize, *mut usize) -> usize, entry, &mut value);
            }
            (Kind::OwnText, Value::Text(value)) => {
                let mut value = self.own_text(value);
                call!(game, 0x1_40c2_d230, (usize, *mut usize) -> usize, entry, value.as_mut_ptr());
            }
            other => panic!("not set: {other:?}"),
        }
    }

    /// Compares a value with all that is in it.
    fn compare(&self, tree: &Tree, ours: Entry, theirs: usize) {
        // SAFETY: fields of every `PipboyValue`.
        let (number, is_changed) = unsafe { (field::<u32>(theirs, Self::ID), field::<bool>(theirs, Self::IS_CHANGED)) };
        assert_eq!((ours.number(), tree.is_changed(ours)), (number, is_changed), "number, and whether it is different");
        match self.kind(theirs) {
            7 => {
                let items = self.items(theirs);
                assert_eq!(tree.items(ours).len(), items.len());
                for (ours, theirs) in tree.items(ours).iter().zip(items) {
                    self.compare(tree, *ours, theirs);
                }
            }
            8 => {
                // The order in the game is that of addresses of names, and whoever names something first decides about
                // capital letters.
                let small = |name: &str| name.to_ascii_lowercase();
                let ours: BTreeMap<_, _> =
                    tree.members(ours).iter().map(|(name, entry)| (small(name), *entry)).collect();
                let theirs: BTreeMap<_, _> =
                    Self::members(theirs).into_iter().map(|(name, entry)| (small(&name), entry)).collect();
                assert!(ours.keys().eq(theirs.keys()), "{ours:?}, in the game {theirs:?}");
                for (ours, theirs) in ours.into_values().zip(theirs.into_values()) {
                    self.compare(tree, ours, theirs);
                }
            }
            kind => {
                let (ours, theirs) = (tree.value(ours), self.value(theirs, kind));
                // What is no number is not equal to itself.
                assert_eq!(format!("{ours:?}"), format!("{:?}", Some(theirs)));
            }
        }
    }

    /// Lets a frame pass, and gives the groups that the game said are different.
    fn take_changes(&self, tree: &Tree) -> Vec<Group> {
        call!(self.game, 0x1_40c0_6300, (usize), self.manager);
        let group = |value| {
            let is_this = |group: &&Group| self.places[&tree.group(**group)].0 == value;
            *Group::ALL.iter().find(is_this).expect("one of the groups")
        };
        CHANGED.take().into_iter().map(group).collect()
    }
}

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

/// Changes something in both trees.
fn change(ours: &mut Tree, theirs: &mut Theirs, random: &mut Random) {
    const NAMES: [&str; 6] = ["text", "value", "Name", "filterFlag", "stackID", "formID"];

    // In the order of their numbers, as that of a `HashMap` is another one each time. The root keeps its members.
    let mut entries: Vec<_> = theirs.places.iter().map(|(entry, (place, kind))| (*entry, *place, *kind)).collect();
    entries.sort_by_key(|(entry, ..)| entry.number());
    let (entry, place, kind) = pick(random, &entries[1..]);
    let (name, game) = (pick(random, &NAMES), theirs.game);
    let new = |kind, random: &mut Random| match kind {
        Kind::List => New::List,
        Kind::Object => New::Object,
        _ => New::Value(any_value(kind, random)),
    };
    match (kind, random.below(20)) {
        (Kind::List, 0) => {
            ours.clear(entry);
            call!(game, 0x1_40c0_4300, (usize), place);
        }
        (Kind::List, 1..8) if !ours.items(entry).is_empty() => {
            let index = random.below(ours.items(entry).len() as u32);
            ours.remove_at(entry, index as usize);
            call!(game, 0x1_40c0_4270, (usize, u32), place, index);
        }
        (Kind::List, 8..13) => {
            let (kind, index) = (pick(random, &Kind::BETWEEN), random.below(ours.items(entry).len() as u32 + 1));
            let new = new(kind, random);
            let made = ours.insert_at(entry, index as usize, new.clone());
            theirs.insert_at(made, place, index, kind, &new);
        }
        (Kind::List, _) => {
            let kind = pick(random, &Kind::ITEMS);
            let new = new(kind, random);
            let made = ours.push(entry, new.clone());
            theirs.push(made, place, kind, &new);
        }
        (Kind::Object, 0) => {
            ours.clear(entry);
            call!(game, 0x1_40c3_1460, (usize), place);
        }
        (Kind::Object, 1..8) => {
            ours.remove(entry, Name::new(name));
            call!(game, 0x1_40c3_13d0, (usize, *const usize), place, &fixed(game, name));
        }
        (Kind::Object, _) => {
            let kind = pick(random, &Kind::MEMBERS);
            let new = new(kind, random);
            let made = ours.insert(entry, Name::new(name), new.clone());
            theirs.insert(made, place, name, kind, &new);
        }
        _ => {
            let value = any_value(kind, random);
            ours.set(entry, value.clone());
            theirs.set(place, kind, &value);
        }
    }

    // What is in something that was removed is gone as well.
    fn add_all(tree: &Tree, entry: Entry, all: &mut Vec<Entry>) {
        all.push(entry);
        let members = tree.members(entry).iter().map(|(_, member)| member);
        tree.items(entry).iter().chain(members).for_each(|child| add_all(tree, *child, all));
    }
    let mut left = Vec::new();
    add_all(ours, ours.root(), &mut left);
    theirs.places.retain(|entry, _| left.contains(entry));
}

#[test]
#[ignore = "needs the game"]
fn the_tree_is_the_same_after_the_same_changes() {
    with_replaced(&replacements(), |game| {
        for seed in 1..=150 {
            let random = &mut Random::new(seed);
            let mut ours = Tree::default();
            let mut theirs = Theirs::new(game, &ours);
            for frame in 0..25 {
                theirs.compare(&ours, ours.root(), theirs.places[&ours.root()].0);
                let changed: Vec<_> = ours.take_changes().collect();
                assert_eq!(changed, theirs.take_changes(&ours), "series {seed}, frame {frame}");
                for _ in 0..random.below(7) {
                    change(&mut ours, &mut theirs, random);
                }
            }
        }
    });
}

/// What the game and we do with the groups when a game begins.
#[test]
#[ignore = "needs the game"]
fn groups_are_emptied_and_filled_in_the_same_order() {
    thread_local! {
        static LOG: RefCell<Vec<String>> = RefCell::default();
    }
    /// Says what happens to a group, by its place among all.
    fn note(group: usize, what: &str) {
        LOG.with_borrow_mut(|log| log.push(format!("{what} {group}")));
    }
    /// The number that a made-up group has behind everything else.
    const NUMBER: usize = 0xa0;
    unsafe extern "win64" fn fill(group: usize, is_new: bool) {
        // SAFETY: one of the groups below.
        note(unsafe { field(group, NUMBER) }, if is_new { "new" } else { "loaded" });
    }
    unsafe extern "win64" fn clear(group: usize) {
        // SAFETY: as above.
        note(unsafe { field(group, NUMBER) }, "empty");
    }

    struct Ours(Group);
    impl Source<()> for Ours {
        fn group(&self) -> Group {
            self.0
        }
        fn fill(&mut self, tree: &mut Tree, (): &(), is_new_game: bool) {
            assert!(tree.items(tree.group(self.0)).is_empty() && tree.members(tree.group(self.0)).is_empty());
            note(self.0 as usize, if is_new_game { "new" } else { "loaded" });
        }
        fn update(&mut self, _: &mut Tree, (): &()) {}
        fn clear(&mut self) {
            note(self.0 as usize, "empty");
        }
    }

    const PAGE: usize = 0x1_45a6_8260;
    const TABS: usize = 0x1_45a6_8268;
    let mut all = replacements();
    // `PipboyInventoryMenu::ClearStoredSelections`.
    all.push((0x1_40b8_eb00, nothing as *const c_void));
    with_replaced(&all, |game| {
        for is_new in [true, false] {
            let mut pipboy = Pipboy::default();
            let theirs = Theirs::new(game, &pipboy.tree);
            let functions: [usize; 4] = [
                nothing as *const () as usize,
                fill as *const () as usize,
                clear as *const () as usize,
                nothing as *const () as usize,
            ];
            for index in 0..Group::ALL.len() {
                const GROUPS: usize = 0xcc0;
                // SAFETY: the groups of the made-up manager have room for a number, as the real ones are larger. The
                // numbers are of the game.
                unsafe {
                    let group: usize = field(theirs.manager, GROUPS + index * 8);
                    set_field(group, 0, functions.as_ptr());
                    set_field(group, NUMBER, index);
                }
            }
            // SAFETY: the page and the tab of each page.
            unsafe {
                set_field(PAGE, 0, 3_u32);
                set_field(TABS, 0, [3_u32; 5]);
            }
            pipboy.pages.page = Page::Map;
            Page::ALL.into_iter().for_each(|page| pipboy.pages.set_tab(page, 3));
            LOG.take();
            for group in Group::ALL {
                let entry = pipboy.tree.group(group);
                pipboy.tree.push(entry, 1);
                pipboy.tree.insert(entry, Name::new("value"), 1);
            }
            let mut sources: Vec<Box<dyn Source<()>>> =
                Group::ALL.iter().map(|group| -> Box<dyn Source<()>> { Box::new(Ours(*group)) }).collect();
            pipboy.begin_game(&mut sources, &(), is_new);
            let ours = LOG.take();
            call!(game, 0x1_40b9_6960, (bool), is_new);
            assert_eq!(ours, LOG.take());
            // SAFETY: as above.
            let theirs = unsafe { (field::<u32>(PAGE, 0), field::<[u32; 5]>(TABS, 0)) };
            let tabs = Page::ALL.map(|page| pipboy.pages.tab(page));
            assert_eq!((pipboy.pages.page as u32, tabs), theirs);
        }
    });
}
