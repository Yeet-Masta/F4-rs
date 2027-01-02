//! The idles of the game's plugins.

use std::{collections::HashSet, fs, sync::LazyLock, time::SystemTime};

use f4_animation::idles::{Idle, IdleFlags, IdleTrees, Parent};
use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Tag};
use f4_forms::{
    Form, FormId, FormType, Link,
    activator::{Furniture, Terminal},
    idle,
    load_order::{Found, LoadOrder, Plugin},
    record::Origin,
};
use f4_oracle::data;

/// The plugins of the game, so that others that somebody has do not matter.
const PLUGINS: [&str; 7] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
];

const ACTION: Tag = Tag(*b"AACT");

/// A record of an idle, in the order in which plugins have them.
pub struct Loaded {
    pub id: FormId,
    pub is_deleted: bool,
    pub version: u16,
    /// The fields for the game, whose links have the numbers that forms have in the game.
    pub data: Vec<u8>,
    /// What we read.
    pub record: idle::Idle,
}

/// Furniture, or a terminal at which one sits: its record for the game, and what we read.
pub struct Seat {
    pub tag: Tag,
    pub version: u16,
    pub data: Vec<u8>,
    pub record: Furniture,
}

pub struct Plugins {
    pub idles: Vec<Loaded>,
    pub actions: Vec<FormId>,
    /// All furniture that has places.
    pub seats: Vec<Seat>,
}

impl Plugins {
    /// The idle of a record in the words of the trees.
    pub fn idle(&self, loaded: &Loaded) -> Idle<FormId, FormId> {
        let record = &loaded.record;
        Idle {
            graph: record.behavior.as_deref().map(Name::new),
            event: record.event.as_deref().map(Name::new),
            animation: record.animation.clone(),
            parent: record.parent.map(|parent| match self.actions.binary_search(&parent.id) {
                Ok(_) => Parent::Action(parent.id),
                Err(_) => Parent::Idle(parent.id),
            }),
            previous: record.previous.map(|previous| previous.id),
            flags: IdleFlags::from_bits_retain(record.flags),
            is_deleted: loaded.is_deleted,
        }
    }

    pub fn trees(&self) -> IdleTrees<FormId, FormId> {
        IdleTrees::new(self.idles.iter().map(|loaded| (loaded.id, self.idle(loaded))))
    }

    /// All graphs that have trees.
    pub fn graphs(&self) -> Vec<Name> {
        let mut seen = HashSet::new();
        self.idles
            .iter()
            .filter_map(|loaded| Some(Name::new(loaded.record.behavior.as_deref()?)))
            .filter(|graph| seen.insert(*graph))
            .collect()
    }
}

/// The fields of an idle or of furniture, with the numbers that what they name has in the game.
fn with_ids(data: &[u8], plugin: &Plugin) -> Vec<u8> {
    let mut whole = Vec::new();
    for field in Fields::new(data).map(Result::unwrap) {
        // Scripts need their machine, and a mesh for walking is a form with a number of its own.
        if [*b"VMAD", *b"NVNM"].contains(&field.tag.0) {
            continue;
        }
        whole.extend(field.tag.0);
        whole.extend(u16::try_from(field.data.len()).unwrap().to_le_bytes());
        let (numbers, rest) = field.data.as_chunks::<4>();
        // Markers have a position, a heading, a label and a number each.
        if field.tag.0 == *b"SNAM" && rest.is_empty() && numbers.len() % 6 == 0 {
            for (index, number) in numbers.iter().enumerate() {
                let id = u32::from_le_bytes(*number);
                let id = if index % 6 == 4 && id != 0 { plugin.form_id(id).0 } else { id };
                whole.extend(id.to_le_bytes());
            }
        } else if field.tag.0 == *b"ANAM" && field.data.len() == 8 {
            for id in field.data.as_chunks().0 {
                let id = u32::from_le_bytes(*id);
                whole.extend(if id == 0 { 0 } else { plugin.form_id(id).0 }.to_le_bytes());
            }
        } else {
            whole.extend(field.data);
        }
    }
    whole
}

pub fn plugins() -> &'static Plugins {
    static ALL: LazyLock<Plugins> = LazyLock::new(|| {
        let contents = PLUGINS.map(|name| (name, fs::read(data::folder().join(name)).unwrap()));
        let found = contents.iter().map(|(name, data)| {
            let header: Header = plugin::read(data).unwrap().0;
            Found { name: (*name).into(), written: SystemTime::UNIX_EPOCH, header }
        });
        let chosen: String = PLUGINS.iter().map(|name| format!("*{name}\n")).collect();
        let order = LoadOrder::new(found.collect(), &[], &chosen).unwrap();
        let mut all = Plugins { idles: Vec::new(), actions: Vec::new(), seats: Vec::new() };
        for plugin in order.plugins() {
            let (_, data) = contents.iter().find(|(name, _)| *name == plugin.name).unwrap();
            for item in plugin::read(data).unwrap().1 {
                let Item::Group(group) = item.unwrap() else { continue };
                let GroupKind::Type(tag) = group.kind else { continue };
                if ![ACTION, idle::Idle::TAG, Furniture::TAG, Terminal::TAG].contains(&tag) {
                    continue;
                }
                for item in group.items {
                    let Item::Record(record) = item.unwrap() else { continue };
                    let id = plugin.form_id(record.id);
                    if tag == ACTION {
                        all.actions.push(id);
                        continue;
                    }
                    let origin = Origin { plugin, texts: None };
                    if tag != idle::Idle::TAG {
                        let form = if tag == Terminal::TAG {
                            Form::<Terminal>::read(&record, origin, None).unwrap().0.data.furniture
                        } else {
                            Form::<Furniture>::read(&record, origin, None).unwrap().0.data
                        };
                        let (data, version) = (with_ids(&record.data().unwrap(), plugin), record.version);
                        if !form.markers.is_empty() {
                            all.seats.push(Seat { tag, version, data, record: form });
                        }
                        continue;
                    }
                    let (form, _) = Form::read(&record, origin, None).unwrap();
                    let data = with_ids(&record.data().unwrap(), plugin);
                    let (is_deleted, version) = (form.is_deleted(), record.version);
                    all.idles.push(Loaded { id, is_deleted, version, data, record: form.data });
                }
            }
        }
        all.actions.sort_unstable();
        all.actions.dedup();
        let made_up = made_up(&all.actions);
        all.idles.extend(made_up);
        all
    });
    &ALL
}

/// Idles of a plugin that nobody has, for what the game's own do not do: idles with steps, such that end a search, that
/// are in no tree, that are deleted or come twice, and that follow others in any order.
fn made_up(actions: &[FormId]) -> Vec<Loaded> {
    const COUNT: u32 = 1_500;
    const ROOTS: u32 = 60;
    const GRAPHS: [&str; 4] = ["MadeUp1.hkx", "MadeUp2.hkx", "madeup3.hkx", r"Made\Up4.hkx"];
    let mut random = Random::new(17);
    let id = |index: u32| FormId(0x0f00_0800 + index);
    let mut parents = vec![None; COUNT as usize];
    // Most come once, in any order, and some again later.
    let mut order: Vec<u32> = (0..COUNT).collect();
    for index in (1..order.len()).rev() {
        order.swap(index, random.below(index as u32 + 1) as usize);
    }
    order.extend((0..COUNT / 8).map(|_| random.below(COUNT)));
    let mut idles = Vec::new();
    for index in order {
        // Nothing is below itself, as each one is below one with a lower number.
        let parent = if index < ROOTS || random.below(40) == 0 {
            Some(actions[random.below(6) as usize])
        } else if random.below(60) == 0 {
            (random.below(2) == 0).then_some(FormId(0x0f0a_0000))
        } else {
            Some(id(random.below(index.min(400))))
        };
        parents[index as usize] = parent;
        let siblings: Vec<u32> = (0..index).filter(|&other| parents[other as usize] == parent).collect();
        let previous = match random.below(8) {
            0 => None,
            1 => Some(id(random.below(COUNT))).filter(|&other| other < id(index)),
            _ if siblings.is_empty() => None,
            _ => Some(id(siblings[random.below(siblings.len() as u32) as usize])),
        };
        let flag = |random: &mut Random, one_of, flag| if random.below(one_of) == 0 { flag } else { 0 };
        let flags =
            flag(&mut random, 40, 1) | flag(&mut random, 8, 2) | flag(&mut random, 9, 4) | flag(&mut random, 9, 8);
        let record = idle::Idle {
            behavior: Some(GRAPHS[random.below(4) as usize].to_owned()),
            event: (random.below(3) > 0).then(|| format!("Event{index}")),
            parent: parent.map(Link::new),
            previous: previous.map(Link::new),
            flags,
            animation: match random.below(6) {
                0 => Some(format!(r"$(Subgraph)\Sit{index}.hkx")),
                1 => Some(format!(r"Actors\Sit{index}.hkx")),
                2 => Some(format!(r"$(Flavor)\Sit{index}.hkx")),
                _ => None,
            },
            ..idle::Idle::default()
        };
        let mut data = Vec::new();
        let mut add = |tag: &[u8; 4], contents: &[u8]| {
            data.extend(tag);
            data.extend(u16::try_from(contents.len()).unwrap().to_le_bytes());
            data.extend(contents);
        };
        for (tag, text) in [(b"DNAM", &record.behavior), (b"ENAM", &record.event), (b"GNAM", &record.animation)] {
            if let Some(text) = text {
                add(tag, format!("{text}\0").as_bytes());
            }
        }
        add(b"ANAM", &[parent, previous].map(|id| id.unwrap_or_default().0.to_le_bytes()).concat());
        add(b"DATA", &[0, 0, flags, 0, 0, 0]);
        idles.push(Loaded { id: id(index), is_deleted: random.below(25) == 0, version: 131, data, record });
    }
    idles
}
