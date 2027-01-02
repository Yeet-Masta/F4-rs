//! A plugin with made-up forms like those of the owner, for what these do not have.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_formats::plugin::{Fields, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    activator::Terminal,
    answer::Answer,
    dialogue::Topic,
    equipment::Armor,
    head::HeadPart,
    item::Holotape,
    keyword::{Action, Keyword},
    leveled::{LeveledItem, LeveledSpell},
    list::FormList,
    magic::{Enchantment, MagicEffect, Spell},
    package::Package,
    part::Part,
    perk::Perk,
    person::Person,
    projectile::Projectile,
    scene::Scene,
    sound::{PlacedSound, Sound},
    weather::Weather,
};

use super::{BUILT_IN, Linked, MISSING, Raw};
use crate::{field, number_field};

/// The field of a template, which has links at odd places.
const TEMPLATE: Tag = Tag(*b"OBTS");

/// Makes a plugin for this place in the load order up. Gives its contents, and its records once more.
pub fn plugin(linked: &Linked, slot: u8) -> (Vec<u8>, Vec<(FormId, Tag, Raw)>) {
    /// How many there are of each type at least, and how many of the owner's forms of each type they are made from.
    const LEAST: usize = 150;
    const ORIGINALS: usize = 300;
    /// How many answers a topic has.
    const ANSWERS: usize = 4;

    let mut by_type: BTreeMap<[u8; 4], Vec<FormId>> = BTreeMap::new();
    for (id, (place, tag, _)) in &linked.records {
        // In the first plugin, all numbers are those that the forms have in the game.
        if *place == 0 && id.0 > BUILT_IN {
            by_type.entry(tag.0).or_default().push(*id);
        }
    }
    let mut made = MadeUp {
        by_type: &by_type,
        forms: &linked.forms,
        made_up: BTreeMap::new(),
        random: Random::new(5),
        next: u32::from(slot) << 24 | (BUILT_IN + 1),
        records: Vec::new(),
    };
    let mut contents = [&b"TES4"[..], &[0; 20]].concat();
    // The owner has no lists of spells.
    for original in by_type[&LeveledItem::TAG.0].iter().take(4) {
        contents.extend(made.add(LeveledSpell::TAG, &linked.records[original].2));
    }
    // And no projectiles that stay as walls.
    for original in by_type[&Projectile::TAG.0].iter().take(4) {
        let Raw { flags, version, data } = &linked.records[original].2;
        let fields = Fields::new(data).map(Result::unwrap).flat_map(|part| {
            let mut value = part.data.to_vec();
            if part.tag.0 == *b"DNAM" {
                value[2] |= (Projectile::BARRIER >> 16) as u8;
            }
            field(part.tag, &value)
        });
        contents.extend(made.write(Projectile::TAG, Raw { flags: *flags, version: *version, data: fields.collect() }));
    }
    for (tag, ids) in by_type.iter().filter(|(tag, _)| **tag != Answer::TAG.0) {
        let has_parts = |id: &&FormId| {
            let mut fields = Fields::new(&linked.records[id].2.data).map(Result::unwrap);
            fields.any(|part| part.tag == TEMPLATE && part.data.first() != Some(&0))
        };
        let with_parts = ids.iter().filter(has_parts).take(ORIGINALS / 4);
        let originals: Vec<_> = ids.iter().step_by(ids.len().div_ceil(ORIGINALS)).chain(with_parts).collect();
        for original in originals.iter().cycle().take(originals.len().max(LEAST)) {
            let topic = made.next;
            contents.extend(made.add(Tag(*tag), &linked.records[original].2));
            if *tag == Topic::TAG.0 {
                let answers = made.answers(&linked.records, ANSWERS);
                /// The kind of a group with what people say about a topic.
                const ABOUT_TOPIC: u32 = 7;
                let head = [answers.len() as u32 + 24, topic, ABOUT_TOPIC, 0, 0].map(u32::to_le_bytes);
                contents.extend([b"GRUP", head.as_flattened(), &answers].concat());
            }
        }
    }
    (contents, made.records)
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
