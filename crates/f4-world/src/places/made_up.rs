//! Small plugins for tests.

use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Plugin, Slot},
};

/// The flag of a record that only changes a part of a form.
pub const IS_PART: u32 = 0x4000;

pub fn link<T>(id: u32) -> Link<T> {
    Link::new(FormId(id))
}

pub fn field(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    bytes_field(tag, &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
}

pub fn bytes_field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

fn head(tag: &[u8; 4], size: usize, numbers: [u32; 4]) -> Vec<u8> {
    let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
    tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect()
}

/// A record in a group of its own.
pub fn record(tag: &[u8; 4], id: u32, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    let size = data.len() + 48;
    [head(b"GRUP", size, [u32::from_le_bytes(*tag), 0, 0, 0]), head(tag, data.len(), [flags, id, 0, 131]), data]
        .concat()
}

/// A square of land or the cell for what is always there, in the group of its world.
pub fn cell_of_world(world: u32, id: u32, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    const OF_WORLD: u32 = 1;
    let cell = record(b"CELL", id, flags, fields);
    let children = [head(b"GRUP", cell.len(), [world, OF_WORLD, 0, 0]), cell[24..].to_vec()].concat();
    [head(b"GRUP", children.len() + 24, [u32::from_le_bytes(*b"WRLD"), 0, 0, 0]), children].concat()
}

/// A plugin with these groups, which builds on those before it.
pub fn plugin(place: u8, groups: &[Vec<u8>]) -> (Plugin, Vec<u8>) {
    let plugin = Plugin {
        name: format!("made up {place}.esm"),
        header: Header::default(),
        slot: Slot::Normal(place),
        masters: (0..place).map(Slot::Normal).collect(),
    };
    (plugin, [head(b"TES4", 0, [1, 0, 0, 131]), groups.concat()].concat())
}

/// The forms of a single plugin with these groups.
pub fn forms(groups: &[Vec<u8>]) -> Forms {
    let (plugin, data) = plugin(0, groups);
    let mut forms = Forms::default();
    forms.load(&plugin, &data, None).unwrap();
    forms
}
