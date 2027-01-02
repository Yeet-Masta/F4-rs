//! Where the map shows the player, for any world and for a camera that flies around on its own.

use std::{cell::Cell, collections::BTreeMap, ffi::c_void};

use f4_core::random::Random;
use f4_forms::Link;
use f4_ui::pipboy::map::{Guide, place::of_player};
use glam::Vec3;

use super::{
    original::{call, field, nothing, set_field, with_replaced},
    stage::{Object, Stage, find_form, replaced, zeros},
};

thread_local! {
    /// The way from the player to any world, or 0.
    static WAY: Cell<Object> = const { Cell::new(0) };
}

/// Stands for `Pathing::BuildLowPath`.
unsafe extern "win64" fn find_way(_: usize, _: usize, _: usize, way: Object) -> bool {
    let found = WAY.get();
    if found != 0 {
        // SAFETY: both are of the size of a `TeleportPath`.
        unsafe { set_field(way, 0, field::<[u64; 10]>(found, 0)) };
    }
    found != 0
}

/// Stands for the constructor of `TeleportPath`.
unsafe extern "win64" fn no_way(way: Object) -> Object {
    // SAFETY: as above.
    unsafe { set_field(way, 0, [0_u64; 10]) };
    way
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_player_is_at_the_same_place() {
    const CAMERA_PLACE: usize = 0xa0;
    let mut replaced = replaced();
    replaced.extend([
        (0x1_4076_aea0, find_way as *const c_void),
        (0x1_4077_ff40, no_way as *const c_void),
        (0x1_4076_8570, nothing as *const c_void),
        (0x1_4076_87a0, nothing as *const c_void),
        (0x1_4077_9cf0, nothing as *const c_void),
        (0x1_4077_9db0, nothing as *const c_void),
        (0x1_4248_91c0, nothing as *const c_void),
        (0x1_4078_0030, nothing as *const c_void),
        // The records here do not say how high the land is.
        (0x1_4049_7320, nothing as *const c_void),
    ]);
    let mut counts = BTreeMap::new();
    with_replaced(&replaced, |game| {
        for round in 0..20 {
            let mut random = Random::new(9000 + round);
            let mut stage = Stage::new(game, &mut random);
            for step in 0..200 {
                stage.move_player(game, &mut random);
                let (way, path) = stage.any_way(&mut random);
                // Most ways end in a world where they come through.
                let passed = way.iter().flat_map(|way| way.spaces.iter().flatten().copied()).last();
                let worlds = &stage.records.forms.worlds;
                let any =
                    worlds.iter().nth(random.below(worlds.len() as u32) as usize).map(|world| Link::new(world.id));
                let world = match random.below(6) {
                    0 => None,
                    1 | 2 => any,
                    _ => passed,
                };
                let camera =
                    (random.below(3) == 0).then(|| Vec3::from([0; 3].map(|_| random.below(60_000) as f32 - 3e4)));
                stage.way_out = way;
                WAY.set(path);

                let ours = of_player(world, camera, &stage);
                let root = zeros(0x200);
                let mut theirs = [0.0_f32; 3];
                // SAFETY: where an object is in the world.
                camera.inspect(|camera| unsafe { set_field(root, CAMERA_PLACE, camera.to_array()) });
                let is_known = call!(
                    game,
                    0x1_40af_8bb0,
                    (*mut [f32; 3], Object, Object) -> bool,
                    &mut theirs,
                    world.map_or(0, |world| find_form(world.id.0)),
                    if camera.is_some() { root } else { 0 }
                );
                let what = format!("round {round}, step {step}, {world:?}, {camera:?}, {:?}", stage.way_out);
                assert_eq!((ours.place.to_array(), ours.is_known), (theirs, is_known), "{what}");

                let player = stage.player();
                let is_in_room = stage.known().references.get(player.key).is_some_and(|player| {
                    player.cell.and_then(|cell| stage.known().forms.get(cell)).is_some_and(|cell| cell.data.is_room())
                });
                let is_at_door = stage.way_out.iter().flat_map(|way| &way.doors).any(|door| door.exit == ours.place);
                let case = match (is_in_room, is_known) {
                    (true, true) if is_at_door => "at a door",
                    (true, true) => "at a marker or where they left",
                    (true, false) => "in a room without a place",
                    (false, true) if camera.is_some() => "at the camera",
                    (false, true) => "outside",
                    (false, false) => "in a world without a map",
                };
                *counts.entry(case).or_insert(0) += 1;
            }
        }
    });
    println!("{counts:#?}");
    assert!(counts.len() == 6 && counts.values().all(|count| *count > 10), "{counts:?}");
}
