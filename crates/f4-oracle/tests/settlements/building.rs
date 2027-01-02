//! What building costs, how much may stand in a settlement, and what is stored.

use std::{
    ffi::c_void,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use f4_core::formulas::items::Scrapping;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType,
    component::Component,
    equipment::{Armor, Weapon},
    furnishing::Static,
    item::MiscItem,
};
use f4_gameplay::settlement::building::{
    BuildingExperience, BuildingPause, RepairCosts, ScrapPart, Scrapped, Size, SizeLimits, Stored, possible_count,
    scrap,
};
use f4_oracle::{assert_same, game::Game, numbers::many_cases};
use proptest::prelude::*;

use crate::{
    original::{Object, alone, array, call, make_thing, read, room, with_stand_in, write},
    power::Settlement,
};

/// Where the game keeps how much there is in the settlement, and how much there may be.
const DRAWS: usize = 0x1_458d_f61c;
const TRIANGLES: usize = 0x1_458d_f620;
const MOST_DRAWS: usize = 0x1_458d_fdc4;
const MOST_TRIANGLES: usize = 0x1_458d_fe2c;

/// What the stand-ins below give or were told.
static MESHES: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
static WORTH: AtomicU32 = AtomicU32::new(0);
static POINTS: AtomicU32 = AtomicU32::new(0);
static PERK: AtomicU32 = AtomicU32::new(0);

extern "win64" fn meshes_of(_: Object, sums: Object) {
    let [draws, triangles]: [Object; 2] = read(sums, 0);
    write(draws, 0, f32::from_bits(MESHES[0].load(Ordering::Relaxed)));
    write(triangles, 0, MESHES[1].load(Ordering::Relaxed));
}

extern "win64" fn worth(_: Object, _: Object) -> u32 {
    WORTH.load(Ordering::Relaxed)
}

extern "win64" fn learn(_: Object, points: f32, _: bool, _: Object) {
    POINTS.store(points.to_bits(), Ordering::Relaxed);
}

/// How many items of a form there are: the number that stands where forms have their own.
extern "win64" fn available(_: Object, item: Object) -> u32 {
    read(item, 0x14)
}

extern "win64" fn no_components(_: Object, _: Object, _: bool) -> u32 {
    0
}

extern "win64" fn is_item(base: Object) -> bool {
    let id: u32 = read(base, 0x14);
    id & 1 == 1
}

extern "win64" fn change_scrap(_: u32, _: Object, factor: &mut f32) -> bool {
    *factor *= f32::from_bits(PERK.load(Ordering::Relaxed));
    true
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn settlements_are_as_full(
        size in prop::array::uniform2(0_u32..20_000_000),
        most in prop::array::uniform2(prop_oneof![Just(0), 0_u32..20_000_000]),
    ) {
        let game = alone();
        let ours = Size { triangles: size[0], draws: size[1] }.part_of(Size { triangles: most[0], draws: most[1] });
        for (place, number) in [(TRIANGLES, size[0]), (DRAWS, size[1]), (MOST_TRIANGLES, most[0]), (MOST_DRAWS, most[1])] {
            write(place, 0, number);
        }
        assert_same!(ours, call!(game, 0x1_401e_e770, fn() -> f32));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn repairs_cost_the_same(seed: u32, count in 0_u32..5000) {
        let game = alone();
        let costs: RepairCosts = game.settings(seed);
        let theirs = call!(game, 0x1_401f_b000, fn(bool, u32) -> u32, true, count);
        // Settings that make no sense can ask for more than there are numbers.
        if count as f32 * costs.factor < 1e9 {
            prop_assert_eq!(costs.count(count), theirs);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn building_teaches_the_same(seed: u32, value in -100_i32..5000) {
        let mut game = alone();
        let experience: BuildingExperience = game.settings(seed);
        WORTH.store(value as u32, Ordering::Relaxed);
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.replace(0x1_4016_9b10, worth as *const c_void);
            game.replace(0x1_40db_90f0, learn as *const c_void);
        }
        call!(game, 0x1_401f_c400, fn(Object), 0);
        assert_same!(experience.points(value), f32::from_bits(POINTS.load(Ordering::Relaxed)));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn stored_things_are_the_same(steps in prop::collection::vec((0_usize..3, prop::option::of(0_u32..4)), 1..20)) {
        const STORED: usize = 0x38;
        let game = alone();
        let settlement = Settlement::new(&game, 0);
        let things = [1_u32, 2, 3].map(|number| {
            let base = game.create_form(MiscItem::TAG).unwrap().address;
            write(base, 0x14, number);
            make_thing(&game, FormId(0x0200_0000 + number), base)
        });
        let mut ours = Stored::default();
        for (place, step) in steps {
            let id = FormId(place as u32 + 1);
            if let Some(count) = step {
                ours.add(id, count);
                call!(game, 0x1_401f_7bf0, fn(Object, u32, u32), settlement.extra, id.0, count);
            } else {
                let theirs = call!(game, 0x1_401f_7e50, fn(Object, Object) -> bool, settlement.extra, things[place]);
                assert_eq!(ours.take(id), theirs);
            }
            let theirs = array::<Object>(settlement.extra, STORED).into_iter().map(|stored| (FormId(read(stored, 0)), read(stored, 4)));
            assert_eq!(ours.things(), theirs.collect::<Vec<_>>());
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn as_many_can_be_built(
        parts in prop::collection::vec((0_u32..12, prop_oneof![0_u32..100, 0_u32..2_000_000]), 0..5),
        seed: u32,
        is_repair: bool,
    ) {
        const PARTS: usize = 0x50;
        let mut game = alone();
        let costs: RepairCosts = game.settings(seed % 2);
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.replace(0x1_403f_b480, available as *const c_void);
            game.replace(0x1_4040_0370, no_components as *const c_void);
        }
        let (recipe, list, items) = (room(0x60), room(0x20), room(0x10 * parts.len().max(1)));
        write(recipe, PARTS, list);
        write(list, 0, items);
        write(list, 0x10, parts.len() as u32);
        for (place, (needed, available)) in parts.iter().enumerate() {
            write(items, place * 0x10, item_with_number(&game, place, *available));
            write(items, place * 0x10 + 8, *needed);
        }
        let ours = possible_count(parts.iter().map(|&(needed, available)| {
            (if is_repair { costs.count(needed) } else { needed }, available)
        }));
        let (workbench, mut count) = (room(0x10), 0);
        let evaluate = 0x1_401f_c7d0;
        let can = call!(game, evaluate, fn(Object, &Object, bool, &mut u32) -> bool, recipe, &workbench, is_repair, &mut count);
        prop_assert_eq!(ours.is_some(), can);
        // Without any part that is needed, the game says 0.
        prop_assert_eq!(ours.filter(|count| *count < u32::MAX).unwrap_or(0), count);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn scrap_is_the_same(
        seed: u32,
        kind in 0_usize..5,
        can_be_carried: bool,
        has_scrap_recipe: bool,
        count in 0_u32..1000,
        component_factor in prop::option::of(0.0_f32..1.5),
        perk in 0.5_f32..3.0,
    ) {
        /// The table of things whose recipes say what they give: how many places it has, its end and its places.
        const RECIPES: [usize; 3] = [0x1_436d_bd84, 0x1_436d_bd90, 0x1_436d_bda0];
        let mut game = alone();
        let scrapping: Scrapping = game.settings(seed);
        let tag = [Static::TAG, Weapon::TAG, Armor::TAG, MiscItem::TAG, Tag(*b"FLOR")][kind];
        PERK.store(perk.to_bits(), Ordering::Relaxed);
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.replace(0x1_4014_f2a0, is_item as *const c_void);
            game.replace(0x1_4056_0d00, change_scrap as *const c_void);
            game.replace(0x1_402c_d880, factor_of as *const c_void);
        }
        static BASES: OnceLock<[Object; 6]> = OnceLock::new();
        let bases = BASES.get_or_init(|| {
            [Static::TAG, Weapon::TAG, Armor::TAG, MiscItem::TAG, Tag(*b"FLOR"), Component::TAG]
                .map(|tag| game.create_form(tag).unwrap().address)
        });
        let (base, reward) = (bases[kind], if component_factor.is_some() { bases[5] } else { bases[3] });
        write(base, 0x14, if can_be_carried { 1_u32 } else { 2 });
        FACTOR.store(component_factor.unwrap_or(1.0).to_bits(), Ordering::Relaxed);
        let (entry, old) = (room(0x10), (read::<u32>(RECIPES[0], 0), read::<Object>(RECIPES[2], 0)));
        write(entry, 0, if has_scrap_recipe { read::<u32>(base, 0x14) } else { 0 });
        write(entry, 8, read::<Object>(RECIPES[1], 0));
        write(RECIPES[0], 0, 1_u32);
        write(RECIPES[2], 0, entry);
        let theirs = call!(game, 0x1_401f_5540, fn(Object, Object, u32) -> u32, base, reward, count);
        write(RECIPES[0], 0, old.0);
        write(RECIPES[2], 0, old.1);

        let part = ScrapPart { item: FormId(7), count, component_factor };
        let ours = scrap(Scrapped { base: tag, is_item: can_be_carried, has_scrap_recipe }, 1, [part], &scrapping, |factor| factor * perk);
        // A factor below 0 gives no number in either, but not the same one.
        if scrapping.buildable_factor >= 0.0 && (count as f32 * scrapping.buildable_factor) < 1e8 {
            prop_assert_eq!(ours.first().map_or(0, |(_, count)| *count), theirs);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn sizes_add_up_the_same(
        seed: u32,
        steps in prop::collection::vec((any::<bool>(), 0_u32..50, 0_u32..50, 0_u32..100_000), 1..20),
    ) {
        const CURRENT_SETTLEMENT: usize = 0x1_458d_fdbc;
        static THING: OnceLock<Object> = OnceLock::new();
        let mut game = alone();
        let limits: SizeLimits = game.settings(seed % 2);
        // SAFETY: the signature is that of the original.
        unsafe { game.replace(0x1_4022_b0f0, meshes_of as *const c_void) };
        let thing = *THING.get_or_init(|| game.create_form(Tag(*b"REFR")).unwrap().address);
        write(CURRENT_SETTLEMENT, 0, 0_u32);
        let mut ours = Size::default();
        write(TRIANGLES, 0, 0_u32);
        write(DRAWS, 0, 0_u32);
        for (is_new, meshes, effects, triangles) in steps {
            let draws = meshes as f32 + effects as f32 * limits.effect_draws;
            prop_assume!((0.0..1e9).contains(&draws));
            MESHES[0].store(draws.to_bits(), Ordering::Relaxed);
            MESHES[1].store(triangles, Ordering::Relaxed);
            let size = Size::of_thing(triangles, meshes, effects, &limits);
            if is_new {
                ours.add(size);
                call!(game, 0x1_4020_50f0, fn(Object), thing);
            } else {
                ours.remove(size);
                call!(game, 0x1_4020_5250, fn(Object), thing);
            }
            prop_assert_eq!(ours, Size { triangles: read(TRIANGLES, 0), draws: read(DRAWS, 0) });
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn one_waits_as_long_after_building(seed: u32, has_resources: bool) {
        const PAUSE: usize = 0x1_458d_f60c;
        let mut game = alone();
        let pause: BuildingPause = game.settings(seed);
        HAS_RESOURCES.store(has_resources, Ordering::Relaxed);
        with_stand_in(&mut game, 0x1_401f_3000, has_resources_stand_in as *const c_void, |game| {
                call!(game, 0x1_4020_4d90, fn());
        });
        assert_same!(pause.after(has_resources), read(PAUSE, 0));
    }
}

static FACTOR: AtomicU32 = AtomicU32::new(0);
static HAS_RESOURCES: AtomicBool = AtomicBool::new(false);

extern "win64" fn factor_of(_: Object) -> f32 {
    f32::from_bits(FACTOR.load(Ordering::Relaxed))
}

extern "win64" fn has_resources_stand_in(_: Object) -> bool {
    HAS_RESOURCES.load(Ordering::Relaxed)
}

/// An item of which there are so many.
fn item_with_number(game: &Game, place: usize, number: u32) -> Object {
    static ITEMS: OnceLock<Vec<Object>> = OnceLock::new();
    let items = ITEMS.get_or_init(|| (0..5).map(|_| game.create_form(MiscItem::TAG).unwrap().address).collect());
    write(items[place], 0x14, number);
    items[place]
}
