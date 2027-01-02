//! What the player may do with things, which recipe is for what, and what scrapping gives.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::{formulas::items::Scrapping, random::Random};
use f4_forms::{
    FormId, FormType, Link,
    effect::Spline,
    equipment::{Armor, Weapon},
    instance::{Assembly, Attached},
    keyword::Keyword,
};
use f4_gameplay::settlement::{
    handling::{Item, Life, has_scrap_components},
    scrapping::scrap_of,
};
use f4_oracle::game::Game;

use crate::{
    loaded::{Loaded, judge, set_seed, with_forms},
    original::{
        Object, Value, actor_value, call, change_functions, extra, known, known_form, make_thing, read, room, world,
        write,
    },
};

const TYPE: usize = 0x1a;
const ACTOR: u8 = 0x41;
const FLAGS: usize = 0x10;
const IS_DESTROYED: u32 = 1 << 23;
const WORKSHOP: FormId = FormId(0xff00_0100);
const THING: FormId = FormId(0xff00_0800);

/// Where the game has the workbench where the player builds.
const CURRENT_WORKSHOP: Object = 0x1_458d_fdbc;
/// What the stand-ins for functions of one reference answer.
static FACTS: Mutex<Facts> = Mutex::new(Facts { original: 0, is_about_to_explode: false, perk: 1.0 });

struct Facts {
    /// The base of somebody, if it is not the one that the reference has.
    original: Object,
    is_about_to_explode: bool,
    perk: f32,
}

fn facts() -> MutexGuard<'static, Facts> {
    FACTS.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "win64" fn original_base(_: Object) -> Object {
    facts().original
}

extern "win64" fn itself(thing: Object) -> Object {
    thing
}

extern "win64" fn is_about_to_explode(_: Object) -> bool {
    facts().is_about_to_explode
}

/// What perks do to scrap.
extern "win64" fn change_scrap(_: u32, _: Object, part: &mut f32) -> bool {
    *part *= facts().perk;
    true
}

/// A workbench where the player builds, with labels for recipes. Gives it with how many things of a kind are in it.
fn open_workbench(game: &Game, labels: &[Link<Keyword>], stored: &[(FormId, u32)], loaded: &Loaded) -> Object {
    const MAKE_EXTRA: usize = 0x1_400a_9190;
    const ADD_EXTRA: usize = 0x1_4004_2fa0;
    const STORE: usize = 0x1_401f_7bf0;
    let base = loaded.forms.misc_items.iter().next().unwrap().id;
    let workbench = make_thing(game, WORKSHOP, loaded.address(base));
    let mut known_world = world();
    known_world.keywords.extend(labels.iter().map(|label| (workbench, loaded.address(label.id))));
    known_world.keywords.insert((workbench, known_form(known::WORKSHOP)));
    drop(known_world);
    let data = room(0x58);
    call!(game, MAKE_EXTRA, fn(Object) -> Object, data);
    call!(game, ADD_EXTRA, fn(Object, Object), extra(workbench), data);
    for &(base, count) in stored {
        call!(game, STORE, fn(Object, u32, u32), data, base.0, count);
    }
    call!(game, 0x1_4041_1410, fn(Object, Object) -> Object, workbench, CURRENT_WORKSHOP);
    workbench
}

/// A weapon or armor with some parts that recipes make, and with one that is turned off.
fn some_parts(random: &mut Random, loaded: &Loaded) -> Assembly {
    let parts: Vec<_> = loaded.forms.parts.iter().collect();
    let parts = (0..1 + random.below(4)).map(|place| {
        let part = Link::new(parts[random.below(parts.len() as u32) as usize].id);
        Attached { part, index: 0, rank: 1, is_disabled: place == 2 }
    });
    Assembly { template: None, parts: parts.collect() }
}

fn write_parts(game: &Game, thing: Object, assembly: &Assembly, loaded: &Loaded) {
    let data = call!(game, 0x1_4004_2480, fn(Object) -> Object, room(0x28));
    for attached in &assembly.parts {
        let part = loaded.address(attached.part.id);
        call!(game, 0x1_4003_bf70, fn(Object, Object, u8, u8, bool), data, part, attached.index, attached.rank, false);
    }
    /// Where the data has its parts, and where each of them has its number and whether it is turned off.
    const PARTS: usize = 0x18;
    const PART_SIZE: usize = 8;
    const IS_DISABLED: usize = 6;
    let parts: Object = read(read(data, PARTS), 0);
    for (place, attached) in assembly.parts.iter().enumerate() {
        let part = parts + place * PART_SIZE;
        assert_eq!(read::<u32>(part, 0), attached.part.id.0);
        write(part, IS_DISABLED, attached.is_disabled);
    }
    call!(game, 0x1_4004_2fa0, fn(Object, Object), extra(thing), data);
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_recipes_build_and_scrap() {
    with_forms(|loaded, game| {
        /// `Workshop::GetRecipe`, by the number of a base, and `WorkshopCanSelectRef`.
        const RECIPE: usize = 0x1_401f_5be0;
        let (recipes, mut built) = (loaded.recipes(), 0);
        for base in loaded.bases() {
            let theirs = call!(game, RECIPE, fn(u32) -> Object, base.0);
            let ours = recipes.building(base).map_or(0, |recipe| loaded.address(recipe.id));
            assert_eq!(ours, theirs, "the recipe for {base}");
            built += usize::from(ours != 0);
            const IS_PRODUCT: u16 = 1;
            let is_product = read::<u16>(loaded.address(base), 0x18) & IS_PRODUCT != 0;
            assert_eq!(recipes.is_product(base), is_product, "whether a recipe makes {base}");
        }
        assert!(built > 1000, "{built} things can be built");
    });
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_menu_shows_the_same_recipes() {
    with_forms(|loaded, game| {
        /// `Workshop::WorkshopCanShowRecipe`.
        const CAN_SHOW: usize = 0x1_401f_5a40;
        let recipes = loaded.recipes();
        let benches: Vec<_> = loaded.forms.recipes.iter().filter_map(|recipe| recipe.data.workbench).collect();
        let mut shown = 0;
        for (seed, recipe) in (1..).zip(&loaded.forms.recipes) {
            set_seed(seed);
            let mut random = Random::new(seed);
            world().keywords.clear();
            let labels = [pick(&mut random, &benches), recipe.data.workbench.unwrap_or(benches[0])];
            let labels = &labels[usize::from(rarely(&mut random, 8))..];
            let categories: Vec<_> = recipe.data.categories.iter().flatten().copied().chain([benches[0]]).collect();
            let menu = (random.below(8) != 0).then(|| pick(&mut random, &categories));
            let product = recipe.data.product.map(|product| product.id).filter(|_| random.below(4) == 0);
            let stored: Vec<_> = product.into_iter().map(|product| (product, 2)).collect();
            open_workbench(game, labels, &stored, loaded);
            loaded.show();

            let label = menu.map_or(0, |menu| loaded.address(menu.id));
            let theirs = call!(game, CAN_SHOW, fn(Object, Object) -> bool, loaded.address(recipe.id), label);
            let count = stored.first().map_or(0, |(_, count)| *count);
            let ours = recipes.is_shown(&recipe.data, menu, labels, count, &judge);
            assert_eq!(ours, theirs, "whether {menu:?} shows {} at {labels:?}", recipe.id);
            shown += usize::from(ours);
        }
        assert!(shown > 300, "only {shown} are shown");
    });
}

/// One of these, as likely as another.
fn pick<T: Copy>(random: &mut Random, items: &[T]) -> T {
    items[random.below(items.len() as u32) as usize]
}

/// Once in so many times.
fn rarely(random: &mut Random, times: u32) -> bool {
    random.below(times) == 0
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_may_be_done_with_things() {
    with_forms(|loaded, game| {
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.replace(0x1_4040_bc80, original_base as *const c_void);
            game.replace(0x1_4021_3240, is_about_to_explode as *const c_void);
            game.replace(0x1_4056_0d00, change_scrap as *const c_void);
        }
        let game = &*game;
        let (recipes, catalog, bases) = (loaded.recipes(), loaded.catalog(), loaded.bases());
        let equipment: Vec<_> = (bases.iter().copied())
            .filter(|base| [Weapon::TAG, Armor::TAG].contains(&loaded.forms.type_of(*base).unwrap()))
            .collect();
        let benches: Vec<_> = loaded.forms.recipes.iter().filter_map(|recipe| recipe.data.workbench).collect();
        let scrapping: Scrapping = game.settings(0);
        let (mut counts, mut scrapped) = ([0; 6], 0);
        for seed in 1..=ROUNDS {
            set_seed(seed);
            let mut random = Random::new(seed);
            world().keywords.clear();
            let kind = if rarely(&mut random, 4) { &equipment } else { &bases };
            let base = pick(&mut random, kind);
            let labels: Vec<_> = (0..3).map(|_| pick(&mut random, &benches)).collect();
            let stored = [(base, random.below(3)), (pick(&mut random, &bases), 1)];
            let stored: Vec<_> = stored.into_iter().filter(|(_, count)| *count > 0).collect();
            let workbench = open_workbench(game, &labels, &stored, loaded);

            let is_actor = rarely(&mut random, 4);
            let life = match random.below(5) {
                _ if !is_actor => Life::Thing,
                0 | 1 => Life::Alive,
                2 => Life::Dead,
                _ => Life::Turret { has_health: random.below(2) == 0, is_dead: random.below(2) == 0 },
            };
            let item = Item {
                base,
                is_projectile: rarely(&mut random, 6),
                has_parts: false,
                is_kept: rarely(&mut random, 6),
                is_in_settlement: random.below(2) == 0,
                is_wire: loaded.forms.type_of(base) == Some(Spline::TAG),
                life,
                is_destroyed: rarely(&mut random, 4),
                is_about_to_explode: rarely(&mut random, 6),
            };
            let assembly = (rarely(&mut random, 3)).then(|| some_parts(&mut random, loaded));
            let item = Item { has_parts: assembly.is_some(), ..item };
            let count = if rarely(&mut random, 3) { 1 + random.below(20) } else { 1 };
            let perk = pick(&mut random, &[1.0, 1.0, 1.5, 2.0]);
            *facts() = Facts { original: loaded.address(base), is_about_to_explode: item.is_about_to_explode, perk };
            let thing = make_item(game, &item, workbench, loaded);
            if let Some(assembly) = &assembly {
                write_parts(game, thing, assembly, loaded);
            }
            if count > 1 {
                call!(game, 0x1_4008_6fb0, fn(Object, i16), extra(thing), count as i16);
            }

            let (forms, judge) = (&loaded.forms, &judge);
            let stored = stored.iter().find(|(stored, _)| *stored == base).map_or(0, |(_, count)| *count);
            let is = |address: usize| {
                // SAFETY: all of these take a reference and say yes or no.
                unsafe { game.function::<unsafe extern "win64" fn(Object) -> bool>(address)(thing) }
            };
            let has_workbench = random.below(2) == 0;
            let with_items = random.below(2) == 0;
            let bench = if has_workbench { workbench } else { 0 };
            let create = call!(game, 0x1_401f_4c00, fn(Object, Object) -> bool, bench, thing);
            let scrap = call!(game, 0x1_401f_4a60, fn(Object, bool) -> bool, thing, !with_items);
            let results = [
                ("selected", item.can_be_selected(&recipes), is(0x1_401f_49d0)),
                ("scrapped", item.can_be_scrapped(with_items, &recipes, forms), scrap),
                (
                    "built again",
                    item.can_be_built_again(has_workbench.then_some(&labels[..]), stored, judge, &recipes, forms),
                    create,
                ),
                ("stored", item.can_be_stored(judge, &recipes, forms), is(0x1_4021_3720)),
                ("moved", item.can_be_moved(&recipes, forms), is(0x1_4020_e4d0)),
                ("repaired", item.needs_repair(&recipes), is(0x1_401f_b730)),
            ];
            for (count, (what, ours, theirs)) in counts.iter_mut().zip(results) {
                assert_eq!(ours, theirs, "{seed}: whether {item:?} can be {what}");
                *count += u32::from(ours);
            }
            assert_eq!(item.can_be_carried(forms), is(0x1_401f_2e80), "{seed}: whether one can carry {item:?}");
            assert_eq!(has_scrap_components(base, forms), is(0x1_4020_e260), "{seed}: whether {base} has components");
            let is_in_settlement = item.is_in_settlement && !item.life.is_dead();
            assert_eq!(is_in_settlement, is(0x1_401f_2e00), "{seed}: whether {item:?} is in the settlement");
            let perks = |part| part * perk;
            let ours = scrap_of(&item, assembly.as_ref(), count, &scrapping, perks, &recipes, &catalog);
            let ours: Vec<_> = ours.into_iter().map(|(item, count)| (loaded.address(item), count)).collect();
            assert_eq!(ours, scrap_in_game(game, thing), "{seed}: what {count} of {item:?} with {assembly:?} give");
            scrapped += usize::from(ours.len() > 1);
        }
        assert!(scrapped > 500, "only {scrapped} things gave more than one kind of scrap");
        // All of these happen often enough.
        assert!(counts.iter().all(|count| (ROUNDS / 50..ROUNDS * 49 / 50).contains(count)), "{counts:?}");
    });
}

/// What the game gives for a thing: items, and how many of each.
fn scrap_in_game(game: &Game, thing: Object) -> Vec<(Object, u32)> {
    /// Where a list for a short time has its items, and how many there are.
    const ITEMS: usize = 8;
    const COUNT: usize = 0x18;
    let list = room(0x20);
    let collect = room(8);
    write(collect, 0, list);
    call!(game, 0x1_4022_80c0, fn(Object, bool, Object), thing, false, collect);
    let items: Object = read(list, ITEMS);
    (0..read::<u32>(list, COUNT) as usize)
        .map(|place| items + place * 16)
        .map(|item| (read(item, 0), read(item, 8)))
        .collect()
}

/// How many things are looked at.
const ROUNDS: u32 = 10_000;

/// A reference of the game that is the same as `item`.
fn make_item(game: &Game, item: &Item, workbench: Object, loaded: &Loaded) -> Object {
    const IS_PROJECTILE: usize = 0x5a8 / 8;
    /// The actor value `Health`.
    const HEALTH: usize = 0xd8;
    let thing = make_thing(game, THING, loaded.address(item.base));
    if item.is_projectile {
        change_functions(thing, 0, &[(IS_PROJECTILE, itself as *const c_void)]);
    }
    if item.is_destroyed {
        write(thing, FLAGS, read::<u32>(thing, FLAGS) | IS_DESTROYED);
    }
    if item.is_in_settlement {
        call!(game, 0x1_4048_1020, fn(Object, Object, Object), thing, workbench, known_form(known::ITEM));
    }
    loaded.show();
    let health = actor_value(game, HEALTH);
    let mut known_world = world();
    if item.is_kept {
        const NO_SCRAP: usize = 0x1_458d_fb28;
        known_world.keywords.insert((thing, known_form(NO_SCRAP)));
    }
    if item.life != Life::Thing {
        write(thing, TYPE, ACTOR);
    }
    known_world.machines.remove(&thing);
    known_world.dead.remove(&thing);
    if item.life.is_dead() {
        known_world.dead.insert(thing);
    }
    if let Life::Turret { has_health, .. } = item.life {
        known_world.machines.insert(thing);
        let value = Value { base: if has_health { 1.0 } else { 0.0 }, ..Value::default() };
        known_world.values.insert((thing, health), value);
    }
    thing
}
