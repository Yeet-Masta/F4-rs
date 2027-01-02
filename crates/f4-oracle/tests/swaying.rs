//! Lightning, ropes, fading and wind in trees, compared with the game.

#[path = "swaying/bolts.rs"]
mod bolts;
#[path = "swaying/fading.rs"]
mod fading;
#[path = "swaying/packed.rs"]
mod packed;
#[path = "swaying/ropes.rs"]
mod ropes;
#[path = "swaying/wind.rs"]
mod wind;

use std::sync::Once;

use f4_core::maths::Sphere;
use f4_oracle::{game::Game, shading::Memory};
use proptest::{prelude::*, test_runner::TestCaseError};

/// Lets the game begin with the same random numbers as [`Random`](f4_core::random::Random).
fn seed_game(game: &Game, seed: u32) {
    // SAFETY: the signature of `BSRandom::Init`.
    unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed) };
}

/// Lets the game make its tables of square roots and sines, as when it starts.
fn prepare_tables(game: &Game) {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // SAFETY: the signatures of `NiPoint3::_SDMInit` and `CreateSinTable`.
        unsafe {
            for start in [0x1_41bc_5530, 0x1_41ba_88a0] {
                game.function::<unsafe extern "win64" fn()>(start)();
            }
        }
    });
}

/// The list of the game with this item count at an offset, as it is in memory: where it is, room, and count.
///
/// # Safety
///
/// The object must have a `BSTArray` of these there.
unsafe fn list<T: Copy>(object: &Memory, offset: usize) -> Vec<T> {
    let (items, count) = (object.get::<*const T>(offset), object.get::<u32>(offset + 0x10));
    // SAFETY: the caller vouches for it.
    (0..count as usize).map(|index| unsafe { items.add(index).read_unaligned() }).collect()
}

/// Puts a list into an object of the game, which must not outlive it.
fn set_list<T>(object: &mut Memory, offset: usize, items: &[T]) {
    object.set(offset, items.as_ptr());
    object.set(offset + 8, items.len() as u32);
    object.set(offset + 0x10, items.len() as u32);
}

/// Numbers that differ by less than a part of the larger one, or by less than that.
fn check_close(what: &str, ours: &[f32], theirs: &[f32], most: f32) -> Result<(), TestCaseError> {
    prop_assert_eq!(ours.len(), theirs.len(), "{}", what);
    for (place, (&ours, &theirs)) in ours.iter().zip(theirs).enumerate() {
        let is_close = (ours - theirs).abs() <= most * theirs.abs().max(1.0);
        prop_assert!(is_close, "{what} at {place}: {ours} and {theirs}");
    }
    Ok(())
}

fn bits(numbers: impl IntoIterator<Item = f32>) -> Vec<u32> {
    numbers.into_iter().map(f32::to_bits).collect()
}

fn of_sphere(sphere: Sphere) -> [f32; 4] {
    sphere.center.extend(sphere.radius).to_array()
}
