//! Limbs that come off as they are in the mesh.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::random::Random;
use f4_oracle::{game::Game, shading::Memory};
use f4_scene::limbs::{
    Limb,
    segments::{ShownSegments, Slot},
    swap,
};

use crate::{
    fake::Fake,
    shapes::{Object, Shape, each_mesh, load, ready, same, shown},
};

/// The copy of a shape that the game gets for the limb.
static COPY: AtomicUsize = AtomicUsize::new(0);

/// Stands for `NiObject::Clone`, which would need the graphics card.
unsafe extern "win64" fn copy(_: usize, _: usize) -> usize {
    COPY.load(Ordering::Relaxed)
}

/// Lets the game take a limb off a shape.
fn come_off(game: &Game, shape: Shape, segment: u8, limb: u32, bursts: bool) {
    /// Where a `BGSBodyPart` has the number of its segment.
    const SEGMENT: usize = 0x120;
    let mut part = Memory::new();
    part.set(SEGMENT, segment);
    let part: *const Memory = &raw const *part;
    let (actor, body) = (Fake::actor(&[]), Fake::new(&[]));
    let body: *const Memory = &raw const *body;
    let (nothing, comes_off_whole, mut needs_cloth) = (0_usize, true, false);
    let context: [*const c_void; 9] = [
        (&raw const nothing).cast(),
        (&raw const *actor).cast(),
        (&raw const part).cast(),
        (&raw const bursts).cast(),
        (&raw const comes_off_whole).cast(),
        (&raw const limb).cast(),
        (&raw const body).cast(),
        (&raw const body).cast(),
        (&raw mut needs_cloth).cast_const().cast(),
    ];
    // SAFETY: the signature of the step of `Actor::HideDismemberedLimb` for each object of a body, and what it refers to:
    // what to leave out, the actor, the part of the body, whether it bursts, whether it comes off as it is in the mesh,
    // its kind, the body, the limb, and whether there is cloth.
    unsafe {
        game.function::<unsafe extern "win64" fn(*const *const c_void, Object) -> u32>(0x1_40dc_a5c0)(
            context.as_ptr(),
            shape.0,
        )
    };
}

/// Whether the game draws nothing of a shape, as it is hidden itself.
fn is_culled(shape: Shape) -> bool {
    const FLAGS: usize = 0x108;
    // SAFETY: everything in a scene has its flags here.
    unsafe { shape.0.get::<u64>(FLAGS) & 1 != 0 }
}

/// All parts of all segments.
fn parts_of(shape: &ShownSegments) -> Vec<(usize, usize)> {
    let parts = |segment| (0..shape.slots(segment).len()).map(move |part| (segment, part));
    (0..shape.len()).flat_map(parts).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn limbs_come_off_the_same() {
    // SAFETY: the signature of `NiObject::Clone`.
    unsafe { ready().replace(0x1_41b9_4be0, copy as *const c_void) };
    let (severed, burst) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each_mesh(|mesh, file| {
        let Some((game, pairs)) = load(mesh, file) else { return Ok(()) };
        drop(game);
        let Some((game, copies)) = load(mesh, file) else { return Ok(()) };
        for (number, ((file, theirs), (_, copy))) in pairs.into_iter().zip(copies).enumerate() {
            let mut random = Random::new(number as u32);
            let mut ours = shown(file);
            // Some shapes of heads are hidden in their files.
            let is_hidden = is_culled(theirs);
            // Most bodies show no gore at first, and some parts are covered.
            for (segment, part) in parts_of(&ours) {
                let is_gore = ours.slots(segment).nth(part).is_some_and(Slot::is_gore);
                if random.below(4) < if is_gore { 3 } else { 1 } {
                    ours.hide_part(segment, part);
                    theirs.hide_part(&game, segment as u32, part as u32);
                }
            }
            // Each limb at most once, one after the other.
            let mut segments: Vec<_> = (0..ours.len()).collect();
            while !segments.is_empty() {
                let segment = segments.swap_remove(random.below(segments.len() as u32) as usize);
                let bursts = random.below(2) == 0;
                let limb = Limb(random.below(4) as u8);
                // SAFETY: the signature of `BSGeometrySegmentData::CopyFrom`.
                unsafe {
                    game.function::<unsafe extern "win64" fn(Object, Object)>(0x1_41b9_c710)(
                        copy.data(),
                        theirs.data(),
                    );
                };
                COPY.store(copy.0.0, Ordering::Relaxed);
                come_off(&game, theirs, segment as u8, limb.0.into(), bursts);
                if !ours.has_triangles(segment) {
                    same(&game, &ours, theirs)?;
                } else if bursts {
                    let is_there = swap::burst(&mut ours, segment, limb);
                    if is_there == is_culled(theirs) && !is_hidden {
                        return Err(format!("limb {limb:?} bursts, and the shape is there: {is_there}"));
                    }
                    if !is_there {
                        break;
                    }
                    same(&game, &ours, theirs).map_err(|error| format!("{segment} bursts: {error}"))?;
                    burst.fetch_add(1, Ordering::Relaxed);
                } else {
                    let limb = swap::sever(&mut ours, segment);
                    same(&game, &ours, theirs).map_err(|error| format!("body without {segment}: {error}"))?;
                    same(&game, &limb, copy).map_err(|error| format!("limb {segment}: {error}"))?;
                    severed.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        Ok(())
    });
    let (severed, burst) = (severed.into_inner(), burst.into_inner());
    println!("{severed} limbs came off, {burst} burst");
    assert!(severed > 3000 && burst > 3000, "only {severed} limbs came off, {burst} burst");
}
