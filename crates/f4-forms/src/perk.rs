//! Perks, and what they do to whoever has them.

pub mod answer;
pub mod place;

use std::cmp::{Ordering, Reverse};

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link, actor_value::ActorValue, condition::Conditions, leveled::LeveledItem, magic::Spell,
    quest::Quest, record::Field, sound::Sound,
};

/// Something that a person is good at.
#[derive(Clone, Debug, PartialEq)]
pub struct Perk {
    /// The name that players see.
    pub title: Option<String>,
    /// What the menu says about it.
    pub description: Option<String>,
    /// Whether it is a trait.
    pub is_trait: bool,
    /// Its level.
    pub level: u8,
    /// How many ranks it has.
    pub ranks: u8,
    /// Whether players can get it.
    pub is_playable: bool,
    /// Whether players do not see it.
    pub is_hidden: bool,
    /// What somebody needs to get it.
    pub conditions: Conditions,
    /// What it does, in the order of [`PerkEntry::order`].
    pub entries: Vec<PerkEntry>,
    /// The next rank.
    pub next: Option<Link<Perk>>,
    /// What is heard when a player chooses it.
    pub sound: Option<Link<Sound>>,
    /// The file with its moving picture.
    pub movie: Option<String>,
    /// The entry that the next fields are about, and which of its conditions are.
    current: Option<(usize, u8)>,
}

/// One of the things that a perk does.
#[derive(Clone, Debug, PartialEq)]
pub struct PerkEntry {
    /// The rank that it belongs to.
    pub rank: u8,
    /// Those with a higher number come first.
    pub priority: u8,
    /// What it does.
    pub effect: PerkEffect,
}

/// What an entry of a perk does.
#[derive(Clone, Debug, PartialEq)]
pub enum PerkEffect {
    /// It sets the stage of a quest.
    Quest(Option<Link<Any>>, u16),
    /// It gives an ability.
    Ability(Option<Link<Spell>>),
    /// It changes a number, or something else, where the game asks perks about it.
    Change(PerkChange),
}

/// How a perk changes something where the game asks perks about it.
#[derive(Clone, Debug, PartialEq)]
pub struct PerkChange {
    /// The number of the place in the game that asks.
    pub place: u8,
    /// What is done there with `operand`.
    pub operation: Option<PerkOperation>,
    /// When it works. What each list is about, such as the owner of the perk or the target, depends on `place`.
    pub conditions: Vec<Conditions>,
    /// What it works with.
    pub operand: Option<Operand>,
    /// The number by which scripts know it, or 0xffff.
    pub id: u16,
}

/// What a perk does with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it all")]
pub enum PerkOperation {
    Nothing,
    Set,
    Add,
    Multiply,
    AddRange,
    AddActorValueTimes,
    MakePositive,
    MakeNegative,
    AddItems,
    AddChoice,
    SelectSpell,
    SetGraphVariable,
    SetToActorValueTimes,
    MultiplyByActorValueTimes,
    MultiplyByOnePlusActorValueTimes,
    SetText,
}

/// What the operation of a perk works with.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    /// A number.
    Number(f32),
    /// The ends of a range.
    Range(f32, f32),
    /// A leveled list of items.
    Items(Option<Link<Any>>),
    /// Something more that one can do with an object.
    Choice {
        /// What the player sees.
        title: Option<String>,
        /// What happens to the object.
        spell: Option<Link<Spell>>,
        /// Bits that say how it works. What they mean is not known yet.
        flags: u16,
    },
    /// A spell.
    Spell(Option<Link<Spell>>),
    /// The name of a variable of the movements.
    GraphVariable(String),
    /// A text that players see.
    Text(Option<String>),
    /// An actor value, and what it is multiplied by.
    ActorValue(Option<Link<ActorValue>>, f32),
}

impl Default for Perk {
    fn default() -> Self {
        Self {
            title: None,
            description: None,
            is_trait: false,
            level: 0,
            ranks: 1,
            is_playable: true,
            is_hidden: false,
            conditions: Conditions::default(),
            entries: Vec::new(),
            next: None,
            sound: None,
            movie: None,
            current: None,
        }
    }
}

impl PerkEntry {
    /// What the entries of a perk are sorted by: the rank, the priority from the highest on, and the kind.
    pub fn order(&self) -> (u8, Reverse<u8>, u8) {
        let kind = match self.effect {
            PerkEffect::Quest(..) => 0,
            PerkEffect::Ability(_) => 1,
            PerkEffect::Change(_) => 2,
        };
        (self.rank, Reverse(self.priority), kind)
    }

    /// Reads `PRKE`.
    fn read(field: &mut Field<'_>) -> Option<Self> {
        let &[kind, rank, priority] = field.bytes(3)? else { return None };
        let effect = match kind {
            0 => PerkEffect::Quest(None, 0),
            1 => PerkEffect::Ability(None),
            2 => PerkEffect::Change(PerkChange {
                place: 0,
                operation: Some(PerkOperation::Nothing),
                conditions: Vec::new(),
                operand: None,
                id: PerkChange::NO_ID,
            }),
            _ => return None,
        };
        Some(Self { rank, priority, effect })
    }

    /// Reads a field that is about this entry.
    fn read_more(&mut self, field: &mut Field<'_>, conditions: &mut u8) {
        match (&mut self.effect, &field.tag.0) {
            (PerkEffect::Quest(quest, stage), b"DATA") => {
                *quest = field.link();
                field.set(stage);
            }
            (PerkEffect::Ability(ability), b"DATA") => *ability = field.link(),
            (PerkEffect::Change(change), _) => change.read(field, conditions),
            _ => {}
        }
    }
}

impl PerkOperation {
    /// All operations, in the order of their numbers.
    const ALL: [Self; 16] = [
        Self::Nothing,
        Self::Set,
        Self::Add,
        Self::Multiply,
        Self::AddRange,
        Self::AddActorValueTimes,
        Self::MakePositive,
        Self::MakeNegative,
        Self::AddItems,
        Self::AddChoice,
        Self::SelectSpell,
        Self::SetGraphVariable,
        Self::SetToActorValueTimes,
        Self::MultiplyByActorValueTimes,
        Self::MultiplyByOnePlusActorValueTimes,
        Self::SetText,
    ];
}

impl PerkChange {
    /// The `id` of a change that has none.
    pub const NO_ID: u16 = 0xffff;
    /// The first version of the editor's format in which choices have an `id`.
    const HAS_ID: u16 = 35;
    /// The first version in which that has a field of its own.
    const HAS_ID_FIELD: u16 = 127;

    /// Reads a field that is about this change.
    fn read(&mut self, field: &mut Field<'_>, conditions: &mut u8) {
        match &field.tag.0 {
            b"DATA" => {
                let Some(&[place, operation, count]) = field.bytes(3) else { return };
                self.place = place;
                self.operation = PerkOperation::ALL.get(usize::from(operation)).copied();
                self.conditions = vec![Conditions::default(); count.into()];
            }
            b"PRKC" => field.set(conditions),
            b"CTDA" | b"CIS1" | b"CIS2" => {
                if let Some(conditions) = self.conditions.get_mut(usize::from(*conditions)) {
                    conditions.read(field);
                }
            }
            b"EPFT" => {
                self.operand = match field.number::<u8>() {
                    Some(1) => Some(Operand::Number(0.0)),
                    Some(2) => Some(Operand::Range(0.0, 0.0)),
                    Some(3) => Some(Operand::Items(None)),
                    Some(4) => Some(Operand::Choice { title: None, spell: None, flags: 0 }),
                    Some(5) => Some(Operand::Spell(None)),
                    Some(6) => Some(Operand::GraphVariable(String::new())),
                    Some(7) => Some(Operand::Text(None)),
                    Some(8) => Some(Operand::ActorValue(None, 0.0)),
                    _ => return field.reject(),
                };
                self.id = Self::NO_ID;
            }
            b"EPFB" if self.operand.is_some() => field.set(&mut self.id),
            b"EPF2" => {
                if let Some(Operand::Choice { title, .. }) = &mut self.operand {
                    *title = Some(field.translated());
                }
            }
            b"EPF3" => {
                if let Some(Operand::Choice { flags, .. }) = &mut self.operand {
                    field.set(flags);
                    if field.version < Self::HAS_ID {
                        self.id = Self::NO_ID;
                    } else if field.version < Self::HAS_ID_FIELD {
                        field.set(&mut self.id);
                    }
                }
            }
            b"EPFD" => match &mut self.operand {
                Some(Operand::Number(number)) => field.set(number),
                Some(Operand::Range(from, to)) => {
                    field.set(from);
                    field.set(to);
                }
                Some(Operand::Items(items)) => *items = field.link(),
                Some(Operand::Choice { spell, .. } | Operand::Spell(spell)) => *spell = field.link(),
                Some(Operand::GraphVariable(name)) => *name = field.text(),
                Some(Operand::Text(text)) => *text = Some(field.translated()),
                Some(Operand::ActorValue(value, factor)) => {
                    *value = field.link();
                    field.set(factor);
                }
                None => {}
            },
            _ => {}
        }
    }
}

impl Perk {
    /// Puts an entry where it belongs. Gives its place.
    ///
    /// The place among equal ones is that of the original, which depends on how it searches.
    fn add(&mut self, entry: PerkEntry) -> usize {
        let (mut low, mut high) = (0, self.entries.len());
        while low < high {
            // The original's `high` is the last place, not the one after it.
            let middle = usize::midpoint(low, high - 1);
            match entry.order().cmp(&self.entries[middle].order()) {
                Ordering::Greater => low = middle + 1,
                Ordering::Less => high = middle,
                Ordering::Equal => {
                    low = middle;
                    break;
                }
            }
        }
        self.entries.insert(low, entry);
        low
    }
}

impl FormType for Perk {
    const TAG: Tag = Tag(*b"PERK");

    fn read(&mut self, field: &mut Field<'_>) {
        if let Some((entry, conditions)) = &mut self.current {
            if field.tag.0 == *b"PRKF" {
                field.skip();
                self.current = None;
            } else {
                self.entries[*entry].read_more(field, conditions);
            }
            return;
        }
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DESC" => self.description = Some(field.description()),
            b"DATA" => {
                field.set_bool(&mut self.is_trait);
                field.set(&mut self.level);
                field.set(&mut self.ranks);
                // Older versions have only a part of this.
                if field.left() > 0 {
                    field.set_bool(&mut self.is_playable);
                }
                if field.left() > 0 {
                    field.set_bool(&mut self.is_hidden);
                }
            }
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"NNAM" => self.next = field.link(),
            b"SNAM" => self.sound = field.link(),
            b"FNAM" => self.movie = Some(field.text()),
            b"PRKE" => match PerkEntry::read(field) {
                Some(entry) => self.current = Some((self.add(entry), 0)),
                None => field.reject(),
            },
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        for entry in &mut self.entries {
            match &mut entry.effect {
                PerkEffect::Quest(quest, _) => forms.only(quest, &[Quest::TAG]),
                PerkEffect::Change(PerkChange { operand: Some(Operand::Items(items)), .. }) => {
                    forms.only(items, &[LeveledItem::TAG]);
                }
                PerkEffect::Ability(_) | PerkEffect::Change(_) => {}
            }
        }
    }
}
