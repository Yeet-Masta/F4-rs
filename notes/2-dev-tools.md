# 2-dev-tools: tools for who makes mods or looks for an error

No new dependency. The branch begins at `claude/2-train10`. Game files: `exe plugins meshes`, and `pdb` for names.

All five points of the brief are done, as far as they do not need Havok's writer of files. Of 313 rows, 254 are closed: 153 `ported`, 60 `generated`, 40 `crate`, 1 `dropped`. **59 stay `todo`**, see below.

## Result

Everything here gives lists or text to whoever wants them, and costs nothing else. **Nothing shows any of it yet**: the console, the log and whoever draws over the picture have to ask.

| For | Ask | Get |
|---|---|---|
| How long scripts take | `bEnableProfiling:Papyrus` and the functions of `Debug`, as in the original. `Machine::profile` for the console | The original's files, line by line. `Scripts::write_log` writes them |
| What a package is about | `f4_ai::packages::describe::Describer` | Text for its inputs, places, targets and topics |
| Who is in the aliases of a quest | `Quests::describe_aliases` | A line for each |
| Why a quest begins, or not | `Quests::story_log`, on with `bEnableStoryManagerLogging:General` | `StoryNote`s, whose `text` has the original's lines |
| Why a way goes as it does | `PathBuilder::build_with_remarks` | The path and its `Remark`s: messages, warnings and errors, some with a place |
| New conditions, stances, and where land belongs in a plugin | `Condition::ask`, `Stances::add_body` and its neighbors, `Land::belongs_in` | What the Creation Kit asks for |
| What a camera sees of a cell | `f4_render::visibility::debug`: `Rays`, `draw_openings`, `draw_cell`, `draw_view`, `draw_depths`, and `Visible::draw` | A `f4_core::debug::Drawing`: lines and triangles with colors |
| What something collides with | `Shape::surface`, then `Surface::draw` or `draw_edges` | The same |
| Where somebody looks, and how far bones may turn | `Drawing::look_target`, `bone_axis`, `bone_limit` | The same |
| How long anything takes | `f4_core::profile::Meter` | `Entry`s, and `Table` for them as text |
| What finding contacts costs | `f4_physics::profile::CollisionTimes::report` | The same, with the names and the order of Havok's own tools |
| What is asked of the physics | `f4_physics::describe::Command::of` | Havok's line for it |
| What is wrong with cloth and shapes | `f4_physics::debug::Message`, `MessageFilter` | Havok's line, without those that the game hides |
| Which names fill the memory | `Name::all` | All of them, sorted |

**One way to measure:** `Meter::measure("name", |meter| ...)`. A meter that is off runs the closure and does not look at the clock. Work in many small pieces adds up in a `Time` and is given to the meter at the end.

## Proof

All against functions of the executable (C1), in `crates/f4-oracle/tests/dev_tools/` unless another file is named.

| Test | What is the same |
|---|---|
| `profile.rs` (3) | The files of 81,130 lines for random scripts with a made-up clock: names, lines, order |
| `describe.rs` (4) | Text of places, targets, values, areas; what each of the functions of conditions suggests |
| `story.rs`, `quests/lives.rs`, `quests/aliases.rs` | Lines of the story while quests begin and end, and of aliases |
| `paths/builder.rs` | Remarks of each path, with their places |
| `editor.rs` (2) | Stances from bones, and groups of land |
| `pictures.rs` (7) | Umbra draws into a stand-in: 32,768 rays, 5,874 openings, cells, views, depths, objects, boxes; and which cell 8,000 places are in |
| `shapes.rs` (7) | Triangles of capsules (each corner), balls and solids (form and volume), welded points (exactly), lines for bones, arrows and stars |
| `havok.rs` (9) | Times in the order of the original's stream; 34 kinds of commands, 5 of notes, and lines as text; 3,000 messages against each of the two filters |
| `combat_shapes.rs::pairs_that_the_game_searches_as_well` | 60,000 pairs, which ours knows by a formula |
| `names.rs::all_names_are_listed` | The names in the pool |

**With more than each run does:** paths with `F4_PATHS=7/60`, `23/60` and `51/60`, 20 minutes each in debug, lives of quests with three more seeds, and pictures with 49,152 rays, 20,276 openings and 20,000 places.

### Tolerances

- Rays 1 % of the distance (6 of 32,768 are off by more): the library turns a matrix around in 32 bits that has the near side at 5 and the far one at 350,000 units. Which objects they hit is the same for all 610.
- Solids 0.01 m (0.06 m for the game's own shapes) and 1 % of the volume: points that lie on one plane can be cut into triangles in many ways, and the game joins sides that almost look the same way.
- Lines 0.02 units: Havok estimates roots, sines and cosines.

### Planted errors

39 in all crates of this slice, one at a time. 35 were found at once. The other four:

- **3 showed gaps and have a test now** that finds them: `cell_at` where planes cut a place (`places_are_in_the_same_cell`), and two in which events the story's log is about.
- **1 changes nothing:** ending the grid of a box at 0.95 instead of 1, as ten steps of 0.1 are a little more than 1.

### Debug and release

`dev_tools` takes 33 seconds in debug and 5 in release. Release found five faults in the tests, none in the code: the game wrote into arrays that Rust was told do not change, and a text was at an odd address, where Havok keeps a flag in the lowest bit.

## Decisions

1. **Openings are drawn if anything is seen through them.** The original draws one each time when something *new* is seen, which depends on the order of its work. All that it draws are in our list, and up to a third more.
2. **Rays are a second opinion**, as in the library: if `Rays` and `Visible` differ much, one is wrong. They only look at tiles with all details.
3. **The story and the path builder say more than one line at a time** only if asked: `StoryLog` is off without its setting, and `build` has nobody to tell.
4. **Commands are not in a queue.** `Command` exists to be written down. What Havok has as unprintable letters is a number here.
5. **The checks of threads have no code.** The compiler does what `hknpThreadSafetyCheck` and `hkMultiThreadCheck` do, and before the program runs.
6. **A search for two shapes** (`CheckIntersection`) is the one that `f4_ai::combat::shapes::search` has. For these pairs `Shape::overlaps` takes a formula, which does not give up. The search does in about 2 % of the capsules and balls that overlap.

### Why rows are `generated` or `crate`

The ledger has only the item of `generated` rows, so that the reasons are here.

| Item | Reason | Rows |
|---|---|---|
| `f4_script::profile::Profiler`, `Subject` | files, lists and texts that the compiler makes and frees, and comparing keys of a map | 13 |
| `std` | `format!` puts a line together | 3 |
| `f4_navigation::path::describe::Remark` | who wants to hear remarks is a field, and nobody is None: there is no object to make or to take away | 3 |
| `f4_script::machine::Machine` | it gives 0 and the other one writes nothing: scripts in plugins have no more than their properties | 2 |
| `f4_render::visibility::debug::Tracer` | vectors hold what waits, and the compiler makes and frees them | 4 |
| `f4_render::visibility::debug::Tracer` | a mark for the memory of a query, which a vector does without | 1 |
| `f4_core::debug::Drawing` | a drawing is two vectors that whoever draws gets, with no list of listeners behind a lock | 3 |
| `f4_core::debug::Drawing` | lines go into a drawing at once, not into a queue from which another thread takes them | 1 |
| `f4_core::profile::Meter` | a Meter owns its entries in a vector, which the compiler makes and frees | 3 |
| `f4_physics::debug::messages::MessageFilter` | the compiler frees what the filter holds | 6 |
| `f4_physics::debug::messages::MessageFilter` | empty in the executable: reports and warnings go nowhere there, and here whoever gets a message decides | 7 |
| `std` | write! and std::fmt put numbers and texts into a String | 18 |
| `std` | a Vec<u8> grows by itself, and std::io::Write writes into it | 12 |
| `f4_physics::engine::Engine` | the compiler checks that nobody reads what another thread writes: & and &mut, Send and Sync | 7 |
| `f4_physics::describe::Command` | the compiler makes what frees an object | 1 |
| `f4_core::profile::Meter` | empty in the executable: no tool of Havok can connect. Drawing and Meter are for what it did | 7 |
| `f4_ui::debug::DebugTextLook` | whoever draws text has the look and no object that counts who uses it | 1 |
| `f4_core::name::Name` | an iterator gives the names, so that there is no object to call back and to free | 2 |

The one `dropped` row, 0x1413bdca0, is a message that a class to be measured "is not valid". It cannot be reached: a class that is not linked already counts as missing, which has a message of its own (tested with a broken class).

## Not done

- **56 rows of `SaveWorld`** stay `todo`: the command writes a world for Havok's tools and needs Havok's writer of files (M12).
- **3 rows of `BSClothExtraData::SaveBinary`** (0x141da6060, 0x141da7c30, 0x141da7d80) stay `todo` for the same reason: they write cloth with that writer.

## Not tested, not known

- Nothing ran in the running game, as nothing shows it yet.
- `script_machine`: 9 tests `owned::*` need the scripts of the base game (profile `base`), and `visibility.rs::only_a_lack_of_room_makes_the_game_see_more` needs `dlc`. Both were not there, so these 10 stop at the missing files.
- Path messages about a way straight over the ground ("raycast search") are left out: that way is not ported. The test does not compare them.
- Ground (`Shape::Heights`) is cut from south-east to north-west in pictures. Which way the original's is cut is not part of the shape.
- Nobody fills `CollisionTimes` yet: `2-contacts` finds contacts.
- `DebugTextLook::FONT` is fixed: settings with text cannot be read.
- Who asks for suggestions of `FIRST_ENTRY` (1) in conditions about furniture: what entry that is.

## What others have to do

- **`2-script-classes`:** `Form`, `Alias` and `ActiveMagicEffect` have `StartObjectProfiling` and `StopObjectProfiling`, which refuse now. They can give `call.profile(Order::Begin(Watched::Thing(handle)))` and `End`.
- **`2-commands-*`:** `StartPapyrusScriptProfile` and the like call `Machine::profile`; quests and packages can show what `describe` gives.
- **Who wires the game:** `Scripts::allow_profiling` at the start, `Machine::profile_pause` around travel, and the texts of `story_log.notes` into `Logs/StoryManager/StoryManager.N.log` (four are kept).
- **`2-contacts`:** add to `CollisionTimes` while `Meter::is_on`.
- **Who draws:** take a `Drawing` and draw it after the picture is finished.

## Files outside of the brief's list

- Hooks: `f4-script/src/{machine,native}.rs`, `machine/{binding,calls,events,schedule}.rs`; `f4-gameplay/src/scripts/{debug,frame}.rs`, `quests.rs`, `quests/{running,story}.rs`; `f4-navigation/src/path.rs`, `path/{ends,tries}.rs`; `f4-render/src/visibility.rs`, `visibility/{depths,eye}.rs`; `f4-physics/src/hull.rs`; `f4-ai/src/packages/targets/found.rs`; `f4-core/src/name.rs`. Each is small: a call, a getter, or a part that became a function.
- New, with other names as they belong to a module: `f4-animation/src/speeds/stances/build.rs`, `f4-forms/src/condition/suggest.rs`, `f4-forms/src/land/groups.rs`.
- Tests: `visibility.rs` gave its stand-ins for the library to `visibility/library.rs`, so that two tests can use them; nothing else in it changed.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Measuring scripts while a game is loaded | Writes `POP` for stacks that are dropped | Only closes the files | Who measures scripts | `profile.rs` |
| Names of files of measured things | Several unusual letters become one `_` | Each becomes one | The same | `profile.rs` |
| A package about what interrupts it | Its text is overwritten with "Target: ..." | Says what interrupts it | Who reads packages | `places_and_targets_have_the_same_text` |
| An alias without a name | Shown as "(null)" | Shown as an empty name | Who reads quests | `aliases_stand_for_the_same` |
| Long lines in the story's log | Cut at 1,023 letters | Whole | The same | `the_story_says_the_same` |
| Limits of bones in pictures | Turned by the rotation of the character twice | Where they are | Who looks for errors in animations | `bones_and_limits_have_the_same_lines` |
| Openings in pictures of what is seen | Drawn when something new is seen, and some twice | Each once | Who looks for errors in cells | `the_same_openings_are_drawn` |
| Commands of physics as text | "atachBody", no space before "value=" and "enable", single letters for some numbers | Spelled right, and numbers | Nobody: the game does not print them | `commands_have_the_same_text` |
| Messages of Havok | The game tells asserts and errors as "Assert ID: 0x... Message: ..." with the name of the file, and no others | One form for all, with the whole path, the line and how bad it is | Who reads logs | `messages_have_the_same_text` |

The row of `2-script-frame` that says `bEnableProfiling:Papyrus` does nothing goes away.

## Slices that should follow

1. Draw a `Drawing` over the picture, with switches in the console (`f4 view` first).
2. Give what describes things to the console's commands.
3. Measure the stages of a frame with `Meter`, and show a `Table` of them.
4. With M12: `SaveWorld` and `SaveBinary`.

## Ledger

`cargo xtask mark -` with these lines (the reasons of `generated` are above):

```text
ported	f4_script::profile::Profiler::obey crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x141342630 0x1413427d0 0x141342ad0 0x141342cf0 0x141342e30 0x141342f60 0x1413431d0 0x141343300 0x141343680
ported	f4_script::profile::Profiler::watches crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x141342760
ported	f4_script::profile::Profiler::note_pause crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x141343a10
ported	f4_script::profile::Profiler::note crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x141344010 0x141344270 0x141344490
ported	f4_script::profile::Event::text crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x1413447f0 0x141344b90 0x141344e20
ported	f4_script::profile::Profiler::end_all crates/f4-oracle/tests/dev_tools/profile.rs::a_thing_is_followed	0x1413423b0
ported	f4_script::profile::Profiler::follow crates/f4-oracle/tests/dev_tools/profile.rs::a_thing_is_followed	0x141343830
ported	f4_script::profile::Profiler::new crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x14137dd60
ported	f4_script::machine::profile::Machine::profile_queued crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x141343c50 0x141347520
ported	f4_script::machine::profile::Execution::profile_frame crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x141343db0 0x141343ef0
ported	f4_script::machine::profile::Machine::profiler crates/f4-oracle/tests/dev_tools/profile.rs::nothing_is_measured_while_it_is_off	0x141374820
ported	f4_script::machine::profile::ProfileError crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x1413bdbd0
dropped	its text says that a class to be measured is not valid, but one that is not linked counts as missing before	0x1413bdca0
generated	f4_script::profile::Profiler	0x1413422f0 0x141345260 0x141345e60 0x141345fd0 0x141346140
generated	f4_script::profile::Subject	0x141347cc0 0x141347ce0 0x141347eb0 0x141347ed0 0x141347ee0 0x141347f10 0x141347f20 0x141347f40
crate	std: format!	0x141348a60 0x1413493a0 0x1413494c0
ported	f4_gameplay::scripts::debug::add_to crates/f4-oracle/tests/dev_tools/profile.rs::scripts_are_measured_the_same	0x1413b99b0 0x1413b9b80 0x1413b9c20 0x1413b9ee0 0x1413b9fa0 0x1413ba040
ported	f4_ai::packages::describe::Describer::input_name crates/f4-oracle/tests/dev_tools/describe.rs::values_have_the_same_text	0x1406a7fc0 0x140720550
ported	f4_ai::packages::describe::Describer::value crates/f4-oracle/tests/dev_tools/describe.rs::values_have_the_same_text	0x1406a94f0 0x1406a97b0 0x1406a9870 0x1406a9cd0 0x1406aa230 0x1406b1720
ported	f4_ai::packages::describe::Describer::value crates/f4-oracle/tests/dev_tools/describe.rs::areas_have_the_same_text	0x1406aa180
ported	f4_ai::packages::describe::Describer::objects crates/f4-oracle/tests/dev_tools/describe.rs::values_have_the_same_text	0x1406aef50
ported	f4_ai::packages::describe::Describer::topic crates/f4-oracle/tests/dev_tools/describe.rs::values_have_the_same_text	0x1406b25a0
ported	f4_ai::packages::describe::Describer::place crates/f4-oracle/tests/dev_tools/describe.rs::places_and_targets_have_the_same_text	0x140727d70
ported	f4_ai::packages::describe::Describer::target crates/f4-oracle/tests/dev_tools/describe.rs::places_and_targets_have_the_same_text	0x140729bc0
ported	f4_forms::condition::suggest::Condition::ask crates/f4-oracle/tests/dev_tools/describe.rs::new_conditions_get_the_same_suggestions	0x14072c140
ported	f4_gameplay::quests::describe::StoryNote::text crates/f4-oracle/tests/dev_tools/story.rs::the_story_says_the_same	0x1407eebe0
ported	f4_gameplay::quests::describe::Quests::describe_aliases crates/f4-oracle/tests/quests/aliases.rs::aliases_stand_for_the_same	0x1405dca50 0x1405e3cd0
ported	f4_navigation::path::describe::Job::remark crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x142520480 0x1425204b0 0x1425204f0 0x142520530 0x142520590 0x1425205a0 0x1425205b0
ported	f4_navigation::path::describe::PathBuilder::build_with_remarks crates/f4-oracle/tests/paths/builder.rs::paths_are_the_same	0x1424c2a60
generated	f4_navigation::path::describe::Remark	0x142520460 0x142520570 0x1424c3d40
ported	f4_animation::speeds::stances::build::Stances::add_shot crates/f4-oracle/tests/dev_tools/editor.rs::stances_are_made_the_same	0x1416b0590 0x1416b0650 0x1416b1780 0x1416b0680 0x1416b1850
ported	f4_animation::speeds::stances::build::Stances::set_direction crates/f4-oracle/tests/dev_tools/editor.rs::stances_are_made_the_same	0x1416b0740
ported	f4_animation::speeds::stances::build::Stances::add_body crates/f4-oracle/tests/dev_tools/editor.rs::stances_are_made_the_same	0x1416b0840 0x1416b0890 0x1416b1940 0x1416b1b90
ported	f4_animation::speeds::stances::build::Joint::at_end_of crates/f4-oracle/tests/dev_tools/editor.rs::stances_are_made_the_same	0x1416adec0
ported	f4_forms::land::groups::Land::belongs_in crates/f4-oracle/tests/dev_tools/editor.rs::land_is_in_the_same_groups	0x14039d030
ported	f4_forms::land::groups::Land::next_group crates/f4-oracle/tests/dev_tools/editor.rs::land_is_in_the_same_groups	0x14039d0a0
generated	f4_script::machine::Machine	0x1413821c0 0x141383fc0
ported	f4_formats::visibility::read::Header::read crates/f4-oracle/tests/visibility.rs::every_map_can_be_read	0x1428a47f0
ported	f4_render::visibility::debug::Rays::new crates/f4-oracle/tests/dev_tools/pictures.rs::rays_get_as_far	0x142906250 0x142907110 0x142907ea0
ported	f4_render::visibility::debug::Tracer::trace crates/f4-oracle/tests/dev_tools/pictures.rs::rays_get_as_far	0x142908ca0 0x142906090 0x142906dd0 0x1429088a0
ported	f4_render::visibility::debug::Tracer::cross crates/f4-oracle/tests/dev_tools/pictures.rs::rays_get_as_far	0x142908100
ported	f4_render::visibility::debug::cell_at crates/f4-oracle/tests/dev_tools/pictures.rs::the_cell_of_the_camera_and_its_view_are_drawn	0x142903990 0x142903fa0
ported	f4_render::visibility::debug::leaf_at crates/f4-oracle/tests/dev_tools/pictures.rs::the_cell_of_the_camera_and_its_view_are_drawn	0x142904120 0x1428e33c0 0x1428e2450
ported	f4_render::visibility::debug::draw_cell crates/f4-oracle/tests/dev_tools/pictures.rs::the_cell_of_the_camera_and_its_view_are_drawn	0x142905950 0x1429051c0
ported	f4_render::visibility::debug::draw_view crates/f4-oracle/tests/dev_tools/pictures.rs::the_cell_of_the_camera_and_its_view_are_drawn	0x142905a00
ported	f4_render::visibility::debug::draw_surface crates/f4-oracle/tests/dev_tools/pictures.rs::depths_and_objects_are_drawn	0x1429019d0
ported	f4_render::visibility::debug::draw_openings crates/f4-oracle/tests/dev_tools/pictures.rs::the_same_openings_are_drawn	0x142918880
ported	f4_core::debug::Drawing::box_of_grids crates/f4-oracle/tests/dev_tools/pictures.rs::boxes_have_the_same_grids	0x142902da0
ported	f4_core::debug::sides_of_box crates/f4-oracle/tests/dev_tools/pictures.rs::boxes_have_the_same_grids	0x14291d720
ported	f4_core::debug::Drawing::line crates/f4-oracle/tests/dev_tools/pictures.rs::rays_get_as_far	0x142903100
ported	f4_core::debug::Drawing::quad crates/f4-oracle/tests/dev_tools/pictures.rs::depths_and_objects_are_drawn	0x142903140
generated	f4_render::visibility::debug::Tracer	0x142906b90 0x1429028d0 0x1428e3180 0x142903470
generated	f4_render::visibility::debug::Tracer	0x1429049c0
ported	f4_core::debug::Drawing::look_target crates/f4-oracle/tests/dev_tools/shapes.rs::bones_and_limits_have_the_same_lines	0x14200b020
ported	f4_core::debug::Drawing::bone_axis crates/f4-oracle/tests/dev_tools/shapes.rs::bones_and_limits_have_the_same_lines	0x14200b060
ported	f4_core::debug::Drawing::bone_limit crates/f4-oracle/tests/dev_tools/shapes.rs::bones_and_limits_have_the_same_lines	0x14200b1a0
ported	f4_core::debug::Drawing::line crates/f4-oracle/tests/dev_tools/shapes.rs::bones_and_limits_have_the_same_lines	0x1418e7f10
ported	f4_core::debug::Drawing::arrow crates/f4-oracle/tests/dev_tools/shapes.rs::bones_and_limits_have_the_same_lines	0x1418e8340
ported	f4_core::debug::Drawing::star crates/f4-oracle/tests/dev_tools/shapes.rs::bones_and_limits_have_the_same_lines	0x1418e8660
generated	f4_core::debug::Drawing	0x1418e7380 0x1418e7410 0x1418e9bb0
generated	f4_core::debug::Drawing	0x141769bf0
ported	f4_physics::describe::DrawnLine::fmt crates/f4-oracle/tests/dev_tools/havok.rs::lines_have_the_same_text	0x141769c40
ported	f4_physics::debug::Surface::weld crates/f4-oracle/tests/dev_tools/shapes.rs::near_points_become_the_same_one	0x1418352c0 0x141835570 0x141830140 0x1418306b0
ported	f4_physics::debug::Surface::of_ball crates/f4-oracle/tests/dev_tools/shapes.rs::balls_have_the_same_corners	0x14182fb50
ported	f4_physics::debug::Surface::of_capsule crates/f4-oracle/tests/dev_tools/shapes.rs::capsules_have_the_same_triangles	0x1418319c0
ported	f4_physics::debug::Surface::of_solid crates/f4-oracle/tests/dev_tools/shapes.rs::solids_have_the_same_form	0x14181b350
ported	f4_physics::debug::thickened crates/f4-oracle/tests/dev_tools/shapes.rs::solids_have_the_same_form	0x141815ec0
ported	f4_physics::debug::Surface::around crates/f4-oracle/tests/dev_tools/shapes.rs::solids_have_the_same_form	0x1417bb1e0
ported	f4_physics::debug::Shape::surface crates/f4-oracle/tests/dev_tools/shapes.rs::shapes_of_the_game_have_the_same_form	0x1417bae20
ported	f4_physics::debug::cloth_in_meters crates/f4-oracle/tests/dev_tools/shapes.rs::cloth_is_drawn_at_the_same_place	0x141daf340
ported	f4_ai::combat::shapes::search::is_overlapping crates/f4-oracle/tests/combat_shapes.rs::pairs_that_the_game_searches_as_well	0x140970da0 0x1409748a0 0x140978260
ported	f4_physics::profile::SolidTimes::report crates/f4-oracle/tests/dev_tools/havok.rs::times_are_reported_the_same	0x1419d1870
ported	f4_physics::profile::FieldTimes::report crates/f4-oracle/tests/dev_tools/havok.rs::times_are_reported_the_same	0x1419d1b40
ported	f4_physics::profile::PartTimes::report crates/f4-oracle/tests/dev_tools/havok.rs::times_are_reported_the_same	0x1419d1be0
ported	f4_physics::profile::PartsTimes::report crates/f4-oracle/tests/dev_tools/havok.rs::times_are_reported_the_same	0x1419d1eb0 0x1419d2140
ported	f4_physics::profile::CollisionTimes::report crates/f4-oracle/tests/dev_tools/havok.rs::times_are_reported_the_same	0x1419d24c0
ported	f4_physics::profile::cloth_time crates/f4-oracle/tests/dev_tools/havok.rs::cloth_takes_the_same_time	0x141da7980
ported	f4_core::profile::FrameTime::begin_frame crates/f4-oracle/tests/dev_tools/havok.rs::frames_take_the_same_time	0x142926d80
ported	f4_core::profile::FrameTime::end crates/f4-oracle/tests/dev_tools/havok.rs::frames_take_the_same_time	0x142926de0
generated	f4_core::profile::Meter	0x141699200 0x141699270 0x1416992d0
ported	f4_physics::debug::messages::MessageFilter::pass crates/f4-oracle/tests/dev_tools/havok.rs::messages_have_the_same_text	0x1419972f0 0x141997280 0x141997240 0x1419972d0 0x1419972e0
ported	f4_physics::debug::messages::MessageFilter::show_all crates/f4-oracle/tests/dev_tools/havok.rs::messages_have_the_same_text	0x1419972b0
ported	f4_physics::debug::messages::MessageFilter::begin_topic crates/f4-oracle/tests/dev_tools/havok.rs::messages_have_the_same_text	0x1419973e0
ported	f4_physics::debug::messages::MessageFilter::end_topic crates/f4-oracle/tests/dev_tools/havok.rs::messages_have_the_same_text	0x141997430
ported	f4_physics::debug::messages::Message::fmt crates/f4-oracle/tests/dev_tools/havok.rs::messages_have_the_same_text	0x141997440
ported	f4_physics::debug::messages::Message::new untested: it only fills the fields, and the texts are compared	0x1416ddf70 0x1416ddfb0 0x1416de030
ported	f4_physics::debug::messages::BufferProblem::message crates/f4-oracle/tests/dev_tools/havok.rs::problems_of_cloth_have_the_same_text	0x141e19110 0x141e19400
ported	f4_physics::debug::messages::MessageFilter::pass crates/f4-oracle/tests/dev_tools/havok.rs::the_game_hides_the_same_messages	0x1406359b0 0x140635860 0x140635890 0x140635d40 0x1406357a0
ported	f4_physics::debug::messages::MessageFilter::hide crates/f4-oracle/tests/dev_tools/havok.rs::the_game_hides_the_same_messages	0x140635530
ported	f4_physics::debug::messages::MessageFilter::show crates/f4-oracle/tests/dev_tools/havok.rs::the_game_hides_the_same_messages	0x140635620
ported	f4_physics::debug::messages::MessageFilter::of_game crates/f4-oracle/tests/dev_tools/havok.rs::the_game_hides_the_same_messages	0x140633bd0
ported	f4_physics::debug::messages::MessageFilter::show_all crates/f4-oracle/tests/dev_tools/havok.rs::messages_have_the_same_text	0x140635610
ported	f4_physics::debug::messages::Source::short untested: what it gives, the name of a file without its folders, is only used here to compare	0x1406357d0
ported	f4_physics::debug::messages::Message::fmt crates/f4-oracle/tests/dev_tools/havok.rs::messages_have_the_same_text	0x140635380
generated	f4_physics::debug::messages::MessageFilter	0x1419971f0 0x1419975a0 0x141997670 0x140634bb0 0x140635090 0x140634720
generated	f4_physics::debug::messages::MessageFilter	0x140635760 0x140635b60 0x140635d80 0x140635d90 0x140635da0 0x140635d20 0x140635d30
ported	f4_physics::describe::Command::fmt crates/f4-oracle/tests/dev_tools/havok.rs::commands_have_the_same_text	0x14176fd80
ported	f4_physics::describe::EarlyContact::fmt crates/f4-oracle/tests/dev_tools/havok.rs::early_contacts_have_the_same_text	0x141772910
ported	f4_physics::describe::Note::fmt crates/f4-oracle/tests/dev_tools/havok.rs::early_contacts_have_the_same_text	0x141772a20 0x141773040
ported	f4_physics::describe::Parts::fmt crates/f4-oracle/tests/dev_tools/havok.rs::commands_have_the_same_text	0x14174d260
ported	f4_physics::describe::Command::fmt crates/f4-oracle/tests/dev_tools/havok.rs::commands_have_the_same_text	0x14174d2c0
ported	f4_physics::describe::Rows::fmt crates/f4-oracle/tests/dev_tools/havok.rs::commands_have_the_same_text	0x14174d320 0x14174d3a0
crate	std: write! and std::fmt put numbers and texts into a String	0x1416de070 0x1416de130 0x1416de340 0x14174cb40 0x14174cf70 0x14174cfc0 0x14174d000 0x14174d030 0x14174d0b0 0x14174d100 0x14174d150 0x14174d1a0 0x14174d710 0x14174d820 0x14174d830 0x142ae19c0 0x14174d620 0x141897210
crate	std: a Vec<u8> grows by itself, and std::io::Write writes into it	0x14174da80 0x14174df30 0x14174df90 0x14174e080 0x14174e0f0 0x14174e110 0x14174e140 0x1418e2ac0 0x1418e2b20 0x1418e2bf0 0x1418e2fb0 0x1418e2fc0
crate	std::backtrace, which every panic has if RUST_BACKTRACE is set	0x1418e4b20 0x1418e4b40 0x1418e4b60 0x1418e4d50 0x1418e5010 0x1418e52a0
crate	std::thread::current	0x14174e2e0
generated	f4_physics::engine::Engine	0x14175afe0 0x1414b2500 0x1414b2700 0x1414b28c0 0x1414b2a10 0x1414b2460 0x1414b2640
generated	f4_physics::describe::Command	0x1414cf1a0
generated	f4_core::profile::Meter	0x141dc92b0 0x141dc92c0 0x141dc92d0 0x141dc92e0 0x141dc9380 0x141dc93f0 0x141dc9400
ported	f4_ui::debug::DebugTextLook crates/f4-oracle/tests/dev_tools/pictures.rs::text_looks_the_same	0x142111960
generated	f4_ui::debug::DebugTextLook	0x142110df0
ported	f4_core::name::Name::all crates/f4-oracle/tests/names.rs::all_names_are_listed	0x141b41a90
generated	f4_core::name::Name	0x141b41a70 0x141b451d0
ported	f4_gameplay::quests::story::Quests::turn crates/f4-oracle/tests/quests/lives.rs::quests_live_the_same_lives	0x1407f61e0
```
