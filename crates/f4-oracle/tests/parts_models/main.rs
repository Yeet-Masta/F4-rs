//! Things that consist of parts: the game's own functions put the owner's weapons, armor, robots and power armor
//! together, and ours do the same.
//!
//! The game loads the meshes itself. Its resources, such as the lists of models and materials, are stand-ins, which
//! write down what they are asked.

mod joined;
mod made_up;
mod moving;
mod original;
mod spots;
mod taken_in;
mod things;
mod whole;

use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

/// An object of the game.
type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own or
        // have what the function reads.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
use call;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes into an object of the game.
fn write<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// An object full of zeros, which is never freed.
fn zeros(size: usize) -> Address {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// What the game loads of a mesh here: what has a place, what it looks like, its bones, and the places for parts.
fn is_loaded(class: &str) -> bool {
    const ALL: [&str; 23] = [
        "NiNode",
        "BSLeafAnimNode",
        "BSTreeNode",
        "BSValueNode",
        "BSOrderedNode",
        "BSMultiBoundNode",
        "BSMultiBound",
        "BSMultiBoundAABB",
        "BSMultiBoundOBB",
        "BSBlastNode",
        "BSDamageStage",
        "NiBillboardNode",
        "NiSwitchNode",
        "BSTriShape",
        "BSMeshLODTriShape",
        "BSSubIndexTriShape",
        "BSSkin::Instance",
        "BSSkin::BoneData",
        "BSLightingShaderProperty",
        "BSEffectShaderProperty",
        "BSConnectPoint::Parents",
        "BSConnectPoint::Children",
        "NiStringExtraData",
    ];
    ALL.contains(&class) || MOVES.load(Ordering::Relaxed) && is_mover(class)
}

/// Whether what moves a mesh is loaded too.
static MOVES: AtomicBool = AtomicBool::new(false);

/// Whether blocks of a class move places of nodes, or show and hide them.
fn is_mover(class: &str) -> bool {
    const ALL: [&str; 13] = [
        "NiControllerManager",
        "NiControllerSequence",
        "NiDefaultAVObjectPalette",
        "NiMultiTargetTransformController",
        "NiTransformController",
        "NiTransformInterpolator",
        "NiTransformData",
        "NiBlendTransformInterpolator",
        "NiVisController",
        "NiBoolInterpolator",
        "NiBoolTimelineInterpolator",
        "NiBoolData",
        "NiBlendBoolInterpolator",
    ];
    ALL.contains(&class)
}
