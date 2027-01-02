//! The scene as the game sees it: its own `CombatInventory`, and functions that answer for the rest of the game.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::weapons::{Body, Object as Thing, magic::Caster};
use f4_forms::{FormId, Link, combat::CombatChoices};
use f4_oracle::{game::Game, records::GameForm};

use super::{
    buffers::{Loading, Manager, Saving},
    forms::{At, EFFECTS, form_of_number},
    scene::{Payment, Scene, VALUES, scene},
    stage::Object,
};

/// Calls a function of the game from a stand-in. The game is at the same place in all tests.
macro_rules! from_inside {
    ($address:expr, fn($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the game is loaded at the addresses that it was built for, as it calls this. The signature was compared
        // with what the original's callers pass.
        unsafe {
            std::mem::transmute::<*const c_void, unsafe extern "win64" fn($($type),*) $(-> $result)?>(
                ptr::with_exposed_provenance::<c_void>($address),
            )($($argument),*)
        }
    };
}

fn read<T: Copy>(address: usize, offset: usize) -> T {
    GameForm { address }.at(offset)
}

/// Writes into memory of the game.
fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: the callers give places of objects that are there.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

/// Where the things are that stand-ins find. They belong to [`Theirs`].
#[derive(Default)]
struct Places {
    /// Actor values, in the order of [`VALUES`].
    values: [usize; 4],
    blocking: usize,
    /// What the game asks for actor values, and for forms that its code needs.
    value_list: usize,
    default_objects: usize,
    caster: usize,
}

static PLACES: Mutex<Places> =
    Mutex::new(Places { values: [0; 4], blocking: 0, value_list: 0, default_objects: 0, caster: 0 });

fn places<R>(action: impl FnOnce(&mut Places) -> R) -> R {
    action(&mut PLACES.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The number of a form at an address.
fn id(address: usize) -> FormId {
    scene(|scene| scene.loaded.id(address))
}

/// The thing in a `BGSObjectInstance`.
fn thing(instance: usize) -> Thing {
    let parts: u64 = read(instance, 8);
    Thing { form: Link::new(id(read(instance, 0))), parts: (parts != 0).then_some(parts) }
}

/// Writes a `BGSObjectInstance`, which then holds on to its parts.
fn write_thing(place: usize, thing: Option<Thing>) {
    let form = thing.map_or(0, |thing| scene(|scene| scene.loaded.address(thing.form.id)));
    let parts = thing.and_then(|thing| thing.parts).unwrap_or(0) as usize;
    write(place, 0, form);
    write(place, 8, parts);
    if parts != 0 {
        write(parts, 8, read::<u32>(parts, 8) + 1);
    }
}

fn caster(index: usize) -> Caster {
    Caster::ALL[index]
}

// What the game calls instead of its own functions. The names are those of the scene.
mod answers {
    use super::*;

    pub extern "win64" fn nothing() {}
    pub extern "win64" fn zero() -> u64 {
        0
    }
    pub extern "win64" fn actor(this: usize) -> usize {
        this
    }
    pub extern "win64" fn unarmed(_actor: usize, place: usize) -> usize {
        let unarmed = scene(|scene| Thing::plain(scene.unarmed));
        write_thing(place, Some(unarmed));
        place
    }
    pub extern "win64" fn can_use(_actor: usize, weapon: usize, _is_held: bool) -> bool {
        let weapon = thing(weapon);
        scene(|scene| scene.can_use(weapon.form.id))
    }
    pub extern "win64" fn is_shield(armor: usize, _place: u32) -> bool {
        let armor = id(armor);
        scene(|scene| scene.is_shield(armor))
    }
    pub extern "win64" fn damage(_actor: usize, _target: usize, weapon: usize, ammo: usize) -> f32 {
        let (weapon, ammo) = (thing(weapon), id(ammo));
        scene(|scene| scene.damage(weapon, ammo))
    }
    pub extern "win64" fn damage_per_second(_actor: usize, object: usize, ammo: usize, target: usize) -> f32 {
        let (object, ammo) = (thing(object), id(ammo));
        scene(|scene| scene.damage_per_second(object, ammo, target != 0))
    }
    pub extern "win64" fn scale() -> f32 {
        scene(|scene| scene.scale)
    }
    pub extern "win64" fn main_slot(_actor: usize, _index: u32) -> usize {
        scene(|scene| scene.main_slot.map_or(0, |slot| scene.loaded.address(slot.id)))
    }
    pub extern "win64" fn index_of_slot(_actor: usize, place: usize, slot: usize) -> usize {
        let slot = id(slot);
        write(place, 0, scene(|scene| scene.source(slot)) as u32);
        place
    }
    pub extern "win64" fn source_of_slot(_actor: usize, slot: usize) -> u32 {
        let slot = id(slot);
        scene(|scene| scene.source(slot)) as u32
    }
    pub extern "win64" fn attacks_with(_actor: usize, index: u32) -> bool {
        scene(|scene| scene.attacks_with(index as usize))
    }
    /// Who casts with a hand. It notes which one, and is the same for all.
    pub extern "win64" fn caster_of_hand(_actor: usize, source: u32) -> usize {
        let caster = places(|places| places.caster);
        let casts = scene(|scene| scene.casts_with(source as usize));
        write(caster, 0x28, usize::from(casts));
        caster
    }
    pub extern "win64" fn is_crippled(_actor: usize, condition: usize) -> bool {
        scene(|scene| {
            let lost = (0..scene.slots.len()).find(|&place| scene.condition(place) == condition);
            lost.is_some_and(|place| scene.moment.lost.contains(f4_ai::combat::weapons::slots::Slots::at(place)))
        })
    }
    pub extern "win64" fn held_in(_process: usize, place: usize, slot: usize) -> usize {
        let slot = id(slot);
        write_thing(place, scene(|scene| scene.held_in(slot)));
        place
    }
    pub extern "win64" fn each_spell(_actor: usize, visitor: usize) {
        for spell in scene(|scene| scene.spells.clone()) {
            let address = scene(|scene| scene.loaded.address(spell.id));
            let visit: usize = read(read(visitor, 0), 8);
            from_inside!(visit, fn(usize, usize) -> u32, visitor, address);
        }
    }
    pub extern "win64" fn parts_of_stack(extra: usize) -> usize {
        read(extra, 8)
    }
    pub extern "win64" fn charge_of_stack(extra: usize) -> f32 {
        read(extra, 0x10)
    }
    pub extern "win64" fn charge_cost(magic: usize, _caster: usize) -> f32 {
        let magic = id(magic);
        scene(|scene| scene.charge_cost(magic))
    }
    pub extern "win64" fn is_needed(item: usize) -> bool {
        let form = id(read(item, 0));
        scene(|scene| scene.is_needed(form))
    }
    pub extern "win64" fn unlock(_actor: usize, form: usize, _is_locked: bool) {
        let form = id(form);
        scene(|scene| scene.log.push(format!("unlocked {form}")));
    }

    pub extern "win64" fn is_fleeing() -> bool {
        scene(|scene| scene.moment.is_fleeing)
    }
    pub extern "win64" fn is_dark() -> bool {
        scene(|scene| scene.moment.is_dark)
    }
    pub extern "win64" fn can_change() -> bool {
        scene(|scene| scene.moment.can_change)
    }
    pub extern "win64" fn can_move() -> bool {
        scene(|scene| scene.moment.can_move)
    }
    pub extern "win64" fn is_knocked_down() -> bool {
        scene(|scene| scene.moment.body == Body::KnockedDown)
    }
    pub extern "win64" fn is_invisible() -> bool {
        scene(|scene| scene.moment.body == Body::Invisible)
    }
    pub extern "win64" fn is_blocking() -> bool {
        scene(|scene| scene.moment.is_blocking)
    }
    pub extern "win64" fn is_bashing() -> bool {
        scene(|scene| scene.moment.is_bashing)
    }
    pub extern "win64" fn extent() -> f32 {
        scene(|scene| scene.moment.extent)
    }
    pub extern "win64" fn collision_extent() -> f32 {
        scene(|scene| scene.moment.collision_extent)
    }
    pub extern "win64" fn distance(_actor: usize, _target: usize, min: &mut f32, max: &mut f32) {
        let distance = scene(|scene| scene.moment.distance);
        (*min, *max) = (distance.min, distance.max);
    }
    pub extern "win64" fn needed_range() -> f32 {
        scene(|scene| scene.moment.needed_range)
    }
    pub extern "win64" fn range_factor() -> f32 {
        scene(|scene| scene.moment.range_factor)
    }
    pub extern "win64" fn sight() -> f32 {
        scene(|scene| scene.moment.sight)
    }
    pub extern "win64" fn target_range() -> f32 {
        scene(|scene| scene.moment.target_range)
    }
    pub extern "win64" fn range_preference() -> f32 {
        scene(|scene| scene.moment.range_preference)
    }

    pub extern "win64" fn value_list() -> usize {
        places(|places| places.value_list)
    }
    pub extern "win64" fn default_objects() -> usize {
        places(|places| places.default_objects)
    }
    fn value_at(address: usize) -> Option<u32> {
        places(|places| places.values.iter().position(|&value| value == address)).map(|place| VALUES[place])
    }
    pub extern "win64" fn value(_owner: usize, value: usize) -> f32 {
        if places(|places| places.blocking == value) {
            return scene(|scene| scene.blocking_skill());
        }
        let value = value_at(value).expect("an actor value of the scene");
        scene(|scene| scene.value(value))
    }
    pub extern "win64" fn permanent_value(_owner: usize, value: usize) -> f32 {
        let value = value_at(value).expect("an actor value of the scene");
        scene(|scene| scene.permanent_value(value))
    }
    pub extern "win64" fn recovery(_actor: usize, value: usize) -> f32 {
        let value = value_at(value).expect("an actor value of the scene");
        scene(|scene| scene.recovery(value))
    }

    /// `CombatMagicItemData::GatherData`. The magic is at a place of it, and so is what was found.
    pub extern "win64" fn appraise(data: usize) -> bool {
        const MAGIC: usize = 0x10;
        const SCORE: usize = 0x48;
        let magic = id(read(data, MAGIC));
        let worth = scene(|scene| scene.worth(magic));
        if let Some(worth) = &worth {
            write(data, SCORE, worth.score);
        }
        worth.is_some()
    }
    pub extern "win64" fn cost(data: usize) -> f32 {
        let magic = id(read(data, 0x10));
        scene(|scene| scene.cost(magic))
    }
    /// `CombatMagicItemData::CreateMagicItem`. The original has a function for each way to use magic.
    pub extern "win64" fn create_magic(data: usize, kind: u32, object: usize, score: f32) -> usize {
        const FIRST: usize = 0x1_4105_ab70;
        const SIZE: usize = 0x1b0;
        let magic: usize = read(data, 0x10);
        let magic_id = id(magic);
        let worth = scene(|scene| scene.worth(magic_id)).unwrap();
        let create = FIRST + worth.caster as usize * SIZE;
        let item = from_inside!(create, fn(u32, usize, f32) -> usize, kind, object, score);
        write(item, 0x38, read::<usize>(read(magic, 0x98), worth.effect * 8));
        write(item, 0x40, [worth.duration, worth.magnitude]);
        item
    }
    pub extern "win64" fn payment(magic: usize, source: u32) -> usize {
        if magic == 0 {
            return 0;
        }
        let magic = id(magic);
        let value = match scene(|scene| scene.payment(magic, source as usize)) {
            None => return 0,
            Some(Payment::Value(index)) => index,
            Some(Payment::Charge(hand)) => 2 + hand,
        };
        places(|places| places.values[value])
    }
    pub extern "win64" fn knows_enough(checker: usize) -> bool {
        let spell = id(read(checker, 0x18));
        scene(|scene| scene.knows_enough(spell))
    }
    /// Magic looks at the ranges of weapons and at the best of them, so these are noted.
    pub extern "win64" fn should_cast(item: usize, controller: usize) -> bool {
        const INVENTORY: usize = 0x50;
        let inventory: usize = read(controller, INVENTORY);
        let (list, count): (usize, u32) = (read(inventory, 8), read(inventory, 0x18));
        let best = (count > 0).then(|| read::<u32>(read(list, 0), 0x24) >> 4 & 0xf).unwrap_or(0);
        let score = from_inside!(0x1_4103_f730, fn(usize, u32) -> f32, inventory, 0);
        let ranges = [read(inventory, 0x1c4), read(inventory, 0x1cc)];
        let (form, slot) = (id(read(item, 0x10)), id(read(item, 0x28)));
        scene(|scene| scene.should_cast(form, slot, ranges, best, score))
    }
    pub extern "win64" fn end_healing(item: usize, _controller: usize) {
        let form = id(read(item, 0x10));
        scene(|scene| scene.log.push(format!("laid down {form}")));
    }

    pub extern "win64" fn save_form(buffer: &mut Saving, form: usize, _: bool) {
        buffer.push_form(id(form));
    }
    pub extern "win64" fn load_form(buffer: &mut Loading<'static>, place: &mut u32) -> bool {
        *place = buffer.take_form().0;
        true
    }
    /// `TESForm::GetFormByNumericID`.
    pub extern "win64" fn form_that_is_left(number: u32) -> usize {
        if scene(|scene| scene.lost == Some(FormId(number))) { 0 } else { form_of_number(number) }
    }
    pub extern "win64" fn save_thing(object: usize, buffer: &mut Saving) {
        let object = thing(object);
        buffer.push_form(object.form.id);
        buffer.push(&scene(|scene| scene.stack(object)).unwrap_or(u32::MAX).to_le_bytes());
    }
    pub extern "win64" fn load_thing(object: usize, buffer: &mut Loading<'static>) {
        let form = buffer.take_form();
        let stack = u32::from_le_bytes(buffer.take());
        let form = if scene(|scene| scene.lost == Some(form)) { FormId(0) } else { form };
        let parts = scene(|scene| scene.parts_of_stack(form, stack));
        write_thing(object, (form != FormId(0)).then(|| Thing { form: Link::new(form), parts }));
    }
}

impl Scene {
    /// The address of the made-up actor value that says whether a place is healthy.
    fn condition(&self, place: usize) -> usize {
        const CONDITION: usize = 0x40;
        read(self.loaded.address(self.slots[place].id), CONDITION)
    }

    /// The number of the stack with the parts of something.
    pub fn stack(&self, object: Thing) -> Option<u32> {
        object.parts?;
        let mut stacks = self.piles.iter().filter(|pile| pile.object.form == object.form);
        stacks.position(|pile| pile.object == object).map(|place| place as u32)
    }

    /// The parts of a stack.
    pub fn parts_of_stack(&self, form: FormId, stack: u32) -> Option<u64> {
        let mut stacks = self.piles.iter().filter(|pile| pile.object.form.id == form);
        stacks.nth(stack as usize)?.object.parts
    }
}

/// All functions that are replaced.
pub fn stand_ins() -> Vec<(usize, *const c_void)> {
    macro_rules! list {
        ($($address:literal => $function:ident),* $(,)?) => {
            vec![$(($address, answers::$function as *const c_void)),*]
        };
    }
    let mut all = list![
        0x1_40df_fd80 => unarmed, 0x1_40d8_eb70 => can_use, 0x1_4033_2e60 => is_shield,
        0x1_40fb_f4e0 => damage, 0x1_410b_7f70 => damage_per_second, 0x1_403f_8540 => scale,
        0x1_403f_e4f0 => main_slot, 0x1_403f_e540 => index_of_slot, 0x1_40e1_1730 => source_of_slot,
        0x1_40e0_0ae0 => attacks_with, 0x1_40e1_3a10 => zero, 0x1_40df_7870 => is_crippled,
        0x1_40e2_bf70 => held_in, 0x1_40e1_4500 => each_spell, 0x1_4008_a430 => parts_of_stack,
        0x1_4008_b3b0 => charge_of_stack, 0x1_4007_8da0 => charge_cost, 0x1_401a_6390 => is_needed,
        0x1_4089_e260 => is_fleeing, 0x1_40d9_66c0 => is_dark, 0x1_40e0_1130 => can_change,
        0x1_40d8_9c60 => can_move, 0x1_40d8_9db0 => is_knocked_down, 0x1_40db_4e50 => is_invisible,
        0x1_40db_86a0 => is_blocking, 0x1_40e0_0d10 => is_bashing, 0x1_40df_e930 => nothing,
        0x1_410a_ea20 => extent, 0x1_410a_ea60 => collision_extent, 0x1_4123_ed60 => distance,
        0x1_4123_ebb0 => needed_range, 0x1_4123_ec40 => range_factor, 0x1_4123_eb60 => sight,
        0x1_410b_82a0 => target_range, 0x1_4123_eeb0 => range_preference, 0x1_4006_b1f0 => value_list,
        0x1_4006_b2a0 => default_objects, 0x1_40df_66c0 => recovery, 0x1_4105_3b90 => appraise,
        0x1_4105_4010 => cost, 0x1_4105_3f70 => create_magic, 0x1_40c7_3650 => payment,
        0x1_4105_44c0 => knows_enough, 0x1_40d0_9aa0 => save_form, 0x1_40d0_6bc0 => load_form,
        0x1_402f_80c0 => save_thing, 0x1_402f_8100 => load_thing,
    ];
    all.push((0x1_4015_2c90, answers::form_that_is_left as *const c_void));
    // The original has each of these once for each thing that magic can be in.
    for vessel in 0..4 {
        const SHOULD_CAST: usize = 0x1_4107_6240;
        const END_HEALING: usize = 0x1_4108_3b60;
        let mut address = SHOULD_CAST + vessel * 0x4f0;
        for index in 0..16 {
            all.push((address, answers::should_cast as *const c_void));
            address += match caster(index) {
                Caster::Offensive => 0x30,
                Caster::Stagger => 0x60,
                _ => 0x50,
            };
        }
        all.push((END_HEALING + vessel * 0x140, answers::end_healing as *const c_void));
    }
    all
}

/// Somebody of the game who chooses weapons.
pub struct Theirs {
    pub controller: Object,
    pub inventory: Object,
    actor: Object,
    list: Object,
    race: Object,
    style: Object,
    /// Whatever only has to stay.
    _others: Vec<Object>,
    _functions: Vec<[*const c_void; 0x140]>,
    /// The items and stacks of the inventory.
    piles: Vec<Object>,
    slots: Object,
}

/// Where the game has forms that its code needs: the slots for blocking and for lights, and the label for blocking.
const BLOCK_SLOT: usize = 0x1_459d_c0d0;
const LIGHT_SLOT: usize = 0x1_458e_37c0;
const BLOCK_LABEL: usize = 0x1_459d_c1b0;

impl Theirs {
    /// Somebody who has not looked yet. Call this while the stand-ins are there.
    pub fn new(game: &Game) -> Self {
        let mut functions = vec![[ptr::null::<c_void>(); 0x140]; 3];
        let [of_actor, of_values, of_caster] = &mut functions[..] else { unreachable!() };
        of_actor[0x198 / 8] = answers::actor as *const c_void;
        of_actor[0x390 / 8] = answers::unlock as *const c_void;
        of_actor[0x3e0 / 8] = answers::caster_of_hand as *const c_void;
        of_values[1] = answers::value as *const c_void;
        of_values[2] = answers::permanent_value as *const c_void;
        of_caster[0xb0 / 8] = answers::zero as *const c_void;

        let mut actor = Object::new(0x490);
        let [mut race, mut person, mut caster] = [0x6d8, 0x300, 0x40].map(Object::new);
        let [extra, process, list] = [0x28, 0xe8, 0x80].map(Object::new);
        let values: Vec<_> = (0..5).map(|_| Object::new(0x180)).collect();
        let [mut value_list, mut default_objects] = [0x400, 0x200].map(Object::new);
        actor.set(0, functions[0].as_ptr());
        actor.set(0x1a, 0x41_u8);
        actor.set(0x28, 500_u32);
        actor.set(0x58, functions[1].as_ptr());
        actor.set(0xe0, person.address());
        actor.set(0xf8, list.address());
        actor.set(0x100, extra.address());
        actor.set(0x300, process.address());
        actor.set(0x418, race.address());
        person.set(0x1b8, race.address());
        caster.set(0, functions[2].as_ptr());
        value_list.set(0x58, values[4].address());
        value_list.set(0x200, values[2].address());
        value_list.set(0x120, values[3].address());
        let mut values = values;
        for charge in &mut values[2..4] {
            /// The type of actor values for the charge of what is in a hand.
            const CHARGE: u32 = 6;
            charge.set(0x170, CHARGE);
        }
        places(|places| {
            *places = Places {
                values: std::array::from_fn(|place| values[place].address()),
                blocking: values[4].address(),
                value_list: value_list.address(),
                default_objects: default_objects.address(),
                caster: caster.address(),
            };
        });

        let mut slots = Object::new(0x200);
        scene(|scene| {
            let address = |slot: Option<Link<_>>| {
                slot.map_or(0, |slot: Link<f4_forms::combat::EquipSlot>| scene.loaded.address(slot.id))
            };
            for (place, slot) in scene.slots.iter().enumerate() {
                let condition = Object::new(0x180);
                write(scene.loaded.address(slot.id), 0x40, condition.address());
                slots.set(place * 0x10, scene.loaded.address(slot.id));
                values.push(condition);
            }
            race.set(0x5d8, slots.address());
            race.set(0x5d8 + 0x10, scene.slots.len() as u32);
            race.set(0x5f0, if scene.can_hold_weapons { 1_u32 << 1 } else { 0 });
            default_objects.set(0xa8, address(scene.potion_slot));
            // SAFETY: pointers in the image.
            unsafe {
                *game.global::<usize>(BLOCK_SLOT) = address(scene.block_slot);
                *game.global::<usize>(LIGHT_SLOT) = address(scene.light_slot);
                *game.global::<usize>(BLOCK_LABEL) = scene.loaded.address(scene.label.id);
            }
        });

        let mut controller = Object::new(0x190);
        let style = Object::new(0xe8);
        controller.set(0x80, style.address());
        controller.set(0x178, actor.address());
        controller.set(0x180, actor.address());
        let inventory = Self::inventory(game, &mut controller);
        let mut this = Self {
            controller,
            inventory,
            actor,
            list,
            race,
            style,
            _others: values.into_iter().chain([person, caster, extra, process, value_list, default_objects]).collect(),
            _functions: functions,
            piles: Vec::new(),
            slots,
        };
        this.look_around();
        this
    }

    /// An inventory with nothing in it.
    fn inventory(game: &Game, controller: &mut Object) -> Object {
        let inventory = Object::new(0x200);
        controller.set(0x50, inventory.address());
        // SAFETY: the signature is that of the constructor, and there is enough memory.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(0x1_4103_e0a0)(
                inventory.address(),
                controller.address(),
            );
        }
        inventory
    }

    /// Brings what the game finds in memory up to date with the scene.
    pub fn look_around(&mut self) {
        let _ = (&self.race, &self.slots);
        scene(|scene| {
            self.actor.set(0x130, if scene.moment.body == Body::Dead { 0xe_0000_u32 } else { 0 });
            self.actor.set(0x134, if scene.moment.has_drawn { 3_u32 << 1 } else { 1 << 1 });
            let CombatChoices {
                offensive,
                defensive,
                group_offensive,
                melee,
                magic,
                ranged,
                shout,
                unarmed,
                staff,
                ..
            } = scene.style;
            self.style.set(0x20, [offensive, defensive, group_offensive, melee, magic, ranged, shout, unarmed, staff]);

            // An item for each form, which points to the first of its stacks.
            let mut items: Vec<(FormId, Vec<Object>)> = Vec::new();
            for pile in &scene.piles {
                let [mut stack, mut extra] = [0x28, 0x28].map(Object::new);
                stack.set(8, 1000_u32);
                stack.set(0x18, extra.address());
                stack.set(0x20, pile.count);
                stack.set(0x24, pile.flags);
                extra.set(8, pile.object.parts.unwrap_or(0));
                extra.set(0x10, pile.charge);
                let form = pile.object.form.id;
                match items.last_mut().filter(|(last, _)| *last == form) {
                    Some((_, stacks)) => {
                        let before = stacks.len() - 2;
                        stacks[before].set(0x10, stack.address());
                        stacks.extend([stack, extra]);
                    }
                    None => items.push((form, vec![stack, extra])),
                }
            }
            let mut all = Object::new(items.len().max(1) * 0x10);
            for (place, (form, stacks)) in items.iter().enumerate() {
                all.set(place * 0x10, [scene.loaded.address(*form), stacks[0].address()]);
            }
            self.list.set(0x58, all.address());
            self.list.set(0x58 + 0x10, items.len() as u32);
            self.piles = items.into_iter().flat_map(|(_, stacks)| stacks).chain([all]).collect();
        });
    }

    /// Calls a function that gets nothing but the inventory.
    pub fn call(&self, game: &Game, address: usize) -> bool {
        // SAFETY: the callers know the function. What gives nothing leaves anything in the result.
        unsafe { game.function::<unsafe extern "win64" fn(usize) -> u8>(address)(self.inventory.address()) & 1 != 0 }
    }

    /// The items of an array.
    pub fn list(&self, offset: usize, size: usize) -> Vec<usize> {
        let count: u32 = self.inventory.get(offset + 0x10);
        (0..count as usize).map(|place| read(self.inventory.get(offset), place * size)).collect()
    }

    /// What the game writes for all of it.
    pub fn save(&self, game: &Game) -> Vec<u8> {
        let _manager = Manager::new(game);
        let mut buffer = Saving::new();
        // SAFETY: `CombatInventory::SaveGame`.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, *mut Saving)>(0x1_4103_fc60)(
                self.inventory.address(),
                &mut buffer,
            );
        }
        buffer.written().to_vec()
    }

    /// Lets the game read a save into a new inventory.
    pub fn load(&mut self, game: &Game, data: &[u8], version: u8) {
        let _manager = Manager::new(game);
        let mut buffer = Loading::new(data, version);
        scene(|scene| scene.loaded.set_effects(scene.effects));
        self.inventory = Self::inventory(game, &mut self.controller);
        // SAFETY: `CombatInventory::LoadGame`.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, *mut Loading<'_>)>(0x1_4104_00f0)(
                self.inventory.address(),
                &mut buffer,
            );
        }
        assert_eq!(buffer.position as usize, data.len());
        scene(|scene| scene.loaded.set_effects(EFFECTS as u32));
    }
}
