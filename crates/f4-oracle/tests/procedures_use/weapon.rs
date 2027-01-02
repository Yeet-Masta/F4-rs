//! To use a weapon.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{c_char, c_void},
};

use f4_ai::{
    life::Gun,
    packages::{
        inputs::{Inputs, Value},
        places::Kind,
        rules::objects::ObjectKind,
        tree::{
            Outcome,
            use_object::{
                aiming::Aim,
                weapon::{Action, Armed, AttackStep, Attacking, Blow, Deed, Fighter, Handling, Held, Order, Slot},
            },
        },
    },
};
use f4_core::random::Random;
use f4_forms::{
    Any, Link,
    equipment::WeaponKind,
    package::{PackageTarget, TargetChoice},
};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    activation::{OBJECTS, forget_all, make_up, next_frame, our_area},
    aiming::{prepare_actions, travel_number, visit_people},
    magic::{make_up_area, make_up_targets, next_hands},
    stage::{
        Choose, Did, LAST, ME, Ours, Stage, Theirs, class, form, frame_room, game_with_stage, given, inputs, key, link,
        number, number_of, object, part, read, room, same_bytes, show as show_stage, take_theirs, theirs, write,
    },
};

const INIT: usize = 0x1_4070_ede0;
/// Where somebody begins.
const FIRST_AREA: usize = 0x1_4070_f110;
const PROCESS: usize = 0x1_4070_f160;
const NEW: usize = 0x1_4071_15c0;
const NOTE_SHOT: usize = 0x1_4071_1690;
const STOP: usize = 0x1_4071_1700;
const SAVE: usize = 0x1_4071_1b50;
const LOAD: usize = 0x1_4071_1e60;

/// Something that somebody did for a weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Use {
    Equip(u32),
    Unequip(u32),
    ChooseAmmo(u32),
    Deed(Deed),
}

/// What is known of a weapon.
#[derive(Clone, Copy, Debug)]
struct Weapon {
    kind: WeaponKind,
    /// Only this action depends on it.
    is_automatic: bool,
    winds_up: bool,
    /// Whether the power grows while the trigger is held: a switch, and for how many seconds it does.
    holds_power: bool,
    charge_seconds: f32,
}

/// The facts of this test.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    weapons: BTreeMap<u32, Weapon>,
    /// What is in the slots.
    slots: Vec<(u32, u32)>,
    first_slot: u32,
    fights: bool,
    has: bool,
    can_equip: bool,
    /// How far each person is with an attack.
    steps: BTreeMap<u32, u32>,
    gun_states: Vec<u8>,
    can_shoot: bool,
    ammo: bool,
    ammo_after_choice: bool,
    is_empty: bool,
    is_charged: bool,
    can_strike: bool,
    blows: Vec<(Blow, [bool; 2], f32, f32, bool)>,
    points: f32,
    blocks: bool,
}

const WEAPONS: [u32; 5] = [0x1301, 0x1302, 0x1303, 0x1304, 0x1305];
const WEAPON: u8 = 0x2b;
/// Where a record has what it is about.
const WEAPON_TYPE: usize = 0x2cf;

impl Facts {
    fn kind(&self, weapon: u32) -> Option<WeaponKind> {
        self.weapons.get(&weapon).map(|weapon| weapon.kind)
    }

    /// Nothing if it is none of these weapons, as in the other tests.
    pub fn is_of_kind(&self, object: u32, kind: u32) -> Option<bool> {
        use WeaponKind::{Bow, Grenade, Gun, Mine, Staff};
        let weapon = self.kind(object)?;
        Some(match ObjectKind::from_number(kind) {
            Some(ObjectKind::Weapon | ObjectKind::Equipment) => true,
            Some(ObjectKind::RangedWeapon) => matches!(weapon, Bow | Staff | Gun),
            Some(ObjectKind::MeleeWeapon) => !matches!(weapon, Bow | Staff | Gun | Grenade | Mine),
            _ => false,
        })
    }

    pub fn kind_of(&self, object: u32) -> Option<ObjectKind> {
        use ObjectKind::{MeleeWeapon, RangedWeapon, Weapon};
        self.kind(object)?;
        let is = |kind: ObjectKind| self.is_of_kind(object, kind.number()) == Some(true);
        Some([MeleeWeapon, RangedWeapon].into_iter().find(|&kind| is(kind)).unwrap_or(Weapon))
    }

    /// The slot for a blow: that of the last weapon, or another one.
    fn slot_of_blow(&self, fits: bool) -> u32 {
        self.slots.last().map_or(0, |&(slot, _)| slot) + u32::from(!fits)
    }

    /// The blow whose event has this text, if it is one of them.
    pub fn blow_of(&self, event: usize) -> Option<usize> {
        EVENTS.with_borrow(|events| events.iter().position(|&known| event != 0 && known == event))
    }
}

impl Stage {
    fn use_it(&mut self, what: Use) {
        self.did.push(Did::Weapon(what));
    }
}

impl Fighter for Ours {
    fn is_in_active_combat(&self) -> bool {
        self.stage.weapon.fights
    }
    fn is_thing(&self, object: Link<Any>) -> bool {
        self.stage.weapon.kind(object.id.0).is_some()
    }
    fn first_slot(&self) -> Slot {
        Slot(self.stage.weapon.first_slot)
    }
    fn in_slot(&self, slot: Slot) -> Option<Held> {
        let facts = &self.stage.weapon;
        let &(_, object) = facts.slots.iter().find(|&&(number, _)| number == slot.0)?;
        let Weapon { kind, winds_up, holds_power, charge_seconds, .. } = facts.weapons[&object];
        Some(Held {
            object: link(object)?,
            kind,
            winds_up,
            gains_power: holds_power || charge_seconds > 0.0 || kind == WeaponKind::Bow,
        })
    }
    fn slots(&self) -> Vec<Slot> {
        self.stage.weapon.slots.iter().map(|&(slot, _)| Slot(slot)).collect()
    }
    fn has(&self, _: Option<Link<Any>>, _: ObjectKind) -> bool {
        self.stage.weapon.has
    }
    fn equip(&mut self, object: Link<Any>) -> bool {
        self.stage.use_it(Use::Equip(object.id.0));
        self.stage.weapon.can_equip
    }
    fn unequip(&mut self, slot: Slot) -> bool {
        let object = self.in_slot(slot).unwrap().object;
        self.stage.use_it(Use::Unequip(object.id.0));
        self.stage.weapon.can_equip
    }
    fn attack_step(&self, who: ReferenceKey, slot: Slot) -> AttackStep {
        step(self.stage.weapon.steps[&number(who)] + slot.0)
    }
    fn act(&mut self, action: Action, target: Option<ReferenceKey>, slot: Slot) -> bool {
        let (number_of_action, blow) = match action {
            Action::Attack => {
                let held = self.in_slot(slot).unwrap();
                let weapon = self.stage.weapon.weapons[&held.object.id.0];
                let number = match weapon {
                    Weapon { holds_power: true, .. } => 0x73,
                    Weapon { winds_up: true, .. } => 0x72,
                    Weapon { is_automatic: true, .. } => 0x74,
                    Weapon { kind: WeaponKind::Gun, .. } => 0x71,
                    _ => 0x25,
                };
                (number, None)
            }
            Action::PlainAttack => (0x25, None),
            Action::Release => (0x27, None),
            Action::PowerAttack => (0x3b, None),
            Action::Blow { number, is_power } => (if is_power { 0x3b } else { 0x25 }, Some(number)),
            Action::Reload => (0x6c, None),
            Action::Sight => (0x6e, None),
            Action::EndSight => (0x6f, None),
        };
        self.stage.act_at(number_of_action, target.map_or(0, number), slot.0, blow)
    }
    fn act_for_weapon(&mut self, deed: Deed) {
        self.stage.use_it(Use::Deed(deed));
    }
    fn gun(&self) -> Gun {
        Gun::from_number(self.stage.hands.gun)
    }
    fn can_hold_gun(&self, gun: Gun) -> bool {
        self.stage.weapon.gun_states.contains(&(gun as u8))
    }
    fn can_shoot(&self, _: Slot) -> bool {
        self.stage.weapon.can_shoot
    }
    fn has_ammo(&self, _: Slot) -> bool {
        self.stage.weapon.ammo
    }
    fn choose_ammo(&mut self, slot: Slot) {
        self.stage.choose_ammo(slot.0);
    }
    fn is_empty(&self, _: Slot) -> bool {
        self.stage.weapon.is_empty
    }
    fn is_charged(&self, _: Slot) -> bool {
        self.stage.weapon.is_charged
    }
    fn can_strike(&self) -> bool {
        self.stage.weapon.can_strike
    }
    fn blows(&self, slot: Slot) -> Vec<Blow> {
        let facts = &self.stage.weapon;
        let is_known = |&[has_animation, fits]: &[bool; 2]| has_animation && facts.slot_of_blow(fits) == slot.0;
        facts.blows.iter().filter(|(_, known, ..)| is_known(known)).map(|&(blow, ..)| blow).collect()
    }
    fn has_action_points(&self) -> bool {
        self.stage.weapon.points > 0.0
    }
    fn blow_cost(&self, blow: usize, _: Slot) -> f32 {
        self.stage.weapon.blows[blow].2
    }
    fn choice_chance(&self, blow: usize, _: ReferenceKey) -> f32 {
        self.stage.weapon.blows[blow].3
    }
    fn would_hit(&self, blow: usize, _: ReferenceKey, angle_factor: f32) -> bool {
        assert_eq!(angle_factor.to_bits(), ANGLE_FACTOR.get().to_bits());
        self.stage.weapon.blows[blow].4
    }
    fn is_blocking(&self) -> bool {
        self.stage.weapon.blocks
    }
}

thread_local! {
    /// What of its angle a blow has to hit with, as the settings say in this world.
    static ANGLE_FACTOR: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// The events of blows, as texts of the game.
    static EVENTS: RefCell<Vec<usize>> = RefCell::default();
}

impl Stage {
    fn choose_ammo(&mut self, slot: u32) {
        self.use_it(Use::ChooseAmmo(slot));
        self.weapon.ammo = self.weapon.ammo_after_choice;
    }
}

fn step(number: u32) -> AttackStep {
    use AttackStep::{
        Bash, BowAttached, BowDraw, BowDrawn, BowFollowThrough, BowNext, BowReleased, BowReleasing, Draw, Fire, Fired,
        Firing, FollowThrough, Hit, Next, Swing,
    };
    [
        Draw,
        Swing,
        Hit,
        Next,
        FollowThrough,
        Bash,
        BowDraw,
        BowAttached,
        BowDrawn,
        BowReleasing,
        BowReleased,
        BowNext,
        BowFollowThrough,
        Fire,
        Firing,
        Fired,
    ]
    .into_iter()
    .find(|&step| step as u32 == number)
    .unwrap_or_default()
}

fn act(what: Use) {
    theirs(|stage| stage.use_it(what));
}

/// Writes the number of a slot for the game.
///
/// # Safety
///
/// There must be room for it.
unsafe fn give_slot(found: *mut u32, slot: u32) -> *mut u32 {
    // SAFETY: the caller vouches for it.
    unsafe { *found = slot };
    found
}

unsafe extern "win64" fn first_slot(_: usize, found: *mut u32, _: usize) -> *mut u32 {
    // SAFETY: the game passes room for a slot.
    unsafe { give_slot(found, theirs(|stage| stage.weapon.first_slot)) }
}

/// The slot that a blow is for.
unsafe extern "win64" fn slot_of_blow(_: usize, found: *mut u32, slot: u32) -> *mut u32 {
    // SAFETY: the game passes room for a slot.
    unsafe { give_slot(found, slot) }
}

unsafe extern "win64" fn attack_step(who: usize, slot: u32) -> u32 {
    step(theirs(|stage| stage.weapon.steps[&number_of(who)]) + slot) as u32
}

unsafe extern "win64" fn in_slot(_: usize, found: usize, slot: u32) -> usize {
    let object = theirs(|stage| stage.weapon.slots.iter().find(|&&(number, _)| number == slot).copied());
    // SAFETY: the game passes room for an object and its data.
    unsafe { write(found, 0, [form(object.map_or(0, |(_, object)| object)), 0]) };
    found
}

unsafe extern "win64" fn has_objects(_: usize, _: usize, _: u32, count: u32, other: u32) -> bool {
    assert_eq!((count, other), (1, 0));
    theirs(|stage| stage.weapon.has)
}

/// Shows each weapon that is equipped to the function of the game that looks for the right one.
unsafe extern "win64" fn for_each_equipped(_: usize, form_type: u8, visitor: *const usize) -> u32 {
    const LOOK: usize = 0x1_4071_2330;
    assert_eq!(form_type, WEAPON);
    for (slot, _) in theirs(|stage| stage.weapon.slots.clone()) {
        let item = frame_room(0x20);
        // SAFETY: the signature is that of the original, and the game passes a pointer to what it takes.
        let goes_on = unsafe {
            write(item, 0x18, slot);
            std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize) -> u32>(LOOK)(*visitor, item)
        };
        if goes_on == 0 {
            return 0;
        }
    }
    1
}

unsafe extern "win64" fn ammo(_: usize, _: u32) -> usize {
    usize::from(theirs(|stage| stage.weapon.ammo))
}

unsafe extern "win64" fn choose_ammo(_: usize, slot: u32) -> bool {
    theirs(|stage| stage.choose_ammo(slot));
    true
}

/// Nothing if this is another test.
pub fn equip(object: u32) -> Option<bool> {
    theirs(|stage| {
        if stage.weapon.weapons.is_empty() {
            return None;
        }
        stage.use_it(Use::Equip(object));
        Some(stage.weapon.can_equip)
    })
}

unsafe extern "win64" fn unequip(_: usize, _: usize, object: *const usize, count: u32) -> bool {
    assert_eq!(count, 1);
    // SAFETY: the game passes an object with its data.
    act(Use::Unequip(number_of(unsafe { *object })));
    theirs(|stage| stage.weapon.can_equip)
}

thread_local! {
    static TORCH_SECONDS: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

unsafe extern "win64" fn wait_with_torch(_: usize, seconds: f32) {
    TORCH_SECONDS.set(seconds);
}

unsafe extern "win64" fn put_torch_away(_: usize, _: usize, form_type: u8, other: bool) {
    assert_eq!((form_type, other), (0x22, false));
    act(Use::Deed(Deed::PutTorchAway { seconds: TORCH_SECONDS.get() }));
}

unsafe extern "win64" fn prevent_combat(_: usize, prevents: bool) {
    act(Use::Deed(Deed::PreventCombat(prevents)));
}

unsafe extern "win64" fn raise_fists(_: usize, raises: bool) {
    assert!(!raises);
    act(Use::Deed(Deed::LowerFists));
}

unsafe extern "win64" fn force_target(_: usize, target: *const u32) {
    // SAFETY: the game passes a handle.
    let target = unsafe { *target };
    act(Use::Deed(Deed::ForceTarget((target != 0).then(|| key(target)))));
}

unsafe extern "win64" fn change_gun(_: usize, state: u32) -> bool {
    assert_eq!(state, Gun::Ready as u32);
    act(Use::Deed(Deed::ReadyGun));
    true
}

unsafe extern "win64" fn can_hold_gun(_: usize, state: u32) -> bool {
    theirs(|stage| stage.weapon.gun_states.contains(&(state as u8)))
}

unsafe extern "win64" fn count_ammo(_: usize, _: u32) -> u32 {
    u32::from(!theirs(|stage| stage.weapon.is_empty))
}

macro_rules! answers {
    ($($name:ident: $type:ty = $facts:ident => $value:expr;)*) => {$(
        unsafe extern "win64" fn $name() -> $type {
            theirs(|stage| {
                let $facts = &stage.weapon;
                $value
            })
        }
    )*};
}

answers! {
    fights: bool = facts => facts.fights;
    can_shoot: bool = facts => facts.can_shoot;
    can_strike: bool = facts => facts.can_strike;
    power: f32 = facts => if facts.is_charged { 1.0 } else { 0.9 };
    points: f32 = facts => facts.points;
    blocks: bool = facts => facts.blocks;
}

unsafe extern "win64" fn has_weapon(_: usize, _: u32, _: usize) -> bool {
    true
}

/// Where an attack has all this.
mod attack {
    pub const HOLDERS: usize = 0x8;
    pub const EVENT: usize = 0x10;
    pub const CHANCE: usize = 0x1c;
    pub const FLAGS: usize = 0x28;
    pub const SLOT: usize = 0x50;
    /// Its number here, where the original has nothing.
    pub const NUMBER: usize = 0x80;
}

fn blow_at(address: usize) -> usize {
    // SAFETY: the game passes an attack of ours.
    unsafe { read(address, attack::NUMBER) }
}

/// Gives a pointer to the list of attacks, in the same order as here.
unsafe extern "win64" fn attacks(_: usize) -> usize {
    let facts = theirs(|stage| stage.weapon.clone());
    let blows = &facts.blows;
    let (list, holder, entries) = (frame_room(0x80), frame_room(0x10), frame_room(0x18 * blows.len().max(1)));
    for (number, &(blow, [_, fits], ..)) in blows.iter().enumerate() {
        let data = frame_room(0x90);
        // SAFETY: there is so much room, and an attack has all this at these places.
        unsafe {
            write(data, attack::HOLDERS, 0x100_u32);
            write(data, attack::EVENT, event(number));
            write(data, attack::CHANCE, blow.chance);
            let flags = u32::from(blow.is_bash) << 1 | u32::from(blow.is_power) << 2 | u32::from(blow.is_charge) << 3;
            write(data, attack::FLAGS, flags);
            write(data, attack::SLOT, facts.slot_of_blow(fits));
            write(data, attack::NUMBER, number);
            // Who is behind an entry does not matter, but it has to be there.
            write(entries, number * 0x18, [1, data, 1]);
        }
    }
    // SAFETY: as above, for a list.
    unsafe {
        write(list, 8, 0x100_u32);
        write(list, 0x1c, blows.len() as u32);
        write(list, 0x38, if blows.is_empty() { 0 } else { entries });
        write(holder, 0, list);
    }
    holder
}

/// Gives the animations for attacks.
unsafe extern "win64" fn animations(_: usize, found: usize) -> bool {
    let blows = theirs(|stage| stage.weapon.blows.clone());
    let known: Vec<usize> = (0..blows.len()).filter(|&number| blows[number].1[0]).collect();
    let entries = frame_room(0x28 * known.len().max(1));
    for (place, &number) in known.iter().enumerate() {
        // SAFETY: there is so much room.
        unsafe { write(entries, place * 0x28 + 0x18, event(number)) };
    }
    // SAFETY: the game passes an empty list.
    unsafe {
        write(found, 8, entries);
        write(found, 0x18, known.len() as u32);
    }
    true
}

unsafe extern "win64" fn forget_animations(_: usize) {}

fn event(number: usize) -> usize {
    EVENTS.with_borrow(|events| events[number])
}

unsafe extern "win64" fn motion(animation: usize, _: usize, motion: *mut [f32; 3], _: usize) -> bool {
    // SAFETY: the game passes one of the animations, and room for a vector.
    unsafe {
        let event: usize = read(animation, 0x18);
        *motion = theirs(|stage| stage.weapon.blows[stage.weapon.blow_of(event).unwrap()].0.motion).to_array();
    }
    true
}

unsafe extern "win64" fn cost(_: usize, blow: usize, _: usize) -> f32 {
    theirs(|stage| stage.weapon.blows[blow_at(blow)].2)
}

unsafe extern "win64" fn choice_chance(_: usize, _: usize, blow: usize) -> f32 {
    theirs(|stage| stage.weapon.blows[blow_at(blow)].3)
}

unsafe extern "win64" fn would_hit(_: usize, _: usize, blow: usize, factor: f32, other: usize, another: bool) -> bool {
    assert_eq!((factor.to_bits(), other, another), (ANGLE_FACTOR.get().to_bits(), 0, false));
    theirs(|stage| stage.weapon.blows[blow_at(blow)].4)
}

/// Shows everybody who is loaded to the function of the game that looks who is in the way.
unsafe extern "win64" fn for_everybody(_: usize, visitor: *const usize) {
    const LOOK: usize = 0x1_4071_24b0;
    // SAFETY: the signature is that of the original, and the game passes a pointer to what it takes.
    visit_people(|who| unsafe {
        std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize) -> u32>(LOOK)(*visitor, who) != 0
    });
}

unsafe extern "win64" fn values() -> usize {
    thread_local!(static VALUES: usize = room(0x40));
    VALUES.with(|&values| values)
}

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_40df_fdd0, first_slot as _),
        (0x1_403f_e540, slot_of_blow as _),
        (0x1_40e0_07c0, attack_step as _),
        (0x1_40df_f9a0, in_slot as _),
        (0x1_40df_fd00, in_slot as _),
        (0x1_40d9_0410, has_objects as _),
        (0x1_4071_2f00, for_each_equipped as _),
        (0x1_40db_4ea0, ammo as _),
        (0x1_40df_df90, choose_ammo as _),
        (0x1_40e1_c0b0, unequip as _),
        (0x1_40e7_68b0, wait_with_torch as _),
        (0x1_40e1_c690, put_torch_away as _),
        (0x1_40e7_9400, prevent_combat as _),
        (0x1_40e3_7910, raise_fists as _),
        (0x1_4009_8000, force_target as _),
        (0x1_40e0_5100, change_gun as _),
        (0x1_40e0_5070, can_hold_gun as _),
        (0x1_40d8_ea40, count_ammo as _),
        (0x1_40df_f2b0, fights as _),
        (0x1_40e0_0f60, can_shoot as _),
        (0x1_40e0_0ee0, can_strike as _),
        (0x1_4071_3bf0, has_weapon as _),
        (0x1_4066_17f0, power as _),
        (0x1_40db_86a0, blocks as _),
        (0x1_40df_f920, attacks as _),
        (0x1_40e0_0340, animations as _),
        (0x1_4060_c910, forget_animations as _),
        (0x1_406a_3cd0, motion as _),
        (0x1_4066_0370, cost as _),
        (0x1_4123_e160, choice_chance as _),
        (0x1_410b_04d0, would_hit as _),
        (0x1_4071_3010, for_everybody as _),
        (0x1_4006_b1f0, values as _),
    ]
}

/// Whether the person wants to block.
const WANTS_TO_BLOCK: u32 = 1 << 4;

/// Puts the facts into the objects of the game, for what it reads without asking anybody.
pub fn show(facts: &Facts) {
    const WINDS_UP: u32 = 1 << 9;
    const AUTOMATIC: u32 = 1 << 15;
    const HOLDS_POWER: u32 = 1 << 11;
    thread_local! {
        static CLASS: usize = class(&[(0x170, is_thing as _)]);
        static VALUES_CLASS: usize = class(&[(0x8, points as _)]);
    }
    unsafe extern "win64" fn is_thing(_: usize) -> bool {
        true
    }
    // SAFETY: the objects have all this at these places.
    unsafe {
        for (&number, weapon) in &facts.weapons {
            let record = form(number);
            write(record, 0, CLASS.with(|&class| class));
            write(record, part::TYPE, WEAPON);
            write(record, WEAPON_TYPE, weapon.kind as u8);
            let flag = |is_set: bool, flag: u32| if is_set { flag } else { 0 };
            let flags = flag(weapon.is_automatic, AUTOMATIC)
                | flag(weapon.holds_power, HOLDS_POWER)
                | flag(weapon.winds_up, WINDS_UP);
            write(record, 0x2a8, flags);
            write(record, 0x290, weapon.charge_seconds);
        }
        if !facts.weapons.is_empty() {
            write(object(ME), 0x58, VALUES_CLASS.with(|&class| class));
            let state: u32 = read(object(ME), part::WEAPON);
            write(object(ME), part::WEAPON, state | WANTS_TO_BLOCK);
        }
    }
}

/// Makes texts of the game for the events of blows.
fn prepare_events(game: &Game) {
    const NEW_TEXT: usize = 0x1_41b4_1d40;
    let events = (0..MOST_BLOWS).map(|number| {
        let text = room(0x10);
        let chars = std::ffi::CString::new(format!("blow{number}")).unwrap();
        // SAFETY: the signature is that of the original, which copies what it reads.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, *const c_char)>(NEW_TEXT)(text, chars.as_ptr());
            read(text, 0)
        }
    });
    let events = events.collect();
    EVENTS.set(events);
}
const MOST_BLOWS: usize = 6;

fn make_up_weapons(random: &mut Random) -> BTreeMap<u32, Weapon> {
    use WeaponKind::{Bow, Dagger, Grenade, Gun, HandToHand, Mine, Staff, TwoHandAxe, TwoHandSword};
    let weapon = |random: &mut Random| Weapon {
        kind: random.one_of(&[HandToHand, Dagger, TwoHandSword, TwoHandAxe, Bow, Staff, Gun, Gun, Gun, Grenade, Mine]),
        is_automatic: random.one_in(4),
        winds_up: random.one_in(4),
        holds_power: random.one_in(6),
        charge_seconds: random.one_of(&[0.0, 0.0, 0.0, 0.0, 0.5, 2.0]),
    };
    WEAPONS.into_iter().map(|number| (number, weapon(random))).collect()
}

fn next_state(random: &mut Random, stage: &mut Stage, wanted: Option<u32>) {
    let others: Vec<u32> = stage.things.keys().copied().collect();
    let facts = &mut stage.weapon;
    let goes_well = !random.one_in(3);
    let wanted = wanted
        .filter(|wanted| WEAPONS.contains(wanted) && !random.one_in(8))
        .unwrap_or_else(|| random.one_of(&WEAPONS));
    facts.slots = match random.below(8) {
        0 => Vec::new(),
        1 | 2 => vec![(0, random.one_of(&WEAPONS)), (2, wanted)],
        _ => vec![(0, wanted)],
    };
    facts.first_slot = if random.one_in(5) { 2 } else { 0 };
    facts.fights = random.one_in(6);
    facts.has = !random.one_in(40);
    facts.can_equip = random.one_in(2);
    facts.steps =
        others.into_iter().map(|who| (who, random.one_of(&[0, 0, 0, 2, 3, 4, 5, 10, 12, 15, 15, 16]))).collect();
    if random.one_in(4) {
        let step = random.below(18);
        facts.steps.insert(ME, step);
    }
    facts.gun_states = [5, 6].into_iter().filter(|_| random.one_in(2)).collect();
    facts.can_shoot = random.one_in(2);
    facts.ammo = !random.one_in(6);
    facts.ammo_after_choice = random.one_in(2);
    facts.is_empty = random.one_in(8);
    facts.is_charged = random.one_in(2);
    facts.can_strike = goes_well || random.one_in(2);
    facts.points = if random.one_in(4) { 0.0 } else { 20.0 };
    facts.blocks = random.one_in(2);
    facts.blows = (0..random.below(MOST_BLOWS as u32 + 1) as usize)
        .map(|number| {
            let blow = Blow {
                number,
                is_bash: random.one_in(6),
                is_power: random.one_in(3),
                is_charge: random.one_in(4),
                chance: if random.one_in(6) { 0.0 } else { random.between(0.0, 1.0) },
                motion: if random.one_in(2) { Vec3::ZERO } else { random.position(3.0) },
            };
            let knows = [!random.one_in(6), !random.one_in(6)];
            let chance = if random.one_in(6) { 0.0 } else { random.between(0.0, 1.5) };
            (blow, knows, random.one_of(&[0.0, 5.0]), chance, !random.one_in(4))
        })
        .collect();
    stage.hands.gun = random.one_of(&[0, 0, 5, 5, 6, 6, 1, 2, 3, 4, 7, 8]);
    stage.hands.possible = [0x25, 0x27, 0x3b, 0x6c, 0x6e, 0x6f, 0x71, 0x72, 0x73, 0x74]
        .into_iter()
        .filter(|_| !random.one_in(3))
        .collect();
    stage.taking.stance = random.below(3);
}

/// Compares what both remember.
fn compare(ours: &Armed<u32>, state: usize, stage: &Stage, about: &str) {
    // SAFETY: the state has its parts at these places.
    unsafe {
        let area: usize = read(state, 0x10);
        assert_eq!(ours.area, if area == 0 { None } else { our_area(area) }, "{about}");
        assert_eq!(ours.travel, travel_number(read(state, 0x20)), "{about}");
        assert_eq!(ours.object.map_or(0, |object| object.id.0), number_of(read(state, 0x28)), "{about}");
        assert_eq!(ours.kind.map_or(0, ObjectKind::number), read::<u32>(state, 0x30), "{about}");
        assert_eq!(ours.attacker.map_or(0, number), read::<u32>(state, 0x34), "{about}");
        // Whoever is gone is nobody, also if the handle is still there.
        let there = |number: &u32| stage.things.contains_key(number);
        let their_target = Some(read::<u32>(state, 0x38)).filter(there);
        assert_eq!(ours.target.map(number).filter(there), their_target, "{about}");
        let attacking = match read::<u32>(state, 0x3c) {
            17 => Attacking::Begun,
            18 => Attacking::Ending,
            _ => Attacking::No,
        };
        assert_eq!(ours.attacking, attacking, "{about}");
        assert_eq!(ours.seconds_left.to_bits(), read::<u32>(state, 0x40), "{about}");
        let counts = [ours.shots, ours.shots_fired, ours.volleys_fired];
        assert_eq!(counts, read::<[i16; 3]>(state, 0x44), "{about}");
        assert_eq!([ours.power_attacks, ours.plain_attacks], read::<[u8; 2]>(state, 0x4a), "{about}");
    }
}

/// How often each action was done, and how the package ended.
#[derive(Debug, Default)]
struct Seen {
    actions: BTreeMap<(u32, bool), u32>,
    uses: BTreeMap<String, u32>,
    finished: u32,
    failed: u32,
    blocked: u32,
    blocks: u32,
}

impl Seen {
    fn note(&mut self, did: &[Did]) {
        for did in did {
            match did {
                Did::ActAt { action, blow, .. } => {
                    *self.actions.entry((*action, blow.is_some())).or_default() += 1;
                }
                Did::Weapon(what) => {
                    let text = format!("{what:?}");
                    let name = text.split([' ', '{']).next().unwrap().to_owned();
                    *self.uses.entry(name).or_default() += 1;
                }
                _ => {}
            }
        }
    }
}

/// Which weapon it is, and how it is used.
fn make_up_order(random: &mut Random) -> (PackageTarget, Inputs) {
    let who = match random.below(12) {
        0..6 => TargetChoice::Object(random.maybe(|random| link(random.one_of(&WEAPONS))).flatten()),
        6..10 => TargetChoice::Kind(random.one_of(&[11, 11, 11, 19, 20, 20, 12, 18, 5])),
        10 => TargetChoice::Alias(1),
        _ => TargetChoice::Myself,
    };
    let weapon = PackageTarget { who, value: 0 };
    let float = |random: &mut Random, most: f32| Some(Value::Float(random.between(-0.2 * most, most)));
    let int = |random: &mut Random, most: i32| Some(Value::Int(random.integer_between(-1, most)));
    let switch = |random: &mut Random, odds: u32| Some(Value::Bool(random.one_in(odds)));
    let sometimes = |random: &mut Random, odds: u32| random.maybe(|random| switch(random, odds)).flatten();
    let values = inputs([
        (3, switch(random, 2)),
        (4, sometimes(random, 2)),
        (5, switch(random, 2)),
        (6, sometimes(random, 2)),
        (7, switch(random, 2)),
        (8, switch(random, 2)),
        (9, float(random, 1.0)),
        (10, float(random, 1.0)),
        (11, int(random, 4)),
        (12, int(random, 6)),
        (13, int(random, 6)),
        (14, sometimes(random, 2)),
        (15, sometimes(random, 6)),
        (16, sometimes(random, 2)),
        (17, random.maybe(|random| float(random, 60.0)).flatten()),
        (18, random.maybe(|random| float(random, 130.0)).flatten()),
        (19, random.maybe(|random| Value::Int(random.integer_between(0, 5)))),
    ]);
    (weapon, values)
}

/// Tells both sides that somebody has fired.
fn note_shot(game: &Game, armed: &mut Armed<u32>, state: usize, stage: &Stage, shooter: u32) {
    type Event = unsafe extern "win64" fn(usize, usize, usize) -> u32;
    show_stage(game, stage);
    let event = room(0x10);
    // SAFETY: the signature is that of the original. The listener is a part of the state, and the event has
    // who it is there.
    unsafe {
        write(event, 8, object(shooter));
        game.function::<Event>(NOTE_SHOT)(state + 8, event, 0);
    }
    armed.note_shot(key(shooter));
}

#[test]
#[ignore = "needs private/kit"]
fn weapons_are_used_alike() {
    let seeds: u32 = if std::env::var_os("F4_ALL_USES").is_some() { 400_000 } else { 12_000 };
    let game = game_with_stage();
    prepare_actions(&game);
    prepare_events(&game);
    let mut seen = Seen::default();
    for seed in 1..seeds {
        forget_all();
        let aim: Aim = game.settings(seed % 500 + 1);
        let handling: Handling = game.settings(seed % 500 + 1);
        ANGLE_FACTOR.set(handling.strike_angle);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        let kind = random.one_of(&[Kind::Actor, Kind::Actor, Kind::Actor, Kind::Object]);
        // Some references are weapons.
        let base = random.one_of(&[WEAPONS[0], OBJECTS[1].0]);
        ours.stage.weapon.weapons = make_up_weapons(random);
        make_up(random, &mut ours.stage, base, kind);
        make_up_targets(random, &mut ours.stage);
        ours.stage.hands.area = random.maybe(|random| make_up_area(random, &ours.stage));

        let state = room(0x80);
        // SAFETY: the signature is that of the original, and there is so much room.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(NEW)(state) };
        let mut armed = Armed::default();
        compare(&armed, state, &ours.stage, "new");
        let their_side = Theirs::new(state, &[0, 2]);
        // SAFETY: the procedure begins with its table of functions.
        unsafe { write(their_side.procedure, 0, class(&[(0x48, INIT as *const c_void)])) };
        let (weapon, mut values) = make_up_order(random);
        their_side.set_inputs(&values);
        their_side.set_found_input(1, &weapon);
        values.set(1, Value::Target(weapon));
        let order = Order::from(given(&values));
        for frame in 0..40 {
            if random.one_in(20) {
                make_up(random, &mut ours.stage, base, kind);
            }
            next_frame(random, &mut ours.stage, None);
            next_hands(random, &mut ours.stage);
            ours.stage.is_walking = random.one_in(8);
            ours.stage.level = if random.one_in(25) { random.below(5) as u8 } else { random.below(2) as u8 };
            if !random.one_in(12) {
                ours.stage.activation.sit_up(ME);
            }
            next_state(random, &mut ours.stage, armed.object.map(|object| object.id.0));
            let kinds = [ObjectKind::Weapon, ObjectKind::RangedWeapon, ObjectKind::Ammo];
            let carried = WEAPONS.into_iter().filter(|_| random.one_in(3)).collect::<Vec<_>>();
            ours.stage.hands.carried = carried.into_iter().map(|object| (object, random.one_of(&kinds))).collect();
            let seconds = random.between(0.0, 1.5);
            let about = format!("seed {seed}, frame {frame}, {order:?}, {armed:?} {:?}", ours.stage);
            if frame == 0 && random.one_in(4) {
                let theirs = their_side.first_area(&game, FIRST_AREA, &ours.stage);
                let first = armed.first_area(&order, &mut ours);
                assert_eq!(first, (theirs != 0).then(|| our_area(theirs)).flatten(), "{about}");
                assert_eq!(std::mem::take(&mut ours.stage.did), take_theirs(), "{about}");
            }
            let their_outcome = their_side.go_on(&game, PROCESS, &ours.stage, seconds);
            let outcome = armed.go_on(&order, (&aim, &handling), seconds, &mut ours);
            let did = std::mem::take(&mut ours.stage.did);
            // The game takes back the wish to block without a function, so nothing is noted there.
            let stops = Did::Weapon(Use::Deed(Deed::StopBlocking));
            // SAFETY: the person has their state there.
            let (wish, state_bits) =
                unsafe { (read::<u32>(object(ME), part::WEAPON), read::<u32>(object(ME), part::STATE)) };
            assert_eq!(did.contains(&stops), wish & WANTS_TO_BLOCK == 0, "{about}");
            assert_eq!(ours.stage.taking.sneaks, state_bits & 1 << 30 != 0, "{about}");
            let did: Vec<Did> = did.into_iter().filter(|did| *did != stops).collect();
            assert_eq!(did, take_theirs(), "{about}");
            assert_eq!(outcome, their_outcome, "{about}");
            compare(&armed, state, &ours.stage, &about);

            seen.finished += u32::from(outcome == Outcome::Succeeded);
            seen.failed += u32::from(outcome == Outcome::Failed);
            seen.blocked += u32::from(wish & WANTS_TO_BLOCK == 0);
            seen.blocks += u32::from(armed.seconds_left == 1.2);
            seen.note(&did);
            if random.one_in(2) {
                let shooter = if random.one_in(6) { 3 } else { ME };
                note_shot(&game, &mut armed, state, &ours.stage, shooter);
                compare(&armed, state, &ours.stage, &about);
            }
            if outcome != Outcome::Continues {
                break;
            }
        }
        if random.one_in(4) {
            show_stage(&game, &ours.stage);
            let about = format!("seed {seed}, {armed:?}, {:?}", ours.stage);
            // SAFETY: the signature is that of the original, which takes what packages share.
            unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(STOP)(state, their_side.shared) };
            armed.stop(&mut ours);
            assert_eq!(std::mem::take(&mut ours.stage.did), take_theirs(), "{about}");
        }
    }
    let Seen { actions, uses, finished, failed, blocked, blocks } = &seen;
    assert!(actions.len() == 11 && actions.values().all(|&count| count > 50), "{seen:?}");
    assert!(uses.values().all(|&count| count > 50), "{seen:?}");
    assert!(*finished > seeds / 50 && *failed > seeds / 20 && *blocked > 100 && *blocks > 50, "{seen:?}");
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_weapon() {
    let mut game = game_with_stage();
    let random = &mut Random::new(6);
    for _ in 0..200 {
        let mut count = || random.integer_between(-1, 9) as i16;
        let [shots, shots_fired, volleys_fired] = [count(), count(), count()];
        let armed = Armed {
            area: random.maybe(|random| make_up_area(random, &Stage::default())),
            travel: random.maybe(|random| random.below(99)),
            object: random.maybe(|random| link(random.one_of(&WEAPONS))).flatten(),
            kind: random.maybe(|random| ObjectKind::from_number(1 + random.below(29))).flatten(),
            attacker: random.maybe(|_| key(ME)),
            target: random.maybe(|random| key(random.index_between(2, LAST + 1))),
            shots,
            shots_fired,
            volleys_fired,
            seconds_left: random.between(0.0, 3.0),
            power_attacks: random.below(20) as u8,
            plain_attacks: random.below(20) as u8,
            attacking: Attacking::No,
        };
        same_bytes(
            &mut game,
            0.0,
            (LOAD, SAVE),
            |writer, world| armed.save(world, writer),
            |reader, world| Armed::load(world, reader),
            |loaded| assert_eq!(*loaded, armed),
        );
    }
}
