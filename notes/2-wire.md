# 2-wire: the pieces become one game that runs (X1)

Built on group 5 (`claude/2-train5`), with group 4 in it. No new package from outside. Between our own crates: `f4` uses `f4-game` and `f4-world`, and `f4-game` uses `f4-core`, `f4-forms`, `f4-platform` and `f4-world`.

## Result

- **There is one frame.** `f4 walk` runs `f4_game::Game::frame`, which goes through the stages in their order. The clock, the time of day, `Pace`, the controls, the settings, the viewpoint and the world belong to the game. The window only has the devices and the graphics card, and gets a `Picture` of the game in `Stage::Picture` through the trait `Screen`.
- **The world follows the player.** `Cells::update` runs in `Stage::Begin`, and the viewer follows the `Change`s. Models, lamps, land, water, people, grass and the distant land come and go with the cells. One can go anywhere in the Commonwealth, and E goes through the door before one.
- **The same without a window**: `f4 walk ... by <list of keys> <folder>` holds keys, turns, writes pictures, and says how long the frames took.

- **The ground carries the player**, walls stop them, and they climb stairs. G lets them fly as before. This has come with `2-ground`.

## How it works

**The game** (`crates/f4-game`). `Game` has an `Engine`, which now has the clock of play too, and its `Forms` in an `Arc`, as threads that make cells ready read them beside the frame. What a menu stops is decided by `Stage::runs` and `Pace::of_world`. A door that is used in a frame is gone through when the next one begins, before `Cells::update`.

**The viewer** (`crates/f4/src/view`).

| File | What it does |
|---|---|
| `viewer.rs` | Gets a `Picture`, and draws it. It has the light and the sky of the world or room, and the distant land |
| `cells.rs` | `Around` follows the `Change`s. Threads make a cell ready as a whole (`Scenery`): they read files, fill the graphics card, and make the shaders ready that it needs. The picture goes on meanwhile. Only when the player arrives somewhere, such as behind a door, does it wait |
| `shelf.rs`, `library.rs` | What was read or put on the graphics card once, for all threads. Each cell that comes is a visit with a number. When a cell goes, what no visit since the oldest one that is left has needed is forgotten |
| `script.rs`, `costs.rs` | The list of keys, and how long frames took |
| `window.rs` | The window |

In `f4-render`, clones of a pass share their shaders (`Pipelines`), and nothing that was made ready borrows the mesh any more, so that a thread can hand it over.

**Two changes that saved most of the time of a frame:** asking the graphics card how much of the sun one sees no longer waits for the answer, which took 12 ms of each frame outside. The answer of a few frames ago is used. And shaders of effects are made ready in the background, where one frame took 70 ms before.

**What is solid** (`crates/f4-game/src/solids.rs`, with `2-ground`). `Solids` follows the `Change`s as the viewer does, and has the `f4_physics::World`. Another thread reads the land and the meshes of a cell, and turns them into bodies. The frame then puts those of one cell into the world. Bodies leave it as soon as one cannot touch their cell any more, so those of a world are not in a room, which has the same coordinates. `footing.rs` walks: it is the walk of `2-ground`, moved from the window into the game.

For that, `CellRecords::land` reads the land of a cell from the plugins, also if the last one that has it is no master. `Reference::place` says where something is, for drawing and for bodies.

## Stand-ins

Each is small, says in its first lines that it is one, and can go without a change elsewhere.

| What | Instead of |
|---|---|
| `f4_game::calendar` | The calendar of `2-weather` |
| `f4_game::doors` | What the player aims at, found by a ray. No lock stops anybody, and nothing asks whose door it is |
| `f4_game::footing` | How somebody walks, jumps and slides (slices 17 and 18 of `notes/2-map-havok.md`) |
| `f4_game::viewpoint` | The camera of `2-camera` |
| E in the table of `f4_platform::input::tables` for those without `Fallout4.exe` | The game's own table, which has it |

## Proof

**Without the game** (`crates/f4-game/src/game/tests.rs`): a world and a room are written into a plugin, and a player with made-up keys plays in it. This looks at the order of the stages, also while paused; that time, steps of physics and the player stand still then and keys do not; how fast time and the player go; that cells come in the frame after one moved; that each `Change` reaches the picture once; that a door leads into the room and out again, and that none is taken that is switched off, farther away, behind the player or in another world; and that who walks far has the same around them as who begins there.

**With the game** (`crates/f4/src/view/tests.rs`, ignored, as it needs a graphics card too):

- `who_walks_over_borders_has_the_same_around_them_as_who_begins_there`: from Sanctuary over several borders. The same 25 cells have the same things, and as many solid parts, clear parts, effects, pieces of land, water, shadows, particle systems, lamps and pictures before lamps as if one began there. At least ten cells of the beginning are gone.
- `nothing_of_a_room_is_left_behind_its_door`: out of the museum in Concord, where the room is gone and 25 cells are there, and back in through the same door, where all is as it was.
- Both make sure that the viewer keeps no cell that the game has let go of.

**Pictures** before and after: the same rooms (the museum in Concord, Vault 111) have the same pixels. Outside, only the grass and the distant trees of group 5 are new. Counts of things, lamps and particle systems are the same.

## Repairs of the joined groups

Group 4 compiled as it was joined. Group 5 did not. Each repair has a commit of its own:

| What was wrong | Commit |
|---|---|
| `2-start` moved the files of the game into `Game::installed`, and heads, guests and far land still asked `Game` | Look for files where the start keeps them |
| `2-ai-values` took reading and writing out of `TimeStamp`, and detection still used it | Save the times of detection as the clock gives them now |
| `Event` has a field `also` since `2-script-events`, and statistics did not fill it | Tell only the script that waits for a statistic |
| A draw has to know what scripts added to lists since `2-who-appears`, and three tests came from before that | Draw from lists without what scripts added in the tests of other slices |
| Calling a function of the game needs `Surroundings` since `2-script-linking`, and the test of statistics had none | Say what there is around scripts in the test of statistics |

**A worktree inside of the checkout cannot be built as it is.** Cargo joins the lists of `.cargo/config.toml` of both folders, so the linker gets `libudev` twice and refuses. `private/work/wire/c.sh` starts Cargo from a folder outside of both, with `--config`.

## Measured

A walk from Sanctuary over five borders, at first walking and then running, in 15 seconds: release, 1280 by 720, on the owner's PC with an RTX 3080. Two walks, as the longest frame differs each time.

| | Half below | 99 of 100 below | Longest |
|---|---:|---:|---:|
| Until the processor is done | 16.1 and 16.2 ms | 24.9 and 26.3 ms | 38 and 59 ms |
| Until the graphics card is done too | 22.8 and 22.6 ms | 35.0 and 33.9 ms | 58 and 72 ms |

- Before the two changes above, the longest frame took 97 ms until the processor was done.
- **The longest frames come while cells arrive**, mostly in `LightPass::draw` and while water is prepared. Threads fill the graphics card then. That both wait for the same lock in `wgpu` is a guess, which fits but was not proven.
- Making a cell ready takes 0.4 s in the background, of which 0.24 s go to waiting for others and making shaders ready.
- In each frame, most of the processor's time goes to particles, water, and lights with shadows, which are all prepared anew. 6 ms go to what `wgpu` does when the commands are finished.
- The program uses 2.4 GB of memory during the walk.

## Planted errors

36, one after the other. Of those in `f4-game`, 4 of 22 were missed at first: doors at any distance, a clock of play that stands still, running that is not faster, and T that does nothing. The tests ask for these now and find each.

| Where | Found | Missed |
|---|---|---|
| `f4-game`: stages, pause, time, doors, viewpoint, keys | 22 | |
| `shelf.rs`, `script.rs`, `camera.rs`, `costs.rs` | 9 | |
| Cells of the viewer, with the real game | 3: cells that are gone are kept, cells that are too far away stay in the picture, the first picture does not wait | 2 |

Missed are:

- **What an earlier visit to a cell brings is taken for the newest one.** One would have to leave a cell and come back within half a second. Nothing shows it, as both have nearly the same in them.
- **No cell comes after the 60th visit.** The walk of the test only has about 45, so the error never happened in it. A lost cell would let the test wait for ever.

What the same code does wrong at a start and after a walk is not found by comparing both. That is what the pictures before and after are for.

## Not tested, not known

- **No real window was opened.** All ran without one, through the same `Game::frame` and the same viewer.
- Only the Commonwealth and a few rooms were walked through, and no world of an add-on.
- No mod was loaded.
- If a thread that makes cells ready crashes while one has just come through a door, the program waits for ever.
- What is switched on, moved or taken away while its cell is there is not drawn anew. Nothing does that yet.

## Decisions

1. **A cell appears as a whole.** It is made ready in the background as one `Scenery`, so that the frame only takes it over. Single things would come earlier, but the frame would have to collect them.
2. **Behind a door, the frame waits**, for what is near and for the distant land. Else one would see an empty room. The original shows a loading screen.
3. **Shared things are forgotten by visit**, and not by counting who has them. So what the next cell needs as well is not read again, and nobody has to give anything back.
4. **Threads and not `rayon`**, as this is work that goes on over many frames and mostly waits for the disk and the graphics card. Results do not depend on which thread is faster: cells are kept by their place, and lamps are collected in that order.
5. **The mouse is let go of by the first Escape** and the second one ends the program, as there is no menu yet.

## Rows for CHANGES.md

None. What differs from the original is a stand-in, and listed above.

## Ledger

No `mark` was run: nothing here is a port of a function that has a row of its own. The order of the stages is from before.

## Who calls what

What is finished, who calls it in the running game now, and what is missing for the rest. `f4 inspect` and tests do not count.

| What | Who calls it | What is missing |
|---|---|---|
| Files, archives, load order, settings (`f4_platform`) | `f4` | |
| All records (`f4_forms`) | `Game::new` | |
| Input, rumble, controls (`f4_platform::input`, `f4_gameplay::controls`) | `Game`, in `Stage::Controls` | What one aims at, and a menu for Escape |
| Cells, what is always there, resetting (`f4_world::cells`) | `Game`, in `Stage::Begin` | Nobody knows yet where all enemies are dead. `Cells::follow` has no caller, as nothing moves |
| Doors (`f4_world::door`) | `Game` | Opening and closing, locks (`f4_world::lock`), sounds |
| Models, land, water, sky, lamps, shadows, particles, grass, distant land (`f4_scene`, `f4_render`) | The viewer | |
| Heads (`f4_scene::head`) | The viewer, for everybody in a cell | Bodies. People whom a mod changes: `finished_head` still takes the plugin that made them for the last that changed them |
| Animations (`f4_animation`) | The viewer, for one guest | Everybody else. Feet, reaching and looking need the ground and targets |
| `f4_world::enabling`, `links`, `placing` | `Cells` | What is switched on or off while its cell is there is not drawn anew. Nothing switches yet |
| Collision of meshes, ground and layers (`f4_scene::collision`), questions about bodies (`f4_physics::world`) | `Solids`, in `Stage::Begin`, and the walk | Bodies that move: `Stage::Physics` steps if there is an engine, and there is none. Doors stay closed |
| Scripts (`f4_script::machine`) | Nobody | `Surroundings` for the game, `Request`s in the frame, the functions of the game (`notes/2-script-events.md`, number 2), `Machine::expect_native` for each (`notes/2-script-linking.md`) |
| Menus (`f4_ui`) | `Game` has an empty `Menus` | A Flash player for movies, and `notes/2-ui-stack.md` with group 6 |
| Sound (`f4_audio`) | Nobody | Who plays what: steps, doors, music. The mixer runs on its own thread, so a channel with changes fits (`notes/2-mixer.md`) |
| Statistics (`f4_gameplay::statistics`) | Nobody | A field in `Engine`, `impl Counting for Engine`, and those who send events |
| Places and areas (`f4_world::places`) | Nobody | `Atlas` right after the forms, `Places` in `Engine`, and `Cells` that use both (`notes/2-places.md`) |
| Crime and factions (`f4_gameplay::crime`, `factions`) | Nobody | `Law` in `Engine`, and somebody who answers its trait `People`: detection, fights, lists of who is near (`notes/2-ai-crime.md`) |
| Detection, fights, packages, values, perks, faces, looking, conditions (`f4_ai`) | Nobody | Actors. There are only references for people now, without values, without a package and without a place in `Stage::Actors` or `Stage::Minds` |
| Paths (`f4_navigation`) | Nobody | Actors that walk, and the meshes of cells that are there |
| Inventory, magic, progress, settlements, impacts, scenes, dialogue (`f4_gameplay`) | Nobody | Actors, and things that one can pick up, hit or talk to |
| Who appears (`f4_forms::draw`, `templates`) | Nobody | People from lists have no head and no body, as nobody draws them from their lists |
| Limbs that come off (`f4_scene::limbs`), effects for a time (`f4_scene::temporary`) | Nobody | Hits |
| Saves (`f4_save`) | Nobody | Somebody who loads one and gives its parts to `Cells`, `Places` and the others |
| What walls hide (`f4_render::visibility`) | Nobody | `2-view-visibility`, which I join next |

**What most of it waits for is an actor**: a person in the world with values, things, a package, a skeleton and a body that walks. It needs solid ground first. That is the slice that I would do next after it.

