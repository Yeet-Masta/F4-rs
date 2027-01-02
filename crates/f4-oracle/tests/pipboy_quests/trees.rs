//! The game's tree of values, for the groups of these tests.

use std::{collections::BTreeMap, ffi::c_void};

use f4_oracle::game::{Game, text};
use f4_ui::pipboy::data::{Entry, Group, Source, Tree, Value};

use super::{Address, call, nothing, read, write, zeros};

/// Where the game has its `PipboyDataManager`.
const MANAGER: usize = 0x1_458d_0af0;

/// The constructors of the other groups, which would want more of the game.
const OTHERS: [usize; 7] =
    [0x1_40c4_05b0, 0x1_40c3_f890, 0x1_40c3_3450, 0x1_40c0_b7d0, 0x1_40c2_3490, 0x1_40c3_ae40, 0x1_40c4_4370];

/// Makes what all groups have in common.
unsafe extern "win64" fn make_group(group: Address, throttle: Address, value: Address) -> Address {
    type Make = unsafe extern "win64" fn(Address, Address, Address) -> Address;
    // SAFETY: the signature of the constructor of `PipboyDataGroup`, and the game gives it what it gives to groups.
    unsafe { std::mem::transmute::<usize, Make>(0x1_40c0_5010)(group, throttle, value) }
}

/// What the game has to do without.
pub fn replacements() -> Vec<(usize, *const c_void)> {
    let mut all = OTHERS.map(|group| (group, make_group as *const c_void)).to_vec();
    // Telling the menu of a group, `UI::BeginMenuStateChange` with its end, and `PipboyStatusData::Update`.
    let silent = [0x1_40c0_56c0, 0x1_4204_3b70, 0x1_4204_3cc0, 0x1_40c4_52b0];
    all.extend(silent.map(|function| (function, nothing as *const c_void)));
    all
}

/// How the game fills and empties a group.
#[derive(Clone, Copy)]
pub struct Filling {
    pub group: Group,
    pub fill: usize,
    pub empty: usize,
}

/// The same group of the game and of ours.
pub struct Both<'a, S> {
    game: &'a Game,
    manager: Address,
    filling: Filling,
    pub tree: Tree,
    source: S,
}

impl<'a, S> Both<'a, S> {
    pub fn new(game: &'a Game, filling: Filling, source: S) -> Self {
        /// The number that the next value gets.
        const NEXT: usize = 0x1_45a6_9d70;
        let manager = zeros(0x1000);
        // SAFETY: the game has a number and a pointer there.
        unsafe {
            *game.global::<u32>(NEXT) = 0;
            *game.global::<Address>(MANAGER) = manager;
        }
        call!(game, 0x1_40c0_5b80, fn(Address) -> Address, manager);
        Self { game, manager, filling, tree: Tree::default(), source }
    }

    /// The object of the group, which hears of events.
    fn group(&self) -> Address {
        const GROUPS: usize = 0xcc0;
        read(self.manager, GROUPS + self.filling.group as usize * 8)
    }

    /// Fills both, as when a game begins.
    pub fn fill<E>(&mut self, engine: &E)
    where
        S: Source<E>,
    {
        assert_eq!(self.source.group(), self.filling.group);
        self.source.clear();
        self.tree.clear(self.tree.group(self.filling.group));
        self.source.fill(&mut self.tree, engine, true);
        call!(self.game, self.filling.empty, fn(Address), self.group());
        call!(self.game, self.filling.fill, fn(Address, bool), self.group(), true);
    }

    /// Lets ours take over what happened.
    pub fn update<E>(&mut self, engine: &E)
    where
        S: Source<E>,
    {
        self.source.update(&mut self.tree, engine);
    }

    /// Tells the game of something that happened. `place` is where the group has what listens.
    pub fn tell<T>(&self, place: usize, function: usize, event: &T) {
        call!(self.game, function, fn(Address, &T, Address) -> u32, self.group() + place, event, 0);
    }

    /// Lets the menus take over all changes.
    pub fn take_changes(&mut self) {
        let _ = self.tree.take_changes();
        call!(self.game, 0x1_40c0_6300, fn(Address), self.manager);
    }

    /// Compares the group: all values, their numbers, and which are marked as changed.
    #[track_caller]
    pub fn compare(&self, when: &str) {
        const VALUE: usize = 0x90;
        let group = self.tree.group(self.filling.group);
        let (ours, theirs) = (described(&self.tree, group), self.describe(read(self.group(), VALUE)));
        if ours != theirs {
            let differs = ours.iter().zip(&theirs).position(|(ours, theirs)| ours != theirs);
            let at = differs.unwrap_or(ours.len().min(theirs.len()));
            let around = |lines: &[String]| lines[at.saturating_sub(16)..lines.len().min(at + 8)].join("\n");
            panic!("the trees differ {when}, from line {at} on\nours\n{}\ntheirs\n{}", around(&ours), around(&theirs));
        }
    }

    /// All that is in a value of the game, a line for each.
    fn describe(&self, value: Address) -> Vec<String> {
        let (number, is_changed): (u32, bool) = (read(value, 8), read(value, 0xc));
        let kind = call!(self.game, read(read(value, 0), 4 * 8), fn(Address) -> u8, value);
        let mut lines = Vec::new();
        match kind {
            7 => {
                lines.push(format!("{number} many {is_changed}"));
                let (items, count): (Address, u32) = (read(value, 0x18), read(value, 0x28));
                lines.extend((0..count as usize).flat_map(|index| self.describe(read(items, index * 8))));
            }
            8 => {
                lines.push(format!("{number} many {is_changed}"));
                for (name, member) in self.members(value) {
                    lines.push(format!("{name}:"));
                    lines.extend(self.describe(member));
                }
            }
            kind => lines.push(format!("{number} {} {is_changed}", self.simple(value, kind))),
        }
        lines
    }

    /// The members of an object by their names, which the game keeps in no order.
    fn members(&self, object: Address) -> BTreeMap<String, Address> {
        let (size, table): (u32, Address) = (read(object, 0x24), read(object, 0x40));
        let entries = (0..if table == 0 { 0 } else { size as usize }).map(|index| table + index * 24);
        let used = entries.filter(|entry| read::<Address>(*entry, 16) != 0);
        used.map(|entry| {
            let chars = call!(self.game, 0x1_41b4_1fe0, fn(Address) -> *const u8, entry);
            // SAFETY: names end with a zero.
            (unsafe { text(chars) }.to_ascii_lowercase(), read(entry, 8))
        })
        .collect()
    }

    fn simple(&self, value: Address, kind: u8) -> String {
        const PLACE: usize = 0x18;
        /// What says the kind of a text that is a name.
        const NAME: usize = 0x1_40c3_a3b0;
        match kind {
            0 => read::<bool>(value, PLACE).to_string(),
            // Whole numbers, whose kind no movie tells apart.
            3 | 4 => read::<i32>(value, PLACE).to_string(),
            5 => format!("{:?}", read::<f32>(value, PLACE)),
            6 => {
                let is_name = read::<usize>(read(value, 0), 4 * 8) == NAME;
                let function = if is_name { 0x1_41b4_1fe0 } else { 0x1_41b4_2900 };
                let chars = call!(self.game, function, fn(Address) -> *const u8, value + PLACE);
                // SAFETY: texts end with a zero.
                format!("{:?}", if chars.is_null() { String::new() } else { unsafe { text(chars) } })
            }
            other => panic!("a value of kind {other}"),
        }
    }
}

/// The same as [`Both::describe`] for our tree.
fn described(tree: &Tree, entry: Entry) -> Vec<String> {
    let (number, is_changed) = (entry.number(), tree.is_changed(entry));
    if let Some(value) = tree.value(entry) {
        let value = match value {
            Value::Bool(value) => value.to_string(),
            Value::Integer(value) => value.to_string(),
            Value::Unsigned(value) => value.cast_signed().to_string(),
            Value::Number(value) => format!("{value:?}"),
            Value::Text(value) => format!("{value:?}"),
        };
        return vec![format!("{number} {value} {is_changed}")];
    }
    let mut lines = vec![format!("{number} many {is_changed}")];
    lines.extend(tree.items(entry).iter().flat_map(|item| described(tree, *item)));
    let members: BTreeMap<String, Entry> =
        tree.members(entry).iter().map(|(name, member)| (name.to_ascii_lowercase(), *member)).collect();
    for (name, member) in members {
        lines.push(format!("{name}:"));
        lines.extend(described(tree, member));
    }
    lines
}

/// Lets the game find a number in the place of a global variable of it.
pub fn set_global<T>(game: &Game, address: usize, value: T) {
    write(game.global::<T>(address) as usize, 0, value);
}
