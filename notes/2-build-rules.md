# 2-build-rules: storing, scrapping, repairing, wires and doors

Dependencies: none that is new.

Everything is in `f4_gameplay::settlement`, next to what `2-settlements` made. What moves and places a thing belongs to `2-build-place`.

## What there is

| What | Where |
|---|---|
| Which recipe builds a thing and which one says what it gives; what the menu shows | `recipes::Recipes` |
| What the player may choose, scrap, store, move, build again or repair | `handling::Item` |
| What scrap is in a thing, with its parts and with perks | `scrapping::scrap_of` |
| What is done when a thing is stored or scrapped, what is undone for it, and when something joins or leaves a settlement | `removal::{store, scrap, part, set_belonging}` |
| What is asked before repairs and scrapping, and what repairs take | `requests`, `building::RepairCosts::bill` |
| What follows when a thing gets power, loses it, breaks, is repaired or switched, or when a turret dies | `changes` |
| Wires: their ends, how they hang, which ones follow a thing that is moved, wires of plugins | `wires` |
| Terminals that open doors and work machines through wires | `terminals::establish` |
| Settlements that share what they have through caravans | `sharing::containers` |
| Beds under a roof | `beds` |
| Beginning to build, each picture of it, the border, and the end | `session::Session` |
| The tree of the building menu, and the way through it | `menu::Menu` |
| Grids and stored things in saves | `saved::{restore, save}` |
| What menus, conditions, the console and plugins ask | `questions` |

The functions change nothing in the world. They give back lists of steps in the order of the original, such as `removal::Step` and `session::Step`. Whoever has the world does them, and tells scripts and menus. The documentation of each step says what it is.

## What others have to give

- `wires::Links`: the links between references with their labels.
- `handling::Item`, `removal::Leaving`, `changes::Repaired` and `session::Moment`: what is known about a thing or a moment, as plain data.
- `beds::ShelterSearch`: the shapes that a ball hits. `Probe::over` says which balls to cast, and `Probe::is_under_roof` counts the hits.
- `crafting::Judge` for conditions, `crafting::Catalog` and `Bench` for components.
- `removal::set_belonging` and `questions::searched_cells` are what plugins ask for with `SetIsWorkshopItem` and `EnumerateLoadedWorkshops`.

## Proof

`crates/f4-oracle/tests/settlement_rules.rs`. The game's own functions run in the test process (C1). Its recipes, keywords, lists, parts and junk are those of the owner's official plugins, read by the game itself. The settlements are made up.

| Test | What it compares |
|---|---|
| `handling::the_same_recipes_build_and_scrap` | The recipe of every thing that any recipe makes, more than 1,000 |
| `handling::the_menu_shows_the_same_recipes` | Each recipe of the owner, with other labels, conditions and stored things |
| `handling::the_same_may_be_done_with_things` | 10,000 things, people and turrets: what may be done with them, the scrap in them, and how a whole settlement is cleared |
| `removal::things_go_by_the_same_steps` | Storing and scrapping of any kind of thing: what is done, in which order |
| `removal::the_same_ties_are_undone` | What is undone with wires, people, things on top and echoes |
| `removal::things_join_by_the_same_steps` | Joining and leaving for plugins |
| `requests::the_player_is_asked_the_same` | 4,000 requests for repairs, and when scrapping is offered |
| `repairs::repairs_take_the_same` | What repairs take, with other costs |
| `changes::*` | Resources that are lost and regained, power, repairs, stages of damage, doors that one can pass, switches, and what follows for the settlement |
| `wires::*` | Ends, other ends, wires that follow, connecting and disconnecting, wires of plugins, where wires are fixed and how they hang |
| `terminals::terminals_open_the_same_doors` | The links of terminals to doors, lights and turrets in grids with switches |
| `sharing::the_same_containers_are_shared` | Which containers count, through caravans |
| `beds::the_same_beds_are_sheltered` | Where the balls are cast and how large they are, and what becomes of the bed for any number of hits |
| `session::building_goes_on_in_the_same_steps` | Beginning, any number of pictures inside and outside the border, leaving, and beginning again |
| `menu::the_menu_has_the_same_places` | The whole tree, 30 steps through it in 25 menus, the path that is shown, and how many can be built |
| `saved::*` | 500 made-up settlements through the game's reading and writing, all settlements in the owner's saves, and which things share a grid |
| `questions::*` | What is missing, the nearest workbench, the size, the number of built things, the cells that are searched, when building is refused, where happiness goes |

The official plugins lack some cases, so the test adds them to the records for both sides: deleted recipes, things with a recipe for building and one for scrapping, and a list of the menu that leads to nothing but its own label.

Everything is the same bit for bit, but for the changes below. Each test passes alone, and all of them together pass in mixed orders. One such order showed that a test left a changed pointer behind, which is repaired.

## Decisions, with reasons

- **Steps instead of effects.** The original changes references, scripts, sounds and menus in between. A list of steps can be compared with the order of the calls in the game, and needs nothing from the world.
- **No shared container.** The original moves everything that settlements share into a hidden container and fills it again after each change. `Bench` counts what is in all containers. `Step::RefillShared` says when the numbers on the screen have to be counted again.
- **No lists of listeners.** Who wants to know something gets it from the steps.
- **Each ball for beds is cast by itself**, so that no hits have to be sorted by ball.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| First look at a row of the building menu | Chooses the first thing there, but goes one row too deep that one time. It also says then that one cannot go on | Chooses the first thing and stays in the row | Nobody, or a button that is missing for one picture | `menu::the_menu_has_the_same_places` calls it once before it compares |
| Lists of the building menu that are in themselves | Hang the game | Stop after 32 lists | Mods with such a list | None, as the original has no answer |

Found and not changed:

- Repairs take a part of a part. What was chosen is enough for the repair, and only a part of that goes. Junk that was chosen without any is taken once, too. What is left over from the junk is given back in full.
- Something that takes nothing to build can never be repaired, unless building is free.
- A turret that breaks twice loses its resources twice, and gets back half of that.
- The search for a roof counts the height of a bed twice.
- A door that shares power with a terminal without wires keeps its link when that ends.
- Whether two things are wired is only asked of the first wire between them.
- Cleared settlements also store things outside their border, but scrap nothing there.

## Not done, or not tested

- **`Workshop::Update` as a whole.** `Session::pass` was compared for pictures without anything in the player's hands. The rest of it belongs to what `2-build-place` does, so its row stays `todo`.
- **Nothing calls these functions in the running game yet.** All of this is compared function by function. There was no test of a whole evening of building.
- `Probe::is_under_roof` was compared with the rule for a number of hits, but the hits are made up. Real shapes need the world of physics.
- The real saves have two settlements, and both are empty: no wires and nothing stored. Full ones were only made up.
- Names in the menu test are made up, as the texts are in other files. The label for things without a place in the menu was not used.
- Wires that are fixed to people need the bones of their model.
- Questions of the game to the player are only decided here. Nobody shows them.
- `ExportPowerGrid`, which writes a grid to a file, is not ported. It is on the list of functions for plugins, so it stays `todo`.
- `InitItem` for grids that come from plugins, `RequestStoreCallback` and `RequestScrapCallback`, `FindAndRemoveHolotapeFromTerminal`, `HandleLoad3DForSpline`, `GetLoadedCounts`, sounds of rooms, sparks, and some questions about one keyword or actor value stay `todo`.

## Planted errors

62 errors in the shipped code, one at a time. 55 were found at once. The other seven showed what the tests did not meet: deleted recipes, wires among the things, things with two recipes, things that belong to another workbench, a time that is over to the point, stored things whose recipe is not allowed any more, and a list that leads to its own label. The tests have these cases now and find all 62.

The new cases showed two more things. One was an error of a stand-in in the test for repairs. The other was that the original takes one of junk that was chosen without any.

## Ledger

265 rows of `shared-misc`, by `cargo xtask mark -`, with tabs between the columns. No rule for many rows at once was used. 297 rows of `Workshop*` are still `todo`; they are placing and moving, physics, and what is listed above.

```
ported	f4_gameplay::settlement::handling::Item::can_be_selected crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x1401f49d0
ported	f4_gameplay::settlement::handling::Item::can_be_scrapped crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x1401f4a60
ported	f4_gameplay::settlement::handling::Item::can_be_built_again crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x1401f4c00
ported	f4_gameplay::settlement::handling::Item::can_be_stored crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x140213720
ported	f4_gameplay::settlement::handling::Item::can_be_moved crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x14020e4d0
ported	f4_gameplay::settlement::handling::Item::needs_repair crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x1401fb730
ported	f4_gameplay::settlement::handling::Item::can_be_carried crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x1401f2e80
ported	f4_gameplay::settlement::handling::Item::belongs_to_settlement crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x1401f2e00
ported	f4_gameplay::settlement::handling::has_scrap_components crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x14020e260
ported	f4_gameplay::settlement::scrapping::scrap_of crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x14021f130 0x1402280c0 0x14021d200 0x140226df0
ported	f4_gameplay::settlement::questions::clearing crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x14021b2a0
ported	f4_gameplay::settlement::recipes::Recipes::is_product crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_recipes_build_and_scrap	0x1401f4780
ported	f4_gameplay::settlement::recipes::Recipes::building crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_recipes_build_and_scrap	0x1401f5be0 0x1401f5ba0
ported	f4_gameplay::settlement::recipes::Recipes::new crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_recipes_build_and_scrap	0x1402126e0 0x140212850 0x140212a90
ported	f4_gameplay::settlement::recipes::Recipes::is_shown crates/f4-oracle/tests/settlement_rules/handling.rs::the_menu_shows_the_same_recipes	0x1401f5a40
ported	f4_gameplay::settlement::removal::store crates/f4-oracle/tests/settlement_rules/removal.rs::things_go_by_the_same_steps	0x140207b10
ported	f4_gameplay::settlement::removal::scrap crates/f4-oracle/tests/settlement_rules/removal.rs::things_go_by_the_same_steps	0x1402084c0
ported	f4_gameplay::settlement::removal::Holder::of_actor crates/f4-oracle/tests/settlement_rules/removal.rs::things_go_by_the_same_steps	0x1401fb180 0x1401fb0f0
ported	f4_gameplay::settlement::removal::part crates/f4-oracle/tests/settlement_rules/removal.rs::the_same_ties_are_undone	0x140207eb0 0x140227500 0x14023cac0
ported	f4_gameplay::settlement::changes::repair crates/f4-oracle/tests/settlement_rules/changes.rs::repairs_have_the_same_steps	0x1401eed60
ported	f4_gameplay::settlement::changes::after_power crates/f4-oracle/tests/settlement_rules/changes.rs::power_does_the_same_to_things	0x1402038f0
ported	f4_gameplay::settlement::changes::first_animation crates/f4-oracle/tests/settlement_rules/changes.rs::power_does_the_same_to_things	0x1402010c0
ported	f4_gameplay::settlement::changes::is_passable crates/f4-oracle/tests/settlement_rules/changes.rs::the_same_things_are_passable	0x1401f3100
ported	f4_gameplay::settlement::changes::Damaged::resource crates/f4-oracle/tests/settlement_rules/changes.rs::resources_are_lost_and_regained_the_same	0x140210680
ported	f4_gameplay::settlement::changes::machine_resource_after crates/f4-oracle/tests/settlement_rules/changes.rs::resources_are_lost_and_regained_the_same	0x1402103f0
ported	f4_gameplay::settlement::changes::Damaged::of_stages crates/f4-oracle/tests/settlement_rules/changes.rs::stages_mean_the_same	0x140248020
ported	f4_gameplay::settlement::changes::after_switch crates/f4-oracle/tests/settlement_rules/changes.rs::settlements_follow_the_same	0x1401f44d0
ported	f4_gameplay::settlement::changes::after_damage crates/f4-oracle/tests/settlement_rules/changes.rs::settlements_follow_the_same	0x1401f45f0
ported	f4_gameplay::settlement::changes::after_life crates/f4-oracle/tests/settlement_rules/changes.rs::settlements_follow_the_same	0x140210240
ported	f4_gameplay::settlement::changes::after_life untested: it only calls the function of turrets, which is compared	0x140247f40
ported	f4_gameplay::settlement::changes::is_switched crates/f4-oracle/tests/settlement_rules/changes.rs::the_same_switches_count	0x1402480d0
ported	f4_gameplay::settlement::wires::Hung::between crates/f4-oracle/tests/settlement_rules/wires.rs::wires_hang_the_same	0x140200b50
ported	f4_gameplay::settlement::wires::fixing_point crates/f4-oracle/tests/settlement_rules/wires.rs::wires_are_fixed_at_the_same_points	0x1402001f0
ported	f4_gameplay::settlement::wires::fixing_point untested: only the search in it was compared, as it loads the model	0x140200080
ported	f4_gameplay::settlement::wires::ends crates/f4-oracle/tests/settlement_rules/wires.rs::wires_lead_to_the_same_things	0x140200a90 0x140227a60
ported	f4_gameplay::settlement::wires::are_wired crates/f4-oracle/tests/settlement_rules/wires.rs::wires_lead_to_the_same_things	0x1402008c0 0x1402009a0 0x1402276a0
ported	f4_gameplay::settlement::wires::connect crates/f4-oracle/tests/settlement_rules/wires.rs::wires_lead_to_the_same_things	0x140200e50
ported	f4_gameplay::settlement::wires::disconnect crates/f4-oracle/tests/settlement_rules/wires.rs::wires_lead_to_the_same_things	0x140200f50 0x140227770
ported	f4_gameplay::settlement::wires::following crates/f4-oracle/tests/settlement_rules/wires.rs::wires_lead_to_the_same_things	0x14020d930 0x14023d2f0
ported	f4_gameplay::settlement::wires::other_end crates/f4-oracle/tests/settlement_rules/wires.rs::wires_lead_to_the_same_things	0x140227430
ported	f4_gameplay::settlement::wires::adopt_wires crates/f4-oracle/tests/settlement_rules/wires.rs::things_of_plugins_get_the_same_wires	0x14020da30
ported	f4_gameplay::settlement::wires::find_ends crates/f4-oracle/tests/settlement_rules/wires.rs::wires_of_plugins_get_the_same_ends	0x140219120 0x1402195a0
ported	f4_gameplay::settlement::terminals::establish crates/f4-oracle/tests/settlement_rules/terminals.rs::terminals_open_the_same_doors	0x140204610 0x140204c10 0x140204b30 0x140226970 0x14022af40 0x140242290 0x1402401c0
ported	f4_gameplay::settlement::terminals::is_link_label crates/f4-oracle/tests/settlement_rules/terminals.rs::terminals_open_the_same_doors	0x140204400
ported	f4_gameplay::settlement::sharing::containers crates/f4-oracle/tests/settlement_rules/sharing.rs::the_same_containers_are_shared	0x140206e10 0x1401f9090 0x140212650
ported	f4_gameplay::settlement::beds::Probe::over crates/f4-oracle/tests/settlement_rules/beds.rs::the_same_beds_are_sheltered	0x140210d50
ported	f4_gameplay::settlement::session::Session::begin crates/f4-oracle/tests/settlement_rules/session.rs::building_goes_on_in_the_same_steps	0x14020a3a0
ported	f4_gameplay::settlement::session::Session::pass crates/f4-oracle/tests/settlement_rules/session.rs::building_goes_on_in_the_same_steps	0x140217df0 0x140217400 0x140211870 0x140226860
ported	f4_gameplay::settlement::session::Session::leave crates/f4-oracle/tests/settlement_rules/session.rs::building_goes_on_in_the_same_steps	0x14020a7b0
ported	f4_gameplay::settlement::session::Session::refusal crates/f4-oracle/tests/settlement_rules/questions.rs::building_is_refused_for_the_same_reasons	0x1401ee670
ported	f4_gameplay::settlement::menu::Menu::new crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x1402122e0 0x1402118e0 0x140211bf0 0x140211cf0 0x140221670 0x1401f8a70 0x140224d00 0x1402258a0 0x1401f89e0
ported	f4_gameplay::settlement::menu::Menu::go_back_to crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x1401f8b50
ported	f4_gameplay::settlement::menu::Menu::chosen crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x1401f8cd0
ported	f4_gameplay::settlement::menu::Menu::path crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x1401f8dc0
ported	f4_gameplay::settlement::menu::Menu::can_go_back crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x14020b490
ported	f4_gameplay::settlement::menu::Menu::can_go_on crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x14020b4b0
ported	f4_gameplay::settlement::menu::Menu::step crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x14020b580
ported	f4_gameplay::settlement::menu::Menu::can_step crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x14020b4f0 0x14020b530
ported	f4_gameplay::settlement::menu::available crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x14020d7f0 0x140206c80
ported	f4_gameplay::settlement::building::possible_count crates/f4-oracle/tests/settlements/building.rs::as_many_can_be_built	0x1401ffdb0
ported	f4_gameplay::settlement::saved::save crates/f4-oracle/tests/settlement_rules/saved.rs::settlements_come_out_of_saves_the_same	0x1401f7ef0
ported	f4_gameplay::settlement::saved::restore crates/f4-oracle/tests/settlement_rules/saved.rs::settlements_come_out_of_saves_the_same	0x1401f8020 0x1401f8300
ported	f4_gameplay::settlement::building::RepairCosts::bill crates/f4-oracle/tests/settlement_rules/repairs.rs::repairs_take_the_same	0x14023cd40
ported	f4_gameplay::settlement::questions::Shortage::new crates/f4-oracle/tests/settlement_rules/questions.rs::the_same_things_are_missing	0x1401eeb10 0x1401eeb70 0x1401eebd0 0x1401eec30
ported	f4_gameplay::settlement::questions::nearest_workbench crates/f4-oracle/tests/settlement_rules/questions.rs::the_same_workbench_is_nearest	0x140212e10
ported	f4_gameplay::settlement::questions::nearest_workbench untested: it only runs the search over all cells, which is compared	0x1401f5610
ported	f4_gameplay::settlement::questions::count_built crates/f4-oracle/tests/settlement_rules/questions.rs::as_many_stand_there	0x1401ef130 0x14021b3e0
ported	f4_gameplay::settlement::questions::size_of crates/f4-oracle/tests/settlement_rules/questions.rs::settlements_have_the_same_size	0x140205040
ported	f4_gameplay::settlement::questions::searched_cells crates/f4-oracle/tests/settlement_rules/questions.rs::the_same_cells_are_searched	0x1401f56c0
ported	f4_gameplay::settlement::questions::searched_cells untested: the same order of cells was compared for the list of workbenches	0x140226b60
ported	f4_gameplay::settlement::resources::happiness_trend crates/f4-oracle/tests/settlement_rules/questions.rs::happiness_goes_the_same_way	0x1401eea40
ported	f4_gameplay::settlement::power::network::Network::share_grid crates/f4-oracle/tests/settlement_rules/saved.rs::the_same_things_share_a_grid	0x1401f3ca0
ported	f4_gameplay::settlement::power::network::Network::is_powered crates/f4-oracle/tests/settlement_rules/saved.rs::the_same_things_share_a_grid	0x1401f2f60
ported	f4_gameplay::settlement::resources::add_up crates/f4-oracle/tests/settlements/resources.rs::everything_adds_up_to_the_same	0x140210840 0x140210950
ported	f4_gameplay::settlement::resources::resource_damage crates/f4-oracle/tests/settlements/resources.rs::damage_counts_the_same	0x140210b60
ported	f4_gameplay::settlement::resources::PowerRating::new crates/f4-oracle/tests/settlements/resources.rs::everything_adds_up_to_the_same	0x140210c50
ported	f4_gameplay::settlement::power::flow::flow crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140202360 0x1402024d0 0x1402027b0 0x140202e30 0x140202fc0 0x140243690
ported	f4_gameplay::settlement::power::grid::Grid::saved_lines crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x1402034a0
ported	f4_gameplay::settlement::power::network::Network::refresh crates/f4-oracle/tests/settlements/power.rs::grids_have_the_same_lines_and_power	0x140210480
ported	f4_gameplay::settlement::building::Stored::count crates/f4-oracle/tests/settlement_rules/handling.rs::the_menu_shows_the_same_recipes	0x1401f65f0
ported	f4_gameplay::settlement::requests::ask_repair crates/f4-oracle/tests/settlement_rules/requests.rs::the_player_is_asked_the_same	0x1402139a0
ported	f4_gameplay::settlement::requests::offers_scrapping crates/f4-oracle/tests/settlement_rules/requests.rs::the_player_is_asked_the_same	0x1402130f0
ported	f4_gameplay::settlement::requests::offers_scrapping untested: it only hands over what is in the hands of the player	0x140213170
ported	f4_gameplay::settlement::removal::set_belonging crates/f4-oracle/tests/settlement_rules/removal.rs::things_join_by_the_same_steps	0x1401f5770
ported	f4_gameplay::settlement::changes::after_life crates/f4-oracle/tests/settlement_rules/changes.rs::settlements_follow_the_same	0x1401eec50 0x1401eecf0
ported	f4_gameplay::settlement::handling::Item::can_be_scrapped crates/f4-oracle/tests/settlement_rules/handling.rs::the_same_may_be_done_with_things	0x1401f4bd0
ported	f4_gameplay::settlement::menu::available crates/f4-oracle/tests/settlement_rules/menu.rs::the_menu_has_the_same_places	0x1401f3c00
dropped	each ball is cast by itself, so that no hits have to be sorted by the ball that they belong to	0x140236b90 0x140251390 0x1402546d0 0x14023acf0
generated		0x14021ed80 0x14021ee30 0x14021ef30 0x14021f030 0x14021f080 0x14021f2b0 0x14021f4c0 0x14021f650 0x1401f8940 0x1402367f0 0x140236490 0x140221570 0x140221fc0 0x140222a90 0x140222d20 0x140224820 0x140224e50 0x140224fd0 0x1402250a0 0x1402252f0 0x1402253e0 0x1402254e0 0x140225810 0x140225a90 0x140225f70 0x140227b40 0x140227ca0 0x1402293a0 0x140229510 0x140229630 0x1402296d0 0x1402297d0 0x140229980 0x140239720 0x140239840 0x140243b90 0x140243fc0 0x140223ad0 0x140212f10 0x14022a640
dropped	`Bench` counts what is in all containers, so nothing is moved into a shared one	0x1401f5900 0x14020e150 0x14020e1f0 0x1401f58e0
dropped	reads one actor value, which the owner of the actor values does	0x1401ee7d0 0x1401ee810 0x1401ee850 0x1401ee890 0x1401ee8d0 0x1401ee910 0x1401ee950
dropped	who listens gets what a function gives back, so there are no lists of listeners	0x1401f3dd0 0x1401f3e00 0x1401f3e30 0x1401f3e60 0x1401f3e90 0x1401f3ec0 0x1401f3ef0 0x1401f3f20 0x1401f3f50 0x1401f3f80 0x1401f3fb0 0x1401f3fe0 0x1401f4010 0x1401f4040 0x1401f4070 0x1401f40a0 0x1401f40d0 0x1401f4100 0x1401f4130 0x1401f4160 0x1401f4190 0x1401f41c0 0x1401f41f0 0x1401f4220
dropped	makes what the original calls when a question was answered; the steps are given back here	0x1402365f0 0x140236640 0x1402366d0
dropped	calls another function with the number of a reference, which is the key here	0x1401f7d20 0x1401f7d70 0x1401f7dc0
generated		0x14024eba0 0x14024eca0 0x14024ef70 0x14024f080 0x14024f5d0 0x14024f6d0 0x14024f9a0 0x14024faa0 0x14024fd70 0x14024fe80 0x14024ff70 0x14024ff80 0x14024ff90 0x14024ffa0 0x14024ffe0 0x14024fff0 0x140250000 0x140250010 0x140250020 0x1429b9530 0x1429b9660 0x1429b9670 0x1429b96b0 0x1429b9740 0x1429b97c0 0x1429b97d0 0x1429b9900 0x1429b9ac0 0x1429b9ad0 0x1429b9ba0 0x1429b9c30 0x1429bc360 0x1429bc370 0x1429bc380 0x1429bc390 0x1429bc3a0 0x1429bc3b0 0x1429bc3c0 0x1429bc3d0 0x1429bc3e0 0x1429bc3f0 0x1429bc480 0x142b5ee00 0x142b609c0 0x142b60a20
```

## Slices that should follow

- The world that does the steps: links, containers, events for scripts, sounds, deletion.
- The building menu on the screen, with the questions before repairing and scrapping.
- Shapes of physics for roofs, and for what something stands on.
- The shapes and casts of Havok in the same source files, which still are `todo` and belong to physics.
