//! Which bodies stop the camera: the game's own rules for what a ball of it meets.

use std::cell::Cell;

use f4_gameplay::camera::solid::{Ignored, Met, Near, Owner, SolidSettings};

use super::*;

thread_local! {
    /// The object that was met, whose it is, and whether it is the back of a triangle.
    static MET: Cell<(usize, bool)> = const { Cell::new((0, false)) };
}

mod answer {
    use super::*;

    pub extern "win64" fn owner(_: usize) -> usize {
        MET.get().0
    }
    pub extern "win64" fn is_back(_: usize, _: usize) -> bool {
        MET.get().1
    }
}

const FOR_BODIES: [(usize, *const c_void); 2] =
    [(0x1_4040_8580, answer::owner as *const c_void), (0x1_41d8_d5e0, answer::is_back as *const c_void)];

/// `IsValidCollision`, with the numbers of two references, the person who is near with their object, and the point.
type IsInWay = unsafe extern "win64" fn(
    *const Memory,
    usize,
    *const Memory,
    &u32,
    &u32,
    &mut usize,
    &mut usize,
    &mut Vec3,
) -> bool;

#[test]
#[ignore = "needs the game's executable"]
fn the_same_bodies_stop_the_camera() {
    let mut game = prepared();
    with_stand_ins(&mut game, &FOR_BODIES, |game| {
        let mut both = Both::new(game, 1);
        let settings: SolidSettings = made_up(game, 1, |_| true);
        // SAFETY: the address of the pointer to the game's camera.
        unsafe { *game.global(shots::PLAYER_CAMERA) = both.theirs.address() };
        let views = [both.state(0).address(), both.state(12).address()];
        let (object, result) = (kept(Memory::new()), kept(Memory::new()));
        let mut random = Random::new(3);
        let mut counts = [0; 2];
        for number in 0..20_000 {
            let mut any = |count: u32| random.below(count);
            let layer = if any(3) == 0 { [1, 5, 8, 17, 19, 32][any(6) as usize] } else { any(64) };
            let (who, is_back, is_hidden, has_object) = (any(5), any(4) == 0, any(5) == 0, any(8) != 0);
            let [target, seat] = [any(5), any(5)];
            let (is_dialogue, is_vats_on, is_actor) = (any(2) == 0, any(2) == 0, any(3) != 0);
            let mut place = || Vec3::from_array([(); 3].map(|()| random.between(-50.0, 50.0)));
            let (position, middle, point) = (place(), place(), place());
            let radius = random.between(0.0, 200.0);

            let person = |number: u32| (number != 0).then(|| key(number));
            let owner = Owner { reference: person(who), is_actor, is_hidden, position, ball: (middle, radius) };
            let met = Met { layer: layer as u8, point, is_back, owner: has_object.then_some(owner) };
            let ignored = Ignored {
                player: Some(key(PLAYER)),
                target: person(target),
                seat: person(seat),
                is_vats_on,
                is_dialogue,
            };
            let mut near: Option<Near> = None;
            let ours = ignored.is_in_way(&settings, &met, &mut near);

            let reference = if who == 0 { 0 } else { both.people[who as usize].address() };
            if who != 0 {
                both.people[who as usize].set(0x1a, if is_actor { 0x41u8 } else { 0x24 });
                both.people[who as usize].set(POSITION, position);
            }
            MET.set((reference, is_back));
            object.set(0x108, u32::from(is_hidden));
            object.set(0xb0, middle);
            object.set(0xbc, radius);
            // Where it was met is in meters.
            result.set(0, point / METER);
            result.set(0x4c, layer | 0x80);
            both.vats.set(0x40, u32::from(is_vats_on));
            both.theirs.set(0x28, views[usize::from(is_dialogue)]);
            let (mut their_near, mut their_object, mut their_point) = (0, 0, Vec3::ZERO);
            // SAFETY: the signature of the function.
            let theirs = unsafe {
                game.function::<IsInWay>(0x1_4082_6440)(
                    &*result,
                    0,
                    if has_object { &*object } else { ptr::null() },
                    &target,
                    // The game does not look for the seat in the other two cases.
                    &seat,
                    &mut their_near,
                    &mut their_object,
                    &mut their_point,
                )
            };
            // The player can be the one who was met, or nobody.
            let is_player = is_actor && who == PLAYER;
            assert_eq!(ours, theirs, "{number}: {met:?} {ignored:?}, the player: {is_player}");
            assert_eq!(near.is_some(), their_near != 0, "{number}: {met:?}");
            if let Some(near) = near {
                assert!(near.point.abs_diff_eq(their_point, 1e-3), "{number}: {near:?}, {their_point}");
            }
            counts[usize::from(ours)] += 1;
        }
        both.theirs.set(0x28, views[0]);
        assert!(counts.iter().all(|&count| count > 3000), "{counts:?}");
    });
}
