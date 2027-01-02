//! What the player is asked before something is repaired or scrapped.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_gameplay::settlement::{
    handling::{Item, Life},
    requests::{RepairAnswer, ask_repair, offers_scrapping},
};

use crate::{
    handling::{make_item, open_workbench, some_life},
    loaded::{nothing, with_forms},
    original::{Object, call, read, room, world, write},
    stage::{CURRENT_WORKSHOP, noting, pick, rarely, take_deeds, with_all, write_handle},
};

/// What the stand-ins for functions of the game answer.
#[derive(Clone, Copy, Default)]
struct Answers {
    base: Object,
    /// How often everything is there, if it is.
    possible: Option<u32>,
    is_free: bool,
    is_in_area: bool,
    is_in_hands: bool,
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn answers() -> MutexGuard<'static, Option<Answers>> {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn original_base(_: Object) -> Object {
    answers().unwrap().base
}

extern "win64" fn is_free() -> bool {
    answers().unwrap().is_free
}

extern "win64" fn is_in_area(_: Object, _: Object) -> bool {
    answers().unwrap().is_in_area
}

extern "win64" fn is_in_hands(_: Object) -> bool {
    answers().unwrap().is_in_hands
}

/// What the game does with each ingredient, to find out how often everything is there.
extern "win64" fn count_ingredient(search: Object, _: Object, _: u32) -> u32 {
    const IS_ENOUGH: usize = 0x10;
    const COUNT: usize = 0x18;
    match answers().unwrap().possible {
        Some(count) => write(read(search, COUNT), 0, count),
        None => write(read(search, IS_ENOUGH), 0, false),
    }
    1
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_player_is_asked_the_same() {
    /// `RequestRepairItem` and `CanScrapPlacementRef`.
    const REQUEST_REPAIR: usize = 0x1_4021_39a0;
    const CAN_SCRAP: usize = 0x1_4021_30f0;
    /// Where the game has what is in the player's hands, the container for everything that is shared, and whether
    /// several things are moved.
    const IN_HANDS: usize = 0x1_458d_f96c;
    const SHARED_CONTAINER: usize = 0x1_458d_fe3c;
    const ARE_SEVERAL: usize = 0x1_458d_f5f1;
    /// Where the game has the function of the system that puts texts together.
    const JOIN_TEXTS: usize = 0x1_42c1_7918;
    let functions: [(usize, *const c_void); 11] = [
        (0x1_4040_bc80, original_base as _),
        (0x1_401f_fdb0, count_ingredient as _),
        (0x1_40ea_3ba0, is_free as _),
        (0x1_401f_4960, is_in_area as _),
        (0x1_401f_2ee0, is_in_hands as _),
        // The names and texts for the message, and `CancelActiveEdit`.
        (0x1_4040_b760, nothing as _),
        (0x1_4004_31d0, nothing as _),
        (0x1_4015_99b0, nothing as _),
        (0x1_4020_b6e0, nothing as _),
        (0x1_412a_da60, noting!(RepairAnswer::Ask)),
        (0x1_412a_da10, noting!(RepairAnswer::NotEnough)),
    ];
    with_forms(|loaded, game| {
        let join_texts: usize = read(JOIN_TEXTS, 0);
        write(JOIN_TEXTS, 0, nothing as *const c_void);
        let (recipes, bases) = (loaded.recipes(), loaded.bases());
        let built: Vec<_> = bases.iter().copied().filter(|base| recipes.building(*base).is_some()).collect();
        let (mut heard, mut offered) = ([0; 3], 0);
        for seed in 1..=4_000 {
            let mut random = Random::new(seed);
            world().keywords.clear();
            let workbench = open_workbench(game, &[], &[], loaded);
            let kind = if rarely(&mut random, 4) { &bases } else { &built };
            let item = Item {
                base: pick(&mut random, kind),
                is_destroyed: !rarely(&mut random, 3),
                is_kept: rarely(&mut random, 8),
                life: if rarely(&mut random, 4) { some_life(&mut random) } else { Life::Thing },
                ..Item::default()
            };
            let count = pick(&mut random, &[0, 1, 2, 40, u32::MAX]);
            let now = Answers {
                base: loaded.address(item.base),
                possible: (!rarely(&mut random, 4)).then_some(count),
                is_free: rarely(&mut random, 4),
                is_in_area: !rarely(&mut random, 3),
                is_in_hands: rarely(&mut random, 3),
            };
            *answers() = Some(now);
            let thing = make_item(game, &item, workbench, loaded);
            write_handle(game, thing, IN_HANDS);
            write(SHARED_CONTAINER, 0, read::<u32>(CURRENT_WORKSHOP, 0));
            let (is_alone, only_scrap) = (!rarely(&mut random, 4), random.below(2) == 0);
            write(ARE_SEVERAL, 0, !is_alone);
            loaded.show();
            take_deeds();

            with_all(game, &functions, |game| {
                let was_asked = call!(game, REQUEST_REPAIR, fn(Object) -> bool, room(0x30));
                let possible = |recipe: &f4_forms::part::Recipe| {
                    if recipe.ingredients.is_empty() { Some(u32::MAX) } else { now.possible }
                };
                let ours = ask_repair(&item, now.is_free, &recipes, possible).map(|(_, answer)| answer);
                let deeds: Vec<_> = ours.iter().map(|answer| format!("{answer:?}")).collect();
                assert_eq!((deeds, ours.is_some()), (take_deeds(), was_asked), "{seed}: {item:?}");
                heard[ours.map_or(0, |answer| 1 + answer as usize)] += 1;

                let theirs = call!(game, CAN_SCRAP, fn(Object, Object, bool) -> bool, workbench, thing, only_scrap);
                let is_in_reach = now.is_in_area || now.is_in_hands;
                let ours = offers_scrapping(&item, is_in_reach, is_alone, only_scrap, &recipes, &loaded.forms);
                assert_eq!(ours, theirs, "{seed}: {item:?}");
                offered += u32::from(ours);
            });
            write(ARE_SEVERAL, 0, false);
            write(IN_HANDS, 0, 0_u32);
            write(SHARED_CONTAINER, 0, 0_u32);
        }
        write(JOIN_TEXTS, 0, join_texts);
        assert!(heard.iter().all(|count| *count > 300) && offered > 300, "{heard:?} answers, {offered} scrapped");
    });
}
