//! Limits of joints that give way at first, for a ragdoll that begins bent further than it can be.

use std::ffi::c_void;

use f4_oracle::shading::Memory;
use glam::Vec3;

use crate::{
    drive::{Found, any_place, any_pose, for_all},
    people::Person,
};

/// A `hknpEaseConstraintsAction` of the game.
struct Ease(Box<Memory>);

impl Ease {
    /// Lets the joints of somebody give way for some seconds.
    fn new(person: &mut Person, seconds: f32) -> Self {
        type New = unsafe extern "win64" fn(*mut Memory, *const Memory, *const u32, i32);
        type Loosen = unsafe extern "win64" fn(*mut Memory, *mut Memory) -> *mut c_void;
        type Restore = unsafe extern "win64" fn(*mut Memory, *mut Memory, f32);

        let joints: Vec<u32> = (0..person.ragdoll.skeleton().bones().len() as u32 - 1).collect();
        let world = &mut person.twins.theirs;
        let mut action = Memory::new();
        // SAFETY: the signatures of its constructor, of `loosenConstraints` and of `restoreConstraints`. The joints of the
        // ragdoll are the first ones of the world.
        unsafe {
            let (this, memory) = (&raw mut *action, &raw mut *world.memory);
            world.game.function::<New>(0x1_4188_4450)(this, memory, joints.as_ptr(), joints.len() as i32);
            world.game.function::<Loosen>(0x1_4188_4710)(this, memory);
            world.game.function::<Restore>(0x1_4188_4740)(this, memory, seconds);
        }
        Self(action)
    }

    /// What the world does with it before each step. Says whether it goes on.
    fn apply(&mut self, person: &mut Person, seconds: f32) -> bool {
        type Apply = unsafe extern "win64" fn(*mut Memory, *mut Memory, f32) -> i32;
        let world = &mut person.twins.theirs;
        // SAFETY: the signature of `applyAction`.
        unsafe { world.game.function::<Apply>(0x1_4188_4780)(&raw mut *self.0, &raw mut *world.memory, seconds) == 0 }
    }
}

#[test]
#[ignore = "needs the game's files"]
fn joints_that_are_bent_too_far_give_way_as_in_the_game() {
    const STEP: f32 = 1.0 / 60.0;
    let mut found = Found::default();
    for_all(|person, random| {
        let (pose, place) = (any_pose(person, random, 1.0), any_place(random));
        person.put(&pose, place);
        for body in person.twins.bodies() {
            person.twins.set_speed(body, Vec3::ZERO, Vec3::ZERO);
        }
        person.follow();
        // Without any time, all limits hold at once. They do so now and then.
        let seconds = if random.below(4) == 0 { 0.0 } else { 0.25 };
        let mut ease = Ease::new(person, seconds);
        person.twins.ours.ease_joints(person.twins.system, seconds);
        let (mut goes_on, mut count) = (true, 0);
        for _ in 0..25 {
            if goes_on {
                goes_on = ease.apply(person, STEP);
                count += 1;
            }
            found.step(person);
            person.follow();
        }
        assert_eq!(count, if seconds > 0.0 { 15 } else { 1 }, "steps in which limits change");
    });
    found.check_steps(0.01, 0.1);
}
