//! What both sides write into saves. The things that a plan or a context holds on to have nothing in them here.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        controller::{Class, Loaded, Saved, Thing, Things},
        magic::{Memory, Plan, Task},
    },
    packages::places::Space,
};
use f4_formats::Result;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_save::{Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};

use super::{
    buffers::{Loading, NEWEST, Saving, numbers},
    original::{call, function, item_in_hands, kept_aim, person_at, slot},
    ours::Ours,
    scene::{number_of, person, scene, who_has_number},
};

/// The classes of things that have nothing in them.
const ITEM: u32 = 1;
const AIM: u32 = 2;

/// The numbers that things have in the save that the game writes now.
static NUMBERS: Mutex<Option<HashMap<usize, u64>>> = Mutex::new(None);

fn number(object: usize) -> u64 {
    let mut numbers = NUMBERS.lock().unwrap_or_else(PoisonError::into_inner);
    let numbers = numbers.get_or_insert_default();
    let next = (numbers.len() as u64 + 1) * 2;
    *numbers.entry(object).or_insert(next)
}

/// Lets the game begin with another save.
pub fn forget_numbers() {
    *NUMBERS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Writes an item, or what says when to cast it.
extern "win64" fn save_object(buffer: &mut Saving, object: usize) {
    if object == 0 {
        return buffer.push(&0_u64.to_le_bytes());
    }
    buffer.push(&(number(object) | 1).to_le_bytes());
    if object == item_in_hands() {
        return buffer.push(&ITEM.to_le_bytes());
    }
    let class = call!(function(object, slot::CLASS), fn(usize) -> u32, object);
    buffer.push(&class.to_le_bytes());
    call!(function(object, slot::SAVE), fn(usize, &mut Saving), object, buffer);
}

extern "win64" fn save_aim(buffer: &mut Saving, aim: usize) {
    if aim == 0 {
        return buffer.push(&0_u64.to_le_bytes());
    }
    buffer.push(&(number(aim) | 1).to_le_bytes());
    buffer.push(&AIM.to_le_bytes());
}

extern "win64" fn load_object(buffer: &mut Loading<'static>) -> usize {
    if u64::from_le_bytes(buffer.take()) == 0 {
        return 0;
    }
    let item = item_in_hands();
    if u32::from_le_bytes(buffer.take()) == ITEM {
        return item;
    }
    let caster = call!(function(item, slot::item::MAKE_CASTER), fn(usize) -> usize, item);
    call!(function(caster, slot::LOAD), fn(usize, &mut Loading<'static>), caster, buffer);
    caster
}

extern "win64" fn load_aim(buffer: &mut Loading<'static>) -> usize {
    if u64::from_le_bytes(buffer.take()) == 0 {
        return 0;
    }
    assert_eq!(u32::from_le_bytes(buffer.take()), AIM);
    kept_aim()
}

extern "win64" fn save_form(buffer: &mut Saving, form: usize, _: bool) {
    let id = match person_at(form) {
        Some(person) => number_of(person),
        None => scene(|scene| scene.book.number(form)),
    };
    buffer.push_form(id);
}

extern "win64" fn load_form(buffer: &mut Loading<'static>, place: &mut u32) -> bool {
    *place = buffer.take_form().0;
    true
}

/// Casts a form to one of its classes. Nothing here has more than one that comes into question.
extern "win64" fn cast(object: usize, _: usize, _from: usize, _to: usize, _is_reference: bool) -> usize {
    object
}

/// The functions that are only replaced while something is saved or loaded.
fn replaced<R>(game: &mut Game, action: impl FnOnce() -> R) -> R {
    extern "win64" fn form_by_number(number: u32) -> usize {
        if number == 0 {
            return 0;
        }
        match who_has_number(FormId(number)) {
            Some(person) => super::original::person(person),
            None => scene(|scene| scene.book.address(FormId(number))),
        }
    }
    let functions = [
        (0x1_4108_bad0, save_object as *const c_void),
        (0x1_4108_bbf0, save_aim as _),
        (0x1_4108_b010, load_object as _),
        (0x1_4108_b190, load_aim as _),
        (0x1_40d0_9aa0, save_form as _),
        (0x1_40d0_6bc0, load_form as _),
        (0x1_4015_2c90, form_by_number as _),
        (0x1_4293_6c62, cast as _),
    ];
    // SAFETY: the signatures were compared with what the original's callers pass.
    unsafe { super::stage::replaced(game, &functions, action) }
}

/// What the game writes with one of its functions that take a buffer.
pub fn theirs(game: &mut Game, function: usize, object: usize) -> Vec<u8> {
    forget_numbers();
    let mut buffer = Saving::new();
    replaced(game, || call!(function, fn(usize, &mut Saving), object, &mut buffer));
    buffer.written().to_vec()
}

/// Lets the game read into something.
pub fn load_theirs(game: &mut Game, function: usize, object: usize, data: &[u8]) {
    let mut buffer = Loading::new(data, NEWEST);
    replaced(game, || call!(function, fn(usize, &mut Loading<'_>), object, &mut buffer));
    assert_eq!(buffer.position as usize, data.len(), "the game leaves something");
}

/// Runs something that writes.
fn written(write: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    numbers(|numbers| {
        let mut writer = Writer::new(numbers);
        write(&mut writer);
        writer.finish()
    })
}

fn all_read<T>(data: &[u8], read: impl FnOnce(&mut Reader<'_>) -> Result<T>) -> T {
    let numbers = numbers(|numbers| numbers.clone());
    let mut reader = Reader::new(data, &numbers, NEWEST);
    let result = read(&mut reader).unwrap();
    reader.finish().unwrap();
    result
}

/// What ours writes for a plan.
pub fn plan(plan: &Plan, ours: &Ours, clock: Clock) -> Vec<u8> {
    written(|writer| plan.save(&mut Saved::default(), ours, clock, writer))
}

/// The plan of ours that is in such data.
pub fn load_plan(class: Class, data: &[u8], ours: &mut Ours, clock: Clock) -> Plan {
    let mut plan = Plan::of_class(class).unwrap();
    all_read(data, |reader| plan.load(&mut Loaded::default(), ours, clock, reader));
    plan
}

/// What ours writes for a part of a tree.
pub fn memory(memory: &Memory, ours: &Ours, clock: Clock) -> Vec<u8> {
    written(|writer| memory.save(&mut Saved::default(), ours, clock, writer))
}

/// What ours reads for it.
pub fn load_memory(task: Task, data: &[u8], ours: &mut Ours, clock: Clock) -> Memory {
    all_read(data, |reader| task.load(&mut Loaded::default(), ours, clock, reader))
}

impl Things for Ours {
    fn id(&self, reference: ReferenceKey) -> FormId {
        let place = (0..super::scene::PEOPLE).find(|&place| ReferenceKey::from(person(place)) == reference);
        number_of(place.expect("somebody of the scene"))
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.actor(id).map(Into::into)
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        who_has_number(id).map(person)
    }
    fn space(&self, _: FormId) -> Option<Space> {
        None
    }
    fn class(&self, thing: Thing) -> Class {
        match thing {
            Thing::Aim(_) => Class(AIM),
            Thing::Kept(key) => self.plans.get(key).map_or(Class(ITEM), Plan::class),
            _ => unreachable!("magic has nothing else"),
        }
    }
    fn save(&self, thing: Thing, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        if let Thing::Kept(key) = thing
            && let Some(plan) = self.plans.get(key)
        {
            plan.save(saved, self, clock, writer);
        }
    }
    fn create(&mut self, class: Class) -> Option<Thing> {
        if class == Class(ITEM) {
            return Some(Thing::Kept(self.item));
        }
        if class == Class(AIM) {
            return self.aims.keys().next().map(Thing::Aim);
        }
        let plan = Plan::of_class(class)?;
        let key = self.keys.insert(());
        self.plans.insert(key, plan);
        Some(Thing::Kept(key))
    }
    fn load(&mut self, thing: Thing, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        if let Thing::Kept(key) = thing
            && let Some(mut plan) = self.plans.get(key).cloned()
        {
            plan.load(loaded, self, clock, reader)?;
            self.plans.insert(key, plan);
        }
        Ok(())
    }
}
