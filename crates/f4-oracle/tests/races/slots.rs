//! Slots for equipment.

use std::collections::HashMap;

use f4_forms::{FormId, Link, body::slots, combat::EquipSlot};
use f4_oracle::game::{Game, game};

use crate::loaded::{Loaded, loaded};

/// Where slots of the game have their flags, and what these mean.
const FLAGS: usize = 0x38;
const HAS_OPTIONAL_PARENTS: u32 = 1 << 1;
const IS_FOR_ITEMS: u32 = 1 << 2;

/// The flags of all slots as their records have them. `f4_forms` leaves two of them out.
fn flags(loaded: &Loaded) -> HashMap<FormId, u32> {
    // SAFETY: each slot has its flags there.
    loaded.forms.equip_slots.iter().map(|slot| (slot.id, unsafe { loaded.theirs(slot.id).get(FLAGS) })).collect()
}

/// A number that the game gives for a slot and another one.
fn ask(game: &Game, function: usize, slot: usize, other: usize) -> u32 {
    // SAFETY: the callers name functions with these arguments.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(function)(slot, other) }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn slots_cover_the_same() {
    const BASE_COUNT: usize = 0x1_4056_4240;
    const BASE_INDEX: usize = 0x1_4056_42f0;
    const BASE_SLOT: usize = 0x1_4056_43b0;
    const COUNT: usize = 0x1_4056_4470;
    const INDEX: usize = 0x1_4056_4530;
    const SLOT: usize = 0x1_4056_45f0;
    const CONFLICT: usize = 0x1_4056_40f0;
    const USES: usize = 0x1_4056_41b0;

    let (loaded, game) = (loaded(), game());
    let flags = flags(loaded);
    let place = |place: Option<usize>| place.map_or(u32::MAX, |place| place as u32);
    let mut conflicts = [0; 4];
    for slot in &loaded.forms.equip_slots {
        let (link, theirs) = (Link::<EquipSlot>::new(slot.id), loaded.address(slot.id));
        let base = slots::base_slots(link, &loaded.forms);
        let choices = slots::choices(link, &loaded.forms);
        for (ours, count, get) in [(&base, BASE_COUNT, BASE_SLOT), (&choices, COUNT, SLOT)] {
            assert_eq!(ours.len() as u32, ask(&game, count, theirs, 0), "{}", slot.id);
            for index in 0..ours.len() + 2 {
                // SAFETY: the signature is that of the original.
                let found = unsafe {
                    game.function::<unsafe extern "win64" fn(usize, u32) -> usize>(get)(theirs, index as u32)
                };
                assert_eq!(ours.get(index).map(|slot| slot.id), loaded.id(found), "{} {index}", slot.id);
            }
        }
        for other in &loaded.forms.equip_slots {
            let (other, their_other) = (Link::new(other.id), loaded.address(other.id));
            let found = [&base, &choices].map(|slots| place(slots.iter().position(|slot| *slot == other)));
            assert_eq!(
                found,
                [BASE_INDEX, INDEX].map(|index| ask(&game, index, theirs, their_other)),
                "{link:?} {other:?}"
            );

            // SAFETY: the signatures are those of the originals.
            let (uses, needs, conflict) = unsafe {
                let uses = game.function::<unsafe extern "win64" fn(usize, usize, bool) -> bool>(USES);
                let conflict = game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(CONFLICT);
                (uses(theirs, their_other, false), uses(theirs, their_other, true), conflict(theirs, their_other))
            };
            let is_optional = |slot: Link<EquipSlot>| flags[&slot.id] & HAS_OPTIONAL_PARENTS != 0;
            assert_eq!(slots::uses(link, other, &loaded.forms), uses, "{link:?} {other:?}");
            assert_eq!(slots::needs(link, other, &loaded.forms, is_optional), needs, "{link:?} {other:?}");
            assert_eq!(slots::conflict(link, other, &loaded.forms), conflict, "{link:?} {other:?}");
            for (count, holds) in conflicts.iter_mut().zip([uses, uses && !needs, conflict, conflict && !uses]) {
                *count += usize::from(holds);
            }
        }
    }
    println!("{conflicts:?} of {} slots", loaded.forms.equip_slots.len());
    assert!(conflicts.iter().all(|count| *count > 20));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_slots_are_for_items() {
    /// Where the game has the object with all forms, and where that has its list of slots.
    const FORMS: usize = 0x1_458c_f080;
    const SLOTS: usize = 0xc08;
    const MARK: usize = 0x1_4056_3aa0;
    /// Does the same for one slot, as the original has it twice.
    const MARK_ONE: usize = 0x1_4056_4860;

    let (loaded, game) = (loaded(), game());
    let flags = flags(loaded);
    let addresses: Vec<_> = loaded.forms.equip_slots.iter().map(|slot| loaded.address(slot.id)).collect();
    let mut all = vec![0_usize; SLOTS / 8 + 3];
    all[SLOTS / 8] = addresses.as_ptr().expose_provenance();
    // The capacity, and then the length.
    all[SLOTS / 8 + 1] = addresses.len();
    all[SLOTS / 8 + 2] = addresses.len();
    let place = game.global::<usize>(FORMS);
    // SAFETY: the function only reads this list from the object, and has no arguments. Nothing else runs now.
    unsafe {
        let before = place.replace(all.as_ptr().expose_provenance());
        game.function::<unsafe extern "win64" fn()>(MARK)();
        *place = before;
    }
    let mut counts = [0; 2];
    for slot in &loaded.forms.equip_slots {
        let is_marked = |slot: Link<EquipSlot>| flags[&slot.id] & IS_FOR_ITEMS != 0;
        let ours = slots::is_for_items(Link::new(slot.id), &loaded.forms, is_marked);
        let theirs = loaded.theirs(slot.id);
        // SAFETY: the flags are there.
        assert_eq!(ours, unsafe { theirs.get::<u32>(FLAGS) } & IS_FOR_ITEMS != 0, "{}", slot.id);
        counts[usize::from(ours)] += 1;
        // SAFETY: as above. Other tests want the flags of the record again.
        unsafe { ((theirs.address + FLAGS) as *mut u32).write(flags[&slot.id]) };
    }
    for slot in &loaded.forms.equip_slots {
        let is_marked = |slot: Link<EquipSlot>| flags[&slot.id] & IS_FOR_ITEMS != 0;
        let (ours, theirs) =
            (slots::is_for_items(Link::new(slot.id), &loaded.forms, is_marked), loaded.theirs(slot.id));
        // SAFETY: the signature is that of the original, which does not use its first argument.
        let marked = unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(MARK_ONE)(0, theirs.address);
            theirs.get::<u32>(FLAGS) & IS_FOR_ITEMS != 0
        };
        assert_eq!(ours, marked, "{}", slot.id);
        // SAFETY: as above.
        unsafe { ((theirs.address + FLAGS) as *mut u32).write(flags[&slot.id]) };
    }
    assert!(counts.iter().all(|count| *count > 10), "{counts:?}");
}
