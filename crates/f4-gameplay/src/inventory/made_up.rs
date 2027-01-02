//! Made-up forms for the tests of inventories.

use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    draw::{Conditions, Taken},
    instance::Assembly,
    item::Ownership,
    load_order::{Plugin, Slot},
};

use super::moving::{Holder, HolderKind, Supply};

/// Junk without anything special.
pub const JUNK: FormId = FormId(0x801);
/// Junk that a quest needs, as [`QUEST`] says.
pub const LOOT: FormId = FormId(0x802);
/// A leveled list.
pub const LIST: FormId = FormId(0x803);
/// Something to drink.
pub const POTION: FormId = FormId(0x804);
/// Armor that weighs 2 and has 50 points of health.
pub const ARMOR: FormId = FormId(0x805);
/// A quest whose name 1 stands for something that it needs, and 2 for something that it does not.
pub const QUEST: FormId = FormId(0x806);
/// A faction.
pub const FACTION: FormId = FormId(0x807);

/// A field of a record.
pub fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

/// A plugin with these forms.
pub fn forms() -> Forms {
    let alias = |number: u32, flags: u32| {
        [field(b"ALST", &number.to_le_bytes()), field(b"FNAM", &flags.to_le_bytes()), field(b"ALED", &[])].concat()
    };
    let armor = [&10_u32.to_le_bytes(), &2.0_f32.to_le_bytes(), &50_u32.to_le_bytes()].map(|bytes| bytes.to_vec());
    let weight = [&5_i32.to_le_bytes()[..], &1.5_f32.to_le_bytes()].concat();
    let records = [
        (b"MISC", JUNK, field(b"DATA", &weight)),
        (b"MISC", LOOT, field(b"DATA", &weight)),
        (b"LVLI", LIST, Vec::new()),
        (b"ALCH", POTION, Vec::new()),
        (b"ARMO", ARMOR, field(b"DATA", &armor.concat())),
        (b"QUST", QUEST, [alias(1, 1 << 2), alias(2, 0)].concat()),
        (b"FACT", FACTION, Vec::new()),
    ];
    let forms = load(&records);
    assert_eq!(forms.type_of(ARMOR), Some(Tag(*b"ARMO")));
    forms
}

/// A plugin with these records.
pub fn load(records: &[(&[u8; 4], FormId, Vec<u8>)]) -> Forms {
    let record = |tag: &[u8; 4], id: u32, data: &[u8]| {
        let head = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
        [tag, head.as_flattened(), data].concat()
    };
    let records = records.iter().flat_map(|(tag, id, data)| record(tag, id.0, data));
    let data: Vec<u8> = record(b"TES4", 0, &[]).into_iter().chain(records).collect();
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &data, None).unwrap();
    forms
}

/// A container.
pub const CHEST: Holder =
    Holder { id: FormId(0x900), base: FormId(0x901), kind: HolderKind::Container, owner: None, level: 5 };

/// Gives the same from each leveled list, and no parts.
pub struct Always {
    /// What comes, how many, and how whole.
    pub drawn: Vec<(FormId, i32, f32)>,
}

impl Supply for Always {
    fn assemble(&mut self, _: FormId, _: Option<&Conditions>) -> Option<Assembly> {
        None
    }

    fn draw(&mut self, _: FormId, _: u16, _: u16) -> Vec<Taken<'_>> {
        let taken = self.drawn.iter().map(|&(form, count, health)| Taken {
            form,
            title: None,
            count,
            ownership: Ownership { owner: None, condition: 0, health },
            conditions: Conditions::default(),
        });
        taken.collect()
    }
}

/// A name in [`QUEST`].
pub fn alias(alias: u32) -> super::stack::QuestAlias {
    super::stack::QuestAlias { quest: Link::new(QUEST), alias }
}
