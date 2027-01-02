//! The weapons of somebody in saves.
//!
//! Each item is a [thing](crate::combat::controller::Things) that is written where it comes up first. Whoever owns the
//! things knows that an item belongs to [`Weapons`] and passes it on: [`Weapons::class`], [`Weapons::save_item`],
//! [`Weapons::create`] and [`Weapons::load_item`].

use f4_formats::{Error, Result};
use f4_forms::{Any, Link};
use f4_save::{Reader, Writer};
use f4_world::time::Clock;
use slotmap::SecondaryMap;

use super::{
    Category, Equipment, Equipped, Gun, Hand, Item, Kind, Object, Ranges, Shot, Use, Weapons,
    magic::Magic,
    slots::{Place, Slots},
};
use crate::{
    combat::{
        board::{load_time, load_timer, save_time, save_timer},
        controller::{Class, KeptKey, Loaded, Saved, Thing, Things},
        formulas::Range,
    },
    packages::places::saves::{load_count, load_link, save_count, save_link},
};

/// Says how things are found again that somebody has.
pub trait Holdings {
    /// The number of the stack that has these parts, among the stacks of its kind.
    fn stack(&self, object: Object) -> Option<u32>;
    /// The number of the parts of a stack.
    fn parts(&self, form: Link<Any>, stack: u32) -> Option<u64>;
    /// Whether a form still exists.
    fn exists(&self, form: Link<Any>) -> bool;
}

/// Stands for no stack.
const NO_STACK: u32 = u32::MAX;
/// Since this version, saves have the places of what is fixed.
const HAS_FIXED_SLOTS: u8 = 0x33;

impl Use {
    fn class(&self) -> Class {
        Class::named(match self {
            Self::Near(Hand::Weapon, _) => "CombatInventoryItemMelee",
            Self::Near(Hand::Shield, _) => "CombatInventoryItemShield",
            Self::Near(Hand::WeaponBlock, _) => "CombatInventoryItemOneHandedBlock",
            Self::Near(Hand::Torch, _) => "CombatInventoryItemTorch",
            Self::Far(Gun { shot: Shot::Fired, .. }) => "CombatInventoryItemRanged",
            Self::Far(Gun { shot: Shot::Thrown, .. }) => "CombatInventoryItemThrown",
            Self::Far(Gun { shot: Shot::Grenade, .. }) => "CombatInventoryItemGrenade",
            Self::Magic(magic) => return magic.class(),
        })
    }

    /// The use with nothing in it that belongs to a class.
    fn of_class(class: Class) -> Option<Self> {
        let near = [Hand::Weapon, Hand::Shield, Hand::WeaponBlock, Hand::Torch].map(|hand| Self::Near(hand, 0.0));
        let far = [Shot::Fired, Shot::Thrown, Shot::Grenade]
            .map(|shot| Self::Far(Gun { shot, ammo: None, range: Range::default(), optimal: 0.0 }));
        let plain = near.into_iter().chain(far).find(|usage| usage.class() == class);
        plain.or_else(|| Magic::of_class(class).map(Self::Magic))
    }
}

impl Weapons {
    /// What class an item has in saves.
    pub fn class(&self, item: KeptKey) -> Option<Class> {
        Some(self.items.get(item)?.usage.class())
    }

    /// Makes an item of a class with nothing in it. Says whether it is a class of items.
    pub fn create(&mut self, key: KeptKey, class: Class) -> bool {
        let Some(usage) = Use::of_class(class) else { return false };
        let item = Item {
            object: None,
            score: 0.0,
            place: Place::default(),
            usage,
            category: Category::Offensive,
            roles: [None; 2],
        };
        self.items.insert(key, item);
        true
    }

    /// Writes what is in an item.
    pub fn save_item(&self, key: KeptKey, holdings: &impl Holdings, writer: &mut Writer<'_>) {
        let Some(item) = self.items.get(key) else { return };
        save_object(item.object, holdings, writer);
        writer.bytes(item.score.to_le_bytes());
        save_link(item.place.slot.map(|slot| Link::new(slot.id)), writer);
        writer.bytes(item.place.used.bits().to_le_bytes());
        writer.bytes(item.place.required.bits().to_le_bytes());
        let [first, second] = item.roles.map(|role| role.map_or(0, |kind| kind as u32));
        let marks = item.category as u32 | (item.kind() as u32) << 4 | first << 8 | second << 12;
        writer.bytes(marks.to_le_bytes());
        match &item.usage {
            Use::Near(_, reach) => writer.bytes(reach.to_le_bytes()),
            Use::Far(gun) => {
                save_link(gun.ammo.map(|ammo| Link::new(ammo.id)), writer);
                save_range(gun.range, writer);
                writer.bytes(gun.optimal.to_le_bytes());
            }
            Use::Magic(magic) => {
                save_range(magic.range, writer);
                save_numbers(&[magic.duration, magic.magnitude, magic.cost], writer);
                writer.bytes(magic.effect.unwrap_or(u32::MAX).to_le_bytes());
            }
        }
    }

    /// Reads what [`save_item`](Self::save_item) wrote. `effects` says how many effects magic has now.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load_item(
        &mut self,
        key: KeptKey,
        holdings: &impl Holdings,
        effects: impl Fn(Object) -> u32,
        reader: &mut Reader<'_>,
    ) -> Result<()> {
        let Some(item) = self.items.get_mut(key) else { return Err(invalid("there is no such item")) };
        item.object = load_object(holdings, reader)?;
        item.score = reader.read()?;
        item.place = Place {
            slot: load_existing(holdings, reader)?.map(|slot| Link::new(slot.id)),
            used: Slots::from_bits_retain(reader.read()?),
            required: Slots::from_bits_retain(reader.read()?),
        };
        let marks: u32 = reader.read()?;
        let part = |place: u32| marks >> place & 0xf;
        item.category = *Category::ALL.get(part(0) as usize).ok_or_else(|| invalid("an item has no category"))?;
        item.roles = [8, 12].map(|place| Kind::from_number(part(place)));
        match &mut item.usage {
            Use::Near(_, reach) => *reach = reader.read()?,
            Use::Far(gun) => {
                gun.ammo = load_existing(holdings, reader)?.map(|ammo| Link::new(ammo.id));
                gun.range = load_range(reader)?;
                gun.optimal = reader.read()?;
            }
            Use::Magic(magic) => {
                magic.range = load_range(reader)?;
                [magic.duration, magic.magnitude, magic.cost] = reader.read()?;
                let effect: u32 = reader.read()?;
                magic.effect = item.object.filter(|&object| effect < effects(object)).map(|_| effect);
            }
        }
        Ok(())
    }

    /// Writes everything that somebody knows of their weapons.
    pub fn save(&self, saved: &mut Saved, things: &(impl Things + Holdings), clock: Clock, writer: &mut Writer<'_>) {
        save_numbers(&self.ranges.numbers(), writer);
        writer.bytes(self.forbidden.to_le_bytes());
        writer.bytes(self.healthy.bits().to_le_bytes());
        writer.bytes(self.fixed_slots.bits().to_le_bytes());
        save_timer(self.timer, clock, writer);
        writer.bytes((u16::from(self.is_outdated) | u16::from(self.can_move) << 1).to_le_bytes());

        for list in &self.by_category {
            save_items(list, saved, things, clock, writer);
        }
        for set in [&self.wanted, &self.current] {
            save_items(&set.items, saved, things, clock, writer);
            writer.bytes(set.slots.bits().to_le_bytes());
            save_numbers(&[set.score, set.max_range, set.optimal_range, set.least_range], writer);
        }
        save_count(self.equipped.len(), writer);
        for equipped in &self.equipped {
            saved.save(Some(Thing::Kept(equipped.item)), things, clock, writer);
            save_time(equipped.since, clock, writer);
        }
        save_count(self.guns.len(), writer);
        self.guns.iter().for_each(|&gun| save_object(Some(gun), things, writer));
        save_count(self.ammo.len(), writer);
        self.ammo.iter().for_each(|&ammo| save_link(Some(ammo), writer));
        save_count(self.counts.len(), writer);
        for &(object, count) in &self.counts {
            save_object(Some(object), things, writer);
            writer.bytes(count.to_le_bytes());
        }
        save_count(self.fixed.len(), writer);
        self.fixed.iter().for_each(|&object| save_object(Some(object), things, writer));
    }
}

/// What a save has of the weapons of somebody beside the items themselves.
///
/// Items go into the [`Weapons`] that the owner of all things has. So this is read first, and then
/// [put there](Weapons::take_loaded) as well.
#[derive(Clone, Debug)]
pub struct LoadedWeapons(Weapons);

impl LoadedWeapons {
    /// Reads what [`Weapons::save`] wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        loaded: &mut Loaded,
        things: &mut (impl Things + Holdings),
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        let ranges = Ranges::from_numbers(reader.read()?);
        let forbidden = reader.read()?;
        let healthy = Slots::from_bits_retain(reader.read()?);
        let fixed_slots = if reader.version() >= HAS_FIXED_SLOTS { reader.read()? } else { 0 };
        let timer = load_timer(clock, reader)?;
        let marks: u16 = reader.read()?;

        let mut by_category: [Vec<KeptKey>; 7] = Default::default();
        for list in &mut by_category {
            *list = load_items(loaded, things, clock, reader)?;
        }
        let wanted = load_set(loaded, things, clock, reader)?;
        let current = load_set(loaded, things, clock, reader)?;
        let mut equipped = Vec::new();
        for _ in 0..load_count(reader)? {
            let item = load_kept(loaded, things, clock, reader)?;
            let since = load_time(clock, reader)?;
            equipped.extend(item.map(|item| Equipped { item, since }));
        }
        let guns = load_objects(things, reader)?;
        let mut ammo = Vec::new();
        for _ in 0..load_count(reader)? {
            ammo.extend(load_existing(things, reader)?);
        }
        let mut counts = Vec::new();
        for _ in 0..load_count(reader)? {
            let object = load_object(things, reader)?;
            let count = reader.read()?;
            counts.extend(object.map(|object| (object, count)));
        }
        let fixed = load_objects(things, reader)?;
        Ok(Self(Weapons {
            items: SecondaryMap::new(),
            by_category,
            guns,
            ammo,
            counts,
            fixed,
            wanted,
            current,
            equipped,
            timer,
            ranges,
            forbidden,
            healthy,
            fixed_slots: Slots::from_bits_retain(fixed_slots),
            is_outdated: marks & 1 != 0,
            can_move: marks & 2 != 0,
        }))
    }
}

impl Weapons {
    /// Takes in what a save has beside the items. Those that lack something are left out.
    pub fn take_loaded(&mut self, LoadedWeapons(mut loaded): LoadedWeapons) {
        let items = std::mem::take(&mut self.items);
        let is_whole = |key: &KeptKey| items.get(*key).is_some_and(Item::is_whole);
        loaded.by_category.iter_mut().for_each(|list| list.retain(is_whole));
        loaded.wanted.items.retain(is_whole);
        loaded.current.items.retain(is_whole);
        loaded.equipped.retain(|equipped| items.contains_key(equipped.item));
        *self = Self { items, ..loaded };
    }
}

impl Ranges {
    /// The numbers in the order of saves.
    fn numbers(&self) -> [f32; 12] {
        let Self { max, optimal, extent, collision_extent, target, .. } = *self;
        let Self { farthest, farthest_optimal, needed, factor, sight, .. } = *self;
        let Range { min, max: best_max } = optimal;
        let Range { min: nearest, max: widest } = target;
        [
            max,
            min,
            best_max,
            extent,
            collision_extent,
            nearest,
            widest,
            farthest,
            farthest_optimal,
            needed,
            factor,
            sight,
        ]
    }

    fn from_numbers(numbers: [f32; 12]) -> Self {
        let [max, optimal_min, optimal_max, extent, collision_extent, target_min, target_max, rest @ ..] = numbers;
        let [farthest, farthest_optimal, needed, factor, sight] = rest;
        Self {
            max,
            optimal: Range { min: optimal_min, max: optimal_max },
            extent,
            collision_extent,
            target: Range { min: target_min, max: target_max },
            farthest,
            farthest_optimal,
            needed,
            factor,
            sight,
        }
    }
}

fn save_numbers(numbers: &[f32], writer: &mut Writer<'_>) {
    numbers.iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

fn save_range(range: Range, writer: &mut Writer<'_>) {
    save_numbers(&[range.min, range.max], writer);
}

fn load_range(reader: &mut Reader<'_>) -> Result<Range> {
    let [min, max] = reader.read()?;
    Ok(Range { min, max })
}

pub(in crate::combat) fn save_object(object: Option<Object>, holdings: &impl Holdings, writer: &mut Writer<'_>) {
    save_link(object.map(|object| object.form), writer);
    let stack = object.filter(|object| object.parts.is_some()).and_then(|object| holdings.stack(object));
    writer.bytes(stack.unwrap_or(NO_STACK).to_le_bytes());
}

/// Reads something that somebody has. Nothing if there is no such form any more.
pub(in crate::combat) fn load_object(holdings: &impl Holdings, reader: &mut Reader<'_>) -> Result<Option<Object>> {
    let form = load_existing(holdings, reader)?;
    let stack = Some(reader.read()?).filter(|stack| *stack != NO_STACK);
    Ok(form.map(|form| Object { form, parts: stack.and_then(|stack| holdings.parts(form, stack)) }))
}

fn load_objects(holdings: &impl Holdings, reader: &mut Reader<'_>) -> Result<Vec<Object>> {
    let mut objects = Vec::new();
    for _ in 0..load_count(reader)? {
        objects.extend(load_object(holdings, reader)?);
    }
    Ok(objects)
}

fn load_existing(holdings: &impl Holdings, reader: &mut Reader<'_>) -> Result<Option<Link<Any>>> {
    Ok(load_link(reader)?.filter(|form| holdings.exists(*form)))
}

fn save_items(items: &[KeptKey], saved: &mut Saved, things: &impl Things, clock: Clock, writer: &mut Writer<'_>) {
    save_count(items.len(), writer);
    items.iter().for_each(|&item| saved.save(Some(Thing::Kept(item)), things, clock, writer));
}

fn load_items(
    loaded: &mut Loaded,
    things: &mut impl Things,
    clock: Clock,
    reader: &mut Reader<'_>,
) -> Result<Vec<KeptKey>> {
    let mut items = Vec::new();
    for _ in 0..load_count(reader)? {
        items.extend(load_kept(loaded, things, clock, reader)?);
    }
    Ok(items)
}

fn load_kept(
    loaded: &mut Loaded,
    things: &mut impl Things,
    clock: Clock,
    reader: &mut Reader<'_>,
) -> Result<Option<KeptKey>> {
    match loaded.load(things, clock, reader)? {
        None => Ok(None),
        Some(Thing::Kept(key)) => Ok(Some(key)),
        Some(_) => Err(invalid("somebody has something among their weapons that does not belong there")),
    }
}

fn load_set(loaded: &mut Loaded, things: &mut impl Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Equipment> {
    let items = load_items(loaded, things, clock, reader)?;
    let slots = Slots::from_bits_retain(reader.read()?);
    let [score, max_range, optimal_range, least_range] = reader.read()?;
    Ok(Equipment { items, score, max_range, optimal_range, least_range, slots })
}

fn invalid(problem: &str) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.to_owned() }
}
