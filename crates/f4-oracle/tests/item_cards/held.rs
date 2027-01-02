//! What plugins can ask about single stacks, and about all that somebody has.

use std::{
    ffi::c_void,
    sync::{Mutex, atomic::Ordering::Relaxed},
};

use f4_core::random::Random;
use f4_forms::{FormId, Forms};
use f4_gameplay::inventory::{Held, Inventory, Marks, Particulars, Stack, stack::UniqueNumber, worth::WeightRules};
use f4_oracle::game::Game;

use super::{
    Address, call,
    lists::{CONTAINER, PLAYER, Situation, entries_there, fill, make_interface, with_references},
    loaded::Loaded,
    locked,
    player::{Both, IS_IN_POWER_ARMOR, dress, magic_cost, some_particulars},
    read, rounds, write, zeros,
};

/// Where a stack of the game has the next one, its extra data, its number and its marks.
const NEXT: usize = 0x10;
const EXTRA: usize = 0x18;
const MARKS: usize = 0x24;

fn stacks_there(item: Address) -> Vec<Address> {
    let first = Some(read(item, 8)).filter(|&stack| stack != 0);
    std::iter::successors(first, |&stack| Some(read(stack, NEXT)).filter(|&next| next != 0)).collect()
}

/// The parts of a stack as the game keeps them, or 0.
fn instance(game: &Game, stack: Address) -> Address {
    call!(game, 0x1_4008_a430, fn(Address) -> Address, read(stack, EXTRA))
}

/// Things of all kinds, some of them single ones with a number or a reference, and some that cannot be taken off.
fn some_things(random: &mut Random, loaded: &Loaded, game: &Game) -> Both {
    let forms = &loaded.forms;
    let mut both = Both::new(game);
    fill(&mut both, 5, true, random, loaded, game);
    let weapons = forms.weapons.iter().map(|form| form.id);
    let objects: Vec<_> = weapons.chain(forms.armor.iter().map(|form| form.id)).collect();
    for number in 0..6 {
        let object = objects[random.below(objects.len() as u32) as usize];
        let mut particulars = some_particulars(object, random, forms);
        if random.below(2) == 0 {
            particulars.unique = Some(UniqueNumber { number: 3 + number * 7, container: FormId(0x14) });
        }
        if random.below(3) == 0 {
            particulars.origin = Some(FormId([PLAYER, CONTAINER][random.below(2) as usize]));
        }
        let marks = Marks::from_bits_retain([0, 1, 2, 9, 10, 1][random.below(6) as usize]);
        both.add(object, Stack { count: 1 + random.below(4), marks, particulars }, loaded, game);
    }
    both
}

#[test]
#[ignore = "needs the game's executable and files"]
fn stacks_say_the_same() {
    with_references(|loaded, game, _, _| {
        let forms = &loaded.forms;
        let random = &mut Random::new(21);
        let mut counts = [0; 4];
        for _ in 0..rounds(300) {
            let both = some_things(random, loaded, game);
            for (place, held) in both.ours.held().iter().enumerate() {
                let item = both.item(place);
                let stacks = stacks_there(item);
                assert_eq!(held.stacks().len(), stacks.len());
                let marks: Vec<u16> = stacks.iter().map(|&stack| read(stack, MARKS)).collect();
                assert_eq!(held.stacks().iter().map(|stack| stack.marks.bits()).collect::<Vec<_>>(), marks);

                let object = loaded.address(held.object());
                let price = zeros(0x10);
                write(price, 0, object);
                call!(game, 0x1_401a_9830, fn(Address, Address) -> u32, item, price);
                assert_eq!(held.plain_price(magic_cost, forms), read::<i32>(price, 8));
                let weight = zeros(0x10);
                write(weight, 0, object);
                call!(game, 0x1_401a_9890, fn(Address, Address) -> u32, item, weight);
                let (ours, theirs) = (held.plain_weight(&WeightRules::default(), forms), read::<f32>(weight, 8));
                assert_eq!(ours.to_bits(), theirs.to_bits(), "{ours} {theirs}");

                compare_worn(held, &stacks, item, game, &mut counts);
                compare_extra(held, item, game);
            }
        }
        println!("{counts:?} first slots free and taken, and worn that stays on and comes off");
        assert!(counts.iter().all(|&count| count > 50));
    });
}

/// Which stack is worn, and whether it can be taken off.
fn compare_worn(held: &Held, stacks: &[Address], item: Address, game: &Game, counts: &mut [usize; 4]) {
    // A `GetEquippedStackFunctor`: what it found, how many stacks were before, the object, and no slot.
    let found = zeros(0x20);
    write(found, 0x10, read::<Address>(item, 0));
    for &stack in stacks {
        if call!(game, 0x1_401a_a0b0, fn(Address, Address) -> u32, found, stack) == 0 {
            break;
        }
    }
    let theirs = (read::<Address>(found, 0) != 0).then(|| read::<u16>(found, 8).into());
    assert_eq!(held.worn_stack(0), theirs);
    counts[usize::from(theirs.is_some())] += 1;

    for slot in 0..2 {
        // A `CanUnequipObjectFunctor`: the object and its parts, the slot, and the answer.
        let Some(stack) = held.worn_stack(slot) else { continue };
        let question = zeros(0x18);
        write(question, 0, read::<Address>(item, 0));
        write(question, 8, instance(game, stacks[stack]));
        write(question, 0x10, slot as u32);
        write(question, 0x14, 1_u8);
        // A list with this item alone.
        let list = zeros(0x80);
        write(list, 0x58, item);
        write(list, 0x68, 1_u32);
        call!(game, 0x1_40e8_9c30, fn(Address, Address), list, question);
        let theirs = read::<u8>(question, 0x14) != 0;
        assert_eq!(held.can_take_off(stack), Some(theirs));
        counts[2 + usize::from(theirs)] += 1;
    }
    assert_eq!(held.can_take_off(stacks.len()), None);
}

/// Which stacks have something of their own.
fn compare_extra(held: &Held, item: Address, game: &Game) {
    for (place, stack) in held.stacks().iter().enumerate() {
        let particulars = &stack.particulars;
        let own = [
            (0x21, particulars.ownership.owner.is_some()),
            (0x25, particulars.item.health().is_some()),
            (0x49, particulars.item.favorite_key.is_some()),
            (0x6a, particulars.item.rounds.is_some()),
            (0x99, particulars.item.name.is_some()),
            (0x9b, particulars.item.enchantment.is_some()),
            (0x9f, particulars.unique.is_some()),
            (0x35, particulars.assembly.is_some()),
            (0x3e, particulars.item.poison.is_some()),
        ];
        for (kind, ours) in own {
            let has = |place| call!(game, 0x1_401a_6dc0, fn(Address, u32, u8) -> bool, item, place, kind);
            assert_eq!(ours, has(place as u32), "{kind:#x}");
            assert!(!has(held.stacks().len() as u32));
        }
    }
}

/// The numbers that are in a table of scattered entries. Those that are in use say where the next one is.
fn numbers_there(visitor: Address) -> Vec<u16> {
    const ENTRY: usize = 0x10;
    let (entries, count) = (read::<Address>(visitor, 0x28), read::<u32>(visitor, 0xc) as usize);
    let used = (0..count).map(|place| entries + place * ENTRY).filter(|&entry| read::<Address>(entry, 8) != 0);
    let mut numbers: Vec<_> = used.map(|entry| read(entry, 0)).collect();
    numbers.sort_unstable();
    numbers
}

/// What the game dispels: the objects.
static DISPELLED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

extern "win64" fn dispel(_: Address, object: Address, _: bool) {
    locked(&DISPELLED).push(read(object, 0x14));
}

/// The magic that the game wants to have ready.
static READY: Mutex<Vec<u32>> = Mutex::new(Vec::new());

extern "win64" fn get_ready(magic: Address) {
    locked(&READY).push(read(magic, 0x14));
}

pub fn replacements() -> [(usize, *const c_void); 2] {
    // `MagicTarget::Dispel` for all effects of an object, and `MagicItem::Preload`.
    [(0x1_40c6_b2c0, dispel as *const c_void), (0x1_4007_8140, get_ready as *const c_void)]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_things_together_say_the_same() {
    with_references(|loaded, game, player, container| {
        let forms = &loaded.forms;
        let random = &mut Random::new(22);
        write(player, 0x14, PLAYER);
        write(container, 0x14, CONTAINER);
        write(container, 0x1a, 0x40_u8);
        // Only what never goes away can be remembered by a thing.
        for reference in [player, container] {
            write(reference, 0x10, 0x400_u32);
        }
        let (mut found, mut magical) = ([0; 2], 0);
        for _ in 0..rounds(300) {
            let both = some_things(random, loaded, game);
            write(container, 0xf8, both.theirs);

            let some = both.ours.held().iter().map(Held::object).chain([FormId(7)]);
            for (object, id) in some.flat_map(|object| [0, PLAYER, CONTAINER, 99].map(|id| (object, id))) {
                // A `FindObjRefIDFunctor`: the object, the number if it has to be a single one, and the answer.
                let question = zeros(0x10);
                write(question, 0, if object == FormId(7) { 1 } else { loaded.address(object) });
                write(question, 8, id);
                call!(game, 0x1_40dd_92a0, fn(Address, Address, bool), container, question, false);
                let theirs = read::<u8>(question, 0xc) != 0;
                assert_eq!(
                    both.ours.has(object, Some(FormId(id)).filter(|id| *id != FormId(0))),
                    theirs,
                    "{object:?} {id:#x}"
                );
                found[usize::from(theirs)] += 1;
            }
            compare_magic(&both.ours, container, forms, game, &mut magical);
            for address in [false, true] {
                // An empty table, whose chains end at any place that is not in it.
                let visitor = zeros(0x40);
                write(visitor, 0x18, zeros(0x10));
                if address {
                    call!(game, 0x1_4042_04e0, fn(Address, Address, bool), container, visitor, false);
                } else {
                    call!(game, 0x1_4041_c830, fn(Address, Address), both.theirs, visitor);
                }
                assert_eq!(both.ours.used_numbers().into_iter().collect::<Vec<_>>(), numbers_there(visitor));
            }
        }
        write(container, 0xf8, 0_usize);
        println!("{found:?} references not found and found, {magical} things with magic");
        assert!(found.iter().all(|&count| count > 100) && magical > 20);
    });
}

fn compare_magic(ours: &Inventory, holder: Address, forms: &Forms, game: &Game, magical: &mut usize) {
    // The game looks at the first stack only, which need not be the one that is worn.
    if ours.worn().any(|(_, stack)| stack != 0) {
        return;
    }
    let magic = ours.worn_magic(forms);
    locked(&DISPELLED).clear();
    locked(&READY).clear();
    // Whom to dispel it from.
    let target = [1_usize, 0];
    call!(game, 0x1_40e1_88b0, fn(Address, *const usize), holder, target.as_ptr());
    assert_eq!(magic.iter().map(|(object, _)| object.0).collect::<Vec<_>>(), *locked(&DISPELLED));
    call!(game, 0x1_40e1_8950, fn(Address, *const usize), holder, target.as_ptr());
    let all: Vec<_> = magic.iter().flat_map(|(_, magic)| magic).map(|magic| magic.id.0).collect();
    assert_eq!(all, *locked(&READY));
    *magical += magic.len();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_armor_is_the_best() {
    with_references(|loaded, game, _, container| {
        let forms = &loaded.forms;
        let random = &mut Random::new(23);
        // A container takes the rating of the record. People decide by themselves.
        write(container, 0x1a, 0x40_u8);
        let mut fixed = 0;
        for _ in 0..rounds(500) {
            let mut both = some_things(random, loaded, game);
            let armor: Vec<_> = forms.armor.iter().map(|form| form.id).collect();
            for _ in 0..8 {
                let object = armor[random.below(armor.len() as u32) as usize];
                let particulars = some_particulars(object, random, forms);
                let marks = Marks::from_bits_retain([0, 1, 9, 8][random.below(4) as usize]);
                both.add(object, Stack { count: 1, marks, particulars }, loaded, game);
            }
            write(container, 0xf8, both.theirs);
            // The game takes weapons that stay on for armor too.
            let is_odd = |held: &Held| {
                forms.armor.get(held.object()).is_none()
                    && held.stacks()[0].is_worn()
                    && held.stacks().iter().any(|stack| stack.marks.contains(Marks::IS_FIXED))
            };
            let has_odd = both.ours.held().iter().any(is_odd);
            for _ in 0..6 {
                let part = Some(random.below(33)).filter(|&part| part < 32);
                let keeps_fixed = !has_odd && random.below(2) == 0;
                let rating =
                    |armor: &f4_forms::Form<f4_forms::equipment::Armor>, _: Option<&_>| f32::from(armor.data.rating);
                let ours = both.ours.best_armor(part, keeps_fixed, rating, forms);
                let best = [0_usize; 2];
                call!(
                    game,
                    0x1_403f_f2d0,
                    fn(Address, *const usize, u32, bool) -> Address,
                    container,
                    best.as_ptr(),
                    part.unwrap_or(u32::MAX),
                    keeps_fixed
                );
                let ours = ours.map_or([0; 2], |(object, stack)| {
                    let place = both.ours.held().iter().position(|held| held.object() == object).unwrap();
                    fixed += usize::from(both.ours.held()[place].can_take_off(stack) == Some(false));
                    [loaded.address(object), instance(game, stacks_there(both.item(place))[stack])]
                });
                // SAFETY: the game wrote there.
                assert_eq!(ours, unsafe { best.as_ptr().cast::<[usize; 2]>().read_volatile() });
            }
        }
        write(container, 0xf8, 0_usize);
        println!("{fixed} that cannot be taken off");
        assert!(fixed > 50);
    });
}

/// What the player was to drop: the object, the places of its stacks and how many.
static DROPPED: Mutex<Vec<(u32, Vec<u32>, u32)>> = Mutex::new(Vec::new());

/// Stands in for `PlayerCharacter::DropObject`, which gives the number of the new reference.
extern "win64" fn drop_object(
    _: Address,
    reference: &mut u32,
    object: &[Address; 2],
    stacks: Address,
    count: u32,
    _: Address,
    _: Address,
) -> Address {
    // A short array, whose items are in itself as long as the first bit says so.
    const IS_INSIDE: u32 = 1 << 31;
    let inside = read::<u32>(stacks, 0) & IS_INSIDE != 0;
    let (items, length) = (if inside { stacks + 8 } else { read(stacks, 8) }, read::<u32>(stacks, 0x18) as usize);
    let stacks = (0..length).map(|place| read(items, place * 4)).collect();
    locked(&DROPPED).push((read(object[0], 0x14), stacks, count));
    *reference = 0;
    std::ptr::from_mut(reference) as Address
}

#[test]
#[ignore = "needs the game's executable and files"]
fn entries_of_menus_are_dropped_from_the_same_stacks() {
    with_references(|loaded, game, player, container| {
        let random = &mut Random::new(24);
        let table: Address = read(player, 0);
        write(table, 0x758, drop_object as *const () as usize);
        let mut several = 0;
        for _ in 0..rounds(150) {
            let situation = Situation::some(random, container, player);
            IS_IN_POWER_ARMOR.store(false, Relaxed);
            let mut own = dress(player, random, loaded, game);
            fill(&mut own, 8, true, random, loaded, game);
            write(own.theirs, 0x74, PLAYER);
            let interface = make_interface(PLAYER);
            let [filter, sorter] = situation.there(PLAYER);
            call!(game, 0x1_40b0_e6d0, fn(Address, Address, Address), interface, filter, sorter);
            for (place, (object, stacks)) in entries_there(interface, &own, game).into_iter().enumerate() {
                locked(&DROPPED).clear();
                let count = 1 + random.below(5);
                call!(game, 0x1_40ae_cc40, fn(Address, u32), read::<Address>(interface, 0x60) + place * 0x20, count);
                let ours: Vec<_> = stacks.iter().map(|&stack| u32::from(stack)).collect();
                several += usize::from(ours.len() > 1);
                assert_eq!(*locked(&DROPPED), [(object.0, ours, count)]);
            }
        }
        println!("{several} entries of several stacks");
        assert!(several > 20);
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_battery_is_the_best() {
    /// Where the game has `fNewBatteryCapacity`. Things here have a health of at most 2.
    const CAPACITY: usize = 0x1_4372_a848;
    /// The fusion core.
    const BATTERY: FormId = FormId(0x7_5fe4);
    with_references(|loaded, game, _, _| {
        let random = &mut Random::new(25);
        // Mostly batteries, so that some have several stacks.
        let weapon = loaded.forms.weapons.iter().next().unwrap().id;
        let objects = [BATTERY, BATTERY, BATTERY, weapon];
        // SAFETY: the game has a number there, which other tests need.
        let before = unsafe { *game.global::<f32>(CAPACITY) };
        let mut counts = [0; 3];
        for _ in 0..rounds(400) {
            let capacity = [0.5, 1.5, 5.0][random.below(3) as usize];
            // SAFETY: the game has a number there.
            unsafe { *game.global::<f32>(CAPACITY) = capacity };
            let mut both = Both::new(game);
            for _ in 0..random.below(7) {
                let object = objects[random.below(objects.len() as u32) as usize];
                let mut particulars = Particulars::default();
                if random.below(6) != 0 {
                    // Some have as much left as others.
                    particulars.item.set_health(random.below(9) as f32 * 0.25);
                }
                let marks = Marks::from_bits_retain(0);
                both.add(object, Stack { count: 1, marks, particulars }, loaded, game);
            }
            // What is best so far: the object, the place of its stack, and then what is looked at now, how much is left
            // and the place.
            let best = zeros(0x20);
            for place in 0..both.ours.held().len() {
                let item = both.item(place);
                write(best, 0x10, item);
                write(best, 0x1c, 0_u32);
                call!(game, 0x1_40a9_8c50, fn(Address, Address) -> u32, item, best);
                if read::<f32>(best, 0x18) >= capacity {
                    break;
                }
            }
            let ours = both.ours.best_battery(|object| object == BATTERY, capacity);
            let (object, stack, left) =
                ours.map_or((0, 0, 0.0), |(object, stack, left)| (loaded.address(object), stack as u32, left));
            assert_eq!((object, stack, left), (read(best, 0), read(best, 8), read(best, 0x18)));
            counts[if object == 0 {
                0
            } else if left < capacity {
                1
            } else {
                2
            }] += 1;
        }
        // SAFETY: as above.
        unsafe { *game.global::<f32>(CAPACITY) = before };
        println!("{counts:?} without a battery, with an old one and a new one");
        assert!(counts.iter().all(|&count| count > 30));
    });
}
