//! Feet and hands, which the game moves after a graph has played. Usually the scene asks for it, which there is none of
//! here.

use std::ffi::c_void;

use glam::{Quat, Vec3, Vec4};

use super::{Bone, Character, Place, Vector, place};
use crate::shading::Memory;

/// Where a line meets the ground: which part of it is above, and the direction away from the ground.
pub type Hit = (f32, Vec3);

/// A `hkbSpatialQueryInterface` that asks a function.
#[repr(C)]
struct Caster<'a> {
    functions: *const [*const c_void; 3],
    cast: &'a dyn Fn(Vec3, Vec3) -> Option<Hit>,
}

/// Members of a `hkbCharacter`.
mod member {
    use super::place::CHARACTER;

    pub const FOOT_DRIVER: usize = CHARACTER + 0x58;
    pub const HAND_DRIVER: usize = CHARACTER + 0x60;
    pub const QUERIES: usize = CHARACTER + 0x98;
}

/// Stands for `castRay` with a filter.
///
/// # Safety
///
/// Only for the game, which passes the caster that it got, and places for the results.
unsafe extern "win64" fn cast_ray(
    caster: *const Caster,
    has_hit: *mut bool,
    start: *const Vector,
    end: *const Vector,
    _filter: u32,
    part: *mut f32,
    normal: *mut Vector,
) -> *mut bool {
    // SAFETY: the caller vouches for all.
    unsafe {
        let hit = ((*caster).cast)((*start).into(), (*end).into());
        has_hit.write(hit.is_some());
        if let Some((above, away)) = hit {
            part.write(above);
            normal.write(away.into());
        }
    }
    has_hit
}

impl Character<'_> {
    /// A `hkbContext` for the character.
    fn context(&self) -> Box<Memory> {
        let context = Memory::new();
        let character = (&raw const *self.graph).cast::<u8>();
        // SAFETY: the signature of its constructor. Nothing is there for physics and attachments.
        unsafe {
            let new: unsafe extern "win64" fn(usize, *const u8, usize, usize) = self.game.function(0x1_4172_0530);
            new(context.address(), character.add(place::CHARACTER), 0, 0);
        }
        context
    }

    /// Lets the feet stand on the ground with `hkbFootIkDriver::doFootIk`, for a character at some place. Gives the pose,
    /// and how the whole character should move and turn.
    ///
    /// The game refuses it for characters without what it takes, for which there is nothing.
    pub fn stand(
        &mut self,
        at: &Bone,
        seconds: f32,
        cast: &dyn Fn(Vec3, Vec3) -> Option<Hit>,
    ) -> Option<(Vec<Bone>, Vec3, Quat)> {
        const TIME_STEP: usize = 0x1_4382_b4a4;
        const SHIFT: usize = 0x20;
        const TURN: usize = 0x30;
        let driver: *mut c_void = self.graph.get(member::FOOT_DRIVER);
        if driver.is_null() {
            return None;
        }
        let functions = [std::ptr::null(), cast_ray as *const c_void, std::ptr::null()];
        let caster = Caster { functions: &raw const functions, cast };
        self.graph.set(member::QUERIES, &raw const caster);
        let Bone { translation, rotation, scale, .. } = at;
        let there =
            Place { translation: (*translation).into(), rotation: Vector((*rotation).into()), scale: (*scale).into() };
        let context = self.context();
        // SAFETY: the signatures of `setTimestep` and `doFootIk`. What came out of the graph has all that they need, and the
        // places where the original has how the character is to move.
        unsafe {
            let output = self.place_of_character(place::OUTPUT);
            let before = output.replace(there);
            let pose = self.place_of_character(place::POSE);
            let pose_before = pose.replace(there);
            self.game.function::<unsafe extern "win64" fn(*mut c_void, f32)>(0x1_4172_63e0)(driver, seconds);
            let base = *self.game.global::<f32>(TIME_STEP);
            let stand: unsafe extern "win64" fn(*mut c_void, usize, f32, f32, *mut c_void) =
                self.game.function(0x1_4172_3ff0);
            stand(driver, context.address(), seconds, base, self.graph.get(place::OUTPUT));
            output.write(before);
            pose.write(pose_before);
            self.graph.set(member::QUERIES, 0_usize);
            let shift = driver.byte_add(SHIFT).cast::<Vector>().read();
            let turn = Vec4::from_array(driver.byte_add(TURN).cast::<Vector>().read().0);
            Some((self.pose_of(place::OUTPUT), shift.into(), Quat::from_vec4(turn)))
        }
    }

    /// Lets the hands hold on with `hkbHandIkDriver::doHandIk`, and gives the pose.
    pub fn hold(&mut self, seconds: f32) -> Option<Vec<Bone>> {
        /// A `hkPointerMap` from characters to what came out of their graphs, as a list whose length is a power of 2.
        #[repr(C)]
        struct Map {
            items: *const [[usize; 2]; 2],
            count: i32,
            last: i32,
        }
        let driver: *mut c_void = self.graph.get(member::HAND_DRIVER);
        if driver.is_null() {
            return None;
        }
        let character = (&raw const *self.graph).cast::<u8>().wrapping_add(place::CHARACTER).addr();
        // Wherever it begins to look, it finds the only one.
        let items = [[character, self.graph.get(place::OUTPUT)]; 2];
        let map = Map { items: &raw const items, count: 1, last: 1 };
        let context = self.context();
        // SAFETY: the signature of `doHandIk`, as for the feet. It is no second time for a pose that was changed.
        unsafe {
            let hold: unsafe extern "win64" fn(*mut c_void, usize, *mut c_void, *const Map, f32, bool) =
                self.game.function(0x1_4187_a670);
            hold(driver, context.address(), self.graph.get(place::OUTPUT), &raw const map, seconds, false);
        }
        Some(self.pose_of(place::OUTPUT))
    }
}
