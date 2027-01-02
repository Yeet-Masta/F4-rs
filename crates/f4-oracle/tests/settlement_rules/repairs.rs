//! What repairs take out of the containers.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_gameplay::{
    crafting::{Needs, bench::Bench},
    inventory::{Inventory, Particulars, Stack},
    settlement::building::RepairCosts,
};

use crate::{
    loaded::{nothing, with_forms},
    original::{Object, call, make_thing, read, room, write},
    stage::{THING, WORKSHOP, build_at, note, pick, take_deeds, with_all, write_handle},
};

/// What the game chooses for a repair. `BGSConstructibleObject::RefHasRequiredItems` is compared with
/// `Bench::choose` in the tests of workbenches.
static CHOSEN: Mutex<Vec<(Object, u32)>> = Mutex::new(Vec::new());

fn chosen() -> MutexGuard<'static, Vec<(Object, u32)>> {
    CHOSEN.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn choose(_: Object, _: Object, list: Object, is_repair: bool) -> bool {
    /// Adds something to such a list.
    const ADD: usize = 0x1_4021_f130;
    assert!(is_repair);
    // SAFETY: the test that runs holds the game, which called this. The signature is that of the original.
    let add: unsafe extern "win64" fn(Object, Object, u32) = unsafe { std::mem::transmute(ADD) };
    /// Where the list has its items, how large each is, and where it has its count.
    const ITEMS: usize = 8;
    const SIZE: usize = 0x10;
    const COUNT: usize = 8;
    for (place, &(object, count)) in chosen().iter().enumerate() {
        // SAFETY: the list is the one that the game wants to have filled.
        unsafe { add(list, object, 1) };
        // The game can choose none of something, which this function does not add.
        write(read::<Object>(list, ITEMS) + place * SIZE, COUNT, count);
    }
    true
}

extern "win64" fn give_back(_: Object, _: Object, _: Object, is_repair: bool) {
    note(("left over", is_repair));
}

extern "win64" fn take(object: Object, count: u32) {
    note((object, count));
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn repairs_take_the_same() {
    /// Whether the menu says what was used.
    const SHOWS_ITEMS: usize = 0x1_436d_c1e8;
    let functions: [(usize, *const c_void); 7] = [
        (0x1_402e_8400, choose as _),
        (0x1_40b2_5af0, give_back as _),
        (0x1_4020_6fa0, take as _),
        // `IsGodMode`, `QueueRepairWorkshopObject` and `RefillSharedWorkshopContainer`.
        (0x1_40ea_3ba0, nothing as _),
        (0x1_40d5_f230, nothing as _),
        (0x1_401f_5900, nothing as _),
        (0x1_40ae_1e90, nothing as _),
    ];
    with_forms(|loaded, game| {
        let (forms, catalog, recipes) = (&loaded.forms, loaded.catalog(), loaded.recipes());
        let junk: Vec<_> = forms.misc_items.iter().filter(|item| !item.data.components.is_empty()).collect();
        let built: Vec<_> = loaded.bases().into_iter().filter_map(|base| recipes.building(base)).collect();
        write(SHOWS_ITEMS, 0, false);
        let base = loaded.address(junk[0].id);
        let (mut repaired, mut doubled) = (0, 0);
        for seed in 1..=2_000 {
            let costs: RepairCosts = game.settings(if seed % 4 == 0 { seed } else { 0 });
            let mut random = Random::new(seed);
            let mut inventory = Inventory::default();
            for _ in 0..40 {
                let item = pick(&mut random, &junk);
                inventory.add(item.id, Stack::new(1 + random.below(200), Particulars::default()), forms);
            }
            let recipe = pick(&mut random, &built);
            // Larger things than those of the owner, as a part of a few is 1 in any case.
            let larger = |&(ingredient, count): &(_, u32)| (ingredient, count * 20);
            let ingredients: Vec<_> = recipe.data.ingredients.iter().map(larger).collect();
            let needs = Needs { ingredients: &ingredients, repair_factor: Some(costs.factor) };
            let Some(choice) = Bench::new([&inventory], &catalog).bill(&needs, &catalog) else {
                let bill = costs.bill(&ingredients, &mut Bench::new([&inventory], &catalog), &catalog);
                assert_eq!(bill, None);
                continue;
            };
            *chosen() = choice.used.iter().map(|&(object, count)| (loaded.address(object), count)).collect();

            let workbench = make_thing(game, WORKSHOP, base);
            let broken = make_thing(game, THING, base);
            build_at(game, workbench);
            loaded.show();
            /// Where the answer has what is repaired, and the recipe.
            const REPAIRED: usize = 0x10;
            const RECIPE: usize = 0x18;
            let answer = room(0x20);
            write_handle(game, broken, answer + REPAIRED);
            write(answer, RECIPE, loaded.address(recipe.id));
            take_deeds();
            with_all(game, &functions, |game| call!(game, 0x1_4023_cd40, fn(Object, i8), answer, 0));

            let ours = costs.bill(&ingredients, &mut Bench::new([&inventory], &catalog), &catalog).unwrap();
            assert_eq!(ours.left_over, choice.left_over);
            let used = ours.used.iter().map(|&(object, count)| format!("{:?}", (loaded.address(object), count)));
            let expected: Vec<_> = [format!("{:?}", ("left over", true))].into_iter().chain(used).collect();
            assert_eq!(expected, take_deeds(), "{seed}: {}", recipe.id);
            repaired += 1;
            doubled += usize::from(ours.used != choice.used);
        }
        assert!(repaired > 500 && doubled > 50, "{repaired} repairs, {doubled} where less is taken than chosen");
    });
}
