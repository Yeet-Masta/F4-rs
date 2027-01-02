# 2-plugin-world: what plugins may ask of people, references and cameras

Nothing in the game calls these functions, but plugins of F4SE may, by their address. Each row of the ledger names the function that answers such a call.

No new dependency. The branch has `claude/2-ai-life` merged, which is not in main yet. Everything else that it was built on is in main since group 11.

Of 184 rows, 120 are closed: 114 are ported, and 6 are `generated`. 64 stay `todo`, as the port does not have yet what they work on. For 11 of the ported ones, the port had the function or the field already, so they only got a test.

Two more rows changed: 0x14035b950 came with what a soul is worth, and 0x1405b5040 has another path, as the color of hair is asked at the person now.

## What is done

| Where | What one can ask |
|---|---|
| `f4_forms::item::Contents` | Add things, at the end or first, take them away, and add those that another container has more |
| `f4_forms::faction` | The title of a rank for men and women. Ranks can be put in, taken away, and get insignia |
| `f4_forms::person`, `looks`, `race` | Circles and copies among templates, the color of hair and beard, parts and textures of heads, and limits for bones from a JSON file (`f4_formats::body::read_bone_limits`) |
| `f4_forms::body::BodyParts::set_part` | Puts a part into a body |
| `f4_forms::land` | Layers of ground at a quarter: which there are, how much of one is at a point, and which are so rare that they can go |
| `f4_forms::placed::extra::FarThing` | What is kept of a thing that is only seen from far away |
| `f4_world::references::extra` | Charge, time that a light burns, rank of the owner, where something came from, its radio station, as what light treats it, and whether it is outside |
| `f4_world::cells` | The cells that one can see and touch, what is in them, and what of it can break |
| `f4_world::world::extra` | How far one can go in a world, the north of a room, water nearby, squares around one, and things in meshes that were made from many |
| `f4_world::places::extra::Settlement` | Things become a part of a settlement, or leave it |
| `f4_scene` | Which quarters of land a sphere touches, what is below a part of a mesh, rooms around a thing, and stretched bones |
| `f4_gameplay::inventory::extra` | Which stack is worn, whether it comes off, price and weight without magic, numbers in use, magic of worn things, the best armor and the best battery |
| `f4_gameplay` | Who likes whom (`factions::extra`), spells from the start (`magic::extra`), when the game may save by itself and how often the player was warned (`extra`), what uses itself (`activate::parents`), and damage of a kind (`furnishings::destruction`) |
| `f4_ai::extra` | Who is behind, needs a way at once, is close to the ground, shows their health, is left behind, or talks to others. How long somebody was not looked after, and where their weapon points |
| `f4_ai::packages` | Where somebody goes in a step of a package, whether they wander or search, and the package for a warning of pickpockets |
| `f4_ai::detection` | Forget and judge again what somebody thinks of all others |
| `f4_core::formulas` | What a soul is worth, and the picture of a hit |
| `f4_ui::items::extra_worn` | What all worn things do together, and which are the best |

### Functions that were there already

0x140148880 (templates), 0x1405b57f0 (files of a finished face), 0x1401a6dc0 (what a stack has), 0x140aecc40 (stacks of a line in a menu), 0x1403b6300 (things in combined meshes), 0x1403b4c90 (regions of a cell), 0x140398060 (a form by its name), 0x140f10af0 (somebody by their number), 0x140d984c0 (the tilt of somebody), 0x140dea8f0 (the level of a person), 0x14053f1f0 (forget all others).

### What comes in as plain data

`HealthView`, `Near`, `LastTurn` and `Whereabouts` in `f4_ai::extra` say what of a person matters. `Settlement` has the keyword and the location of a workshop. These functions get closures: `best_armor` (how good some armor is for somebody), `best_battery` and `breakable` (what is a battery, what can break and is drawn), `water_nearby` (which loaded square has water), `StartSpells::begin` (the skill for a spell), `goal_radius` (how near one has to come to a place or a target), `Detection::judge`. No trait was needed.

### `generated`

| Row | Why |
|---|---|
| 0x1403ed8e0 | Says yes for any two references, so there is no order in it |
| 0x1403e3500 | Looks at each reference of a cell and changes nothing |
| 0x140daf840, 0x140db0490 | Ask for what moves somebody, do nothing with it and always give 0 |
| 0x141bceb20 | Finds a bone by the address of its place in memory. Who has a bone here has its number |
| 0x140ef5590 | Sets the one place in memory with the player. Here each function gets the key of the player |

## Proof

All by C1, in debug and in release, with `exe`, `plugins` and `meshes`.

- `crates/f4-oracle/tests/plugin_world` (new): 53 tests in the modules `cells`, `contents`, `heads`, `land`, `life`, `people`, `references`, `scene`, `things`.
- `crates/f4-oracle/tests/item_cards`: new modules `held` and `worn`, as these need the stand-in for the player there.
- Small additions: `places.rs` (how far one can go in a world), `worlds.rs` (large things of a whole cell and world), `talking/choices.rs` (answers that need not wait any more).

Where a function asks the running game for something that the port gets as data, the test puts a stand-in there. Nothing of the function itself is replaced.

`f4-oracle/src/imports.rs` got three small stand-ins for the C and C++ libraries, which the game's reader of JSON needs: `sscanf` for one number, and two notes about iterators that do nothing.

### Planted errors

47 errors were planted one by one, and the tests find all of them now. At first they missed two: a second warning that lasts longer, and the last of several batteries that are as full as each other. For these, time goes by in the test, and some batteries are equally full.

## Not tested

- The pictures, sounds and movements that follow from these answers.
- `best_armor` for people: the game asks each person how good some armor is for them. Here the rating of the record stands for that, as for containers.
- `heads.rs::layers_are_mixed_as_by_the_games_shader` did not run, as it needs the files of shaders. Nothing that it tests has changed.
- What the game does if a list is broken, such as a circle among head parts: it does not end.

## Decisions

- Results are as Rust has them. Lists that the game fills come back as `Vec` or as an iterator, and "nothing" is `None`.
- `Detection::judge` judges all that somebody knows. The game only judges those that it forgot before. Here nobody can tell a forgotten one from a neutral one, and `forget_reactions` always comes first.
- Limits for bones, and squares that one can visit, follow the original also where it is odd (see below), as plugins see the result.

## Rows for CHANGES.md

Only for the owner to decide. The port follows the original, if nothing else is said.

| What the original does | Here |
|---|---|
| The search for circles among templates takes a template that is there twice for a circle, and with templates for parts only the last one counts (0x140149410) | Only real circles count |
| The search for copies never ends in a circle (0x1401495d0) | It ends |
| Setting a part or a texture of a head beyond the end of the list fills the gap with what was in memory (0x140602eb0, 0x140606780) | It goes behind all others |
| Taking away rare layers of land skips the one behind each that goes (0x14039ed80) | The same |
| The best armor can be a weapon, if it is worn and cannot be taken off (0x1403ff2d0) | Only armor counts |
| Worn things are looked for by their first stack only, for magic and for the armor that stays on (0x140e188b0, 0x1403ff2d0) | Magic counts for the stack that is worn. For armor, the same |
| The total damage of worn weapons has lines for each weapon (0x140aef920) | The same |
| A border without an area makes a world reach to its middle (0x140496df0) | The same |
| The time since somebody was looked after is given as seconds, but is hours times 6000 (0x140dc1320) | The same |
| Somebody without a file for the limits of bones loses them if there are no sizes either (0x140604f90) | The same |
| A file of a far thing names its base without regard to the order of plugins (0x14040e9e0) | The order counts |

## What stays `todo`

| What is missing | Rows |
|---|---|
| Nodes of the running scene: hide, update, attach | 0x1403bfdd0, 0x1403c0dd0, 0x1403b98c0, 0x1403c5840, 0x140410980, 0x14040a4c0, 0x140410fc0, 0x1404993f0, 0x1406038c0, 0x140e782a0, 0x140e99940, 0x140e9bf30, 0x142841f30, 0x140d8a680 |
| Meshes that the running game makes from many things, and what may be in them | 0x1403b6cb0, 0x1403b7b30, 0x140401320 |
| Water that knows which things are in it | 0x1403b8440, 0x1403b8510, 0x1403e2690 |
| The camera over the world, with its clouds, its clock and its distant land | 0x140840c60, 0x1408410f0, 0x1408412d0, 0x140841c60 |
| The body of the camera in the physics world | 0x14124ca20 |
| Bodies that move, and whether they came to rest | 0x1403f5b20, 0x1403f5bf0 |
| What moves somebody: requests to turn and to go, and messages from it | 0x140d7cc10, 0x140dbd1f0, 0x140dc3ef0, 0x140f20350, 0x140f20650, 0x140f20a70, 0x140f20ba0 |
| How far an animation moves somebody, and animations that are taken away | 0x140d7f2e0, 0x140e71250 |
| Places that somebody keeps away from for a time, with the package for it | 0x140e3a1e0 |
| How long somebody speaks, and whether a sound began | 0x140da99e0, 0x140da9ab0, 0x140deb7b0 |
| Notes in the thoughts of somebody whose owner is not there yet: a scene that begins, a greeting that comes next, shots that go on, torches, bleeding | 0x140df0290, 0x140df32b0, 0x140e378d0, 0x140e3c750, 0x140e3cef0, 0x140e76860, 0x140e79480, 0x140e794a0, 0x140e79520 |
| Use of furniture and weapons step by step, and who rides whom | 0x140e0f200, 0x140e60370, 0x140e83750 |
| The lists of all people by how near they are, and timers in them | 0x140eeda20, 0x140f05580, 0x140f0b820 |
| A conversation that the camera goes back to | 0x140ef54c0 |
| The length of a way through doors | 0x140ea54f0 |
| Things in an inventory that share what they have with a reference in the world | 0x1401a5bb0 |
| Parts for building, which `2-workbench` looks for | 0x140b2c2c0 |
| Files of tools: the face of a shared player, lines for power of a settlement, slow places, a test of saving | 0x1405bd020, 0x140eacde0, 0x1401f3180, 0x1403bf7f0, 0x1403b8800 |

## Slices that should follow

- The rows above, each with the slice that makes what is missing.
- `Detection` could say that a reaction is not known yet. Then `judge` need not go over all of them.
- M11 has to turn addresses and handles of plugins into keys, and results back.

## Commands for the ledger

`cargo xtask mark -` with these lines, where the three parts are divided by tabs:

```
ported	f4_forms::item::extra_contents::Contents::add crates/f4-oracle/tests/plugin_world/contents.rs::containers_are_filled_the_same	0x14014e9d0
ported	f4_forms::item::extra_contents::Contents::add_first crates/f4-oracle/tests/plugin_world/contents.rs::containers_are_filled_the_same	0x14014ed70 0x14014f430
ported	f4_forms::item::extra_contents::Contents::remove crates/f4-oracle/tests/plugin_world/contents.rs::containers_are_filled_the_same	0x14014ee70
ported	f4_forms::item::extra_contents::Contents::add_missing_to crates/f4-oracle/tests/plugin_world/contents.rs::an_empty_list_gets_everything	0x14014f340
ported	f4_forms::faction::extra_ranks::Rank::title crates/f4-oracle/tests/plugin_world/people.rs::ranks_change_the_same	0x1405a5370
ported	f4_forms::faction::extra_ranks::Faction::set_insignia crates/f4-oracle/tests/plugin_world/people.rs::ranks_change_the_same	0x1405a5470
ported	f4_forms::faction::extra_ranks::Faction::remove_rank crates/f4-oracle/tests/plugin_world/people.rs::ranks_change_the_same	0x1405a6300
ported	f4_forms::faction::extra_ranks::Faction::insert_rank crates/f4-oracle/tests/plugin_world/people.rs::ranks_change_the_same	0x1405a6430
ported	f4_forms::body::extra::BodyParts::set_part crates/f4-oracle/tests/plugin_world/people.rs::bodies_get_parts_the_same	0x14055f6d0
ported	f4_forms::person::extra::Form::has_circular_templates crates/f4-oracle/tests/plugin_world/people.rs::templates_lead_to_the_same	0x140149410
ported	f4_forms::person::extra::Form::is_copied_from crates/f4-oracle/tests/plugin_world/people.rs::templates_lead_to_the_same	0x1401495d0
ported	f4_forms::person::Templates crates/f4-oracle/tests/plugin_world/people.rs::templates_lead_to_the_same	0x140148880
ported	f4_gameplay::factions::extra::liking_between crates/f4-oracle/tests/plugin_world/people.rs::factions_like_each_other_the_same	0x140149910
ported	f4_forms::looks::extra::Person::remove_head_part crates/f4-oracle/tests/plugin_world/heads.rs::parts_are_taken_off_the_same	0x1405b9e50
ported	f4_forms::looks::extra::Head::add_part crates/f4-oracle/tests/plugin_world/heads.rs::races_get_parts_the_same	0x140602c50
ported	f4_forms::looks::extra::Head::remove_part crates/f4-oracle/tests/plugin_world/heads.rs::races_get_parts_the_same	0x1406030a0
ported	f4_forms::looks::extra::Head::set_part crates/f4-oracle/tests/plugin_world/heads.rs::races_get_parts_the_same	0x140602eb0
ported	f4_forms::looks::extra::Head::set_face crates/f4-oracle/tests/plugin_world/heads.rs::races_get_textures_the_same	0x140606780
ported	f4_forms::looks::extra::Person::beard_color crates/f4-oracle/tests/plugin_world/heads.rs::beards_have_the_same_color	0x1405b5140
ported	f4_scene::head::finished::finished crates/f4-oracle/tests/plugin_world/heads.rs::finished_faces_have_the_same_files	0x1405b57f0
ported	f4_forms::race::extra::BodyShapes::take_limits crates/f4-oracle/tests/plugin_world/heads.rs::races_get_limits_for_bones_the_same	0x140604f90
ported	f4_forms::land::extra::Quarter::layer_of crates/f4-oracle/tests/plugin_world/land.rs::ground_is_found_and_added_the_same	0x14039d910
ported	f4_forms::land::extra::Quarter::free_layer crates/f4-oracle/tests/plugin_world/land.rs::ground_is_found_and_added_the_same	0x14039d960
ported	f4_forms::land::extra::Quarter::amount crates/f4-oracle/tests/plugin_world/land.rs::ground_is_found_and_added_the_same	0x14039dcd0
ported	f4_forms::land::extra::Quarter::add_amount crates/f4-oracle/tests/plugin_world/land.rs::ground_is_found_and_added_the_same	0x14039e3c0
ported	f4_forms::land::extra::Quarter::remove_rare crates/f4-oracle/tests/plugin_world/land.rs::ground_is_found_and_added_the_same	0x14039ed80
ported	f4_forms::land::extra::Land::is_detailed crates/f4-oracle/tests/plugin_world/land.rs::land_says_the_same_about_its_detail	0x1403a6d30
ported	f4_scene::land::extra::is_within crates/f4-oracle/tests/plugin_world/land.rs::points_are_within_the_same_areas	0x1403a5e10
ported	f4_scene::land::extra::touched crates/f4-oracle/tests/plugin_world/land.rs::spheres_touch_the_same_quarters	0x1403a5fd0 0x1403a70e0
ported	f4_world::references::extra::References::charge crates/f4-oracle/tests/plugin_world/references.rs::things_are_charged_the_same	0x14047e410
ported	f4_world::references::extra::References::set_charge crates/f4-oracle/tests/plugin_world/references.rs::things_are_charged_the_same	0x14047e460
ported	f4_world::references::extra::References::time_left crates/f4-oracle/tests/plugin_world/references.rs::lights_burn_as_long	0x14047ebc0
ported	f4_world::references::extra::References::set_time_left crates/f4-oracle/tests/plugin_world/references.rs::lights_burn_as_long	0x14047ec50
ported	f4_world::references::extra::References::set_owner_rank crates/f4-oracle/tests/plugin_world/references.rs::ranks_of_owners_are_the_same	0x14047f260
ported	f4_world::references::extra::References::set_spawn_container crates/f4-oracle/tests/plugin_world/references.rs::things_come_from_the_same_places	0x140480b90
ported	f4_world::references::extra::References::set_acoustic_parent crates/f4-oracle/tests/plugin_world/references.rs::things_come_from_the_same_places	0x140481210
ported	f4_world::references::extra::References::station_mut crates/f4-oracle/tests/plugin_world/references.rs::stations_change_the_same	0x14047cbc0 0x14047cd30 0x14047ceb0
ported	f4_world::references::extra::Lit::of crates/f4-oracle/tests/plugin_world/references.rs::light_treats_things_the_same	0x1403f3420
ported	f4_world::references::extra::References::is_outside crates/f4-oracle/tests/plugin_world/references.rs::things_are_outside_the_same	0x1403f5360
ported	f4_scene::mesh::extra::first_with_collision crates/f4-oracle/tests/plugin_world/scene.rs::meshes_have_the_same_below	0x1427d4a40
ported	f4_scene::mesh::extra::editor_threshold crates/f4-oracle/tests/plugin_world/scene.rs::meshes_have_the_same_below	0x142823a80
ported	f4_scene::mesh::extra::throws_shadow crates/f4-oracle/tests/plugin_world/scene.rs::meshes_have_the_same_below	0x142823d90
ported	f4_scene::mesh::extra::visit_nodes crates/f4-oracle/tests/plugin_world/scene.rs::nodes_come_in_the_same_order	0x1402e3060
ported	f4_scene::mesh::extra::Room::smallest_around crates/f4-oracle/tests/plugin_world/scene.rs::things_are_in_the_same_rooms	0x1403e2d30
ported	f4_ui::items::extra_worn::damage_of_worn crates/f4-oracle/tests/item_cards/worn.rs::all_that_is_worn_does_the_same	0x140aef920
ported	f4_ui::items::extra_worn::Protection::of_worn crates/f4-oracle/tests/item_cards/worn.rs::all_that_is_worn_does_the_same	0x140aefb70
ported	f4_ui::items::extra_worn::BodyPlace::of crates/f4-oracle/tests/item_cards/worn.rs::the_same_things_are_the_best	0x140af00d0
ported	f4_ui::items::extra_worn::best_of_each crates/f4-oracle/tests/item_cards/worn.rs::the_same_things_are_the_best	0x140af1170 0x140af1350
ported	f4_ui::items::extra_worn::show_best crates/f4-oracle/tests/item_cards/worn.rs::the_same_things_are_the_best	0x140af12c0
ported	f4_gameplay::inventory::extra::Held::plain_price crates/f4-oracle/tests/item_cards/held.rs::stacks_say_the_same	0x1401a9830
ported	f4_gameplay::inventory::extra::Held::plain_weight crates/f4-oracle/tests/item_cards/held.rs::stacks_say_the_same	0x1401a9890
ported	f4_gameplay::inventory::extra::Held::worn_stack crates/f4-oracle/tests/item_cards/held.rs::stacks_say_the_same	0x1401aa0b0
ported	f4_gameplay::inventory::extra::Held::can_take_off crates/f4-oracle/tests/item_cards/held.rs::stacks_say_the_same	0x140e89c30
ported	f4_gameplay::inventory::stack::Particulars crates/f4-oracle/tests/item_cards/held.rs::stacks_say_the_same	0x1401a6dc0
ported	f4_gameplay::inventory::extra::Inventory::used_numbers crates/f4-oracle/tests/item_cards/held.rs::all_things_together_say_the_same	0x14041c830 0x1404204e0
ported	f4_gameplay::inventory::extra::Inventory::has crates/f4-oracle/tests/item_cards/held.rs::all_things_together_say_the_same	0x140dd92a0
ported	f4_gameplay::inventory::extra::Inventory::worn_magic crates/f4-oracle/tests/item_cards/held.rs::all_things_together_say_the_same	0x140e188b0 0x140e18950
ported	f4_gameplay::inventory::extra::Inventory::best_armor crates/f4-oracle/tests/item_cards/held.rs::the_same_armor_is_the_best	0x1403ff2d0
ported	f4_gameplay::inventory::extra::Inventory::best_battery crates/f4-oracle/tests/item_cards/held.rs::the_same_battery_is_the_best	0x140a98c50
ported	f4_ui::items::list::Entry crates/f4-oracle/tests/item_cards/held.rs::entries_of_menus_are_dropped_from_the_same_stacks	0x140aecc40
ported	f4_world::cells::extra::Nearby::attached crates/f4-oracle/tests/plugin_world/cells.rs::cells_are_walked_through_the_same	0x1401df1e0 0x140841bd0
ported	f4_world::cells::extra::Cells::in_attached crates/f4-oracle/tests/plugin_world/cells.rs::cells_are_walked_through_the_same	0x1401f56c0
ported	f4_world::cells::extra::Cells::breakable crates/f4-oracle/tests/plugin_world/cells.rs::cells_are_walked_through_the_same	0x1403b8990
ported	f4_world::world::extra::References::combined crates/f4-oracle/tests/plugin_world/cells.rs::combined_things_are_the_same	0x1403b3590
ported	f4_forms::cell::CombinedObjects crates/f4-oracle/tests/plugin_world/cells.rs::combined_things_are_the_same	0x1403b6300
ported	f4_world::world::extra::turned_to_north crates/f4-oracle/tests/plugin_world/cells.rs::places_are_turned_the_same	0x1403c0ef0
ported	f4_world::world::extra::water_nearby crates/f4-oracle/tests/plugin_world/cells.rs::water_is_found_in_the_same_square	0x140e9a720
ported	f4_world::places::extra::Settlement::take_in crates/f4-oracle/tests/plugin_world/cells.rs::settlements_get_the_same_things	0x1401f5770
ported	f4_world::world::extra::visitable_squares crates/f4-oracle/tests/places.rs::regions_of_plugins_say_the_same	0x140496df0
ported	f4_forms::cell::Cell crates/f4-oracle/tests/places.rs::regions_of_plugins_say_the_same	0x1403b4c90
ported	f4_world::world::extra::LargeReferences::add_all crates/f4-oracle/tests/worlds.rs::large_things_reach_as_far	0x140498fe0 0x1404996a0
ported	f4_gameplay::activate::parents::Parents::goes_around crates/f4-oracle/tests/plugin_world/things.rs::things_use_themselves_the_same	0x1404812d0
ported	f4_forms::placed::extra::FarThing::read crates/f4-oracle/tests/plugin_world/things.rs::far_things_are_read_the_same	0x14040e9e0
ported	f4_world::world::extra::squares_around crates/f4-oracle/tests/plugin_world/things.rs::the_same_squares_are_around	0x14039d150
ported	f4_forms::store::Forms::named crates/f4-oracle/tests/plugin_world/things.rs::modifiers_of_the_image_are_found_by_the_same_name	0x140398060
ported	f4_gameplay::furnishings::destruction::resisted_kind crates/f4-oracle/tests/plugin_world/things.rs::the_same_value_resists_a_kind_of_damage	0x1403ef2d0
ported	f4_ai::extra::aim_of_weapon crates/f4-oracle/tests/plugin_world/things.rs::weapons_point_up_the_same	0x140db75d0
ported	f4_scene::mesh::extra::stretched crates/f4-oracle/tests/plugin_world/things.rs::bones_are_stretched_the_same	0x1405b26d0
ported	f4_world::references::References::actor crates/f4-oracle/tests/plugin_world/things.rs::people_are_found_by_the_same_number	0x140f10af0
ported	f4_ai::packages::rules::extra::Action::wanders crates/f4-oracle/tests/plugin_world/life.rs::steps_are_about_the_same	0x140e29160
ported	f4_ai::packages::rules::extra::Kind::searches_for_attacker crates/f4-oracle/tests/plugin_world/life.rs::steps_are_about_the_same	0x140d73e30
ported	f4_ai::packages::rules::extra::Action::goal_radius crates/f4-oracle/tests/plugin_world/life.rs::steps_are_about_the_same	0x140e29e60
ported	f4_ai::extra::is_guide_behind crates/f4-oracle/tests/plugin_world/life.rs::guides_are_behind_the_same	0x140d97520
ported	f4_ai::extra::Whereabouts::needs_way_at_once crates/f4-oracle/tests/plugin_world/life.rs::ways_are_needed_at_once_the_same	0x140d895e0
ported	f4_ai::extra::HealthView::is_shown crates/f4-oracle/tests/plugin_world/life.rs::health_is_shown_for_the_same	0x140d9c290
ported	f4_ai::extra::is_close_to_ground crates/f4-oracle/tests/plugin_world/life.rs::people_are_as_close_to_the_ground	0x140d9c1c0
ported	f4_ai::extra::LastTurn::time_since crates/f4-oracle/tests/plugin_world/life.rs::the_same_time_went_by	0x140dc1320
ported	f4_core::formulas::magic::extra::SoulValues::worth crates/f4-oracle/tests/plugin_world/life.rs::people_have_the_same_level_soul_and_tilt	0x140e154d0 0x14035b950
ported	f4_world::references::Reference crates/f4-oracle/tests/plugin_world/life.rs::people_have_the_same_level_soul_and_tilt	0x140d984c0
ported	f4_forms::levels::PersonStats::level_beside crates/f4-oracle/tests/plugin_world/life.rs::people_have_the_same_level_soul_and_tilt	0x140dea8f0
ported	f4_ai::detection::extra::Detection::judge crates/f4-oracle/tests/plugin_world/life.rs::people_think_again_about_the_same	0x140dd47f0
ported	f4_ai::detection::extra::Detection::forget_reactions crates/f4-oracle/tests/plugin_world/life.rs::people_think_again_about_the_same	0x140dd4880
ported	f4_ai::detection::knowledge::Detection::forget_all crates/f4-oracle/tests/plugin_world/life.rs::people_think_again_about_the_same	0x14053f1f0
ported	f4_ai::extra::left_behind crates/f4-oracle/tests/plugin_world/life.rs::people_around_the_player_do_the_same	0x140f0a0e0
ported	f4_ai::extra::in_other_conversations crates/f4-oracle/tests/plugin_world/life.rs::people_around_the_player_do_the_same	0x140f0e660
ported	f4_ai::extra::sort_by_distance crates/f4-oracle/tests/plugin_world/life.rs::people_around_the_player_do_the_same	0x140f0eb90
ported	f4_gameplay::extra::SafeToSave::allows crates/f4-oracle/tests/plugin_world/life.rs::the_player_may_save_and_is_warned_the_same	0x140eb8df0
ported	f4_gameplay::extra::Warnings::warn crates/f4-oracle/tests/plugin_world/life.rs::the_player_may_save_and_is_warned_the_same	0x140eb1d00
ported	f4_core::formulas::hits::extra::HitFlash::of_hit crates/f4-oracle/tests/plugin_world/life.rs::the_player_may_save_and_is_warned_the_same	0x140eb0b60
ported	f4_ai::values::known::Known::link crates/f4-oracle/tests/plugin_world/life.rs::the_same_values_have_names	0x140f8bf70 0x140fc2f10
ported	f4_gameplay::magic::extra::StartSpells::begin crates/f4-oracle/tests/plugin_world/life.rs::the_same_spells_are_there_from_the_start	0x140eb02c0
ported	f4_gameplay::magic::extra::all_usable crates/f4-oracle/tests/plugin_world/life.rs::the_same_spells_are_there_from_the_start	0x14053f760
ported	f4_ai::packages::choose::extra::MadePackage::pickpocket_warning crates/f4-oracle/tests/plugin_world/life.rs::people_warn_of_pickpockets_with_the_same_package	0x140d95e40
ported	f4_gameplay::dialogue::memory::Memory::stop_resting crates/f4-oracle/tests/talking/choices.rs::the_same_answers_are_given	0x140eb8090
ported	f4_forms::looks::extra::Person::hair_color crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x1405b5040
generated		0x1403ed8e0 0x1403e3500 0x140daf840 0x140db0490 0x141bceb20 0x140ef5590
```
