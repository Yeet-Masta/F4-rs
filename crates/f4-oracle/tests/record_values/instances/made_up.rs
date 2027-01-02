//! Made-up parts, objects and rules for names, which use all that the original can do. The owner's use less than half.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form, Forms,
    keyword::{Keyword, KeywordKind},
};

use super::Raw;
use crate::{field, number_field};

/// The properties of each type of object, and what each is.
fn kind_of(target: &[u8; 4], property: u16) -> Kind {
    use Kind::{Choice, Flag, Float, Forms, Nothing, Pair, Whole};
    match (target, property) {
        (b"WEAP", 10 | 12 | 28 | 29 | 37 | 44 | 51 | 78) => Whole,
        (b"WEAP", 0..=4 | 6..=8 | 30 | 33..=47 | 49 | 50 | 66 | 70..=72 | 74 | 76 | 79 | 83 | 84 | 87 | 88 | 90) => {
            Float
        }
        (b"WEAP", 16..=27 | 48 | 81 | 85 | 86 | 92 | 93) => Flag,
        (b"WEAP", 9 | 59 | 68 | 82) => Choice(5),
        (b"WEAP", 15) => Choice(12),
        (b"WEAP", 31) | (b"ARMO", 3) | (b"NPC_", 0) => Forms(b"KYWD"),
        (b"WEAP", 32) => Forms(b"AMDL"),
        (b"WEAP", 52..=58 | 91) => Forms(b"SNDR"),
        (b"WEAP", 60 | 63) | (b"ARMO", 1) => Forms(b"IPDS"),
        (b"WEAP", 61) => Forms(b"AMMO"),
        (b"WEAP", 62) => Forms(b"SPEL"),
        (b"WEAP", 64) | (b"ARMO", 2) => Forms(b"MATT"),
        (b"WEAP", 65) | (b"ARMO", 0) | (b"NPC_", 3) => Forms(b"ENCH"),
        (b"WEAP", 67) => Forms(b"ZOOM"),
        (b"WEAP", 69) => Forms(b"IMAD"),
        (b"WEAP", 73) => Forms(b"EQUP"),
        (b"WEAP", 75) => Forms(b"LVLI"),
        (b"WEAP", 80) => Forms(b"PROJ"),
        (b"WEAP", 89) | (b"ARMO", 13) | (b"NPC_", 5) => Forms(b"MSWP"),
        (b"WEAP", 77) | (b"ARMO", 9) => Pair(b"DMGT"),
        (b"WEAP", 94) | (b"ARMO", 10) => Pair(b"AVIF"),
        (b"ARMO", 5..=7 | 11) | (b"NPC_", 2) => Whole,
        // What is a number for all types.
        (b"ARMO", 4 | 12) | (b"NPC_" | b"NONE", 4) => Float,
        (b"NPC_", 1) => Forms(if property.is_multiple_of(2) { b"MISC" } else { b"LVLI" }),
        _ => Nothing,
    }
}

/// What a property is.
#[derive(Clone, Copy)]
enum Kind {
    Float,
    Whole,
    Flag,
    /// One of so many choices.
    Choice(u32),
    Forms(&'static [u8; 4]),
    /// A form with a number.
    Pair(&'static [u8; 4]),
    /// Not one that the game changes.
    Nothing,
}

/// How many properties the types have, and a few more.
const TARGETS: [(&[u8; 4], u32); 3] = [(b"WEAP", 97), (b"ARMO", 16), (b"NPC_", 7)];

/// Makes records up.
pub struct MadeUp<'a> {
    /// All records of the owner.
    originals: &'a [(u32, &'a Raw)],
    random: Random,
    /// The number of the next record.
    next: u32,
    points: Vec<u32>,
    filters: Vec<u32>,
    associations: Vec<u32>,
    keywords: Vec<u32>,
    parts: Vec<u32>,
    records: Vec<Raw>,
}

/// The version of the editor's format of all made-up records.
const VERSION: u16 = 131;

impl<'a> MadeUp<'a> {
    /// The records, whose links have the numbers of the running game. Their own begin with `first`.
    pub fn records(forms: &'a Forms, originals: &'a [(u32, &'a Raw)], first: u32) -> Vec<Raw> {
        let of_kind = |kind: KeywordKind, count| {
            let all = forms.keywords.iter().filter(|keyword| keyword.data.kind == kind);
            all.map(|keyword| keyword.id.0).take(count).collect::<Vec<_>>()
        };
        // Labels that restrict, and some that do not.
        let (restricted, free): (Vec<&Form<Keyword>>, Vec<_>) = forms
            .keywords
            .iter()
            .filter(|keyword| keyword.data.kind == KeywordKind::InstantiationFilter)
            .partition(|keyword| keyword.flags & 1 << 15 != 0);
        let filters = restricted.iter().take(3).chain(free.iter().take(6)).map(|keyword| keyword.id.0).collect();
        let mut new = Self {
            originals,
            random: Random::new(1),
            next: first,
            points: of_kind(KeywordKind::AttachPoint, 7),
            filters,
            associations: of_kind(KeywordKind::ModAssociation, 3),
            keywords: of_kind(KeywordKind::None, 8),
            parts: Vec::new(),
            records: Vec::new(),
        };
        for _ in 0..1500 {
            new.part();
        }
        for (target, count) in [(b"WEAP", 300), (b"ARMO", 200), (b"NPC_", 150)] {
            for _ in 0..count {
                new.object(target);
            }
        }
        new.records
    }

    fn below(&mut self, count: u32) -> u32 {
        self.random.below(count)
    }

    fn any(&mut self, ids: &[u32]) -> u32 {
        ids[self.random.below(ids.len() as u32) as usize]
    }

    fn some(&mut self, ids: &[u32], most: u32) -> Vec<u32> {
        (0..self.below(most + 1)).map(|_| self.any(ids)).collect()
    }

    /// One of the first forms of a type, or sometimes one that does not exist.
    fn form(&mut self, tag: &[u8; 4]) -> u32 {
        if self.below(25) == 0 {
            return if self.below(2) == 0 { 0 } else { 0x00ff_fff0 };
        }
        if tag == b"KYWD" {
            return self.any(&self.keywords.clone());
        }
        let nth = self.below(5) as usize;
        let mut all = self.originals.iter().filter(|(_, record)| record.tag.0 == *tag);
        all.nth(nth).unwrap_or_else(|| panic!("few {}", Tag(*tag))).0
    }

    fn add(&mut self, tag: &[u8; 4], flags: u32, data: Vec<u8>) -> u32 {
        let id = self.next;
        self.next += 1;
        self.records.push(Raw { tag: Tag(*tag), id, flags, version: VERSION, data });
        id
    }

    /// A change of a property.
    fn change(&mut self, target: &[u8; 4], count: u32) -> Vec<u8> {
        // A part for all types changes only what is the same kind of thing for each.
        let property = if target == b"NONE" { 4 } else { self.below(count) as u16 };
        // The last one is not known to the game.
        let operation = [0, 1, 1, 2, 2, 2, 2, 3][self.below(8) as usize];
        let float = self.random.between(-2.0, 3.0) * if operation == 1 { 1.0 } else { 20.0 };
        let whole = self.random.integer_between(-40, 400) as u32;
        let (kind, values) = match kind_of(target, property) {
            // The game does not look at which kind of number it is. Negative ones would be no numbers at all.
            Kind::Float | Kind::Whole if self.below(12) == 0 => (self.below(2), [self.below(400), 7]),
            Kind::Whole if operation != 1 => (0, [whole, 7]),
            Kind::Float | Kind::Whole => (1, [float.to_bits(), 7]),
            Kind::Flag => (2, [self.below(2), 1]),
            Kind::Choice(count) => (5, [self.below(count), 0]),
            Kind::Forms(tag) => {
                let tag = if property == 1 && target == b"NPC_" {
                    [b"MISC", b"LVLI", b"WEAP"][self.below(3) as usize]
                } else {
                    tag
                };
                (4, [self.form(tag), 0])
            }
            Kind::Pair(tag) => (6, [self.form(tag), float.to_bits()]),
            Kind::Nothing => (0, [whole, 0]),
        };
        let step = if self.below(3) == 0 { self.random.between(-5.0, 5.0) } else { 0.0 };
        let numbers = [kind, operation, property.into(), values[0], values[1], step.to_bits()];
        numbers.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    /// Parts, each with an index and whether it is optional and exclusive.
    fn attachments(&mut self, most: u32) -> (u32, Vec<u8>) {
        let count = if self.parts.is_empty() { 0 } else { self.below(most + 1) };
        let mut data = Vec::new();
        for _ in 0..count {
            let missing = self.below(30) == 0;
            let part = if missing { 0x00ff_fff0 } else { self.any(&self.parts.clone()) };
            data.extend(part.to_le_bytes());
            data.push([0, 0, 1, 2, 9, 30][self.below(6) as usize]);
            data.push(u8::from(self.below(2) == 0));
            data.push(u8::from(self.below(2) == 0));
        }
        (count, data)
    }

    fn changes(&mut self, target: &[u8; 4], count: u32, most: u32) -> (u32, Vec<u8>) {
        let changes = self.below(most + 1);
        (changes, (0..changes).flat_map(|_| self.change(target, count)).collect())
    }

    fn part(&mut self) {
        /// The flag of a part that only stands for others.
        const IS_COLLECTION: u32 = 1 << 7;

        let is_collection = self.parts.len() > 50 && self.below(4) == 0;
        let (target, count) = match self.below(8) {
            0 => (b"NONE", 0),
            place => TARGETS[[0, 0, 0, 1, 1, 2, 2][place as usize - 1]],
        };
        let (attached, attachments) = self.attachments(if is_collection { 6 } else { 1 });
        let (changed, changes) = self.changes(target, count, 8);
        let mut data: Vec<u8> = [attached, changed].into_iter().flat_map(u32::to_le_bytes).collect();
        data.extend([self.below(2) as u8, u8::from(self.below(4) == 0)]);
        data.extend(target);
        data.extend([self.below(7) as u8, [0, 0, 1, 2, 60][self.below(5) as usize]]);
        let point = if self.below(12) == 0 { 0 } else { self.any(&self.points.clone()) };
        data.extend(point.to_le_bytes());
        let points = self.some(&self.points.clone(), 3);
        data.extend(number_list(&points));
        let groups: Vec<_> = points.iter().filter(|_| self.random.below(2) == 0).copied().collect();
        data.extend((groups.len() as u32).to_le_bytes());
        for point in groups {
            data.extend([point, self.below(3)].into_iter().flat_map(u32::to_le_bytes));
        }
        data.extend(attachments);
        data.extend(changes);
        let fits = self.some(&self.filters.clone(), 2);
        let associations = self.some(&self.associations.clone(), 1);
        let priority = [0, 0, 0, 0, 1, 50, -3][self.below(7) as usize] as i8;
        let data = [
            field(Tag(*b"DATA"), &data),
            field(Tag(*b"NAM1"), &priority.to_le_bytes()),
            number_field(b"FNAM", &fits),
            number_field(b"MNAM", &associations),
        ];
        let id = self.add(b"OMOD", if is_collection { IS_COLLECTION } else { 0 }, data.concat());
        self.parts.push(id);
    }

    /// Templates, of which some add to others.
    fn templates(&mut self, target: &[u8; 4], properties: u32) -> Vec<u8> {
        let count = self.below(5);
        let mut data = number_field(b"OBTE", &[count]);
        for place in 0..count {
            if self.below(3) == 0 {
                data.extend(field(Tag(*b"OBTF"), &[]));
            }
            if self.below(3) != 0 {
                data.extend(field(Tag(*b"FULL"), [&b"Tuned\0"[..], b"\0"][self.below(4).min(1) as usize]));
            }
            let (attached, attachments) = self.attachments(6);
            let (changed, changes) = self.changes(target, properties, 6);
            let mut main: Vec<u8> = [attached, changed].into_iter().flat_map(u32::to_le_bytes).collect();
            for _ in 0..2 {
                main.extend([0_u16, 0, 3, 12, 30, 100][self.below(6) as usize].to_le_bytes());
            }
            // Only earlier ones, so that none adds to itself.
            let parent = if place > 0 && self.below(2) == 0 { self.below(place) as u16 } else { u16::MAX };
            main.extend(parent.to_le_bytes());
            main.push(u8::from(self.below(3) == 0));
            let labels = [self.some(&self.filters.clone(), 2), self.some(&self.keywords.clone(), 1)].concat();
            main.push(labels.len() as u8);
            main.extend(labels.into_iter().flat_map(u32::to_le_bytes));
            main.extend([[0, 0, 5, 20][self.below(4) as usize], self.below(4) as u8]);
            main.extend(attachments);
            main.extend(changes);
            data.extend(field(Tag(*b"OBTS"), &main));
        }
        data.extend(field(Tag(*b"STOP"), &[]));
        data
    }

    /// Rules for names, for some of which properties count.
    fn rules(&mut self, object_type: u32) -> u32 {
        let mut data = number_field(b"UNAM", &[object_type]);
        for _ in 0..self.below(5) {
            data.extend(number_field(b"VNAM", &[8]));
            for _ in 0..self.below(8) {
                let text = self.below(12) as u8;
                data.extend(field(Tag(*b"WNAM"), super::made_up_text(&[text])));
                let labels: Vec<_> = (0..self.below(3)).map(|_| self.form(b"KYWD")).collect();
                if !labels.is_empty() {
                    data.extend(number_field(b"KSIZ", &[labels.len() as u32]));
                    data.extend(number_field(b"KWDA", &labels));
                }
                if self.below(2) == 0 {
                    // Those of which the game compares an address are left out.
                    let count = if object_type == 43 { 100 } else { 18 };
                    let property = loop {
                        // Without shooting these are 0, and not as usual.
                        let is_shooting = object_type == 43 && self.below(4) == 0;
                        let property =
                            if is_shooting { [51, 83][self.below(2) as usize] } else { self.below(count) as u8 };
                        let is_list =
                            if object_type == 43 { matches!(property, 77 | 94) } else { matches!(property, 9 | 10) };
                        if !is_list {
                            break property;
                        }
                    };
                    let value = [0.0, 1.0, 1.5, 50.0, self.random.between(-5.0, 100.0)][self.below(5) as usize];
                    let rule = [&value.to_le_bytes()[..], &[property, self.below(6) as u8]].concat();
                    data.extend(field(Tag(*b"XNAM"), &rule));
                }
                data.extend(field(Tag(*b"YNAM"), &(self.below(5) as u16 * 10).to_le_bytes()));
            }
        }
        self.add(b"INNR", 0, data)
    }

    /// An object of the owner with other templates, places for parts, numbers and rules for names.
    fn object(&mut self, tag: &[u8; 4]) {
        let is_new = |record: &Raw| record.version == VERSION;
        let of_tag: Vec<_> =
            self.originals.iter().filter(|(_, record)| record.tag.0 == *tag && is_new(record)).collect();
        assert!(of_tag.len() > 10, "few new {}", Tag(*tag));
        let (id, original) = of_tag[self.random.below(of_tag.len() as u32) as usize];
        // Its links must have the numbers of the running game already, which those of the first plugin do.
        let is_first = id >> 24 == 0;
        let mut data = if is_first { original.data.clone() } else { Vec::new() };
        let has_templates = data.windows(4).any(|tag| tag == b"OBTE");
        if !is_first || has_templates {
            data = plain_fields(&original.data, is_first);
        }
        let properties = TARGETS.iter().find(|(target, _)| *target == tag).unwrap().1;
        data.extend(self.templates(tag, properties));
        data.extend(number_field(b"APPR", &self.some(&self.points.clone(), 4)));
        if tag != b"NPC_" {
            let object_type = if tag == b"WEAP" { 43 } else { 29 };
            let wrong_type = self.below(10) == 0;
            let rules = self.rules(if wrong_type { 0 } else { object_type });
            data.extend(number_field(b"INRD", &[rules]));
            for (field, tag) in [(b"BIDS", b"IPDS"), (b"BAMT", b"MATT")] {
                if self.below(2) == 0 {
                    let form = self.form(tag);
                    data.extend(number_field(field, &[form]));
                }
            }
            let damage = [self.form(b"DMGT"), self.below(50), self.form(b"DMGT"), self.below(50)];
            data.extend(number_field(b"DAMA", &damage));
            let value = self.random.between(0.0, 9.0);
            data.extend(number_field(b"AVMG", &[self.form(b"AVIF"), value.to_bits()]));
        }
        if tag == b"WEAP" && self.below(3) == 0 {
            // Numbers that the game puts right, such as a speed of nothing.
            if let Some(place) = data.windows(6).position(|head| head[..4] == *b"DNAM" && head[4..] == [132, 0]) {
                for (place, speed) in
                    [(4, 0.0_f32), (8, -1.0), (12, 0.0), (24, -3.0)].map(|(at, speed)| (place + 6 + at, speed))
                {
                    data[place..place + 4].copy_from_slice(&speed.to_le_bytes());
                }
            }
        }
        self.add(tag, original.flags, data);
    }
}

/// The fields of an object that say nothing about templates, and, unless it `keeps_links`, those with no links.
fn plain_fields(data: &[u8], keeps_links: bool) -> Vec<u8> {
    const WITHOUT_LINKS: [&[u8; 4]; 7] = [b"EDID", b"OBND", b"FULL", b"DATA", b"CRDT", b"ACBS", b"MASE"];
    let fields = f4_formats::plugin::Fields::new(data).map(Result::unwrap);
    let mut templates = false;
    let kept = fields.filter(|part| {
        templates |= part.tag.0 == *b"OBTE";
        let is_template = templates;
        templates &= part.tag.0 != *b"STOP";
        !is_template && (keeps_links || WITHOUT_LINKS.contains(&&part.tag.0))
    });
    kept.flat_map(|part| field(part.tag, part.data)).collect()
}

fn number_list(numbers: &[u32]) -> Vec<u8> {
    [numbers.len() as u32].iter().chain(numbers).flat_map(|number| number.to_le_bytes()).collect()
}
