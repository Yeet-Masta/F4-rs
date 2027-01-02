//! What is written down about the limbs that an actor lost.

use std::{
    cell::Cell,
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{name::Name, random::Random};
use f4_oracle::{game::Game, shading::Memory};
use f4_scene::limbs::{
    Limb,
    lost::{LostLimbs, Outfit},
};

use crate::{
    fake::Fake,
    shapes::{Object, name_in_game, ready},
};

/// What the actor wears at the moment, as addresses of things.
static WORN: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// What the actor lost, in the game.
static LOST: AtomicUsize = AtomicUsize::new(0);

/// Stands for `BipedAnim::BuildObjectArray`, which lists what an actor wears.
unsafe extern "win64" fn list_worn(_: usize, list: *mut usize) {
    const MEMORY_MANAGER: usize = 0x1_438c_c980;
    const ALLOCATE: usize = 0x1_41b0_efd0;
    type Allocate = unsafe extern "win64" fn(usize, usize, u32, bool) -> *mut [usize; 2];
    let worn = WORN.lock().unwrap();
    if worn.is_empty() {
        return;
    }
    // SAFETY: the signature of `MemoryManager::Allocate`, which is at its address in this process. The game passes an
    // empty `BSTArray`, and frees what is in it. Each item is a thing and what is special about it.
    unsafe {
        let items = std::mem::transmute::<usize, Allocate>(ALLOCATE)(MEMORY_MANAGER, worn.len() * 16, 0, false);
        for (index, &thing) in worn.iter().enumerate() {
            items.add(index).write([thing, 0]);
        }
        list.write(items.addr());
        list.add(1).cast::<u32>().write(worn.len() as u32);
        list.add(2).cast::<u32>().write(worn.len() as u32);
    }
}

/// Stands for the search for what an actor lost.
extern "win64" fn lost(_: usize) -> usize {
    LOST.load(Relaxed)
}

/// A virtual function that gives the object that it is called for.
extern "win64" fn itself(this: usize) -> usize {
    this
}

/// The fields of each limb in the game, in our form.
fn limbs_in_game(extra: Object) -> Vec<(Limb, bool, usize, u32, Outfit<usize>, bool)> {
    // SAFETY: an `ExtraDismemberedLimbs` has a list of addresses here, and a `DismemberedLimb` all of these.
    unsafe {
        let (limbs, count) = (extra.get::<*const Object>(0x20), extra.get::<u32>(0x30));
        let limb = |index: usize| {
            let limb = *limbs.add(index);
            let (worn, count) = (limb.get::<*const [usize; 2]>(0), limb.get::<u32>(0x10));
            let worn = (0..count as usize).map(|index| (*worn.add(index))[0]).collect();
            let outfit = if limb.get::<u8>(0x26) != 0 { Outfit::Same } else { Outfit::Worn(worn) };
            let [kind, is_burst] = limb.get::<[u8; 2]>(0x24);
            (Limb(kind), is_burst != 0, limb.get(0x18), limb.get(0x20), outfit, limb.get::<u8>(0x27) != 0)
        };
        (0..count as usize).map(limb).collect()
    }
}

fn check(game: &Game, seed: u32) {
    const BONES: [&str; 3] = ["Head", "LArm_ForeArm1", "RLeg_Calf"];
    let mut random = Random::new(seed);
    let mut extra = Memory::new();
    // SAFETY: the signature of the constructor of `ExtraDismemberedLimbs`.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory) -> usize>(0x1_400b_72e0)(&raw mut *extra) };
    let extra = Object(extra.address());
    LOST.store(extra.0, Relaxed);
    let actor = Fake::actor(&[(162, itself as *const c_void)]);
    let reference = actor.address();
    let mut ours = LostLimbs::default();
    for _ in 0..random.below(12) {
        // Mostly the same things, so that outfits are often the same.
        if random.below(3) == 0 {
            *WORN.lock().unwrap() = (0..random.below(3)).map(|_| 0x1000 + random.below(3) as usize * 0x10).collect();
        }
        let (limb, is_burst) = (Limb(random.below(26) as u8), random.below(4) == 0);
        let (bone, offset) = (BONES[random.below(3) as usize], random.between(-5.0, 30.0));
        let is_actor = random.below(5) != 0;
        let worn = is_actor.then(|| WORN.lock().unwrap().clone());
        ours.add(limb, is_burst, Name::new(bone), offset, worn);
        let removed = (Limb(random.below(26) as u8), random.below(2) == 0);
        ours.set_removed(removed.0, removed.1);
        let shown = Limb(random.below(26) as u8);
        ours.set_shown(shown);

        type Dismember = unsafe extern "win64" fn(Object, usize, u32, bool, &usize, f32);
        type SetRemoved = unsafe extern "win64" fn(Object, u32, bool);
        // SAFETY: the signatures of `ExtraDismemberedLimbs::Dismember` and `RemoveLimb`, and of
        // `TESObjectREFR::SetDismembermentAppliedTo3D`.
        unsafe {
            let actor = if is_actor { reference } else { 0 };
            let bone = name_in_game(game, bone);
            game.function::<Dismember>(0x1_400b_7490)(extra, actor, limb.0.into(), is_burst, &bone, offset);
            game.function::<SetRemoved>(0x1_400b_76a0)(extra, removed.0.0.into(), removed.1);
            game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_4040_9a20)(reference, shown.0.into());
        }

        // SAFETY: both lists of bits are here.
        assert_eq!((ours.known, ours.shown), unsafe { extra.get::<(u16, u16)>(0x18) });
        let limbs: Vec<_> = ours.limbs.iter().collect();
        let fields = limbs.iter().map(|it| {
            let bone = name_in_game(game, &it.bone);
            (it.limb, it.is_burst, bone, it.offset.to_bits(), it.outfit.clone(), it.is_removed)
        });
        assert_eq!(fields.collect::<Vec<_>>(), limbs_in_game(extra));
        // SAFETY: the signature of `ExtraDismemberedLimbs::GetExplodedTorso`.
        let has_burst = unsafe { game.function::<unsafe extern "win64" fn(Object) -> bool>(0x1_400b_7760)(extra) };
        assert_eq!(ours.has_burst(), has_burst);
        let any = Limb(random.below(26) as u8);
        // SAFETY: the signature of `ExtraDismemberedLimbs::GetDismemberedLimb`.
        let found = unsafe {
            game.function::<unsafe extern "win64" fn(Object, u32) -> usize>(0x1_400b_76f0)(extra, any.0.into())
        };
        // SAFETY: as in `limbs_in_game`.
        let place = (0..ours.limbs.len()).find(|&it| unsafe { *extra.get::<*const usize>(0x20).add(it) } == found);
        let own = ours.get(any).map(std::ptr::from_ref);
        assert_eq!(own, place.map(|place| &raw const ours.limbs[place]));
        for limb in 0..26 {
            // SAFETY: the signature of `TESObjectREFR::GetDismembermentAppliedTo3D`.
            let is_shown = unsafe {
                game.function::<unsafe extern "win64" fn(usize, u32) -> bool>(0x1_4040_9a60)(reference, limb)
            };
            // The last number stands for all limbs there.
            assert_eq!(ours.is_shown(Limb(limb as u8)), is_shown, "limb {limb}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_is_written_down() {
    let mut game = ready();
    // SAFETY: the signature of `BipedAnim::BuildObjectArray`.
    unsafe { game.replace(0x1_401c_31a0, list_worn as *const c_void) };
    let count = Cell::new(0);
    let all = |game: &Game| {
        for seed in 0..3000 {
            check(game, seed);
            count.set(count.get() + 1);
        }
    };
    // SAFETY: the signature of the search for what an actor lost.
    unsafe { game.with_replaced(0x1_4009_71c0, lost as *const c_void, all) };
    assert_eq!(count.get(), 3000);
}
