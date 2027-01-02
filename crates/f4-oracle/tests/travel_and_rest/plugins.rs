//! What the owner's plugins say about worlds, regions and markers, without all the rest of them.

use std::{collections::HashMap, fs, sync::OnceLock};

use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    load_order::{Found, LoadOrder, Plugin},
    region::Region,
    world::World,
};
use f4_oracle::data;

/// Something in the cell of a world that is always there.
#[derive(Clone, Copy, Debug)]
pub struct Thing {
    pub id: FormId,
    pub base: FormId,
    /// Its flags as a marker of the map, if it says that it is one.
    pub marker: Option<u8>,
}

/// The owner's worlds and regions.
pub struct Owned {
    pub forms: Forms,
    /// What is always there in each world, in the order of the plugins.
    pub things: HashMap<Link<World>, Vec<Thing>>,
    /// The bytes and the version of the last record of each region.
    pub regions: HashMap<FormId, (Vec<u8>, u16)>,
}

/// The worlds, read once.
pub fn owned() -> &'static Owned {
    static OWNED: OnceLock<Owned> = OnceLock::new();
    OWNED.get_or_init(read)
}

/// A record as it is in a file, so that the port reads it.
fn write(record: &Record<'_>) -> Vec<u8> {
    const IS_PACKED: u32 = 0x4_0000;
    let data = record.data().unwrap();
    let head = [data.len() as u32, record.flags & !IS_PACKED, record.id, 0, record.version.into()];
    [&record.tag.0[..], head.map(u32::to_le_bytes).as_flattened(), &data].concat()
}

/// All records of a type, as the group at the top of a file has them.
fn group(tag: Tag, records: &[u8]) -> Vec<u8> {
    const HEAD: usize = 24;
    let numbers = [(HEAD + records.len()) as u32, u32::from_le_bytes(tag.0), 0, 0, 0];
    [&b"GRUP"[..], numbers.map(u32::to_le_bytes).as_flattened(), records].concat()
}

fn read() -> Owned {
    let mut contents = HashMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut owned = Owned { forms: Forms::default(), things: HashMap::new(), regions: HashMap::new() };
    for plugin in order.plugins() {
        let (mut regions, mut worlds) = (Vec::new(), Vec::new());
        for item in plugin::read(&contents[&plugin.name]).unwrap().1 {
            let Item::Group(group) = item.unwrap() else { continue };
            match group.kind {
                GroupKind::Type(Region::TAG) => {
                    for item in group.items {
                        let Item::Record(record) = item.unwrap() else { continue };
                        regions.extend(write(&record));
                        let data = record.data().unwrap().into_owned();
                        owned.regions.insert(plugin.form_id(record.id), (data, record.version));
                    }
                }
                GroupKind::Type(World::TAG) => owned.read_worlds(group.items, plugin, &mut worlds),
                _ => {}
            }
        }
        let head = Record::new(Tag(*b"TES4"), 0, 131, &[]);
        let data = [write(&head), group(Region::TAG, &regions), group(World::TAG, &worlds)].concat();
        owned.forms.load(plugin, &data, None).unwrap();
    }
    owned
}

impl Owned {
    fn read_worlds(&mut self, items: Items<'_>, plugin: &Plugin, worlds: &mut Vec<u8>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => worlds.extend(write(&record)),
                Item::Group(group) => {
                    let GroupKind::World(world) = group.kind else { continue };
                    let world = Link::new(plugin.form_id(world));
                    for item in group.items {
                        // Only the cell for what is always there stands outside of blocks.
                        if let Item::Group(group) = item.unwrap()
                            && !matches!(group.kind, GroupKind::ExteriorBlock { .. })
                        {
                            self.read_things(group.items, plugin, world);
                        }
                    }
                }
            }
        }
    }

    fn read_things(&mut self, items: Items<'_>, plugin: &Plugin, world: Link<World>) {
        for item in items {
            match item.unwrap() {
                Item::Group(group) => self.read_things(group.items, plugin, world),
                Item::Record(record) if record.tag == Tag(*b"REFR") => {
                    let (id, data) = (plugin.form_id(record.id), record.data().unwrap());
                    let mut thing = Thing { id, base: FormId(0), marker: None };
                    for field in Fields::new(&data) {
                        let field = field.unwrap();
                        match &field.tag.0 {
                            b"NAME" => {
                                thing.base = plugin.form_id(u32::from_le_bytes(field.data.try_into().unwrap()));
                            }
                            b"XMRK" => thing.marker = Some(0),
                            b"FNAM" => thing.marker = thing.marker.map(|_| field.data[0]),
                            _ => {}
                        }
                    }
                    let things = self.things.entry(world).or_default();
                    match things.iter_mut().find(|known| known.id == id) {
                        Some(known) => *known = thing,
                        None => things.push(thing),
                    }
                }
                Item::Record(_) => {}
            }
        }
    }
}
