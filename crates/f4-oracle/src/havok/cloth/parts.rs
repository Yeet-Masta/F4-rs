//! The parts of a fall one by one, which the game only does inside of its operator `hclSimulateOperator`.
//!
//! Operators have to have run once, as they give memory to what these functions work on.

use f4_core::maths::Transform;
use glam::Vec3;

use super::{Cloth, call, field, list, put};
use crate::havok::{Array, Place, Vector};

impl Cloth<'_> {
    /// Where the data of the simulated part has its rules.
    const RULES: usize = 0xb8;

    /// An operator by its number.
    fn operator(&self, number: usize) -> usize {
        const OPERATORS: usize = 0x48;
        // SAFETY: the data of a cloth has a list of operators.
        unsafe { list::<usize>(field(self.address, 0x10), OPERATORS)[number] }
    }

    /// Says whether a `hclBendStiffnessConstraintSet` was bent at rest. All in the game's files were.
    pub fn set_rest(&mut self, rule: usize, has_rest: bool) {
        // SAFETY: the data of the simulated part has a list of rules, and those of this kind have a flag here.
        unsafe { put(list::<usize>(field(self.simulated(), 0x10), Self::RULES)[rule], 0x30, has_rest) };
    }

    /// Says which of its triangles face the other way.
    ///
    /// # Panics
    ///
    /// If there are not as many.
    pub fn set_flips(&mut self, flips: &[bool]) {
        const CORNERS: usize = 0x58;
        const FLIPS: usize = 0x68;
        // SAFETY: the data of the simulated part has a list with three corners for each triangle, and one with a byte for
        // each eight of them, of which the highest bit stands for the first.
        unsafe {
            let data: usize = field(self.simulated(), 0x10);
            assert_eq!(list::<u16>(data, CORNERS).len(), flips.len() * 3, "as many triangles as before");
            let bytes = field::<Array<u8>>(data, FLIPS);
            assert!(usize::try_from(bytes.count).is_ok_and(|count| count * 8 >= flips.len()), "a bit for each");
            for (number, flips) in flips.chunks(8).enumerate() {
                let byte = flips.iter().zip(0..).fold(0, |byte, (flip, place)| byte | u8::from(*flip) << (7 - place));
                bytes.items.cast_mut().add(number).write(byte);
            }
        }
    }

    /// Applies a rule once, with the function `apply` of its `hclConstraintSet`.
    pub fn apply_rule(&mut self, rule: usize, stiffness: f32, keeps_speed: bool) {
        const APPLY: usize = 9;
        let simulated = self.simulated();
        // SAFETY: the data of the simulated part has a list of rules. Each has a table of functions, and this is the
        // signature of the tenth.
        unsafe {
            let set = list::<usize>(field(simulated, 0x10), Self::RULES)[rule];
            let apply: usize = field(field::<usize>(set, 0), APPLY * 8);
            let apply: unsafe extern "win64" fn(usize, usize, usize, i32, f32, bool) = self.havok.game.function(apply);
            apply(set, simulated, self.address, i32::try_from(rule).expect("few rules"), stiffness, keeps_speed);
        }
    }

    /// Keeps the particles out of the colliders at their places, with `_iterateCollidables`. `seconds` is how long a part
    /// of a step is.
    pub fn collide(&mut self, seconds: f32) {
        const COLLIDERS: usize = 0xd0;
        const COPIES: usize = 0x1b8;
        /// The size of a `hclCollidable`.
        const SIZE: usize = 0x90;
        let simulated = self.simulated();
        // SAFETY: the signature of the function. It works on copies, for which the operator has made room.
        unsafe {
            let colliders = list::<usize>(simulated, COLLIDERS);
            assert_eq!(field::<u32>(simulated, COPIES) as usize, colliders.len(), "a copy of each collider");
            let copies: usize = field(simulated, COPIES + 8);
            for (number, collider) in colliders.into_iter().enumerate() {
                put(copies, number * SIZE, field::<[u64; SIZE / 8]>(collider, 0));
            }
            let collide: unsafe extern "win64" fn(usize, bool, bool, bool, f32) =
                self.havok.game.function(0x1_4202_16e0);
            collide(simulated, true, true, false, seconds);
        }
    }

    /// Lets particles fall without any rule, with `hclSimulateOperator::_integrateTaskCpu`. `part` is how long a part of
    /// a step is.
    pub fn advance(&mut self, operator: usize, seconds: f32, part: f32) {
        let operator = self.operator(operator);
        let execution = self.execution(seconds);
        // SAFETY: the signatures of `notifyPreExecution`, which looks what winds there are, and of the function.
        unsafe {
            call(0x1_41eb_ce50, [operator, (&raw const execution).expose_provenance(), 0, 0]);
            let integrate: unsafe extern "win64" fn(usize, usize, usize, f32) = self.havok.game.function(0x1_41fb_6e70);
            integrate(operator, self.address, self.simulated(), part);
        }
    }

    /// Finds out which way it faces at each particle, with `hclSimulateOperator::_updateNormalsCpu`.
    pub fn face_triangles(&mut self, operator: usize) {
        // SAFETY: the signature of the function.
        unsafe { call(0x1_41eb_e610, [self.operator(operator), self.simulated(), 0, 0]) };
    }

    /// Passes the way of a bone on to the particles, with `hclSimulateOperator::_transferMotionTaskCpu`.
    pub fn carry(&mut self, operator: usize, [from, to]: [&Transform; 2], seconds: f32) {
        let [from, to] = [from, to].map(Place::new);
        // SAFETY: the signature of the function.
        unsafe {
            let carry: unsafe extern "win64" fn(usize, usize, *const Place, *const Place, f32) =
                self.havok.game.function(0x1_41fb_79d0);
            carry(self.operator(operator), self.simulated(), &raw const from, &raw const to, seconds);
        }
    }

    /// Lets a wind blow at it that has done so for some seconds, or none. Gives the speed of the air.
    ///
    /// All cloths in the tests have the same wind, so this changes it for all.
    pub fn set_wind(&mut self, wind: Option<(Vec3, [f32; 2], f32, f32)>) -> Vec3 {
        const ACTIONS: usize = 0x50;
        // SAFETY: the list of what acts on a cloth has only a `hclBSClothParameterizedWindAction` with these fields, and
        // the last function is the one that lets time go by for it.
        unsafe {
            let action = list::<usize>(self.address, ACTIONS)[0];
            put(action, 0x58, wind.is_some());
            if let Some((direction, speeds, frequency, seconds)) = wind {
                put(action, 0x10, Vector::from(direction));
                put(action, 0x20, speeds);
                put(action, 0x28, frequency);
                put(action, 0x40, 0.0_f32);
                let step: unsafe extern "win64" fn(usize, f32) = self.havok.game.function(0x1_41dd_6eb0);
                step(action, seconds);
            }
            field::<Vector>(action, 0x30).into()
        }
    }
}
