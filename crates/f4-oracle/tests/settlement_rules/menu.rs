//! What the menu for building has, and how one gets around in it.

use std::{
    collections::HashMap,
    ffi::{CString, c_void},
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_forms::{FormId, FormType, Link, keyword::Keyword, part::Recipe};
use f4_gameplay::settlement::{
    building::Stored,
    menu::{Menu, Node, Shelf, Side, available, wire_recipe},
};
use f4_oracle::game::Game;

use crate::{
    handling::open_workbench,
    loaded::{Loaded, judge, nothing, set_seed, with_forms},
    original::{Object, array, call, known_form, read, world, write},
    stage::{CURRENT_WORKSHOP, pick, with_all},
};

/// Where the game has the menu, the recipe for wires, and the row where the player is.
const ROOT: usize = 0x1_458e_0850;
const WIRE_RECIPE: usize = 0x1_458e_08c8;
const ROW: usize = 0x1_458d_f5dc;
const LAST_WORKSHOP: usize = 0x1_458d_fdc0;
const SHARED_CONTAINER: usize = 0x1_458d_fe3c;
const ROOT_LIST: usize = 0x1_458e_0838;
const WIRE_ICON: usize = 0x1_459d_6fb0;
const FREE_BUILD: usize = 0x1_458e_0758;

/// Names that the forms have here, by number. Some have none, and some have the same.
static TITLES: Mutex<Option<HashMap<u32, CString>>> = Mutex::new(None);

fn titles() -> MutexGuard<'static, Option<HashMap<u32, CString>>> {
    TITLES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn title(id: FormId) -> &'static str {
    const WORDS: [&str; 7] = ["Wall", "wall", "Roof", "Ä", "", "Chair", "Small Chair"];
    let mut titles = titles();
    let titles = titles.get_or_insert_default();
    let title = titles.entry(id.0).or_insert_with(|| {
        let number = id.0.wrapping_mul(0x9e37_79b1) >> 20;
        let word = WORDS[number as usize % WORDS.len()];
        let title = if word.is_empty() { String::new() } else { format!("{word} {}", number % 50) };
        CString::new(title).unwrap()
    });
    // SAFETY: nothing ever takes a title out of the map or changes it, and moving a `CString` leaves its text in place.
    unsafe { std::ffi::CStr::from_ptr(title.as_ptr()) }.to_str().unwrap()
}

/// `TESFullName::GetFullName`.
extern "win64" fn title_in_game(form: Object) -> *const u8 {
    title(FormId(read(form, 0x14))).as_ptr()
}

/// How often something can be built, which is not what these tests are about.
static POSSIBLE: Mutex<u32> = Mutex::new(0);

/// What the game does with each ingredient, to find that out.
extern "win64" fn count_ingredient(search: Object, _: Object, _: u32) -> u32 {
    const COUNT: usize = 0x18;
    write(read(search, COUNT), 0, *POSSIBLE.lock().unwrap_or_else(PoisonError::into_inner));
    1
}

/// A place in the menu of the game must be the same as ours, with everything below it.
fn assert_same(ours: &[Node], parent: Object, row: u16, loaded: &Loaded, count: &mut usize) {
    let theirs: Vec<Object> = array(parent, 0x10);
    assert_eq!(ours.len(), theirs.len(), "in row {row}");
    let address = |id: Option<FormId>| id.map_or(0, |id| loaded.address(id));
    for (place, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        let recipe = address(ours.recipe.map(|recipe| recipe.id));
        let source = if ours.is_of_list { recipe } else { 0 };
        let expected = [address(ours.label.map(|label| label.id)), recipe, source, address(ours.form)];
        let found = [0, 0x28, 0x30, 0x38].map(|offset| read::<Object>(theirs, offset));
        assert_eq!(expected, found, "{ours:?} in row {row}");
        assert_eq!([read::<u16>(theirs, 0x44), read(theirs, 0x46)], [row, place as u16]);
        *count += 1;
        assert_same(&ours.children, theirs, row + 1, loaded, count);
    }
}

/// Lets the game choose the first thing wherever nothing is chosen yet.
///
/// It does so when it first looks for what is chosen in a row, but then it goes on to the row below and says that there
/// is nothing, or something else. So the same question has another answer the second time.
fn choose_first(game: &Game) {
    const ROWS: u32 = 8;
    for _ in 0..ROWS {
        call!(game, 0x1_401f_8cd0, fn(u32, &mut u32) -> Object, ROWS, &mut 0);
    }
}

/// What is chosen must be the same, and where one can go from there.
fn assert_same_choice(ours: &Menu, game: &Game, loaded: &Loaded) {
    let row = ours.row() as u32;
    assert_eq!(row, u32::from(read::<u16>(ROW, 0)));
    let mut column = 0;
    choose_first(game);
    let theirs = call!(game, 0x1_401f_8cd0, fn(u32, &mut u32) -> Object, row, &mut column);
    let chosen = ours.chosen(ours.row()).expect("something in this row");
    assert_eq!(chosen.label.map_or(0, |label| loaded.address(label.id)), read::<Object>(theirs, 0));
    assert_eq!(chosen.form.map_or(0, |form| loaded.address(form)), read::<Object>(theirs, 0x38));
    let theirs = [0x1_4020_b490, 0x1_4020_b4b0, 0x1_4020_b4f0, 0x1_4020_b530];
    let theirs = theirs.map(|address| call!(game, address, fn() -> bool));
    let sides = [Side::Left, Side::Right].map(|side| ours.can_step(side));
    assert_eq!([ours.can_go_back(), ours.can_go_on(), sides[0], sides[1]], theirs);

    let text = [0_u8; 0x200];
    call!(game, 0x1_401f_8dc0, fn(*const u8, *const u8) -> bool, text.as_ptr(), c">".as_ptr().cast());
    let theirs = text.split(|byte| *byte == 0).next().unwrap();
    let ours: String = ours.path().iter().map(|label| format!(">{}", title(label.id))).collect();
    assert_eq!(ours.trim_start_matches('>'), String::from_utf8_lossy(theirs).trim_start_matches('>'));
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_menu_has_the_same_places() {
    let functions: [(usize, *const c_void); 3] = [
        (0x1_4015_99b0, title_in_game as _),
        (0x1_401f_fdb0, count_ingredient as _),
        // `PlacementItemData::Clear`: nothing is in the player's hands.
        (0x1_4024_1160, nothing as _),
    ];
    with_forms(|loaded, game| {
        let root: Link<f4_forms::list::FormList> = loaded.named("WorkshopMenuRootFormList_DO");
        let icon = loaded.named::<Keyword>("WorkshopIconWire").id;
        for (place, form) in [(ROOT_LIST, loaded.address(root.id)), (WIRE_ICON, loaded.address(icon))] {
            write(place, 0, form);
        }
        let free_build = game.create_form(Keyword::TAG).unwrap().address;
        write(FREE_BUILD, 0, free_build);
        loaded.show();
        // The label that most recipes are for.
        let mut benches: HashMap<FormId, usize> = HashMap::new();
        for bench in loaded.forms.recipes.iter().filter_map(|recipe| recipe.data.workbench) {
            *benches.entry(bench.id).or_default() += 1;
        }
        let bench = *benches.iter().max_by_key(|(_, count)| **count).unwrap().0;
        let recipes = loaded.recipes();
        let things: Vec<_> = (loaded.forms.recipes.iter())
            .filter(|recipe| recipe.data.workbench == Some(Link::new(bench)))
            .filter_map(|recipe| recipe.data.product)
            .map(|product| product.id)
            .collect();
        let forms = &loaded.forms;
        let (mut places, mut bookmark) = (0, None);
        for seed in 1..=ROUNDS {
            set_seed(seed);
            let mut random = Random::new(seed);
            world().keywords.clear();
            let labels = [Link::<Keyword>::new(bench)];
            let mut stored: Vec<_> =
                (0..random.below(4) * 15).map(|_| (pick(&mut random, &things), 1 + random.below(3))).collect();
            stored.sort_unstable();
            stored.dedup_by_key(|(id, _)| *id);
            let workbench = open_workbench(game, &labels, &stored, loaded);
            let is_free = random.below(4) == 0;
            // The game only looks for ingredients if there is a container with them.
            write(SHARED_CONTAINER, 0, read::<u32>(CURRENT_WORKSHOP, 0));
            if is_free {
                world().keywords.insert((workbench, known_form(FREE_BUILD)));
            }
            loaded.show();
            // It stays where it was if it is the workbench of the last time.
            let is_same = bookmark.is_some() && random.below(3) != 0;
            write(LAST_WORKSHOP, 0, if is_same { read::<u32>(CURRENT_WORKSHOP, 0) } else { 1 });

            let in_workbench = Stored::new(stored.clone());
            let shelf = Shelf {
                forms,
                recipes: &recipes,
                workbench: &labels,
                stored: &in_workbench,
                unsorted: None,
                judge: &judge,
                title: &|id| title(id),
            };
            let mut ours = Menu::new(&forms.get(root).unwrap().data, &shelf);
            with_all(game, &functions, |game| {
                call!(game, 0x1_4021_22e0, fn());
                assert_same(ours.nodes(), ROOT, 0, loaded, &mut places);
                let wire = wire_recipe(forms, icon, &labels).map_or(0, |recipe| loaded.address(recipe.id));
                assert_eq!(wire, read::<Object>(WIRE_RECIPE, 0));
                if let Some(bookmark) = bookmark.take().filter(|_| is_same) {
                    ours.go_back_to(bookmark);
                }
                for _ in 0..30 {
                    assert_same_choice(&ours, game, loaded);
                    assert_same_count(&ours, &stored, is_free, &mut random, game, loaded);
                    match random.below(4) {
                        0 => {
                            let row = if random.below(3) == 0 { ours.row().saturating_sub(1) } else { ours.row() + 1 };
                            ours.go_to(row);
                            write(ROW, 0, ours.row() as u16);
                        }
                        side => {
                            let side = if side == 1 { Side::Left } else { Side::Right };
                            let context = crate::original::room(0x30);
                            let step = 0x1_4020_b580;
                            let moved = call!(game, step, fn(bool, Object) -> bool, side == Side::Left, context);
                            assert_eq!(ours.step(side), moved);
                        }
                    }
                }
            });
            bookmark = ours.bookmark();
        }
        assert!(places > 3_000, "only {places} places");
    });
}

/// How many of the chosen thing can be built must be the same.
fn assert_same_count(
    ours: &Menu,
    stored: &[(FormId, u32)],
    is_free: bool,
    random: &mut Random,
    game: &Game,
    loaded: &Loaded,
) {
    let chosen = ours.chosen(ours.row()).unwrap();
    let Some(recipe) = chosen.recipe else { return };
    let recipe: &Recipe = &loaded.forms.get(recipe).unwrap().data;
    let possible = random.below(5);
    *POSSIBLE.lock().unwrap_or_else(PoisonError::into_inner) = possible;
    let (mut theirs, mut column) = (0, 0);
    let row = ours.row() as u32;
    call!(game, 0x1_401f_8cd0, fn(u32, &mut u32) -> Object, row, &mut column);
    assert!(call!(game, 0x1_4020_d7f0, fn(&mut u32, u32, u32) -> bool, &mut theirs, row, column));
    // The game is only asked for something that takes anything.
    let possible = if recipe.ingredients.is_empty() { u32::MAX } else { possible };
    let stored = stored.iter().find(|(id, _)| Some(*id) == chosen.form).map_or(0, |(_, count)| *count);
    assert_eq!(available(stored, Some(possible), recipe.conditions.hold(judge), is_free), theirs);
}

/// How many menus are made.
const ROUNDS: u32 = 25;
