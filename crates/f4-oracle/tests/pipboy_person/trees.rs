//! The game's tree of values, as far as it is about the player.

use std::{collections::BTreeMap, ffi::c_void};

use f4_core::name::Name;
use f4_oracle::game::{Game, text};
use f4_ui::pipboy::data::{Entry, Group, Tree, Value};

use super::{Address, call, read, zeros};

/// Where the game has its `PipboyDataManager`.
const MANAGER: usize = 0x1_458d_0af0;

/// The constructors of the groups that are not about the player, which would want more of the game.
const OTHERS: [usize; 6] = [0x1_40c0_b7d0, 0x1_40c3_50a0, 0x1_40c4_7d90, 0x1_40c1_db40, 0x1_40c2_3490, 0x1_40c4_b8a0];

/// Makes what all groups have in common.
unsafe extern "win64" fn make_group(group: Address, throttle: Address, value: Address) -> Address {
    type Make = unsafe extern "win64" fn(Address, Address, Address) -> Address;
    // SAFETY: the signature of the constructor of `PipboyDataGroup`, and the game gives it what it gives to groups.
    unsafe { std::mem::transmute::<usize, Make>(0x1_40c0_5010)(group, throttle, value) }
}

extern "win64" fn nothing() -> usize {
    0
}

/// What the game has to do without.
pub fn replacements() -> Vec<(usize, *const c_void)> {
    let mut all = OTHERS.map(|group| (group, make_group as *const c_void)).to_vec();
    all.extend(
        // Telling the menu of a group, and `UI::BeginMenuStateChange` with its end.
        [0x1_40c0_56c0, 0x1_4204_3b70, 0x1_4204_3cc0].map(|function| (function, nothing as *const c_void)),
    );
    all
}

/// The functions of a group that fill and empty it.
struct Filling {
    group: Group,
    fill: usize,
    empty: usize,
}

const FILLING: [Filling; 4] = [
    Filling { group: Group::Stats, fill: 0x1_40c4_0690, empty: 0x1_40c4_0a40 },
    Filling { group: Group::Special, fill: 0x1_40c3_f8e0, empty: 0x1_40c3_fc20 },
    Filling { group: Group::Perks, fill: 0x1_40c3_34d0, empty: 0x1_40c3_3620 },
    Filling { group: Group::PlayerInfo, fill: 0x1_40c3_af30, empty: 0x1_40c3_bb40 },
];

/// The game's tree.
pub struct Theirs<'a> {
    game: &'a Game,
    manager: Address,
}

impl<'a> Theirs<'a> {
    pub fn new(game: &'a Game) -> Self {
        let manager = zeros(0x1000);
        call!(game, 0x1_40c0_5b80, fn(Address) -> Address, manager);
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<Address>(MANAGER) = manager };
        // The attributes, which the game looks up when its forms are there.
        call!(game, 0x1_40c4_0040, fn());
        Self { game, manager }
    }

    /// The object of a group, which hears of events.
    pub fn group(&self, group: Group) -> Address {
        const GROUPS: usize = 0xcc0;
        read(self.manager, GROUPS + group as usize * 8)
    }

    /// The list or object of a group.
    fn content(&self, group: Group) -> Address {
        const VALUE: usize = 0x90;
        read(self.group(group), VALUE)
    }

    /// Empties the groups, and fills them again. From then on, entries get the numbers that `ours` gives next.
    pub fn fill(&self, groups: &[Group]) {
        let wanted = || FILLING.iter().filter(|filling| groups.contains(&filling.group));
        for Filling { group, empty, .. } in wanted().rev() {
            call!(self.game, *empty, fn(Address), self.group(*group));
        }
        for Filling { group, fill, .. } in wanted() {
            call!(self.game, *fill, fn(Address, bool), self.group(*group), false);
        }
    }

    /// Tells the game of something that happened. `place` is where the group has what listens.
    pub fn tell<T>(&self, group: Group, place: usize, function: usize, event: &T) {
        call!(self.game, function, fn(Address, &T, Address) -> u32, self.group(group) + place, event, 0);
    }

    /// Lets the menu take over all changes.
    pub fn take_changes(&self) {
        call!(self.game, 0x1_40c0_6300, fn(Address), self.manager);
    }

    /// Compares a group, with which entries are marked as changed.
    pub fn compare(&self, tree: &Tree, group: Group, when: &str) {
        let (ours, theirs) = (described(tree, tree.group(group)), self.describe(self.content(group)));
        if ours != theirs {
            let differs = ours.iter().zip(&theirs).position(|(ours, theirs)| ours != theirs);
            let at = differs.unwrap_or(ours.len().min(theirs.len()));
            let around = |lines: &[String]| lines[at.saturating_sub(12)..lines.len().min(at + 6)].join("\n");
            panic!("{group:?} {when}, from line {at} on\nours\n{}\ntheirs\n{}", around(&ours), around(&theirs));
        }
    }

    /// What protects each place of the figure, as text.
    pub fn places(&self) -> String {
        let places = self.members(self.content(Group::PlayerInfo)).remove("slotresists");
        self.describe(places.expect("the list of places")).join("\n")
    }

    fn kind(&self, value: Address) -> u8 {
        let function: usize = read(read(value, 0), 4 * 8);
        call!(self.game, function, fn(Address) -> u8, value)
    }

    /// All that is in a value of the game, a line for each.
    fn describe(&self, value: Address) -> Vec<String> {
        const IS_CHANGED: usize = 0xc;
        let is_changed: bool = read(value, IS_CHANGED);
        let mut lines = Vec::new();
        match self.kind(value) {
            7 => {
                lines.push(format!("many {is_changed}"));
                let (items, count): (Address, u32) = (read(value, 0x18), read(value, 0x28));
                for index in 0..count as usize {
                    lines.extend(self.describe(read(items, index * 8)));
                }
            }
            8 => {
                lines.push(format!("many {is_changed}"));
                for (name, member) in self.members(value) {
                    let member = self.describe(member);
                    lines.extend(std::iter::once(format!("{name}:")).chain(member));
                }
            }
            kind => lines.push(format!("{} {is_changed}", self.simple(value, kind))),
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
        /// What says the kind of a text that the game does not share.
        const OWN_TEXT: usize = 0x1_40c2_e810;
        match kind {
            0 => read::<bool>(value, PLACE).to_string(),
            // Signed and not signed bytes, and whole numbers, whose kind no movie tells apart.
            1 => i32::from(read::<i8>(value, PLACE)).to_string(),
            3 | 4 => read::<i32>(value, PLACE).to_string(),
            5 => format!("{:?}", read::<f32>(value, PLACE)),
            6 => {
                let function: usize = read(read(value, 0), 4 * 8);
                let chars = if function == OWN_TEXT {
                    read(value, PLACE)
                } else {
                    call!(self.game, 0x1_41b4_2900, fn(Address) -> Address, value + PLACE)
                };
                // SAFETY: texts end with a zero.
                let chars = if chars == 0 { String::new() } else { unsafe { text(chars as *const u8) } };
                format!("{chars:?}")
            }
            other => panic!("a value of kind {other}"),
        }
    }
}

/// The same as [`Theirs::describe`] for our tree.
pub fn described(tree: &Tree, entry: Entry) -> Vec<String> {
    let is_changed = tree.is_changed(entry);
    if let Some(value) = tree.value(entry) {
        let value = match value {
            Value::Bool(value) => value.to_string(),
            Value::Integer(value) => value.to_string(),
            Value::Unsigned(value) => value.cast_signed().to_string(),
            Value::Number(value) => format!("{value:?}"),
            Value::Text(value) => format!("{value:?}"),
        };
        return vec![format!("{value} {is_changed}")];
    }
    // An empty list looks like an empty object here.
    let mut lines = vec![format!("many {is_changed}")];
    lines.extend(tree.items(entry).iter().flat_map(|item| described(tree, *item)));
    let members: BTreeMap<String, Entry> =
        tree.members(entry).iter().map(|(name, member)| (small(*name), *member)).collect();
    for (name, member) in members {
        lines.push(format!("{name}:"));
        lines.extend(described(tree, member));
    }
    lines
}

fn small(name: Name) -> String {
    name.to_ascii_lowercase()
}
