# 2-wire: the pieces become one game that runs (X1)

Built on group 5 (`claude/2-train5`), with group 4 in it. Groups 6 to 14 came with `main` later. No new package from outside. Between our own crates: `f4` uses `f4-game` and `f4-world`, and `f4-game` uses `f4-animation`, `f4-core`, `f4-formats`, `f4-forms`, `f4-navigation`, `f4-physics`, `f4-platform`, `f4-save`, `f4-scene` and `f4-world`.

## Result

- **There is one frame.** `f4 walk` runs `f4_game::Game::frame`, which goes through the stages in their order. The clock, the time of day, `Pace`, the controls, the settings, the viewpoint and the world belong to the game. The window only has the devices and the graphics card, and gets a `Picture` of the game in `Stage::Picture` through the trait `Screen`.
- **The world follows the player.** `Cells::update` runs in `Stage::Begin`, and the viewer follows the `Change`s. Models, lamps, land, water, people, grass and the distant land come and go with the cells. One can go anywhere in the Commonwealth, and E goes through the door before one.
- **The same without a window**: `f4 walk ... by <list of keys> <folder>` holds keys, turns, writes pictures, and says how long the frames took.
- **The ground carries the player**, walls stop them, and they climb stairs. G lets them fly as before. This has come with `2-ground`.
- **Walls hide what is behind them** in rooms, with `2-view-visibility`.
- **The weather is that of the game**: clouds, wind, rain and wet ground go on with the time and change with the region, with `2-weather`.
- **Something can be hit**, which leaves a mark on it, with `2-decals-draw`. Nobody shoots yet, so the option `--hits` does it.
- **A game can go on from a save**: `f4 walk --save <file>`. Place, time, weather, things, cells, global variables and statistics are as in the save.
- **What is open stands open**, such as a door that somebody has left open in the save. One sees it, can go through it, and sees the next room behind it. A closed door hides that room.
- **The camera is that of the game.** The eye follows the player softly, also up stairs, V changes the view, the wheel zooms, and walls stop the camera.
- **The player has a body**, which one sees from behind: it stands, walks, jogs and runs with the animations of its race, in the clothes and with the head that the plugins give it.
- **What the editor joined is drawn as one**, with `2-combined`. Pictures outside take half of the time.
- **Lamps flicker as in the game**, with `2-lamps-draw`, and the player has a sharper shadow of the sun than others.
- **Limbs can come off**, with `2-cut-limbs`. Only the guest of `f4 view ... without` loses one yet.
- **What the running game has made is there too**, such as the houses that somebody has built in a settlement.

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

**Who works beside the picture** (`crates/f4-game/src/crew.rs`). A `Crew` has the threads that make cells ready, read what is far away, or read bodies. If one of them fails with a panic, whoever asks for results fails with the same one, so the program ends. Before, it waited for ever behind a door, or went on without the cell or the ground.

**Meshes that the editor joined** (`crates/f4/src/view/joined.rs`, from `2-combined`) stand in for the things in them, if each stands where its record says, is there, and is closed. A thing that is open, or that a save has moved or switched off, has its whole joined mesh left out, and all in it are drawn one by one. Nobody reads the models of the others: of the 1,353,557 things in joined meshes, with 16,839 models, none is a lamp and none has water. At Mass Fusion that saves 4 of 12 seconds until the first picture. What looks the same is joined once more for the whole cell. In rooms, walls hide less of it then, and it still is faster: 1.5 s in place of 2.0 s for 159 pictures of 53 rooms. Joined only once, one of these pictures also differed from the one without the map.

**What is solid** (`crates/f4-game/src/solids.rs`, with `2-ground`). `Solids` follows the `Change`s as the viewer does, and has the `f4_physics::World`. Another thread reads the land and the meshes of a cell, and turns them into bodies. The frame then puts those of one cell into the world. It waits only for cells beside the player, whose ground would not be there otherwise. Cells come two squares ahead, so that is for a slow disk or processor: GitHub's computer was slow enough for the player of a test to fall through the ground. Bodies leave it as soon as one cannot touch their cell any more, so those of a world are not in a room, which has the same coordinates. `footing.rs` walks: it is the walk of `2-ground`, moved from the window into the game.

For that, `CellRecords::land` reads the land of a cell from the plugins, also if the last one that has it is no master. `Reference::place` says where something is, for drawing and for bodies.

**What the weather does** (`crates/f4-game/src/day.rs`). `Engine` has the calendar and the weather. `Day` goes on with them in `Stage::Surroundings`, and has what comes of them: wind, rain, wet ground, lightning, and how far the clouds are. The viewer only asks it. A game begins with the likeliest weather of its climate, so that a picture of a place is the same each time.

**What walls hide** (`crates/f4/src/view/hidden.rs`). The map of a room is made when one comes into it. A room with a broken map, or without one, is drawn as before, as a whole.

**Hits** (`crates/f4-game/src/hits.rs`). `Game::hit` sends a ray through the bodies of `Solids`, and keeps the mark. The marks of a cell go with it. The branch had its own rays through triangles that one sees, which are not needed any more.

**Saves** (`crates/f4-game/src/saved.rs`). `SavedGame::read` turns the file into parts with the numbers of today's load order, and `Game::go_on_from` puts them into a game that has not begun, in the order of `notes/2-save-load.md`. What belongs to cells that are not loaded waits in `Waiting`, and changes them as soon as they come, before anybody looks at them. Nothing is written into a save yet.

**What stands in a cell** (`crates/f4-game/src/things.rs`). `things_in` gives everything in a cell to those who draw it and to those who make it solid, also what has no record in a plugin. `opening::is_open` knows from a reference whether it is open, by the same rule as `InitNonNPCAnimation`, and `standing` puts the mesh where its animation `Open` ends. Nothing opens before one's eyes yet.

`standing` also takes away the place that the root of a mesh has. The original replaces it by the place of the thing (`TESObjectREFR::Load3D`), and we had both. One mesh of 27 has such a place, mostly half a turn: walls of vaults and buildings, roads and signs. So these stood the wrong way around, for the eyes and for the body. What people wear keeps it, as it hangs on their bones.

**Heads and mods.** `Game::plugins_of` in `crates/f4/src/view/load.rs` says which plugin was the last to change somebody. So a person whom a mod changes gets a newly made head, as `notes/2-heads.md` says, and creations count as the game's own.

**The camera** (`crates/f4-game/src/camera.rs`). `Camera` has the `f4_gameplay::camera::Camera`, and says to it in each frame what the player does. It moves at the start of `Stage::Surroundings`, when everybody is where they are. `Solid` asks the `World` of `Solids` for walls. Whoever puts the player somewhere calls `Game::put`, else the eye comes after them softly. A picture keeps its height and not its width, as in the original: a wider one shows more at the sides.

**The body** (`crates/f4-game/src/body.rs`). `Body::of_player` takes the behavior graph of the race, and adds the one for walking, which `library::Races` finds by the labels of the person and of the race. `Stage::Actors` tells it how fast the player goes: `legs.rs` asks `speeds::Contour` what that means for the graph, so that feet do not slide. `Graph::play` gives the pose. The hands move the player, and not the animation. The viewer puts clothes and head on a copy of the bones (`view/player.rs`, `view/figure.rs`), which takes the same pose.

**From behind**, the hands mean the directions of the picture (`steering.rs`, by `PlayerControls::CalculateScreenSpaceMovement`): who wants to go back turns to the camera and walks there. Who flies still goes where they look.

**What is inside of a neck** is a part of each head. It was drawn for everybody, and is not any more.

## Stand-ins

Each is small, says in its first lines that it is one, and can go without a change elsewhere.

| What | Instead of |
|---|---|
| `f4_game::doors` | What the player aims at, found by a ray. No lock stops anybody, and nothing asks whose door it is |
| `f4_game::footing` | How somebody walks, jumps and slides (slices 17 and 18 of `notes/2-map-havok.md`) |
| `f4_game::camera::arms` | The player's own arms with their camera bone. Nobody sees arms yet |
| `Wishes::top_speed` | The speeds of the player's race, with `f4_navigation::walk::player::PlayerSteering`, which also gets faster and slower bit by bit. Shift is eight times as fast, to get around |
| E in the table of `f4_platform::input::tables` for those without `Fallout4.exe` | The game's own table, which has it |

## Proof

**Without the game** (`crates/f4-game/src/game/tests.rs`): a world and a room are written into a plugin, and a player with made-up keys plays in it. This looks at the order of the stages, also while paused; that time, steps of physics and the player stand still then and keys do not; how fast time and the player go; that cells come in the frame after one moved; that each `Change` reaches the picture once; that a door leads into the room and out again, and that none is taken that is switched off, farther away, behind the player or in another world; and that who walks far has the same around them as who begins there.

**With the game** (`crates/f4/src/view/tests.rs`, ignored, as it needs a graphics card too):

- `who_walks_over_borders_has_the_same_around_them_as_who_begins_there`: from Sanctuary over several borders. The same 25 cells have the same things, and as many solid parts, clear parts, effects, pieces of land, water, shadows, particle systems, lamps and pictures before lamps as if one began there. At least ten cells of the beginning are gone.
- `nothing_of_a_room_is_left_behind_its_door`: out of the museum in Concord, where the room is gone and 25 cells are there, and back in through the same door, where all is as it was.
- Both make sure that the viewer keeps no cell that the game has let go of.

What came later has its tests too:

| What | Without the game | With it |
|---|---|---|
| Ground | `footing.rs`: walls, steps, falling, passing what only notices, being stuck | `nobody_falls_through_real_places`: walks in all directions from a street and from a room |
| Walls | Lamps reach as far as they shine, and what has no known box is drawn | `walls_hide_only_what_nobody_sees`: three rooms with and without it, and no picture differs. With `F4_ALL_ROOMS=6`, one of 159 does, as before |
| Weather | It follows the player, waits in rooms, and changes at the border of a region | The branch's own, and the pictures of saves |
| Hits | Marks last as long as their cell, and nothing behind the player is hit | Looked at in pictures |
| Saves | `a_game_goes_on_from_a_save`: time, weather, place, and things near and far that are moved, switched off or made | Four saves of the owner |
| Camera | `game/tests/camera.rs`: it comes after the player softly and is at once where they are put, V changes the view, the wheel zooms, the ground stops it, a menu stops it too, and who flies goes where they look | `walls_of_a_room_keep_the_camera_in_it`: 2,880 pictures in a vault, none from behind a wall |
| Body | `steering.rs`, and `game/tests/body.rs`: labels decide how somebody walks | `feet_that_stand_on_the_ground_stay_there`, and `one_sees_the_player_from_behind` with exactly the 23 shapes that the files have for suit, hands, Pip-Boy and head |
| What stands open | A made-up door with an animation and with a root that is turned, and the record and the changes of a thing | The door in one of the saves |

**Pictures** before and after: the same rooms (the museum in Concord, Vault 111) have the same pixels. Outside, only the grass and the distant trees of group 5 are new. Counts of things, lamps and particle systems are the same.

**Against pictures of the game.** A save has a picture of the moment in which it was made. Four saves of the owner were drawn from where the player stood, and compared by eye with theirs: two without mods, two with. Place, direction, hour, weather, sky, land, buildings and things are the same. This showed the walls that stood the wrong way around, and a door that was open in the save and closed here. What is still different:

- One of the two rooms, a house before the war, is brighter here: 169 of 255 on average, and 116 in the game. The other one, a vault, has the same mean color to 1 of 255, so the light of rooms is right. Saves have a part for effects on the whole picture that go on (`Part::ScreenEffects`), which nobody reads yet. That this is the reason is a guess.
- With many mods, things are missing that come from plugins which were not loaded for the test.
- The player's own body and weapon are not there, and people have heads only.

## Repairs of the joined groups

Group 4 compiled as it was joined. Group 5 did not. Each repair has a commit of its own:

| What was wrong | Commit |
|---|---|
| `2-start` moved the files of the game into `Game::installed`, and heads, guests and far land still asked `Game` | Look for files where the start keeps them |
| `2-ai-values` took reading and writing out of `TimeStamp`, and detection still used it | Save the times of detection as the clock gives them now |
| `Event` has a field `also` since `2-script-events`, and statistics did not fill it | Tell only the script that waits for a statistic |
| A draw has to know what scripts added to lists since `2-who-appears`, and three tests came from before that | Draw from lists without what scripts added in the tests of other slices |
| Calling a function of the game needs `Surroundings` since `2-script-linking`, and the test of statistics had none | Say what there is around scripts in the test of statistics |
| `main` and the branches for ground, weather and grass had three functions twice: what ground is made of, which world another one takes something from, and which region is somewhere. One of each is left | Have one function for what ground is made of, and one for parents of worlds |
| The tests of marks load the game, which limits the memory of their program to 6 GB, and the drawing tests beside them need as much. Together they ended with "memory allocation failed", and each alone did not | Test what the game says about marks in a program of its own |
| The same with `2-cut-limbs`: two of its tests in `drawing` load the game, so that no test there ended | Test what the game says about cut limbs in a program of its own |
| The same with `2-flash-draw` of group 14, so that no drawing test ended on `main` either. Its two tests that ask the game are in `menu_pictures` now | Test what the game says about pictures of menus in a program of its own |
| `2-contacts` and I had both written `World::is_back`. Theirs is compared with the game, so it is the one that is left | Merge main, which has group 12 now |
| `World::add` gives bodies a group since `2-ground`, as `bhkWorld` does, and the test of the engine from `2-bodies` gave the original bodies that had not been through `bhkWorld`. Only the test was wrong | Give the original's bodies their group too where its engine is compared |

**A worktree inside of the checkout cannot be built as it is.** Cargo joins the lists of `.cargo/config.toml` of both folders, so the linker gets `libudev` twice and refuses. `private/work/wire/c.sh` starts Cargo from a folder outside of both, with `--config`.

## Measured

A flight from Sanctuary over five borders, at first as fast as one walks and then as one runs, in 15 seconds: release, 1280 by 720, on the owner's PC with an RTX 3080. Two flights each, as the longest frame differs each time. "First" is the first delivery, with group 5. "Now" has ground, weather, walls, marks and groups 6 to 10 in it.

| | Half below | 99 of 100 below | Longest |
|---|---:|---:|---:|
| First, until the processor is done | 16.1 and 16.2 ms | 24.9 and 26.3 ms | 38 and 59 ms |
| First, until the graphics card is done too | 22.8 and 22.6 ms | 35.0 and 33.9 ms | 58 and 72 ms |
| Now, until the processor is done | 17.1 and 17.6 ms | 29.7 and 27.6 ms | 38 and 33 ms |
| Now, until the graphics card is done too | 20.4 and 20.8 ms | 34.9 and 31.8 ms | 43 and 37 ms |

- Before the two changes above, the longest frame took 97 ms until the processor was done.
- **The camera and the body of the player** make no difference to that flight: three flights each with this and with `main` of group 11, in turns, are 21.5 and 22.0 ms on average. Seen from behind, a picture takes 1.5 ms longer than without the player. The body itself is ready in 22 ms, and then takes 20 µs in each frame. Clothes and head are made for the first picture, so that the first V is not noticed (36 ms, and 167 ms before).
- **Joined meshes** save about half of each picture. This is the same look around, flying, with both programs in turns. Half of the pictures take less than:

  | Place | Before | Now |
  |---|---:|---:|
  | Red Rocket, until the processor is done | 28.1 and 28.2 ms | 13.2 and 13.8 ms |
  | Red Rocket, until the graphics card is done too | 37.2 and 37.0 ms | 17.6 and 18.0 ms |
  | The museum in Concord | 10.7 and 10.6 ms | 3.6 and 3.7 ms |
  | Vault 111 | 4.2 and 3.7 ms | 3.6 and 3.9 ms |
  | The Dugout Inn | 5.5 and 5.7 ms | 1.8 and 2.0 ms |

- **Downtown is still too slow**: at Mass Fusion, half of the pictures take 117 to 130 ms, 94 of them the processor's. Without joined meshes, the same look around took so long that it ended at my limit of two minutes. `2-constants` repairs what `wgpu` does with buffers, which `notes/2-combined.md` blames for more than half of that.

- **Walking on the ground** takes half of the frames less than 17.4 µs in Sanctuary, 99 of 100 less than 43 µs, and the longest 2.4 ms. In the vault it is 32, 79 and 102 µs.
- **Leaving out what walls hide** takes a picture of a room from 23 to 17 ms on average, over 159 pictures of 320 by 180 in 53 rooms. Two of three lamps are left out. One of the pictures differs, in `TheCastleAttackersHoldingCell`, which `notes/2-view-visibility.md` knows.
- **A save** is loaded and drawn in 3.3 to 3.9 s, with 1.8 to 2.2 GB of memory.
- **The longest frames come while cells arrive**, mostly in `LightPass::draw` and while water is prepared. Threads fill the graphics card then. That both wait for the same lock in `wgpu` is a guess, which fits but was not proven.
- Making a cell ready takes 0.4 s in the background, of which 0.24 s go to waiting for others and making shaders ready.
- In each frame, most of the processor's time goes to particles, water, and lights with shadows, which are all prepared anew. 6 ms go to what `wgpu` does when the commands are finished.
- The program uses 2.4 GB of memory during the flight.

## Planted errors

120, one after the other. 14 were missed at first, and the tests ask for them now and find each: doors at any distance, a clock of play that stands still, running that is not faster, T that does nothing, things that are there although the save has switched them off, a mesh that keeps the turn of its root, things without a known box that are left out, the wheel, a camera that does not know who flies, and a player without head, without suit, with an open neck or in front of their own eyes, and a player who walks in place of running after they stood. One for the ground changed nothing, as the code that it broke was not needed. That code is gone.

| Where | Found | Missed |
|---|---|---|
| `f4-game`: stages, pause, time, doors, viewpoint, keys | 22 | |
| `shelf.rs`, `script.rs`, `camera.rs`, `costs.rs` | 9 | |
| Weather, hits, saves, what stands open, what walls hide | 30 | |
| Ground | 18 | |
| Camera, steering, and which side of a triangle was met | 18 | |
| Body and its drawing | 12 | |
| Who works beside the picture, and open things in joined meshes | 5 | |
| Cells of the viewer, with the real game | 3: cells that are gone are kept, cells that are too far away stay in the picture, the first picture does not wait | 2 |

Missed are:

- **What an earlier visit to a cell brings is taken for the newest one.** One would have to leave a cell and come back within half a second. Nothing shows it, as both have nearly the same in them.
- **No cell comes after the 60th visit.** The walk of the test only has about 45, so the error never happened in it. A lost cell would let the test wait for ever.

What the same code does wrong at a start and after a walk is not found by comparing both. That is what the pictures before and after are for.

## Not tested, not known

- **No real window was opened.** All ran without one, through the same `Game::frame` and the same viewer.
- **Feet slide a little**: by 7 of 100 while walking and by 13 to 20 of 100 while running, measured at the ankle, which also moves while a foot rolls. 400, the speed of now, is faster than the fastest animation for empty hands (373).
- The player looks as the plugins have them, and not as somebody has made them in a save. The tints of their face are not painted, like those of others.
- In the air, the legs stand still, as the graph is not told about falling yet. The player turns without moving their feet.
- In the first person, one sees no arms and no own shadow.
- Only the Commonwealth and a few rooms were walked through, and no world of an add-on.
- No mod was loaded.
- What is switched on, moved, opened or taken away while its cell is there is not drawn anew. Nothing does that yet. Who adds it has to make the whole cell ready again, or to keep in mind that the thing can be in a joined mesh.
- No test sees that the viewer gives the sharper shadow to the player, and that they are not in the usual images too. Pictures show it: the chin throws a shadow on the chest.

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
| Worlds and what they take from their parents (`f4_world::world::Worldspace`) | `Day`, `Solids` and the viewer. My own function for that is gone, and so is `water::usual` | The map, flying, trespassing, and what the player has seen (`f4_world::seen`) |
| Doors (`f4_world::door`) | `Game` | Opening and closing while one looks, locks (`f4_world::lock`), sounds |
| Models, land, water, sky, lamps, shadows, particles, grass, distant land (`f4_scene`, `f4_render`) | The viewer | |
| Lamps that flicker, and which of them one gets (`f4_scene::light::flicker`, `f4_render::light::reach`) | The viewer, in each picture | |
| Which room a lamp lights (`f4_scene::light::rooms`) | Nobody | `RoomLamps` in the viewer, with the rooms of `f4_render::visibility` (`notes/2-lamps-draw.md`) |
| Sharper shadows of the sun (`f4_render::light::focus`) | The viewer, for the player | Those who talk, once the camera shows a talk |
| Meshes that the editor joined (`f4_scene::combined`, `f4_render::batch`) | The viewer, in each cell that has them | Their bodies (`_Physics.NIF`). Things keep their own |
| What walls hide (`f4_render::visibility`) | The viewer, in rooms | |
| Weather, calendar, wind, rain (`f4_world::weather`, `calendar`) | `Day`, in `Stage::Surroundings`, and the viewer | Thunder and the sound of rain. Snow on the ground |
| Marks of hits (`f4_scene::decals::marks`, `f4_render::mark_pass`) | `Game::hit`, which only the option `--hits` calls | Whoever shoots. Marks on people (`mark_pass::skin`) and glow need bodies |
| Heads (`f4_scene::head`) | The viewer, for everybody in a cell | Bodies |
| Animations and behavior graphs (`f4_animation`) | `Body`, in `Stage::Actors`, for the player, and the viewer for one guest | Everybody else. Feet, reaching and looking need the ground and targets. Turning in place, falling, sneaking and weapons for the player |
| `f4_world::enabling`, `links`, `placing` | `Cells` | What is switched on or off while its cell is there is not drawn anew. Nothing switches yet |
| Collision of meshes, ground and layers (`f4_scene::collision`), questions about bodies (`f4_physics::world`) | `Solids`, in `Stage::Begin`, and the walk | Bodies that move. Doors do not move |
| Scripts (`f4_script::machine`, `f4_gameplay::scripts::frame`, `f4_script::timers`, `registrations`) | Nobody | `frame::Host` and `Surroundings` for the game, `Request`s in the frame, the functions of the game (`notes/2-script-events.md`, number 2), `Machine::expect_native` for each (`notes/2-script-linking.md`) |
| Menus (`f4_ui::stack`, `movie`, `objects`, `translate`, `names`), the Pip-Boy, locks and terminals (`f4_ui::pipboy`, `menus`, `f4_gameplay::hacking`) | `Game` has an empty `Menus` | A Flash player for movies. Then `Surroundings` for the engine, in a type of `f4-game`, as both belong to other crates |
| Sound (`f4_audio`) | Nobody | Who plays what: steps, doors, music. The mixer runs on its own thread, so a channel with changes fits (`notes/2-mixer.md`) |
| Statistics (`f4_gameplay::statistics`) | `Engine` has them, from a save too | `impl Counting for Engine`, and those who send events |
| Global variables (`f4_gameplay::saved::Globals`) | `Engine` has them, from a save too. The weather asks for them | Scripts and conditions |
| Using things (`f4_gameplay::activate`, `furnishings`) | Nobody. `f4_game::doors` stands in for doors that lead somewhere | An answer to its trait `Surroundings`: inventory, crime, who sees whom, and animations that open a door. Then drawing and bodies of what moves |
| The camera (`f4_gameplay::camera`) | `Game`, in `Stage::Surroundings`: first person, third person, and the way between them | The other views: who talks, rides, sits, bleeds or aims. `start_vanity`, as nobody counts the time without input. `shake`. `Effect`s for arms, the HUD and the whole picture |
| Meshes that move by themselves (`f4_scene::moving`) | `standing`, for how things stand when they appear | One `Moving` for each thing in the world, and drawing that takes new places, looks and lamps in each picture (`notes/2-node-animations.md`, slice 1) |
| Shapes and their mass (`f4_physics::Polyhedron`, `Mass::of`) | Nobody | Bodies that move, and triggers |
| The engine for physics (`f4_physics::Engine`) | Nobody. `Engine::physics` is empty, and `Stage::Physics` steps it as soon as it is not | Time: it has bodies, changes and weight, but nothing moves in it yet (`notes/2-bodies.md`, slices 10 to 13). Then `Solids` can use it in place of a `World` |
| Cloth and what hangs on it (`f4_scene::cloth`, `f4_physics::cloth`) | Nobody | Clothes on bodies, and flags |
| Quests (`f4_gameplay::quests`) | Nobody | Scripts for their stages, and things and people that their aliases can find |
| Things that fly (`f4_gameplay::projectile`) | Nobody | A weapon in the hands of somebody. What it hits can go to `Game::hit` |
| Radio (`f4_gameplay::radio`) | Nobody | Its trait `Sounds`, for which nobody has the mixer in the game yet, and the player's Pip-Boy |
| Conditions about the world and people (`f4_gameplay::conditions`) | Nobody | Somebody who implements their traits for the game: `Objects`, `Quests`, `Scripts` and `Game` answer most. Then values, things and quests of actors |
| Functions of scripts about things (`f4_gameplay::scripts::reference`) | Nobody | `Things` and five more traits for `Engine`, and a field for `Marks` (`notes/2-script-things.md`) |
| The console (`f4_script::console`, `f4_gameplay::commands`) | `Game::type_line`, for lines in the list of keys | Its menu. `Parts` for people, factions, bounties and quests, as nobody keeps those in the game: then about 20 more commands work at once (`notes/2-commands-people.md`). `Engine::display` and `Engine::tools` are set by commands, and neither the viewer nor the camera asks for them yet. `ShakeCamera` needs the mesh whose animation is the shaking (`sCameraShakeFilename`), for `Frame::shaking` of the camera |
| Workbenches (`f4_gameplay::crafting`) | Nobody | The inventory of the player, and a menu |
| Which animation is for whom (`f4_animation::library`, `speeds`) | `Body` | Actors with labels from their weapons. What label women have is not known, so they walk like men |
| Places and areas (`f4_world::places`) | Nobody | `Atlas` right after the forms, `Places` in `Engine`, and `Cells` that use both (`notes/2-places.md`) |
| Crime and factions (`f4_gameplay::crime`, `factions`) | Nobody | `Law` in `Engine`, and somebody who answers its trait `People`: detection, fights, lists of who is near (`notes/2-ai-crime.md`) |
| Detection, fights from frame to frame, packages and their inputs, values, perks, faces, looking, heads that follow somebody, conditions (`f4_ai`) | Nobody | Actors. There are only references for people now, without values, without a package and without a place in `Stage::Actors` or `Stage::Minds` |
| Paths, also around what is in the way and through doors, and how one walks along them (`f4_navigation`, `f4_navigation::walk`) | Nobody | Actors that walk, and the meshes of cells that are there |
| Inventory, magic, progress, settlements, impacts, scenes, dialogue (`f4_gameplay`) | Nobody | Actors, and things that one can pick up, hit or talk to |
| Who appears (`f4_forms::draw`, `templates`) | Nobody | People from lists have no head and no body, as nobody draws them from their lists |
| Limbs that come off (`f4_scene::limbs`) | The viewer, for the guest | Hits, and bodies for people |
| Effects for a time (`f4_scene::temporary`) | Nobody | Hits |
| Saves (`f4_save`, `f4_world::saved`) | `SavedGame`, with `--save` | Inventories, people, quests, places and scripts are left out, as nobody has them. Nothing is saved: `SavedForms::left_out` says that people would be missing |
| Files of saves, when one may save, and the order of loading (`f4_save::files`, `f4_game::load`) | Nobody. `Game::go_on_from` only begins a game, and has its own short order | A menu or a key that asks. Then `LoadStep::ORDER` in a game that runs already |

| Things with bodies that can be moved, and who touches whom (`f4_scene::collision::blueprint`, `f4_physics::Engine`, `engine::contact`) | Nobody | Slice 10 of `notes/2-bodies.md`, as nothing is pushed yet. Triggers could tell already what comes and goes, if `Solids` had an `Engine` |
| Which clip comes after an event, and animations for two (`f4_animation::library::events`, `partners`) | Nobody | Attacks and furniture |
| Magic that works on somebody (`f4_gameplay::magic::active`) | Nobody | Values of the player. They need no actor with a package, so this can come before one |
| The HUD (`f4_ui::hud`) | Nobody | A Flash player, like all menus, and its trait `Host` |
| Pages of the Pip-Boy: status, things, maps (`f4_ui::pipboy::person`, `items`, `map`) | Nobody | The same, and inventory and values of the player |
| Life and death, where fighters aim, who fights together (`f4_ai::life`, `combat::aim`, `combat::group`) | Nobody | Actors |
| Walking speeds, and getting faster and slower (`f4_navigation::walk::player`) | Nobody | The speeds of the race in place of 400, and a key for walking |
| Smooth edges, depth of field, blur, what hot air bends (`f4_render::finish_pass::smooth`, `focus`, `bend`) | Nobody | Work in `canvas.rs` alone: `notes/2-smooth-edges.md` has the steps, about 20 lines. Who moves has to say where they were in the last picture, or they leave a trail |
| Depths without stripes on signs (`f4_render::depths`) | The viewer, in all it draws | |
| Clouds that stand in the world, and colors from the sky (`f4_scene::sky::models`, `emittance`) | Nobody. The viewer leaves these clouds out | A `Scenery` for the whole world, and `RegionWeathers` in `Day` (`notes/2-sky-models.md`) |
| Lightning, ropes, wind in leaves, things that fade far away (`f4_scene::lightning`, `ropes`, `f4_render::sway`) | Nobody | Work in the viewer. Ropes need the least, as nothing else has to be there for them (`notes/2-lightning.md`) |
| Debris off walls (`f4_gameplay::debris`, `f4_physics::debris`) | Nobody | Its trait `Surroundings`, which `Solids` can answer, and drawing of its pieces. `Game::hit` can call it |
| Movies of menus (`f4_flash`) | Nobody | Drawing (slice 4 of `notes/2-flash-crate.md`), somebody who answers its requests from the archives, and calls from a movie to the game |
| Meters, radiation, ammunition and effects of the HUD (`f4_ui::hud::meters`, `radiation`, `ammo`, `effects`) | Nobody | The same as for the HUD, and values of the player |
| Quests, settlements, radio and statistics in the Pip-Boy (`f4_ui::pipboy::quests`, `workshops`, `radio`) | Nobody | The same as for its other pages, and `Quests` in `Engine` |
| People who talk, and scenes (`f4_gameplay::talking`, `scenes`) | Nobody | A `Speaker` for each actor, one `Company`, and sound |
| Bones that look, aim, twist and carry (`f4_animation::graph::aim`) | `Body`, as far as its graph has them, with nothing around | `Graph::set_around`: where somebody is and what they look at |
| Following a path (`f4_navigation::follow`) | Nobody | Actors that walk. It needs only a path and a pace, and no package |
| Choosing a weapon, what fighters keep away from (`f4_ai::combat::weapons`, `threat`, `questions`) | Nobody | Actors, and things that they have |
| Lists for who makes mods (`f4_core::debug`, `f4_physics::debug`, `f4_render::visibility::debug`, `f4_ai::packages::describe`) | Nobody | Lines over the picture, and the log |
| What plugins ask (`extra` in several crates) | Nobody, as it should be | A way to load such plugins |

**What most of it waits for is an actor**: a person in the world with values, things, a package, a skeleton and a body that walks. Ground, body and graph are there now, and work for the player. The next slice gives the same `Body` to everybody in a cell, first standing, then walking on navigation meshes.

**The second is something that moves.** Cells are drawn and made solid as a whole, and nothing in them changes while they are there. Doors that open, things that fall over and lamps that are switched need one way to change a single thing, in drawing and in physics.

