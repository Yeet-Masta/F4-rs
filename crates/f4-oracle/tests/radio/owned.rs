//! The stations and programs in the plugins of the owner.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    FormId, Forms,
    load_order::{Found, LoadOrder, Plugin},
};
use f4_gameplay::radio::Station;
use f4_oracle::data;
use glam::Vec3;

/// A transmitter that the editor put somewhere.
#[derive(Clone, Copy, Debug)]
pub struct Sender {
    pub station: Station,
    pub position: Vec3,
    pub cell: FormId,
    /// Nothing for a room.
    pub world: Option<FormId>,
}

/// A scene as the game reads it.
pub struct SceneRecord {
    pub id: FormId,
    pub version: u16,
    pub data: Vec<u8>,
}

/// What the plugins say about the radio.
#[derive(Default)]
pub struct Owned {
    pub senders: Vec<Sender>,
    pub scenes: HashMap<FormId, SceneRecord>,
    pub forms: Forms,
}

/// A record or a field: its tag, the numbers behind it, and what is in it.
fn packed(tag: Tag, numbers: &[u8], data: &[u8]) -> Vec<u8> {
    [&tag.0[..], numbers, data].concat()
}

/// What is kept of a plugin, and where the walk through it is.
struct Walk<'a> {
    owned: &'a mut Owned,
    senders: BTreeMap<FormId, Sender>,
    plugin: &'a Plugin,
    /// Records to be read by `f4_forms`, in the format of a plugin without groups.
    kept: Vec<u8>,
}

impl Walk<'_> {
    fn keep(&mut self, record: &Record<'_>, data: &[u8]) {
        let flags = record.flags & !Record::COMPRESSED;
        let numbers = [data.len() as u32, flags, record.id, 0, record.version.into()];
        let numbers: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
        self.kept.extend(packed(record.tag, &numbers, data));
    }

    fn walk(&mut self, items: Items<'_>, world: Option<FormId>, cell: Option<FormId>) {
        const WANTED: [&[u8; 4]; 4] = [b"QUST", b"CELL", b"WRLD", b"SCEN"];
        for item in items {
            match item.unwrap() {
                Item::Group(group) => {
                    let id = |id| Some(self.plugin.form_id(id));
                    match group.kind {
                        GroupKind::Type(tag) if !WANTED.contains(&&tag.0) => {}
                        GroupKind::Topic(_) => {}
                        GroupKind::World(number) => self.walk(group.items, id(number), None),
                        GroupKind::CellPersistent(number) | GroupKind::CellTemporary(number) => {
                            self.walk(group.items, world, id(number));
                        }
                        _ => self.walk(group.items, world, cell),
                    }
                }
                Item::Record(record) if record.tag == Tag(*b"SCEN") => self.add_scene(&record),
                Item::Record(record) if record.tag == Tag(*b"REFR") => {
                    let data = record.data().unwrap();
                    let numbers = |tag: &[u8; 4]| {
                        let field = Fields::new(&data).map(Result::unwrap).find(|field| field.tag.0 == *tag)?;
                        let numbers = field.data.as_chunks().0.iter().map(|&bytes| f32::from_le_bytes(bytes));
                        Some(numbers.collect::<Vec<_>>())
                    };
                    if let (Some(radio), Some(place)) = (numbers(b"XRDO"), numbers(b"DATA")) {
                        let station = Station {
                            frequency: radio[0],
                            weak_from: radio[1],
                            weak_to: radio[2],
                            is_everywhere: radio[3].to_bits() as u8 != 0,
                            is_repeater: false,
                        };
                        let position = Vec3::from_slice(&place);
                        let sender = Sender { station, position, cell: cell.unwrap(), world };
                        self.senders.insert(self.plugin.form_id(record.id), sender);
                    }
                }
                Item::Record(_) => {}
            }
        }
    }

    fn add_scene(&mut self, record: &Record<'_>) {
        let data = record.data().unwrap();
        self.keep(record, &data);
        // Scripts need a machine to run them.
        let fields = Fields::new(&data).map(Result::unwrap).filter(|field| field.tag != Tag(*b"VMAD"));
        let data = fields.flat_map(|field| {
            assert!(field.data.len() <= usize::from(u16::MAX));
            packed(field.tag, &(field.data.len() as u16).to_le_bytes(), field.data)
        });
        let id = self.plugin.form_id(record.id);
        self.owned.scenes.insert(id, SceneRecord { id, version: record.version, data: data.collect() });
    }
}

/// Reads all plugins of the owner.
pub fn owned() -> Owned {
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
    let mut owned = Owned::default();
    let mut senders = BTreeMap::new();
    for plugin in order.plugins() {
        let kept = packed(Tag(*b"TES4"), &[0; 20], &[]);
        let mut walk = Walk { owned: &mut owned, senders: BTreeMap::new(), plugin, kept };
        walk.walk(plugin::read(&contents[&plugin.name]).unwrap().1, None, None);
        let Walk { senders: added, kept, .. } = walk;
        senders.extend(added);
        owned.forms.load(plugin, &kept, None).unwrap();
    }
    owned.senders = senders.into_values().collect();
    owned
}
