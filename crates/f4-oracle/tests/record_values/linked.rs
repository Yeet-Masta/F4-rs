//! What forms are after all plugins are read: the game's own `InitItem` after its own `Load`, and then the comparison
//! that the records themselves have.

use std::{
    any::type_name,
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::c_void,
    fs,
    path::PathBuf,
    sync::{LazyLock, Mutex, PoisonError},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Items, Record, Tag};
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    activator::Terminal,
    answer::Answer,
    dialogue::Topic,
    equipment::Armor,
    head::HeadPart,
    item::{Holotape, Key, MiscItem},
    keyword::{Action, Keyword, LocationRefType},
    leveled::{LeveledItem, LeveledSpell},
    list::FormList,
    load_order::{ADD_ONS, Found, LoadOrder, MAIN, Plugin, Slot},
    magic::{Enchantment, MagicEffect, Spell},
    music::MusicTrack,
    package::Package,
    part::Part,
    perk::Perk,
    person::Person,
    projectile::Projectile,
    quest::Quest,
    race::Race,
    scene::Scene,
    sound::{PlacedSound, Sound},
    store::Stored,
    weather::Weather,
    world::World,
    world_location::WorldLocation,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

use crate::{dialogue::LAST_TOPIC, field, map_entries, number_field, takes_all};

/// A record as its plugin has it, without scripts, which need a machine.
struct Raw {
    flags: u32,
    version: u16,
    data: Vec<u8>,
}

/// The forms of the owner and some made-up ones.
struct Linked {
    plugins: Vec<Plugin>,
    /// The last whole record of each form, with the place of its plugin.
    records: BTreeMap<FormId, (usize, Tag, Raw)>,
    /// All records of locations in the order of the plugins, and whether each only changes a part.
    locations: Vec<(FormId, usize, bool, Raw)>,
    /// Forms of which a record changes only a part, or which one deletes. Other tests are about these.
    odd: HashSet<FormId>,
    /// The forms after [`Forms::finish`].
    forms: Forms,
}

/// The number of a form that does not exist.
const MISSING: u32 = 0xff_fff0;

/// What the game takes for water without an image space.
const USUAL_IMAGE_SPACE: FormId = FormId(0x167);

/// Forms up to this one have the same number in all plugins.
const BUILT_IN: u32 = 0x7ff;

static LINKED: LazyLock<Linked> = LazyLock::new(Linked::new);

thread_local! {
    /// The plugin of the record that the game reads or links.
    static PLUGIN: Cell<Option<&'static Plugin>> = const { Cell::new(None) };
    /// Whether links are compared as they are when all plugins are read.
    static IS_LINKED: Cell<bool> = const { Cell::new(false) };
    /// The forms that the game finds in this thread.
    static GAME_FORMS: RefCell<GameForms> = RefCell::default();
    /// The memory that the game has asked for and not given back.
    static BLOCKS: RefCell<HashSet<usize>> = RefCell::default();
}

/// Forms in the game.
#[derive(Default)]
struct GameForms {
    addresses: HashMap<u32, usize>,
    ids: HashMap<usize, u32>,
    /// The keywords of each kind, whose places the game keeps instead of pointers.
    labels: BTreeMap<i32, Vec<usize>>,
}

/// Whether links are compared as they are when all plugins are read.
pub fn is_linked() -> bool {
    IS_LINKED.get()
}

/// The form that a link leads to when all plugins are read, or 0 if there is none of its type.
pub fn target<T>(link: Link<T>) -> u32 {
    macro_rules! tags {
        ($($module:ident::$form:ident)*) => {
            [$((type_name::<f4_forms::$module::$form>(), f4_forms::$module::$form::TAG)),*]
        };
    }
    static TAGS: LazyLock<HashMap<&str, Tag>> = LazyLock::new(|| {
        let tags = tags! {
            acoustics::AcousticSpace acoustics::EffectChain acoustics::Reverb activator::Furniture
            actor_value::ActorValue answer::Answer body::BodyParts camera::CameraPath camera::CameraShot
            camera::Zoom cell::Cell class::Class color::ColorForm combat::CombatStyle combat::DamageType
            combat::EquipSlot component::Component dialogue::DialogueBranch dialogue::Topic effect::ArtObject
            effect::Debris effect::Precipitation effect::ReferenceEffect equipment::Ammo equipment::Armor
            equipment::ArmorModel equipment::Weapon explosion::Explosion explosion::Hazard faction::Faction
            footstep::Footstep footstep::FootstepSet furnishing::Static global::Global head::HeadPart idle::Idle
            image::ImageModifier image::ImageSpace impact::Impact impact::ImpactSet item::Key item::MiscItem
            keyword::AttractionRule keyword::Keyword keyword::LocationRefType landscape::Grass
            landscape::GroundTexture leveled::LeveledCharacter leveled::LeveledItem leveled::LeveledSpell
            light::GodRays light::LensFlare light::LightingTemplate list::FormList list::Outfit
            magic::Enchantment magic::MagicEffect magic::Spell material::CoverMaterial material::MaterialSwap
            material::TextureSet message::Message movement::MovementType music::MusicTrack music::MusicType
            package::Package part::NamingRules part::Part perk::Perk person::Person physics::CollisionLayer
            physics::MaterialType projectile::Projectile quest::Quest race::Race region::Region
            relationship::Association scene::Scene shader::EffectShader sky::Climate sound::Sound
            sound::SoundCategory sound::SoundOutput sound::SoundTags transform::Transform voice::VoiceType
            water::Water weather::Weather world::World world_location::WorldLocation zone::EncounterZone
        };
        tags.into_iter().collect()
    });
    let Some(tag) = LINKED.forms.type_of(link.id) else { return 0 };
    // For the game, actions and kinds of references are labels, too, and keys are ordinary items. The port does not find
    // them as such.
    let is_kind_of = match tag {
        Action::TAG | LocationRefType::TAG => type_name::<T>() == type_name::<Keyword>(),
        Key::TAG => type_name::<T>() == type_name::<MiscItem>(),
        _ => false,
    };
    let is_right = is_kind_of || type_name::<T>() == type_name::<Any>() || TAGS.get(type_name::<T>()) == Some(&tag);
    if is_right { link.id.0 } else { 0 }
}

/// The kind and the number of the label that the game keeps this place for.
pub fn label_at(kind: i32, place: u16) -> Option<(i32, u32)> {
    GAME_FORMS.with_borrow(|forms| {
        let label = forms.labels.get(&kind)?.get(usize::from(place))?;
        Some((kind, forms.ids[label]))
    })
}

impl Linked {
    fn new() -> Self {
        // Plugins of mods could have small numbers, for which the made-up one has no room.
        let is_official = |path: &PathBuf| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.eq_ignore_ascii_case(MAIN) || ADD_ONS.iter().any(|add_on| name.eq_ignore_ascii_case(add_on))
        };
        let mut contents = HashMap::new();
        let found = data::files("esm").into_iter().filter(is_official).map(|path| {
            let data = fs::read(&path).unwrap();
            let (header, _) = plugin::read(&data).unwrap();
            let written = path.metadata().unwrap().modified().unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            contents.insert(name.clone(), data);
            Found { name, written, header }
        });
        let order = LoadOrder::new(found.collect(), &[], "").unwrap();
        // The game takes texts as they are in the records here.
        let without_header = |plugin: &Plugin| Plugin { header: Header::default(), ..plugin.clone() };
        let plugins = order.plugins().iter().map(without_header).collect();
        let mut new = Self {
            plugins,
            records: BTreeMap::new(),
            locations: Vec::new(),
            odd: HashSet::new(),
            forms: Forms::default(),
        };
        for place in 0..new.plugins.len() {
            let contents = contents.remove(&new.plugins[place].name).unwrap();
            new.forms.load(&new.plugins[place], &contents, None).unwrap();
            new.read(place, plugin::read(&contents).unwrap().1);
        }
        new.make_up();
        new.forms.finish();
        new
    }

    /// Whether the game would know something else about a form than this test lets it read.
    fn is_odd(&self, id: FormId) -> bool {
        // Answers ask the quest of their topic, and topics and scenes theirs. Scenes also ask others for which they stand.
        let topic = self.forms.answers.get(id).and_then(|answer| answer.data.topic);
        let own_topic = self.forms.topics.get(id);
        let quest = topic.and_then(|topic| self.forms.get(topic)).or(own_topic).and_then(|topic| topic.data.quest);
        let scene = self.forms.scenes.get(id).map(|scene| &scene.data);
        let quest = quest.or_else(|| scene?.quest);
        let template = scene.and_then(|scene| scene.template).filter(|template| self.forms.get(*template).is_some());
        let others = [topic.map(|topic| topic.id), quest.map(|quest| quest.id)];
        others.into_iter().flatten().chain([id]).any(|id| self.odd.contains(&id))
            || template.is_some_and(|template| self.is_odd(template.id))
    }

    /// The forms that the game has to read before it links others, in this order, and the lists among them.
    fn needed_by(&self, ids: &[FormId], tag: Tag) -> (Vec<FormId>, Vec<FormId>) {
        let linked_by = |id: &FormId| {
            let (place, _, raw) = self.records.get(id)?;
            let numbers = raw.data.windows(4).map(|number| u32::from_le_bytes(number.try_into().unwrap()));
            Some(numbers.map(|number| self.plugins[*place].form_id(number)))
        };
        let of_type = |ids: &BTreeSet<FormId>, tag| -> Vec<FormId> {
            ids.iter().filter(|id| self.forms.type_of(**id) == Some(tag)).copied().collect()
        };
        let mut needed: BTreeSet<FormId> = ids.iter().filter_map(linked_by).flatten().collect();
        if tag == Answer::TAG {
            needed.extend(self.forms.topics.iter().map(|topic| topic.id));
        }
        if [Answer::TAG, Scene::TAG].contains(&tag) {
            needed.extend(self.forms.quests.iter().map(|quest| quest.id));
        }
        // Sounds in the world stand for others.
        needed.extend(of_type(&needed, PlacedSound::TAG).iter().filter_map(linked_by).flatten());
        let lists = of_type(&needed, FormList::TAG);
        if tag == Person::TAG {
            // People look into their lists of packages.
            needed.extend(lists.iter().filter_map(linked_by).flatten());
        }
        needed.insert(USUAL_IMAGE_SPACE);
        // The game looks for some while it reads others: topics for their quests, and all for those of other types.
        let order = |id: &FormId| match self.forms.type_of(*id) {
            Some(other) if other == tag => 2,
            Some(Quest::TAG) => 0,
            _ => 1,
        };
        let mut needed: Vec<FormId> = needed.into_iter().collect();
        needed.sort_by_key(order);
        (needed, lists)
    }

    fn read(&mut self, place: usize, items: Items<'_>) {
        /// The flags of a record that only changes a part of a form, of a deleted one, and of a packed one.
        const PARTIAL: u32 = 0x4000;
        const DELETED: u32 = 0x20;
        const IS_PACKED: u32 = 0x4_0000;

        for item in items {
            match item.unwrap() {
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if !Forms::has_type(tag) && tag.0 != *b"QUST") =>
                    {}
                // What is in cells is read when a cell is shown.
                Item::Group(group)
                    if matches!(group.kind, GroupKind::CellPersistent(_) | GroupKind::CellTemporary(_)) => {}
                Item::Group(group) => self.read(place, group.items),
                // Settings are no forms.
                Item::Record(record) if !Forms::has_type(record.tag) || record.tag == Tag(*b"GMST") => {}
                Item::Record(record) if record.flags & Record::IGNORED != 0 => {}
                Item::Record(record) => {
                    let id = self.plugins[place].form_id(record.id);
                    if record.tag == WorldLocation::TAG && record.flags & DELETED == 0 {
                        let data = only_squares(&record.data().unwrap());
                        let raw = Raw { flags: record.flags, version: record.version, data };
                        self.locations.push((id, place, record.flags & PARTIAL != 0, raw));
                    }
                    if record.flags & (PARTIAL | DELETED) != 0 {
                        self.odd.insert(id);
                        continue;
                    }
                    let data = without_scripts(&record.data().unwrap());
                    let raw = Raw { flags: record.flags & !IS_PACKED, version: record.version, data };
                    self.records.insert(id, (place, record.tag, raw));
                }
            }
        }
    }

    /// Adds a plugin with forms like those of the owner, of which some links lead nowhere or to other types.
    fn make_up(&mut self) {
        /// How many there are of each type at least, and how many of the owner's forms of each type they are made from.
        const LEAST: usize = 150;
        const ORIGINALS: usize = 300;
        /// How many answers a topic has.
        const ANSWERS: usize = 4;

        let mut by_type: BTreeMap<[u8; 4], Vec<FormId>> = BTreeMap::new();
        for (id, (place, tag, _)) in &self.records {
            // In the first plugin, all numbers are those that the forms have in the game.
            if *place == 0 && id.0 > BUILT_IN {
                by_type.entry(tag.0).or_default().push(*id);
            }
        }
        let slot = self.plugins.len() as u8;
        let mut made = MadeUp {
            by_type: &by_type,
            forms: &self.forms,
            made_up: BTreeMap::new(),
            random: Random::new(5),
            next: u32::from(slot) << 24 | (BUILT_IN + 1),
            records: Vec::new(),
        };
        let mut contents = [&b"TES4"[..], &[0; 20]].concat();
        // The owner has no lists of spells.
        for original in by_type[&LeveledItem::TAG.0].iter().take(4) {
            contents.extend(made.add(LeveledSpell::TAG, &self.records[original].2));
        }
        // And no projectiles that stay as walls.
        for original in by_type[&Projectile::TAG.0].iter().take(4) {
            let Raw { flags, version, data } = &self.records[original].2;
            let fields = Fields::new(data).map(Result::unwrap).flat_map(|part| {
                let mut value = part.data.to_vec();
                if part.tag.0 == *b"DNAM" {
                    value[2] |= (Projectile::BARRIER >> 16) as u8;
                }
                field(part.tag, &value)
            });
            contents
                .extend(made.write(Projectile::TAG, Raw { flags: *flags, version: *version, data: fields.collect() }));
        }
        for (tag, ids) in by_type.iter().filter(|(tag, _)| **tag != Answer::TAG.0) {
            let has_parts = |id: &&FormId| {
                let mut fields = Fields::new(&self.records[id].2.data).map(Result::unwrap);
                fields.any(|part| part.tag == TEMPLATE && part.data.first() != Some(&0))
            };
            let with_parts = ids.iter().filter(has_parts).take(ORIGINALS / 4);
            let originals: Vec<_> = ids.iter().step_by(ids.len().div_ceil(ORIGINALS)).chain(with_parts).collect();
            for original in originals.iter().cycle().take(originals.len().max(LEAST)) {
                let topic = made.next;
                contents.extend(made.add(Tag(*tag), &self.records[original].2));
                if *tag == Topic::TAG.0 {
                    let answers = made.answers(&self.records, ANSWERS);
                    /// The kind of a group with what people say about a topic.
                    const ABOUT_TOPIC: u32 = 7;
                    let head = [answers.len() as u32 + 24, topic, ABOUT_TOPIC, 0, 0].map(u32::to_le_bytes);
                    contents.extend([b"GRUP", head.as_flattened(), &answers].concat());
                }
            }
        }
        let records = made.records;
        self.plugins.push(Plugin {
            name: "Made up".to_owned(),
            header: Header::default(),
            slot: Slot::Normal(slot),
            masters: (0..slot).map(Slot::Normal).collect(),
        });
        for (id, tag, Raw { flags, version, data }) in &records {
            if *tag == WorldLocation::TAG {
                let raw = Raw { flags: *flags, version: *version, data: only_squares(data) };
                self.locations.push((*id, slot.into(), false, raw));
            }
        }
        self.records.extend(records.into_iter().map(|(id, tag, raw)| (id, (slot.into(), tag, raw))));
        self.forms.load(self.plugins.last().unwrap(), &contents, None).unwrap();
    }
}

/// Makes records up.
struct MadeUp<'a> {
    /// The forms of the first plugin by their types.
    by_type: &'a BTreeMap<[u8; 4], Vec<FormId>>,
    forms: &'a Forms,
    /// Those that are there already, by their types.
    made_up: BTreeMap<[u8; 4], Vec<FormId>>,
    random: Random,
    /// The number of the next one.
    next: u32,
    records: Vec<(FormId, Tag, Raw)>,
}

impl MadeUp<'_> {
    fn any(&mut self, ids: &[FormId]) -> FormId {
        ids[self.random.below(ids.len() as u32) as usize]
    }

    /// Makes a record like another one, and gives it as a plugin has it.
    fn add(&mut self, tag: Tag, original: &Raw) -> Vec<u8> {
        let Self { by_type, forms, made_up, random, .. } = self;
        let any = |random: &mut Random, ids: &[FormId]| Some(ids[random.below(ids.len() as u32) as usize].0);
        // Parts that come with others, for men and for women.
        let is_extra = |id: &&FormId| forms.head_parts.get(**id).unwrap().data.flags & HeadPart::IS_EXTRA != 0;
        let extra_parts: Vec<FormId> = by_type[&HeadPart::TAG.0].iter().filter(is_extra).copied().collect();
        let data = changed_links(tag, &original.data, |link| {
            let target = forms.type_of(FormId(link)).filter(|_| link > BUILT_IN)?;
            match random.below(8) {
                0 => Some(MISSING),
                // What the game nearly takes, or takes as well.
                1 if tag == Terminal::TAG && target == Terminal::TAG => any(random, by_type.get(&Holotape::TAG.0)?),
                1 => {
                    let any_type = random.below(by_type.len() as u32) as usize;
                    any(random, by_type.values().nth(any_type)?)
                }
                // Sounds in the world stand for what is heard.
                2 if target == Sound::TAG => any(random, by_type.get(&PlacedSound::TAG.0)?),
                2 if target == HeadPart::TAG => any(random, &extra_parts),
                2 if target == Projectile::TAG => any(random, made_up.get(&target.0)?),
                // For the game, this is a keyword, too.
                2 if target == Keyword::TAG && random.below(4) == 0 => any(random, by_type.get(&Action::TAG.0)?),
                2 => any(random, by_type.get(&target.0)?),
                // Made-up ones know each other, too. But the game crashes if a scene begins one without a quest.
                3 if target == Scene::TAG => None,
                3 => any(random, made_up.get(&target.0).or_else(|| by_type.get(&target.0))?),
                _ => None,
            }
        });
        let data = with_odd_numbers(tag, &data, &mut self.random);
        let data = self.with_odd_templates(original.version, &data);
        let data = match tag {
            Armor::TAG => self.with_base(&data),
            Perk::TAG => self.with_items(&data),
            Person::TAG => self.with_lists(&data),
            Scene::TAG => self.with_template(&data),
            MagicEffect::TAG if self.random.below(2) == 0 => {
                /// The place of the projectile in `DATA`.
                const PROJECTILE: usize = 72;
                let ids = &self.made_up[&Projectile::TAG.0];
                let projectile = ids[self.random.below(ids.len() as u32) as usize];
                with_link(&data, *b"DATA", PROJECTILE, projectile.0)
            }
            Weather::TAG => with_link(&data, *b"UNAM", 0, self.any(&self.by_type[&Enchantment::TAG.0]).0),
            // Some topics have a label and need none.
            Topic::TAG if self.random.below(2) == 0 => {
                [data, number_field(b"KNAM", &[self.any(&self.by_type[&Keyword::TAG.0]).0])].concat()
            }
            _ => data,
        };
        self.write(tag, Raw { flags: original.flags, version: original.version, data })
    }

    /// Lets some templates have parts that do not exist, and some the levels of one before them.
    fn with_odd_templates(&mut self, version: u16, data: &[u8]) -> Vec<u8> {
        /// The places in the field of its levels, of the number of the other one, and of how many labels it has.
        const LEVELS: usize = 8;
        const PARENT: usize = 12;
        const LABELS: usize = 15;
        /// The size of a part.
        const SIZE: usize = 7;
        /// Before this version, the field has something else in it.
        const LEAST: u16 = 0x5b;

        let mut count = 0;
        let fields = Fields::new(data).map(Result::unwrap).flat_map(|part| {
            let mut value = part.data.to_vec();
            if part.tag != TEMPLATE || version < LEAST {
                return field(part.tag, &value);
            }
            // In front of the parts are two numbers, levels, labels and tiers.
            let parts = u32::from_le_bytes(*value.first_chunk().unwrap()) as usize;
            let labels = usize::from(value[LABELS]);
            let places = (LABELS + 1..).step_by(4).take(labels);
            for place in places.chain((LABELS + 1 + 4 * labels + 2..).step_by(SIZE).take(parts)) {
                if self.random.below(3) == 0 {
                    value[place..place + 4].copy_from_slice(&MISSING.to_le_bytes());
                }
            }
            // The game never ends if templates lead back to each other, so only to those before.
            let parent = u16::from_le_bytes([value[PARENT], value[PARENT + 1]]);
            let parent = if count > 0 && self.random.below(2) == 0 {
                value[LEVELS + 2 * self.random.below(2) as usize] = 0;
                self.random.below(count) as u16
            } else {
                Some(parent).filter(|&parent| u32::from(parent) < count).unwrap_or(u16::MAX)
            };
            value[PARENT..PARENT + 2].copy_from_slice(&parent.to_le_bytes());
            count += 1;
            field(part.tag, &value)
        });
        fields.collect()
    }

    /// Lets some effects of a perk have a list of items, which none of the owner's perks has.
    fn with_items(&mut self, data: &[u8]) -> Vec<u8> {
        /// The kind of what an effect has, and what it has.
        const KIND: Tag = Tag(*b"EPFT");
        const VALUE: Tag = Tag(*b"EPFD");
        const ITEMS: u8 = 3;

        /// What choices have besides, which the game does not read for a list.
        const OF_CHOICES: [&[u8; 4]; 2] = [b"EPF2", b"EPF3"];

        let mut is_changed = false;
        let fields = Fields::new(data).map(Result::unwrap).flat_map(|part| {
            if part.tag == KIND {
                is_changed = self.random.below(2) == 0;
            }
            match part.tag {
                KIND if is_changed => field(KIND, &[ITEMS]),
                VALUE if is_changed => {
                    let others = [LeveledItem::TAG, LeveledItem::TAG, Armor::TAG][self.random.below(3) as usize];
                    field(VALUE, &self.any(&self.by_type[&others.0]).0.to_le_bytes())
                }
                _ if is_changed && OF_CHOICES.contains(&&part.tag.0) => Vec::new(),
                _ => field(part.tag, part.data),
            }
        });
        fields.collect()
    }

    /// Gives somebody lists of spells in front of the others, and a list of packages, which can be empty.
    fn with_lists(&mut self, data: &[u8]) -> Vec<u8> {
        /// The fields with a spell, and with packages for somebody who looks on.
        const SPELL: &[u8; 4] = b"SPLO";
        const PACKAGES: &[u8; 4] = b"SPOR";

        let fields = Fields::new(data).map(Result::unwrap).filter(|part| part.tag.0 != *PACKAGES);
        let mut data: Vec<u8> = fields.flat_map(|part| field(part.tag, part.data)).collect();
        for _ in 0..self.random.below(3) {
            let lists = &self.made_up[&LeveledSpell::TAG.0];
            let ids = if self.random.below(2) == 0 { lists } else { &self.by_type[&Spell::TAG.0] };
            let spell = ids[self.random.below(ids.len() as u32) as usize];
            data.extend(number_field(SPELL, &[spell.0]));
        }
        let lists = &self.by_type[&FormList::TAG.0];
        let has_packages = |id: &&FormId| {
            let forms = &self.forms.lists.get(**id).unwrap().data.forms;
            forms.iter().flatten().all(|form| self.forms.type_of(form.id) == Some(Package::TAG))
        };
        let lists: Vec<FormId> = lists.iter().filter(has_packages).copied().collect();
        data.extend(number_field(PACKAGES, &[self.any(&lists).0]));
        data
    }

    /// Makes a scene that some other one decides about, which can have such a scene itself.
    fn with_template(&mut self, data: &[u8]) -> Vec<u8> {
        /// The field with the other scene, and the one with flags, of which one says that the player talks.
        const TEMPLATE: &[u8; 4] = b"TNAM";
        const FLAGS: &[u8; 4] = b"FNAM";
        const PLAYER_TALKS: u32 = 1 << 5;

        let mut data = data.to_vec();
        // The made-up ones before this one. The first ones have numbers of another type, and so none.
        let template = match self.random.below(4) {
            0 => return data,
            1 => self.any(&self.by_type[&Scene::TAG.0]).0,
            _ => self.next - 1 - self.random.below(5),
        };
        data.extend(number_field(TEMPLATE, &[template]));
        data.extend(number_field(FLAGS, &[self.random.below(2) * PLAYER_TALKS]));
        data
    }

    /// Makes armor from other armor, mostly made-up one, which can be made from other armor itself.
    fn with_base(&mut self, data: &[u8]) -> Vec<u8> {
        /// The field with the other armor.
        const BASE: Tag = Tag(*b"TNAM");

        let fields = Fields::new(data).map(Result::unwrap).filter(|part| part.tag != BASE);
        let mut data: Vec<u8> = fields.flat_map(|part| field(part.tag, part.data)).collect();
        // Armor with parts of its own loses them to those of its base, so some has no base and is one for others.
        let has_parts = Fields::new(&data).any(|part| part.unwrap().tag == TEMPLATE);
        let base = match self.random.below(4) {
            0 => return data,
            1 | 2 if has_parts => return data,
            1 => self.any(&self.by_type[&Armor::TAG.0]).0,
            // Armor with an even number can be made from one that follows, so that none is made from itself.
            _ if self.next.is_multiple_of(2) => self.next + 1 + 2 * self.random.below(4),
            _ => self.next.saturating_sub(2 + 2 * self.random.below(4)),
        };
        data.extend(number_field(&BASE.0, &[base]));
        data
    }

    fn write(&mut self, tag: Tag, raw: Raw) -> Vec<u8> {
        let head = [raw.data.len() as u32, raw.flags, self.next, 0, raw.version.into()].map(u32::to_le_bytes);
        let bytes = [&tag.0, head.as_flattened(), &raw.data].concat();
        self.records.push((FormId(self.next), tag, raw));
        self.made_up.entry(tag.0).or_default().push(FormId(self.next));
        self.next += 1;
        bytes
    }

    /// Makes answers of one topic, of which the first is a group that others are in.
    fn answers(&mut self, records: &BTreeMap<FormId, (usize, Tag, Raw)>, count: usize) -> Vec<u8> {
        /// The flag of records for groups.
        const IS_GROUP: u32 = 0x40;

        let group = self.next;
        let ids = &self.by_type[&Answer::TAG.0];
        let mut answers = Vec::new();
        for place in 0..count {
            let original = &records[&self.any(ids)].2;
            let is_group = place == 0;
            let fields = Fields::new(&original.data).map(Result::unwrap);
            let fields = fields.filter(|part| !matches!(&part.tag.0, b"GNAM" | b"PNAM"));
            let mut data: Vec<u8> = fields.flat_map(|part| field(part.tag, part.data)).collect();
            // Flags that groups hand on, and others.
            let flags = [0, 0x8, 0x100, 0x200, 0x208, 0x300][self.random.below(6) as usize];
            data.extend(number_field(b"ENAM", &[flags | self.random.below(0x1_0000) << 16]));
            if !is_group && self.random.below(4) != 0 {
                data.extend(number_field(b"GNAM", &[group]));
            }
            let percentage = [50_u16, 100, 101, 300][self.random.below(4) as usize];
            data.extend(field(Tag(*b"TNAM"), &percentage.to_le_bytes()));
            let flags = if is_group { original.flags | IS_GROUP } else { original.flags & !IS_GROUP };
            answers.extend(self.add(Answer::TAG, &Raw { flags, version: original.version, data }));
        }
        answers
    }
}

/// The field of a template, which has links at odd places.
const TEMPLATE: Tag = Tag(*b"OBTS");

fn without_scripts(data: &[u8]) -> Vec<u8> {
    let parts = Fields::new(data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
    parts.flat_map(|part| field(part.tag, part.data)).collect()
}

/// What a location says about squares of land. The rest would change lists of the game that other tests look at.
fn only_squares(data: &[u8]) -> Vec<u8> {
    const SQUARES: [&[u8; 4]; 3] = [b"LCEC", b"ACEC", b"RCEC"];
    let parts = Fields::new(data).map(Result::unwrap).filter(|part| SQUARES.contains(&&part.tag.0));
    parts.flat_map(|part| field(part.tag, part.data)).collect()
}

/// Gives all numbers in the fields of a record that `change` has others for these.
fn changed_links(record: Tag, data: &[u8], mut change: impl FnMut(u32) -> Option<u32>) -> Vec<u8> {
    let mut changed = Vec::new();
    for part in Fields::new(data).map(Result::unwrap) {
        let mut value = part.data.to_vec();
        // Numbers in these can look like links, and the game trusts what they say about the size of lists.
        let is_packed = [*b"OBTS", *b"NVNM"].contains(&part.tag.0) || record == Part::TAG && part.tag.0 == *b"DATA";
        let numbers = if is_packed { &mut [] } else { value.as_chunks_mut::<4>().0 };
        for number in numbers {
            if let Some(other) = change(u32::from_le_bytes(*number)) {
                *number = other.to_le_bytes();
            }
        }
        changed.extend(field(part.tag, &value));
    }
    changed
}

/// Puts another link into a field with this name, if it is long enough.
fn with_link(data: &[u8], name: [u8; 4], place: usize, link: u32) -> Vec<u8> {
    let fields = Fields::new(data).map(Result::unwrap).flat_map(|part| {
        let mut value = part.data.to_vec();
        if let Some(number) = value.get_mut(place..place + 4).filter(|_| part.tag.0 == name) {
            number.copy_from_slice(&link.to_le_bytes());
        }
        field(part.tag, &value)
    });
    fields.collect()
}

/// Changes some numbers of fields with values that the game limits when all plugins are read.
fn with_odd_numbers(record: Tag, data: &[u8], random: &mut Random) -> Vec<u8> {
    let numbers = [0.0, -1.0, 0.5, 5.0, 300.0, 70_000.0].map(f32::to_bits);
    let odd = |random: &mut Random| numbers.into_iter().chain([1, 7, 101]).nth(random.below(9) as usize).unwrap();
    let fields = Fields::new(data).map(Result::unwrap).flat_map(|part| {
        let mut value = part.data.to_vec();
        let is_limited = matches!(
            (&record.0, &part.tag.0),
            (b"EXPL", b"DATA")
                | (b"PROJ" | b"WEAP", b"DNAM")
                | (b"MUST", b"FLTV" | b"DNAM")
                | (b"REVB", b"ANAM")
                | (b"INFO", b"TNAM")
        );
        if is_limited {
            for number in value.as_chunks_mut::<4>().0 {
                if random.below(5) == 0 {
                    *number = odd(random).to_le_bytes();
                }
            }
        }
        field(part.tag, &value)
    });
    fields.collect()
}

/// Puts the start of functions of the game back when it is dropped.
struct Replaced(Vec<(usize, [u8; 12])>);

impl Replaced {
    /// Lets the game find [`GAME_FORMS`], and notes the memory that it asks for. Other tests in the process have their own.
    fn new(game: &mut Game, tested: Tag) -> Self {
        extern "win64" fn form_of_number(number: u32) -> usize {
            GAME_FORMS.with_borrow(|forms| forms.addresses.get(&number).copied()).unwrap_or(0)
        }
        extern "win64" fn to_running_number(_file: usize, number: &mut u32) {
            if let Some(plugin) = PLUGIN.get() {
                *number = plugin.form_id(*number).0;
            }
        }
        extern "win64" fn place_of_label(label: usize, kind: i32) -> u16 {
            let place = GAME_FORMS
                .with_borrow(|forms| forms.labels.get(&kind).and_then(|all| all.iter().position(|it| *it == label)));
            place.map_or(u16::MAX, |place| place.try_into().unwrap())
        }
        extern "win64" fn label_at(kind: i32, place: u16) -> usize {
            GAME_FORMS
                .with_borrow(|forms| forms.labels.get(&kind).and_then(|all| all.get(usize::from(place)).copied()))
                .unwrap_or(0)
        }
        extern "win64" fn allocate(_: usize, size: usize, _alignment: u32, _is_aligned: bool) -> *mut c_void {
            // SAFETY: any size is allowed.
            let block = unsafe { libc::calloc(1, size.max(1)) };
            BLOCKS.with_borrow_mut(|blocks| blocks.insert(block.addr()));
            block
        }
        extern "win64" fn reallocate(_: usize, old: *mut c_void, size: usize, _: u32, _: bool) -> *mut c_void {
            // SAFETY: the game's blocks come from the C library.
            let block = unsafe { libc::realloc(old, size.max(1)) };
            BLOCKS.with_borrow_mut(|blocks| {
                blocks.remove(&old.addr());
                blocks.insert(block.addr());
            });
            block
        }
        extern "win64" fn deallocate(_: usize, block: *mut c_void) {
            BLOCKS.with_borrow_mut(|blocks| blocks.remove(&block.addr()));
            // SAFETY: as above.
            unsafe { libc::free(block) };
        }

        extern "win64" fn nothing() {}
        extern "win64" fn no() -> bool {
            false
        }
        extern "win64" fn is_in_no_list() -> i32 {
            -1
        }
        extern "win64" fn event(_: *const c_void, event: u32) -> u32 {
            event
        }
        extern "win64" fn event_member(_: *const c_void, _: u32, member: u32) -> u32 {
            member
        }

        let mut functions: Vec<(usize, *const c_void)> = vec![
            // `TESForm::GetFormByNumericID`, and `TESFile::AdjustFormIDFileIndex`, which gets no built-in numbers.
            (0x1_4015_2c90, form_of_number as *const c_void),
            (0x1_4013_1fa0, to_running_number as *const c_void),
            // `BGSKeyword::GetIndexForTypedKeyword` and `GetTypedKeywordByIndex`.
            (0x1_4056_8ff0, place_of_label as *const c_void),
            (0x1_4056_9070, label_at as *const c_void),
            // `MemoryManager::Allocate`, `Reallocate` and `Deallocate`.
            (0x1_41b0_efd0, allocate as *const c_void),
            (0x1_41b0_f230, reallocate as *const c_void),
            (0x1_41b0_f2e0, deallocate as *const c_void),
            // What needs the files of textures and materials: `BSTextureStreamer::Manager::ExistsIn`,
            // `BGSTextureSet::GetTexturesFromMaterial`, and the one for the colors of image spaces.
            (0x1_41c9_6fb0, no as *const c_void),
            (0x1_41cb_6650, no as *const c_void),
            (0x1_404c_3c10, nothing as *const c_void),
            (0x1_427d_b200, no as *const c_void),
            // `TESNPC::InitItemImpl`. The test of templates has more that this needs, and is about it.
            (0x1_405b_76b0, nothing as *const c_void),
            // Lists of all idles and of all camera paths, which do not exist here.
            (0x1_405a_a220, nothing as *const c_void),
            (0x1_401e_21a0, is_in_no_list as *const c_void),
            (0x1_404a_1f20, nothing as *const c_void),
            // `BGSSaveLoadGame::AddChange`: the saved game here only has its flags.
            (0x1_40cd_cee0, no as *const c_void),
        ];
        if tested == Scene::TAG {
            // `BGSStoryEventManager::GetEventIndex` and `GetEventMemberIndex`. There are no events, so they keep their
            // letters. Conditions of other forms would look for the events themselves.
            functions.push((0x1_407e_d270, event as *const c_void));
            functions.push((0x1_407e_d300, event_member as *const c_void));
        }
        Self(
            functions
                .into_iter()
                .map(|(address, function)| {
                    // SAFETY: the code of the game can be read, and the signatures are those of the originals.
                    unsafe {
                        let start = game.global::<[u8; 12]>(address).read();
                        game.replace(address, function);
                        (address, start)
                    }
                })
                .collect(),
        )
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for (address, start) in &self.0 {
            // SAFETY: what was there before. The test still has the game, so that nothing runs in it.
            unsafe { (*address as *mut [u8; 12]).write(*start) };
        }
    }
}

/// The types of forms whose contents the game wants to know from others. Of the rest it gets empty ones, unless the
/// test is about them.
const READ: [Tag; 13] = [
    Tag(*b"QUST"),
    Tag(*b"DIAL"),
    Tag(*b"KYWD"),
    Tag(*b"HDPT"),
    Tag(*b"TXST"),
    Tag(*b"CMPO"),
    Tag(*b"GLOB"),
    Tag(*b"PACK"),
    Tag(*b"IDLE"),
    Tag(*b"ENCH"),
    Tag(*b"EXPL"),
    Tag(*b"SOUN"),
    Tag(*b"PROJ"),
];

/// Where a form has its number.
const NUMBER: usize = 0x14;

/// Lets the game read the record of a form, which may be one of the type that the test is about.
fn load(game: &Game, id: FormId, tested: Tag) {
    /// Where a form has its flags.
    const FLAGS: usize = 0x10;
    /// The flag of a form of no plugin, which the game does not put among all others.
    const IS_TEMPORARY: u32 = 0x4000;
    const LAST_EFFECT: usize = 0x1_458d_04d0;
    /// `BGSAttackDataForm::AllocateData`, and where races have what it is for.
    const MAKE_ATTACKS: usize = 0x1_4013_8380;
    const ATTACKS: usize = 0x98;
    /// The place of `Load` in the tables of virtual functions.
    const LOAD: usize = 9;

    let Some((place, tag, raw)) = LINKED.records.get(&id) else { return };
    if GAME_FORMS.with_borrow(|forms| forms.addresses.contains_key(&id.0)) {
        return;
    }
    PLUGIN.set(Some(&LINKED.plugins[*place]));
    // Conditions of magic that does not exist go to the last effect that the game read, also of another form.
    // SAFETY: the pointer to that effect.
    unsafe { game.global::<usize>(LAST_EFFECT).write(0) };
    // Answers belong to the topic that the game read last.
    if let Some(answer) = LINKED.forms.answers.get(id) {
        let topic = answer
            .data
            .topic
            .and_then(|topic| GAME_FORMS.with_borrow(|forms| forms.addresses.get(&topic.id.0).copied()));
        // SAFETY: the same for the topic.
        unsafe { game.global::<usize>(LAST_TOPIC).write(topic.unwrap_or(0)) };
    }
    let form = game.create_form(*tag).unwrap_or_else(|| panic!("a form {tag}"));
    // SAFETY: all forms have their number and their flags there, and the signature is that of the original.
    unsafe {
        let flags = (form.address + FLAGS) as *mut u32;
        ((form.address + NUMBER) as *mut u32).write(id.0);
        let is_list_of_person = tested == Person::TAG && *tag == FormList::TAG;
        if *tag == tested || READ.contains(tag) || is_list_of_person {
            *flags |= IS_TEMPORARY;
            let mut record = Record::new(*tag, id.0, raw.version, &raw.data);
            record.flags = raw.flags;
            let load: usize = GameForm { address: form.get(0) }.get(LOAD * 8);
            let load = game.function::<unsafe extern "win64" fn(usize, *mut c_void) -> bool>(load);
            // For scenes, it says whether there is another field.
            game.with_record(&record, |plugin| _ = load(form.address, plugin));
        }
        *flags &= !IS_TEMPORARY;
        if *tag == Race::TAG {
            // People look for attacks of their race.
            let make_attacks = game.function::<unsafe extern "win64" fn(usize)>(MAKE_ATTACKS);
            make_attacks(form.address + ATTACKS);
        }
    }
    PLUGIN.set(None);
    GAME_FORMS.with_borrow_mut(|forms| {
        forms.addresses.insert(id.0, form.address);
        forms.ids.insert(form.address, id.0);
        if *tag == MusicTrack::TAG {
            // Music links to the part of these that plays.
            forms.ids.insert(form.address + 0x20, id.0);
        }
        if let Some(keyword) = LINKED.forms.keywords.get(id) {
            forms.labels.entry(keyword.data.kind as i32).or_default().push(form.address);
        }
    });
}

/// Writes the numbers of forms over their addresses in all memory that belongs to a form, and gives what was there.
fn numbers_for_links(form: &GameForm) -> Vec<(usize, usize)> {
    let mut old = Vec::new();
    let mut seen = HashSet::from([form.address]);
    let mut left = vec![form.address];
    while let Some(block) = left.pop() {
        // SAFETY: a block that the game has not given back.
        let size = unsafe { libc::malloc_usable_size(block as *mut c_void) };
        for place in (block..block + size).step_by(8) {
            // SAFETY: within the block.
            let value = unsafe { (place as *const usize).read() };
            if let Some(id) = GAME_FORMS.with_borrow(|forms| forms.ids.get(&value).copied()) {
                old.push((place, value));
                // SAFETY: the same.
                unsafe { (place as *mut usize).write(id as usize) };
                continue;
            }
            // Arrays of objects have their number in front.
            let block = [value, value.wrapping_sub(8), value.wrapping_sub(16)]
                .into_iter()
                .find(|block| BLOCKS.with_borrow(|blocks| blocks.contains(block)));
            left.extend(block.filter(|&block| seen.insert(block)));
        }
    }
    old
}

/// The number of a form for its address, or the same for what is no address of one.
pub fn number_of(address: u64) -> u64 {
    GAME_FORMS.with_borrow(|forms| forms.ids.get(&(address as usize)).map_or(address, |&id| id.into()))
}

/// Compares all forms of a type as they are when all plugins are read.
pub fn compare<T: Stored>(mut same: impl FnMut(&Form<T>, &GameForm)) {
    /// `TESForm::InitItem`.
    const LINK_FORM: usize = 0x1_4015_2bc0;
    /// `TESQuest::InitSearchTables`.
    const MAKE_TABLES: usize = 0x1_405e_07d0;
    /// Where the game has the saved game, its flags, and the one that says that it is being saved.
    const THE_SAVED_GAME: usize = 0x1_45a7_3360;
    const SAVED_GAME_FLAGS: usize = 0x360;
    const IS_SAVING: u32 = 1 << 1;
    /// Of types with more forms than this, a share is enough.
    const MANY: usize = 20_000;
    const SHARE: u32 = 8;
    /// Other threads use the same forms only one after the other, as each has its own in the game.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    let linked = &*LINKED;
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let mut ids: Vec<FormId> = linked
        .records
        .iter()
        .filter(|(id, (_, tag, _))| *tag == T::TAG && !linked.is_odd(**id))
        .map(|(id, _)| *id)
        .collect();
    if ids.len() > MANY && !takes_all() {
        // All made-up ones, and some of the owner's.
        let made_up = linked.plugins.len() as u32 - 1;
        ids.retain(|id| id.0 >> 24 == made_up || id.0.is_multiple_of(SHARE));
    }
    let mut game = game();
    let replaced = Replaced::new(&mut game, T::TAG);
    // SAFETY: the game has a pointer there, which is put back below. Other tests need their own.
    let old_topic = unsafe { game.global::<usize>(LAST_TOPIC).read() };
    let actor_values = game.actor_values();
    GAME_FORMS.with_borrow_mut(|forms| {
        // Those of the last type are empty where this one needs their contents.
        *forms = GameForms::default();
        for value in &actor_values {
            // SAFETY: all forms have their number there.
            let id = unsafe { value.get(0x14) };
            forms.addresses.insert(id, value.address);
            forms.ids.insert(value.address, id);
        }
    });
    // The game looks for keywords while it reads others.
    linked.records.iter().filter(|(_, (_, tag, _))| *tag == Keyword::TAG).for_each(|(id, _)| load(&game, *id, T::TAG));
    let (needed, lists) = linked.needed_by(&ids, T::TAG);
    needed.iter().chain(&ids).for_each(|id| load(&game, *id, T::TAG));
    let address = |id: &FormId| GAME_FORMS.with_borrow(|forms| forms.addresses[&id.0]);
    if T::TAG == Answer::TAG {
        // The game goes through the topics.
        let order = linked.forms.topics.iter().flat_map(|topic| topic.data.answers.iter().map(|answer| answer.id));
        let order: HashMap<FormId, usize> = order.zip(0..).collect();
        ids.sort_by_key(|id| order.get(id).copied());
    }
    // The game looks for a saved game that it loads. This one says that it is being saved.
    static SAVED_GAME: LazyLock<usize> = LazyLock::new(|| {
        let mut saved = vec![0_u32; 0x400];
        saved[SAVED_GAME_FLAGS / 4] = IS_SAVING;
        saved.leak().as_mut_ptr().expose_provenance()
    });
    // SAFETY: the game has a pointer there, which is put back below.
    let old_saved_game = unsafe { game.global::<usize>(THE_SAVED_GAME).replace(*SAVED_GAME) };
    let link = |id: &FormId| {
        PLUGIN.set(Some(&linked.plugins[linked.records[id].0]));
        // SAFETY: the signature is that of the original.
        game.with_actor_values(|| unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(LINK_FORM)(address(id));
        });
    };
    if [Answer::TAG, Scene::TAG].contains(&T::TAG) {
        // A quest finds its aliases by their numbers only after this.
        for id in linked.forms.quests.iter().map(|quest| quest.id).filter(|id| !linked.odd.contains(id)) {
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(MAKE_TABLES)(address(&id)) };
        }
    }
    if T::TAG == Person::TAG {
        lists.iter().filter(|id| !linked.odd.contains(id)).for_each(link);
    }
    ids.iter().for_each(link);
    // SAFETY: as above.
    unsafe {
        game.global::<usize>(THE_SAVED_GAME).write(old_saved_game);
        game.global::<usize>(LAST_TOPIC).write(old_topic);
    }
    PLUGIN.set(None);
    drop(replaced);
    drop(game);

    IS_LINKED.set(true);
    for id in &ids {
        let form = GameForm { address: address(id) };
        let old = numbers_for_links(&form);
        same(T::table(&linked.forms).get(*id).unwrap(), &form);
        for (place, value) in old {
            // SAFETY: what was there before.
            unsafe { (place as *mut usize).write(value) };
        }
    }
    IS_LINKED.set(false);
    println!("{} {} linked", T::TAG, ids.len());
    assert_ne!(ids.len(), 0);
}

/// Lets the game read all records of locations in the order of the plugins, and compares which location the squares of
/// land belong to in the end.
pub fn compare_squares() {
    /// The map of a world with the locations of its squares.
    const SQUARES: usize = 0x118;
    /// What reads records that only change a part of a location.
    const LOAD_PART: usize = 0x1_4037_eb00;

    let linked = &*LINKED;
    let mut game = game();
    let _replaced = Replaced::new(&mut game, WorldLocation::TAG);
    let mut forms = GameForms::default();
    for world in linked.forms.worlds.iter() {
        let address = game.create_form(World::TAG).unwrap().address;
        forms.addresses.insert(world.id.0, address);
        forms.ids.insert(address, world.id.0);
    }
    GAME_FORMS.with_borrow_mut(|old| *old = forms);
    for (id, place, is_part, raw) in &linked.locations {
        let known = GAME_FORMS.with_borrow(|forms| forms.addresses.get(&id.0).copied());
        let form = known.map_or_else(|| game.create_form(WorldLocation::TAG).unwrap(), |address| GameForm { address });
        GAME_FORMS.with_borrow_mut(|forms| {
            forms.addresses.insert(id.0, form.address);
            forms.ids.insert(form.address, id.0);
        });
        // SAFETY: all forms have their number there.
        unsafe { ((form.address + NUMBER) as *mut u32).write(id.0) };
        PLUGIN.set(Some(&linked.plugins[*place]));
        if *is_part {
            // SAFETY: the signature is that of the original.
            game.with_record(&Record::new(WorldLocation::TAG, id.0, raw.version, &raw.data), |plugin| unsafe {
                let load = game.function::<unsafe extern "win64" fn(usize, *mut c_void) -> bool>(LOAD_PART);
                assert!(load(form.address, plugin));
            });
        } else {
            game.load_form_again(&form, WorldLocation::TAG, raw.version, &raw.data);
        }
        PLUGIN.set(None);
    }
    let ours: BTreeMap<_, _> =
        linked.forms.squares.iter().map(|((world, square), location)| ((world.id.0, *square), location.id.0)).collect();
    let mut theirs = BTreeMap::new();
    GAME_FORMS.with_borrow(|forms| {
        for world in linked.forms.worlds.iter() {
            // SAFETY: the place is that of the map of a world.
            for entry in unsafe { map_entries(forms.addresses[&world.id.0] + SQUARES, 0x10) } {
                // SAFETY: the types are those of the map.
                let ([y, x], location): ([i16; 2], usize) = unsafe { (entry.get(0), entry.get(8)) };
                theirs.insert((world.id.0, [x, y]), forms.ids[&location]);
            }
        }
    });
    println!("{} squares of {} worlds and {} records", theirs.len(), linked.forms.worlds.len(), linked.locations.len());
    assert_eq!(ours, theirs);
    assert_ne!(ours.len(), 0);
}
