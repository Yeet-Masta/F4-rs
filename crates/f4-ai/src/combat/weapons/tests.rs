//! What can be worked out by hand, without the game.

use f4_formats::plugin::Header;
use f4_forms::{
    Any, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::{CombatChoices, EquipSlot},
    equipment::{Ammo, Shooting, Weapon, WeaponKind, WeaponStats},
    instance::{Assembly, MadeWeapon},
    keyword::Keyword,
    load_order::{Plugin, Slot},
};
use f4_world::{ActorKey, time::Clock};
use slotmap::SlotMap;

use super::{
    Appraisal, Body, Category, Item, Kind, Object, Price, Rules, Situation, Stack, Weapons, Wielder,
    magic::{Caster, Magic, Vessel},
    rating::{AttackRates, UseRanges},
    slots::{Hands, Slots},
};
use crate::combat::{controller::KeptKey, formulas::Range, magic::Arms};

const RIGHT: u32 = 0x801;
const LEFT: u32 = 0x802;
/// Both hands at once.
const BOTH: u32 = 0x803;
/// One of both hands.
const EITHER: u32 = 0x804;
const BULLETS: u32 = 0x810;
const BULLET: u32 = 0x811;
const FISTS: u32 = 0x820;
const KNIFE: u32 = 0x821;
const RIFLE: u32 = 0x822;
const PISTOL: u32 = 0x823;

fn link<T>(number: u32) -> Link<T> {
    Link::new(FormId(number))
}

/// A record with the version of the game's.
fn record(tag: [u8; 4], id: u32, fields: &[(&[u8; 4], &[u32])]) -> Vec<u8> {
    let numbers = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
    let field = |&(tag, contents): &(&[u8; 4], &[u32])| {
        [&tag[..], &(contents.len() as u16 * 4).to_le_bytes(), &numbers(contents)].concat()
    };
    let data: Vec<u8> = fields.iter().flat_map(field).collect();
    [&tag[..], &numbers(&[data.len() as u32, 0, id, 0, 131]), &data].concat()
}

fn forms() -> Forms {
    let bullet = [0, 0.0_f32.to_bits(), 9_000.0_f32.to_bits(), 5_000.0_f32.to_bits()];
    let records = [
        record(*b"TES4", 0, &[]),
        record(*b"EQUP", RIGHT, &[]),
        record(*b"EQUP", LEFT, &[]),
        record(*b"EQUP", BOTH, &[(b"PNAM", &[RIGHT, LEFT]), (b"DATA", &[1])]),
        record(*b"EQUP", EITHER, &[(b"PNAM", &[RIGHT, LEFT]), (b"DATA", &[0])]),
        record(*b"PROJ", BULLET, &[(b"DNAM", &bullet)]),
        record(*b"AMMO", BULLETS, &[(b"DNAM", &[BULLET, 0, 0, 0])]),
        record(*b"WEAP", FISTS, &[]),
        record(*b"WEAP", KNIFE, &[]),
        record(*b"WEAP", RIFLE, &[]),
        record(*b"WEAP", PISTOL, &[]),
    ];
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &records.concat(), None).unwrap();
    forms
}

/// How the weapons here fight.
fn stats(weapon: u32) -> WeaponStats {
    let (kind, damage, ammo) = match weapon {
        FISTS => (WeaponKind::HandToHand, 1, None),
        KNIFE => (WeaponKind::Dagger, 30, None),
        _ => (WeaponKind::Gun, 20, Some(link(BULLETS))),
    };
    WeaponStats {
        kind: Some(kind),
        ammo,
        damage,
        speed: 1.0,
        reload_speed: 1.0,
        reach: 1.0,
        attack_seconds: 1.0,
        capacity: 1,
        out_of_range_factor: 0.5,
        range: [500.0, 1_000.0],
        ..WeaponStats::default()
    }
}

/// Somebody with everything that they have, and where their target is.
struct Somebody {
    forms: Forms,
    slots: Vec<Link<EquipSlot>>,
    keys: SlotMap<KeptKey, ()>,
    things: Vec<(u32, u32)>,
    fixed: Option<u32>,
    situation: Situation,
    held: Vec<(u32, u32)>,
    is_fleeing: bool,
    log: Vec<String>,
}

impl Somebody {
    /// The target is so far away.
    fn new(things: &[u32], distance: f32) -> Self {
        Self {
            forms: forms(),
            slots: vec![link(RIGHT), link(LEFT)],
            keys: SlotMap::with_key(),
            things: things.iter().map(|&thing| (thing, 1)).collect(),
            fixed: None,
            situation: Situation {
                can_move: true,
                extent: 50.0,
                collision_extent: 60.0,
                distance: Range { min: distance, max: distance },
                range_factor: 1.0,
                range_preference: 1.0,
                ..Situation::default()
            },
            held: Vec::new(),
            is_fleeing: false,
            log: Vec::new(),
        }
    }

    fn with_distance(mut self, distance: f32) -> Self {
        self.situation.distance = Range { min: distance, max: distance };
        self
    }
}

impl Wielder for Somebody {
    fn new_key(&mut self) -> KeptKey {
        self.keys.insert(())
    }
    fn drop_key(&mut self, key: KeptKey) {
        self.keys.remove(key).expect("the key of an item");
    }
    fn forms(&self) -> &Forms {
        &self.forms
    }
    fn slots(&self) -> &[Link<EquipSlot>] {
        &self.slots
    }
    fn optional_slots(&self) -> &[Link<EquipSlot>] {
        &[]
    }
    fn main_slot(&self) -> Option<Link<EquipSlot>> {
        Some(link(RIGHT))
    }
    fn block_slot(&self) -> Option<Link<EquipSlot>> {
        None
    }
    fn potion_slot(&self) -> Option<Link<EquipSlot>> {
        None
    }
    fn slot_of(&self, object: Object) -> Option<Link<EquipSlot>> {
        match object.form.id.0 {
            FISTS | RIFLE => Some(link(BOTH)),
            KNIFE | PISTOL => Some(link(EITHER)),
            _ => None,
        }
    }
    fn stacks(&self) -> Vec<Stack> {
        let stack = |&(thing, count): &(u32, u32)| Stack {
            object: Object::plain(link::<Any>(thing)),
            count,
            is_fixed: self.fixed == Some(thing),
            charge: 0.0,
            is_needed: false,
        };
        self.things.iter().map(stack).collect()
    }
    fn spells(&self) -> Vec<Link<Any>> {
        Vec::new()
    }
    fn unarmed(&self) -> Object {
        Object::plain(link::<Any>(FISTS))
    }
    fn weapon(&self, object: Object) -> Option<MadeWeapon<'_>> {
        let form = self.forms.get(link::<Weapon>(object.form.id.0))?;
        let mut weapon = MadeWeapon::new(form, &Assembly::default(), &self.forms);
        weapon.stats = stats(form.id.0);
        Some(weapon)
    }
    fn can_use(&self, _: Object) -> bool {
        true
    }
    fn can_hold_weapons(&self) -> bool {
        true
    }
    fn blocking_fists(&self) -> Option<Link<Keyword>> {
        None
    }
    fn is_shield(&self, _: Object) -> bool {
        false
    }
    fn armor_rating(&self, _: Object) -> u16 {
        0
    }
    fn charge_cost(&self, _: Object) -> f32 {
        0.0
    }
    fn scale(&self) -> f32 {
        1.0
    }
    fn blocking_skill(&self) -> f32 {
        0.0
    }
    fn style(&self) -> CombatChoices {
        CombatChoices { melee: 1.0, ranged: 1.0, unarmed: 1.0, ..CombatChoices::default() }
    }
    fn predicted_damage(&self, weapon: Object, _: Option<Link<Ammo>>) -> f32 {
        stats(weapon.form.id.0).damage.into()
    }
    fn damage_per_second(&self, object: Object, _: Option<Link<Ammo>>, _: Option<ActorKey>) -> f32 {
        stats(object.form.id.0).damage.into()
    }
    fn situation(&self) -> Situation {
        self.situation
    }
    fn appraise(&self, _: Object) -> Option<Appraisal> {
        None
    }
    fn knows_enough(&self, _: Link<Any>) -> bool {
        false
    }
    fn lasts_for_good(&self, _: Object, _: &Magic) -> bool {
        false
    }
    fn should_cast(&self, _: &Item, _: &Arms) -> bool {
        false
    }
    fn price(&self, _: &Item) -> Option<Price> {
        None
    }
    fn value(&self, _: Link<ActorValue>) -> f32 {
        0.0
    }
    fn recovery(&self, _: Link<ActorValue>) -> f32 {
        0.0
    }
    fn charge_in_other_hand(&self, _: Link<ActorValue>) -> f32 {
        0.0
    }
    fn is_fleeing(&self) -> bool {
        self.is_fleeing
    }
    fn is_dark(&self) -> bool {
        false
    }
    fn can_change_weapons(&self) -> bool {
        true
    }
    fn has_drawn(&self) -> bool {
        true
    }
    fn is_attacking_with(&self, _: Link<EquipSlot>) -> bool {
        false
    }
    fn is_casting_with(&self, _: Link<EquipSlot>) -> bool {
        false
    }
    fn is_blocking(&self) -> bool {
        false
    }
    fn is_bashing(&self) -> bool {
        false
    }
    fn held_in(&self, slot: Link<EquipSlot>) -> Option<Object> {
        let held = self.held.iter().find(|(place, _)| *place == slot.id.0);
        held.map(|&(_, thing)| Object::plain(link::<Any>(thing)))
    }
    fn lay_down(&mut self, item: &Item) {
        self.log.push(format!("laid down {}", item.form().unwrap().id));
    }
    fn unlock(&mut self, object: Link<Any>) {
        self.log.push(format!("unlocked {}", object.id));
    }
}

/// The time after some seconds.
fn after(seconds: f32) -> Clock {
    let mut clock = Clock::default();
    clock.advance(seconds);
    clock
}

/// The things in a set, by their numbers.
fn things(weapons: &Weapons, items: &[KeptKey]) -> Vec<u32> {
    items.iter().map(|&item| weapons.item(item).unwrap().form().unwrap().id.0).collect()
}

fn chosen(weapons: &Weapons) -> Vec<u32> {
    things(weapons, &weapons.current().items)
}

fn prepared(somebody: &mut Somebody) -> Weapons {
    let mut weapons = Weapons::new(&Rules::default(), after(0.0));
    weapons.prepare(somebody, &Rules::default());
    weapons
}

#[test]
fn things_take_the_places_of_their_slot() {
    let forms = forms();
    let slots = [link(RIGHT), link(LEFT)];
    let [right, left] = [0, 1].map(Slots::at);
    let hands = Hands { slots: &slots, optional: &[], forms: &forms };
    let place = hands.place(link(BOTH));
    assert_eq!((place.used, place.required), (right | left, right | left));
    assert!(hands.can_hold(&place, right | left) && !hands.can_hold(&place, left));
    assert_eq!(hands.choices(link(BOTH)), [link(BOTH)]);
    assert_eq!(hands.choices(link(EITHER)), [link(RIGHT), link(LEFT)]);

    // With a slot that can do without one of both, one hand is enough.
    let optional = [link(BOTH)];
    let hands = Hands { optional: &optional, ..hands };
    let place = hands.place(link(BOTH));
    assert_eq!((place.used, place.required), (right | left, Slots::empty()));
    assert!(hands.can_hold(&place, left) && !hands.can_hold(&place, Slots::empty()));

    // Somebody with one arm has one of both hands, but not both.
    let hands = Hands { slots: &slots[..1], ..hands };
    assert!(hands.have(link(EITHER)) && !hands.have(link(BOTH)));
}

#[test]
fn guns_are_as_fast_as_their_parts() {
    let somebody = Somebody::new(&[], 0.0);
    let mut gun = somebody.weapon(Object::plain(link::<Any>(PISTOL))).unwrap();
    gun.stats.attack_seconds = 0.5;
    gun.stats.attack_delay = 0.25;
    gun.stats.capacity = 3;
    gun.shooting = Some(Shooting { shot_seconds: 0.125, reload_seconds: 2.0, ..Shooting::default() });
    let rates = AttackRates { shot_time: 0.125, ..AttackRates::default() };
    // Three shots: two pauses of 0.25 + 0.125 seconds, the last shot with half a second, and 2 seconds to load.
    assert_eq!(rates.attacks(&gun), 3.0 / (0.375 * 2.0 + 0.5 + 2.0));
    assert_eq!(rates.shots(&gun), 4.0);
    gun.stats.flags = Weapon::IS_AUTOMATIC;
    // Its animation has 20 shots in half a second.
    assert_eq!(rates.shots(&gun), 40.0);
    assert_eq!(rates.attacks(&gun), 3.0 / (0.5 * (3.0 / 20.0) + 2.0));

    let knife = somebody.weapon(Object::plain(link::<Any>(KNIFE))).unwrap();
    assert_eq!(rates.attacks(&knife), 1.0);
}

#[test]
fn guns_reach_as_far_as_people_use_them() {
    let somebody = Somebody::new(&[], 0.0);
    let rules = Rules::default();
    let gun = somebody.weapon(Object::plain(link::<Any>(RIFLE))).unwrap();
    // The bullet flies 5,000 units, and nine tenths of that are used.
    let range = rules.ranges.of_weapon(&gun, None, 1.0, &rules, &somebody.forms);
    assert_eq!(range, Range { min: 256.0, max: 4_500.0 });
    // A gun that does nothing beyond its own range is not used there, and both distances are 256 units apart.
    let mut short = gun.clone();
    short.stats.out_of_range_factor = 0.0;
    let ranges = UseRanges { part: 0.5, ..rules.ranges };
    assert_eq!(ranges.of_weapon(&short, None, 1.0, &rules, &somebody.forms), Range { min: 0.0, max: 500.0 });
}

#[test]
fn magic_is_good_for_something() {
    let rules = Rules::default();
    let magic = |caster, duration| {
        let magic = Magic { duration, ..Magic::empty(Vessel::Spell, caster) };
        magic.category(false, &rules.durations)
    };
    assert_eq!(magic(Caster::Offensive, 0.0), Category::Offensive);
    assert_eq!(magic(Caster::Restore, 99.0), Category::Restore);
    assert_eq!([29.0, 30.0].map(|time| magic(Caster::Ward, time)), [Category::Defensive, Category::Buff]);
    assert_eq!([9.0, 10.0].map(|time| magic(Caster::Paralyze, time)), [Category::Support, Category::Tactical]);
    assert_eq!([0.0, 1.0].map(|time| magic(Caster::TargetEffect, time)), [Category::Tactical, Category::Support]);
}

#[test]
fn the_distance_says_which_weapon() {
    let all = [KNIFE, RIFLE, BULLETS];
    // The rifle does less damage, but counts twice as it reaches far.
    for (distance, weapon) in [(2_000.0, RIFLE), (60.0, KNIFE)] {
        let mut somebody = Somebody::new(&all, distance);
        let weapons = prepared(&mut somebody);
        assert_eq!(things(&weapons, &weapons.wanted().items), [RIFLE]);
        assert_eq!(chosen(&weapons)[0], weapon, "at {distance}");
    }
    // Without bullets, a rifle is nothing to fight with.
    let mut somebody = Somebody::new(&[KNIFE, RIFLE], 2_000.0);
    let weapons = prepared(&mut somebody);
    assert_eq!(chosen(&weapons), [KNIFE]);
    assert!(weapons.has(Object::plain(link::<Any>(RIFLE))));
}

#[test]
fn magic_learns_of_the_other_weapons() {
    let mut somebody = Somebody::new(&[KNIFE, RIFLE, BULLETS], 2_000.0);
    let weapons = prepared(&mut somebody);
    let arms = weapons.arms(&somebody);
    assert_eq!((arms.nearest, arms.best), (2_000.0, Some(Kind::Ranged)));
    assert_eq!(arms.best_score, weapons.item(weapons.current().items[0]).unwrap().score);
    // The bullet flies 5,000 units.
    assert!(arms.farthest > 2_000.0 && arms.farthest <= 5_000.0, "{}", arms.farthest);
}

#[test]
fn hands_hold_one_thing_each() {
    // There is one knife for two hands.
    let mut somebody = Somebody::new(&[KNIFE], 60.0);
    assert_eq!(chosen(&prepared(&mut somebody)), [KNIFE]);
    somebody.things = vec![(KNIFE, 2)];
    let mut weapons = prepared(&mut somebody);
    weapons.update(&mut somebody, &Rules::default(), after(1.0));
    assert_eq!(chosen(&weapons), [KNIFE, KNIFE]);
    let places = weapons.current().items.iter().map(|&item| weapons.item(item).unwrap().place.used);
    // The same knife is a little worse in the second hand.
    assert_eq!(places.collect::<Vec<_>>(), [Slots::at(0), Slots::at(1)]);
}

#[test]
fn they_choose_again_after_a_second() {
    let rules = Rules::default();
    let mut somebody = Somebody::new(&[KNIFE, RIFLE, BULLETS], 2_000.0);
    let mut weapons = prepared(&mut somebody);
    somebody = somebody.with_distance(60.0);
    weapons.update(&mut somebody, &rules, after(0.9));
    assert_eq!(chosen(&weapons), [RIFLE]);
    weapons.update(&mut somebody, &rules, after(1.0));
    assert_eq!(chosen(&weapons)[0], KNIFE);

    // What they find counts at once if somebody says so.
    somebody.things = vec![(RIFLE, 1), (BULLETS, 1)];
    weapons.take_stock_soon();
    weapons.update(&mut somebody, &rules, after(1.1));
    assert_eq!(chosen(&weapons), [RIFLE]);
    assert_eq!(somebody.keys.len(), 2, "only the rifle and the fists are left");
}

#[test]
fn weapons_stay_in_hands_for_a_while() {
    let rules = Rules::default();
    let mut somebody = Somebody::new(&[KNIFE, RIFLE, BULLETS], 2_000.0);
    let mut weapons = prepared(&mut somebody);
    let rifle = weapons.current().items[0];
    weapons.equip(Some(rifle), 0, &mut somebody, after(0.0));
    somebody.held = vec![(BOTH, RIFLE)];
    somebody = somebody.with_distance(60.0);
    weapons.update(&mut somebody, &rules, after(1.0));
    let knife = weapons.current().items[0];
    assert_eq!(things(&weapons, &[knife]), [KNIFE]);
    // Five seconds, as the settings say.
    assert!(!weapons.can_equip(Some(knife), 0, &somebody, &rules, after(4.9)));
    assert!(weapons.can_equip(Some(knife), 0, &somebody, &rules, after(5.0)));
    weapons.equip(Some(knife), 0, &mut somebody, after(5.0));
    assert_eq!(somebody.log, [format!("laid down {}", FormId(RIFLE))]);
    assert!(weapons.is_equipped(knife) && !weapons.is_equipped(rifle));

    // Somebody else took it away.
    weapons.update(&mut somebody, &rules, after(6.0));
    assert!(weapons.equipped().is_empty());
}

#[test]
fn what_is_fixed_stays() {
    let mut somebody = Somebody::new(&[KNIFE, RIFLE, BULLETS], 2_000.0);
    somebody.fixed = Some(KNIFE);
    let weapons = prepared(&mut somebody);
    assert_eq!(chosen(&weapons)[0], KNIFE);
    // A gun without bullets would only be in the way.
    somebody.things = vec![(RIFLE, 1)];
    somebody.fixed = Some(RIFLE);
    prepared(&mut somebody);
    assert_eq!(somebody.log, [format!("unlocked {}", FormId(RIFLE))]);
}

#[test]
fn bodies_forbid_weapons() {
    for (body, kinds) in
        [(Body::Able, vec![Kind::Ranged]), (Body::KnockedDown, vec![Kind::Ranged]), (Body::Dead, vec![])]
    {
        let mut somebody = Somebody::new(&[RIFLE, BULLETS, KNIFE], 2_000.0);
        somebody.situation.body = body;
        let weapons = prepared(&mut somebody);
        let chosen = weapons.current().items.iter().map(|&item| weapons.item(item).unwrap().kind());
        assert_eq!(chosen.collect::<Vec<_>>(), kinds, "{body:?}");
    }
    // Whoever flees uses nothing.
    let mut somebody = Somebody::new(&[RIFLE, BULLETS], 2_000.0);
    somebody.is_fleeing = true;
    assert!(chosen(&prepared(&mut somebody)).is_empty());
}
