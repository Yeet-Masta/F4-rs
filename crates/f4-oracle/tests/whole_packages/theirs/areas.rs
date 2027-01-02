//! Areas of the game. What they answer comes from ours, as those were compared before.

use std::cell::RefCell;

use f4_ai::packages::places::{Area, Nearness, Space};
use glam::Vec3;

use super::{StandIns, handle, number, objects_of};
use crate::{
    memory::{Address, class, get, object, put},
    scene::{Scene, key, number as number_of_key, scene},
};

thread_local! {
    /// The areas, and the inputs that they are from.
    static AREAS: RefCell<Vec<(Area, Option<u8>)>> = const { RefCell::new(Vec::new()) };
    static CLASS: Address = class("an area", &[
        (0x0, same as _),
        (0x8, copy as _),
        (0x10, same as _),
        (0x18, is_in_same_space as _),
        (0x20, distance_squared as _),
        (0x28, contains as _),
        (0x30, heading as _),
        (0x38, position as _),
        (0x40, cell as _),
        (0x48, world as _),
        (0x50, outer_radius as _),
        (0x58, radius as _),
        (0x60, can_move as _),
        (0x68, turns_at_end as _),
        (0x70, prefers_soft_path as _),
        (0x78, angle_tolerance as _),
        (0x88, is_round as _),
        (0x90, reference as _),
        (0x98, is_valid as _),
        (0xa0, is_airborne as _),
        (0xb0, set_radius as _),
        (0xb8, name as _),
    ]);
}

/// Forgets all areas.
pub fn forget() {
    AREAS.take();
}

/// An `IAIWorldLocation`, and the number of the input that it is from.
pub fn build(area: Area, input: Option<u8>) -> Address {
    let object = object(0x30);
    put(object, 0, CLASS.with(|&it| it));
    let index = AREAS.with_borrow_mut(|areas| {
        areas.push((area, input));
        areas.len() - 1
    });
    put(object, 8, index);
    object
}

/// The area that an object stands for.
pub fn area_of(object: Address) -> Option<Area> {
    (object != 0).then(|| AREAS.with_borrow(|areas| areas[get::<usize>(object, 8)].0))
}

/// The input from which an area is.
pub fn input_of(object: Address) -> Option<u8> {
    AREAS.with_borrow(|areas| areas[get::<usize>(object, 8)].1)
}

/// The same area, as the nearness that is usual has it.
fn ask<R>(object: Address, answer: impl FnOnce(&mut Area, &Scene) -> R) -> R {
    AREAS.with_borrow_mut(|areas| answer(&mut areas[get::<usize>(object, 8)].0, &scene()))
}

unsafe extern "win64" fn same(area: Address) -> Address {
    area
}

unsafe extern "win64" fn copy(area: Address) -> Address {
    build(area_of(area).unwrap(), input_of(area))
}

unsafe extern "win64" fn contains(area: Address, who: Address) -> bool {
    ask(area, |area, scene| area.contains(key(number(who)), scene))
}

/// Everybody is in the same room or world, so an area only has to be in any.
unsafe extern "win64" fn is_in_same_space(area: Address, _: Address) -> bool {
    ask(area, |area, scene| area.cell(scene).is_some() || area.world(scene).is_some())
}

unsafe extern "win64" fn distance_squared(area: Address, who: Address) -> f32 {
    ask(area, |area, scene| area.distance_squared(key(number(who)), scene)).unwrap_or(f32::MAX)
}

unsafe extern "win64" fn heading(area: Address) -> f32 {
    ask(area, |area, scene| area.heading(scene))
}

unsafe extern "win64" fn position(area: Address) -> Address {
    let position = ask(area, |area, scene| area.find_position(scene)).unwrap_or(Vec3::MAX);
    put(area, 0x10, position.to_array());
    area + 0x10
}

unsafe extern "win64" fn cell(area: Address) -> Address {
    objects_of(ask(area, |area, scene| area.cell(scene)).map(Space::Room))[0]
}

unsafe extern "win64" fn world(area: Address) -> Address {
    objects_of(ask(area, |area, scene| area.world(scene)).map(Space::World))[1]
}

unsafe extern "win64" fn outer_radius(area: Address) -> f32 {
    ask(area, |area, scene| area.outer_radius(scene))
}

unsafe extern "win64" fn radius(area: Address) -> f32 {
    ask(area, |area, scene| area.radius(scene))
}

unsafe extern "win64" fn can_move(area: Address) -> bool {
    ask(area, |area, scene| area.can_move(scene))
}

unsafe extern "win64" fn turns_at_end(area: Address) -> bool {
    ask(area, |area, scene| area.turns_at_end(scene))
}

unsafe extern "win64" fn prefers_soft_path(area: Address) -> bool {
    ask(area, |area, _| area.prefers_soft_path())
}

unsafe extern "win64" fn angle_tolerance(area: Address) -> f32 {
    ask(area, |area, _| area.angle_tolerance(&Nearness::default()))
}

unsafe extern "win64" fn is_round(area: Address) -> bool {
    ask(area, |area, _| area.is_round())
}

unsafe extern "win64" fn reference(area: Address, found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { found.write(ask(area, |area, _| handle(area.reference().map(number_of_key)))) };
    found
}

unsafe extern "win64" fn is_valid(area: Address) -> bool {
    ask(area, |area, scene| area.is_valid(scene))
}

unsafe extern "win64" fn is_airborne(area: Address) -> bool {
    ask(area, |area, scene| area.is_airborne(scene))
}

unsafe extern "win64" fn set_radius(area: Address, radius: f32) {
    ask(area, |area, _| area.set_radius(radius));
}

/// The game's own name for an area of this kind.
unsafe extern "win64" fn name(area: Address) -> Address {
    let function: Address = match area_of(area).unwrap() {
        Area::Around(_) => 0x1_4000_c480,
        Area::Fixed(_) => 0x1_4000_88b0,
        Area::Cell { .. } => 0x1_4000_7c20,
        Area::Trigger(_) => 0x1_4000_b070,
    };
    // SAFETY: these functions of the game only give a pointer.
    unsafe { std::mem::transmute::<Address, unsafe extern "win64" fn() -> Address>(function)() }
}

unsafe extern "win64" fn free(_: Address) {}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[(0x1_406a_d9d0, free as _)];
