//! Somebody who fights, as both sides see them: what they have, and every answer that the choice of weapons asks for.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::{
    formulas::Range,
    weapons::{Body, Object, magic::Caster, slots::Slots},
};
use f4_core::random::Random;
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    combat::{CombatChoices, EquipSlot},
    equipment::{Shooting, Weapon, WeaponStats},
    instance::{Assembly, MadeWeapon},
    keyword::Keyword,
};

use super::forms::{EFFECTS, Loaded};

/// Somebody has at most so many places for weapons here.
pub const MOST_SLOTS: usize = 8;

/// What the parts of something change.
#[derive(Clone, Debug)]
pub struct Tweak {
    pub stats: WeaponStats,
    pub shooting: Option<Shooting>,
    pub rating: u16,
}

/// A stack in the inventory.
#[derive(Clone, Copy, Debug)]
pub struct Pile {
    pub object: Object,
    pub count: u32,
    pub flags: u16,
    pub charge: f32,
}

/// The flag of a pile that nobody may take off.
pub const IS_FIXED: u16 = 1 << 3;

/// Everything that changes from one moment to the next.
#[derive(Clone, Debug)]
pub struct Moment {
    /// Makes the answers of this moment differ from those of others.
    pub number: u32,
    pub body: Body,
    pub can_move: bool,
    pub lost: Slots,
    pub extent: f32,
    pub collision_extent: f32,
    pub distance: Range,
    pub needed_range: f32,
    pub range_factor: f32,
    pub sight: f32,
    pub target_range: f32,
    pub range_preference: f32,
    pub is_fleeing: bool,
    pub is_dark: bool,
    pub can_change: bool,
    pub has_drawn: bool,
    pub is_blocking: bool,
    pub is_bashing: bool,
    /// What is in each slot.
    pub held: Vec<(Link<EquipSlot>, Object)>,
}

/// From what magic is paid here: two actor values, and the charge in either hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Payment {
    Value(usize),
    Charge(usize),
}

/// The numbers that actor values have here: two for magic, and the charge of both hands.
pub const VALUES: [u32; 4] = [0xf001, 0xf002, 0xf003, 0xf004];

pub struct Scene {
    pub loaded: &'static Loaded,
    pub seed: u32,
    /// The slots of the race.
    pub slots: Vec<Link<EquipSlot>>,
    pub optional: Vec<Link<EquipSlot>>,
    pub main_slot: Option<Link<EquipSlot>>,
    pub block_slot: Option<Link<EquipSlot>>,
    pub potion_slot: Option<Link<EquipSlot>>,
    /// Where all lights are held.
    pub light_slot: Option<Link<EquipSlot>>,
    pub can_hold_weapons: bool,
    pub unarmed: Link<Any>,
    /// The label of fists that can block.
    pub label: Link<Keyword>,
    pub scale: f32,
    pub style: CombatChoices,
    pub piles: Vec<Pile>,
    pub spells: Vec<Link<Any>>,
    /// What parts change, by the number of the parts.
    pub tweaks: HashMap<u64, Tweak>,
    pub moment: Moment,
    /// What was unlocked or laid down, in order.
    pub log: Vec<String>,
    /// A form that does not exist any more, while a save is read.
    pub lost: Option<FormId>,
    /// How many effects all magic has, while a save is read.
    pub effects: u32,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

/// Puts a scene up.
pub fn set(scene: Scene) {
    *SCENE.lock().unwrap_or_else(PoisonError::into_inner) = Some(scene);
}

/// Does something with the scene that is up.
pub fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    action(SCENE.lock().unwrap_or_else(PoisonError::into_inner).as_mut().expect("a scene is up"))
}

/// What magic does for somebody here.
pub struct Worth {
    pub caster: Caster,
    pub effect: usize,
    pub duration: f32,
    pub magnitude: f32,
    pub score: f32,
}

impl Scene {
    /// A random number that depends on nothing but the question.
    fn dice(&self, question: impl Hash) -> Random {
        let mut hasher = DefaultHasher::new();
        (self.seed, question).hash(&mut hasher);
        Random::new(hasher.finish() as u32)
    }

    pub fn forms(&self) -> &'static Forms {
        &self.loaded.forms
    }

    /// A weapon with its parts.
    pub fn weapon(&self, object: Object) -> Option<MadeWeapon<'static>> {
        let form: &'static Form<Weapon> = self.forms().weapons.get(object.form.id)?;
        let mut made = MadeWeapon::new(form, &Assembly::default(), self.forms());
        if let Some(tweak) = object.parts.and_then(|parts| self.tweaks.get(&parts)) {
            made.stats = tweak.stats;
            made.shooting = tweak.shooting;
        }
        Some(made)
    }

    pub fn rating(&self, armor: Object) -> u16 {
        match object_tweak(self, armor) {
            Some(tweak) => tweak.rating,
            None => self.forms().armor.get(armor.form.id).map_or(0, |armor| armor.data.rating),
        }
    }

    /// The magic that the record of a staff names, whether it works in a staff or not, or the thing itself.
    pub fn magic_in(&self, object: FormId) -> FormId {
        self.forms()
            .weapons
            .get(object)
            .map_or(object, |staff| staff.data.equipment.enchantment.map_or(FormId(0), |enchantment| enchantment.id))
    }

    pub fn can_use(&self, weapon: FormId) -> bool {
        self.dice(("use", weapon)).below(8) != 0
    }

    pub fn is_shield(&self, armor: FormId) -> bool {
        self.dice(("shield", armor)).below(4) != 0
    }

    pub fn is_needed(&self, form: FormId) -> bool {
        self.dice(("quest", form)).below(3) == 0
    }

    pub fn knows_enough(&self, spell: FormId) -> bool {
        self.dice(("skill", spell)).below(4) != 0
    }

    /// How much an attack hurts. Some weapons are as good as others.
    pub fn damage(&self, object: Object, ammo: FormId) -> f32 {
        let mut dice = self.dice(("damage", object.form.id, object.parts, ammo, self.moment.number / 3));
        if self.dice(("alike", object.form.id)).below(3) == 0 {
            // All of a kind are so nearly the same that their order counts as well.
            return 20.0 + dice.below(5) as f32 * 1e-4;
        }
        match dice.below(6) {
            0 => 0.0,
            1 => 10.0,
            _ => dice.between(0.0, 80.0),
        }
    }

    pub fn damage_per_second(&self, object: Object, ammo: FormId, target: bool) -> f32 {
        self.dice(("dps", object.form.id, object.parts, ammo, target)).between(0.0, 100.0)
    }

    pub fn blocking_skill(&self) -> f32 {
        self.dice(("block", self.moment.number)).between(0.0, 200.0)
    }

    pub fn charge_cost(&self, enchantment: FormId) -> f32 {
        let mut dice = self.dice(("charge", enchantment));
        if dice.below(3) == 0 { 0.0 } else { dice.between(1.0, 50.0) }
    }

    /// What magic does for somebody, or nothing.
    pub fn worth(&self, magic: FormId) -> Option<Worth> {
        if magic == FormId(0) {
            return None;
        }
        let mut dice = self.dice(("magic", magic));
        let mut now = self.dice(("magic now", magic, self.moment.number / 4));
        if now.below(8) == 0 {
            return None;
        }
        let duration = [0.0, 5.0, 10.0, 30.0, 60.0][dice.below(5) as usize];
        // Those that heal and those that protect are for the same places, and come one after the other.
        const RIVALS: [Caster; 3] = [Caster::Restore, Caster::Ward, Caster::Offensive];
        let all: &[Caster] = if dice.below(3) == 0 { &RIVALS } else { &Caster::ALL };
        Some(Worth {
            caster: all[dice.below(all.len() as u32) as usize],
            effect: dice.below(EFFECTS as u32) as usize,
            duration,
            magnitude: dice.between(0.0, 100.0),
            score: now.between(0.0, 60.0),
        })
    }

    pub fn cost(&self, magic: FormId) -> f32 {
        let mut dice = self.dice(("cost", magic));
        if dice.below(4) == 0 { 0.0 } else { dice.between(1.0, 60.0) }
    }

    /// From what magic is paid that is cast from a place. Nothing only if it is free, as the original needs something
    /// that has a price to be paid from somewhere.
    pub fn payment(&self, magic: FormId, source: usize) -> Option<Payment> {
        let mut dice = self.dice(("payment", magic));
        match dice.below(6) {
            0 if self.cost(magic) == 0.0 => None,
            1 | 2 => Some(Payment::Charge(source % 2)),
            _ => Some(Payment::Value(dice.below(2) as usize)),
        }
    }

    /// The place of a slot in the race, from which magic is cast.
    pub fn source(&self, slot: FormId) -> usize {
        self.slots.iter().position(|other| other.id == slot).unwrap_or(0)
    }

    pub fn value(&self, value: u32) -> f32 {
        // Often enough for one thing, but not for two.
        self.dice(("value", value, self.moment.number)).between(0.0, 90.0)
    }

    pub fn permanent_value(&self, value: u32) -> f32 {
        self.dice(("permanent", value)).between(0.0, 150.0)
    }

    pub fn recovery(&self, value: u32) -> f32 {
        self.dice(("recovery", value, self.moment.number)).between(0.0, 10.0)
    }

    pub fn should_cast(&mut self, form: FormId, slot: FormId, ranges: [f32; 2], best: u32, score: f32) -> bool {
        self.log.push(format!("asked for {form} in {slot} with {ranges:?}, {best} and {score}"));
        self.dice(("cast", form, slot, self.moment.number)).below(4) != 0
    }

    pub fn attacks_with(&self, source: usize) -> bool {
        self.dice(("attack", source, self.moment.number)).below(3) == 0
    }

    pub fn casts_with(&self, source: usize) -> bool {
        self.dice(("casting", source, self.moment.number)).below(3) == 0
    }

    /// What is held in a slot.
    pub fn held_in(&self, slot: FormId) -> Option<Object> {
        self.moment.held.iter().find(|(other, _)| other.id == slot).map(|&(_, object)| object)
    }
}

fn object_tweak(scene: &Scene, object: Object) -> Option<&Tweak> {
    object.parts.and_then(|parts| scene.tweaks.get(&parts))
}

impl Moment {
    /// A moment, in which `slots` can be lost.
    pub fn new(number: u32, random: &mut Random, slots: usize) -> Self {
        let mut one_in = |count: u32| random.below(count) == 0;
        let body = if one_in(12) {
            Body::Dead
        } else if one_in(8) {
            Body::KnockedDown
        } else if one_in(6) {
            Body::Invisible
        } else {
            Body::Able
        };
        let can_move = !one_in(4);
        let is_fleeing = one_in(8);
        let is_dark = one_in(2);
        let can_change = !one_in(5);
        let has_drawn = !one_in(4);
        let [is_blocking, is_bashing] = [one_in(4), one_in(4)];
        let lost = (0..slots).filter(|_| one_in(8)).fold(Slots::empty(), |lost, slot| lost | Slots::at(slot));
        let has_no_target = one_in(15);
        let needs_range = one_in(3);
        let farthest = [400.0, 5_000.0][random.below(2) as usize];
        let near = random.between(0.0, farthest);
        let extent = random.between(0.0, 120.0);
        Self {
            number,
            body,
            can_move,
            lost,
            extent,
            collision_extent: extent + random.between(-20.0, 60.0),
            distance: if has_no_target {
                Range::default()
            } else {
                Range { min: near, max: near + random.between(0.0, 300.0) }
            },
            needed_range: if needs_range { random.between(0.0, 3_000.0) } else { 0.0 },
            range_factor: random.between(0.3, 2.0),
            sight: random.between(0.0, 4_000.0),
            target_range: random.between(0.0, 1_500.0),
            range_preference: random.between(0.5, 4.0),
            is_fleeing,
            is_dark,
            can_change,
            has_drawn,
            is_blocking,
            is_bashing,
            held: Vec::new(),
        }
    }
}
