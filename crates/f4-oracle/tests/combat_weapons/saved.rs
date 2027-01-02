//! What a save says about somebody's weapons, read by nothing but the layout, so that both sides can be compared.

use std::{cell::RefCell, collections::HashMap};

use f4_ai::combat::{
    controller::{Class, KeptKey, Loaded, Saved, Thing, Things},
    weapons::{Holdings, LoadedWeapons, Object, Rules, Weapons},
};
use f4_ai::packages::places::Space;
use f4_formats::Result;
use f4_forms::{Any, FormId, Link};
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use slotmap::SlotMap;

use super::{buffers::numbers, scene::scene};

/// An item: its class, what it is, its score, where it is held, its marks, and the rest.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenItem {
    pub class: u32,
    pub object: (FormId, u32),
    pub score: f32,
    pub slot: (FormId, u16, u16),
    pub marks: u32,
    pub ammo: Option<FormId>,
    pub numbers: Vec<f32>,
    pub effect: Option<u32>,
}

/// A whole save. Items are named by the order in which they come up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub items: Vec<SeenItem>,
    pub numbers: Vec<f32>,
    pub forbidden: u32,
    pub slots: [u16; 2],
    pub timer: [f32; 2],
    pub marks: u16,
    pub lists: Vec<Vec<usize>>,
    pub sets: Vec<(Vec<usize>, u16, Vec<f32>)>,
    pub equipped: Vec<(usize, f32)>,
    pub guns: Vec<(FormId, u32)>,
    pub ammo: Vec<FormId>,
    pub counts: Vec<((FormId, u32), u32)>,
    pub fixed: Vec<(FormId, u32)>,
}

struct Eye<'a> {
    reader: Reader<'a>,
    known: HashMap<u64, usize>,
    items: Vec<SeenItem>,
}

impl Eye<'_> {
    fn object(&mut self) -> Result<(FormId, u32)> {
        Ok((self.reader.form()?, self.reader.read()?))
    }

    fn item(&mut self) -> Result<usize> {
        let number: u64 = self.reader.read()?;
        assert_ne!(number, 0, "there is always an item");
        if number & 1 == 0 {
            return Ok(self.known[&number]);
        }
        let class: u32 = self.reader.read()?;
        let object = self.object()?;
        let score = self.reader.read()?;
        let slot = (self.reader.form()?, self.reader.read()?, self.reader.read()?);
        let marks = self.reader.read()?;
        let is = |names: &[&str]| names.iter().any(|name| Class::named(name).0 == class);
        let (mut ammo, mut effect) = (None, None);
        let numbers = if is(&[
            "CombatInventoryItemMelee",
            "CombatInventoryItemShield",
            "CombatInventoryItemOneHandedBlock",
            "CombatInventoryItemTorch",
        ]) {
            self.reader.read::<[f32; 1]>()?.to_vec()
        } else if is(&["CombatInventoryItemRanged", "CombatInventoryItemThrown", "CombatInventoryItemGrenade"]) {
            ammo = Some(self.reader.form()?);
            self.reader.read::<[f32; 3]>()?.to_vec()
        } else {
            let numbers = self.reader.read::<[f32; 5]>()?.to_vec();
            effect = Some(self.reader.read()?);
            numbers
        };
        self.known.insert(number & !1, self.items.len());
        self.items.push(SeenItem { class, object, score, slot, marks, ammo, numbers, effect });
        Ok(self.items.len() - 1)
    }

    fn all<T>(&mut self, mut one: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        (0..self.reader.count()?).map(|_| one(self)).collect()
    }
}

impl Seen {
    /// Reads a save.
    pub fn new(data: &[u8], version: u8) -> Self {
        let numbers = numbers(|numbers| numbers.clone());
        let mut eye = Eye { reader: Reader::new(data, &numbers, version), known: HashMap::new(), items: Vec::new() };
        let mut seen = Self::read(&mut eye).unwrap();
        seen.items = eye.items;
        eye.reader.finish().unwrap();
        // The original keeps these in the order of a table that depends on addresses.
        seen.counts.sort();
        seen
    }

    /// Without what does not exist. The original keeps places for it until it takes stock the next time.
    pub fn without_nothing(mut self) -> Self {
        let exists = |object: &(FormId, u32)| object.0 != FormId(0);
        self.guns.retain(exists);
        self.ammo.retain(|ammo| *ammo != FormId(0));
        self.counts.retain(|(object, _)| exists(object));
        self.fixed.retain(exists);
        self
    }

    fn read(eye: &mut Eye<'_>) -> Result<Self> {
        Ok(Self {
            items: Vec::new(),
            numbers: eye.reader.read::<[f32; 12]>()?.to_vec(),
            forbidden: eye.reader.read()?,
            slots: eye.reader.read()?,
            timer: eye.reader.read()?,
            marks: eye.reader.read()?,
            lists: (0..7).map(|_| eye.all(Eye::item)).collect::<Result<_>>()?,
            sets: (0..2)
                .map(|_| {
                    let items = eye.all(Eye::item)?;
                    Ok((items, eye.reader.read()?, eye.reader.read::<[f32; 4]>()?.to_vec()))
                })
                .collect::<Result<_>>()?,
            equipped: eye.all(|eye| Ok((eye.item()?, eye.reader.read()?)))?,
            guns: eye.all(Eye::object)?,
            ammo: eye.all(|eye| eye.reader.form())?,
            counts: eye.all(|eye| Ok((eye.object()?, eye.reader.read()?)))?,
            fixed: eye.all(Eye::object)?,
        })
    }
}

/// Who has the weapons while they are saved and loaded.
struct Owner<'a> {
    weapons: RefCell<&'a mut Weapons>,
    keys: &'a mut SlotMap<KeptKey, ()>,
}

fn key(thing: Thing) -> KeptKey {
    let Thing::Kept(key) = thing else { panic!("only items are here") };
    key
}

impl Things for Owner<'_> {
    fn id(&self, _: ReferenceKey) -> FormId {
        FormId(0)
    }
    fn reference(&self, _: FormId) -> Option<ReferenceKey> {
        None
    }
    fn actor(&self, _: FormId) -> Option<ActorKey> {
        None
    }
    fn space(&self, _: FormId) -> Option<Space> {
        None
    }
    fn class(&self, thing: Thing) -> Class {
        self.weapons.borrow().class(key(thing)).unwrap()
    }
    fn save(&self, thing: Thing, _: &mut Saved, _: Clock, writer: &mut Writer<'_>) {
        self.weapons.borrow().save_item(key(thing), self, writer);
    }
    fn create(&mut self, class: Class) -> Option<Thing> {
        let key = self.keys.insert(());
        self.weapons.borrow_mut().create(key, class).then_some(Thing::Kept(key))
    }
    fn load(&mut self, thing: Thing, _: &mut Loaded, _: Clock, reader: &mut Reader<'_>) -> Result<()> {
        self.weapons.borrow_mut().load_item(key(thing), &Stacks, |_| scene(|scene| scene.effects), reader)
    }
}

/// Finds stacks in the scene.
struct Stacks;

impl Holdings for Stacks {
    fn stack(&self, object: Object) -> Option<u32> {
        scene(|scene| scene.stack(object))
    }
    fn parts(&self, form: Link<Any>, stack: u32) -> Option<u64> {
        scene(|scene| scene.parts_of_stack(form.id, stack))
    }
    fn exists(&self, form: Link<Any>) -> bool {
        scene(|scene| scene.lost != Some(form.id) && scene.forms().type_of(form.id).is_some())
    }
}

impl Holdings for Owner<'_> {
    fn stack(&self, object: Object) -> Option<u32> {
        Stacks.stack(object)
    }
    fn parts(&self, form: Link<Any>, stack: u32) -> Option<u64> {
        Stacks.parts(form, stack)
    }
    fn exists(&self, form: Link<Any>) -> bool {
        Stacks.exists(form)
    }
}

/// What ours writes.
pub fn save(weapons: &mut Weapons, keys: &mut SlotMap<KeptKey, ()>, clock: Clock) -> Vec<u8> {
    let whole = weapons.clone();
    let owner = Owner { weapons: RefCell::new(weapons), keys };
    numbers(|numbers| {
        let mut list = numbers.clone();
        let mut writer = Writer::new(&mut list);
        whole.save(&mut Saved::default(), &owner, clock, &mut writer);
        let data = writer.finish();
        *numbers = list;
        data
    })
}

/// Lets ours read a save.
pub fn load(data: &[u8], version: u8, keys: &mut SlotMap<KeptKey, ()>, rules: &Rules, clock: Clock) -> Weapons {
    let mut weapons = Weapons::new(rules, clock);
    let numbers = numbers(|numbers| numbers.clone());
    let mut reader = Reader::new(data, &numbers, version);
    let mut owner = Owner { weapons: RefCell::new(&mut weapons), keys };
    let rest = LoadedWeapons::load(&mut Loaded::default(), &mut owner, clock, &mut reader).unwrap();
    reader.finish().unwrap();
    weapons.take_loaded(rest);
    weapons
}
