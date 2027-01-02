# 2-view-visibility: do not draw what nobody can see (R3b)

No new dependency. Besides the brief's game files, `dlc` was used for the rooms of the add-ons.

## Result

- **`f4 view` and `f4 walk` leave out what walls hide in rooms**: parts of things, water, particles, and lamps whose light falls on nothing that one sees. What throws shadows stays, as it can do that from behind a wall. `f4 view` says how much it left out.
- **`f4_scene::visibility`** finds the map of a room (`file`), decides whether it still fits (`RoomMap::new`) and asks it (`RoomMap::seen_from`).
- **`crates/f4/src/view/hidden.rs`** asks for the box of each thing, and counts.
- `uvd` and `hkx` are in `READ` in `crates/f4-oracle/tests/kinds.rs`.
- **Cells outside are left to a next slice.** To join their maps, about 10,000 lines of C++ in 121 functions have to be read, which is far more than half of the work. Without a map, everything is drawn as before.

## What the numbers in a map mean

Read in the C++ and checked with all 249 rooms of `Fallout4.esm` that have a map (`numbers_in_maps_are_of_things_in_the_room`, which looks at all with `F4_ALL_ROOMS`):

| Kind | Found |
|---|---|
| Things, 27,166 | Each is a thing of the room, is in the cell's list `XPRI`, and is in no combined mesh. 222 are farther from their box than it is large, as their model is not around its middle or for reasons that were not looked at |
| Pieces of combined meshes, 191,505 | Not one per mesh: there are about nine for each. They are not the things that were put into the meshes either, of which there are 349,057. The game counts what it attaches for all meshes of a cell together, in the order of the cell's list `XCRI`, if it fades with the distance. Which things a piece is made of was not found out |
| Doors, 1,053 | Each is a door in the room. 364 of them are open at first. None is in `XPRI` |

The game keeps the numbers of doors that are closed, by the lower 24 bits. `HandleOpenFinish`, `HandleCloseFinish` and loading a game change that list. A door that it was never told about counts as open.

## When a map is out of date

**The game does not know.** That was checked in the C++ and in the machine code:

- It looks for `Vis\<first plugin that has the cell>\<lower 24 bits of its number, or of the one in RVIS>.uvd`.
- It does without if the record of the cell has the flag `0x80`.
- It reads the date `VISI`, but no function compares it. Only the date of the combined meshes, `PCMB`, is compared, with that of each record of a thing that is loaded into the cell. If that is newer, and the thing is in a combined mesh, the combined meshes are not used. The map still is.

So a mod that takes a wall away makes things vanish behind where it was. Our rule is stricter. A map is used only if

1. the last record of the room has a date, and the flag is not set, and
2. no plugin after the one that made the map has a record of something that the map is about: a thing in `XPRI`, one in a combined mesh, or a door. The first plugin that has the date made the map, as later ones copy it.

Things that are new do not matter: they can only hide more. Not noticed is a plugin that gives a thing another model. No room of the official add-ons fails this rule, as they made new maps for the rooms that they change.

## Decisions

1. **Boxes are asked for, not numbers.** With numbers, 0.5 to 0.8 % more parts are hidden. The price would be the distances in a map from which on the game does not show small things, which it fades out before. We do not fade them yet, so they would vanish suddenly. The references are drawn here and not the combined meshes, so 7 in 8 numbers would have nothing to belong to.
2. **The leeway is 128 units**, where the game has 0, or 18 for a power armor. The empty space of a map ends up to 64 units before a wall, and narrow gaps are closed. With 0, about 1 picture in 10 had holes, some with nothing but the nearest thing left. The game has the same holes, but its camera does not get as close to walls. That costs time: from 20 places in rooms with holes, pictures took 0.50 of the time that they take with nothing left out, where it was 0.45 with the camera as it is and boxes that are larger by 128 instead.
3. **All doors count as open.** They are drawn as they are in their files, as nothing moves them yet, and some stand open there. `seen_from` takes a function, so that whoever opens doors can say which are. This hides 0.3 % less.
4. **A camera in a wall** sees everything, as decided in `1-umbra`.
5. A map that cannot be read is an error with the name of the file, as for other files of a room.

## Proof

Pictures with and without leaving out have to have the same pixels. Places are where a player can stand, from the navigation meshes: a third in doorways, a third at walls, a third in the open, with eyes 110 above the ground and any direction. Pictures have 320 by 180 pixels.

| | |
|---|---|
| Rooms | 310, all that have a map, with the add-ons |
| Pictures | 925, and 5 more from within a wall |
| The same | 922 |
| Different, 3 | `DLC04BottlingPlant01`: 2 pixels. `DLC04GrandchesterMansion01`: 970 pixels, not looked at closer. `TheCastleAttackersHoldingCell`: all pixels. That one is a room that nobody visits, with the same plan as two others where the place was inside of a tank, or behind a wall that is only drawn from the front |
| Left out in each picture | 196 parts that are in view, and 97 of 141 lamps |
| Time for a picture on llvmpipe, one thread | 0.75 s without, 0.44 s with |

Two more pictures are known to differ, both in `Vault111Cryo` from `613 -442 63`, where one looks past a machine through a gap in the walls. In 21 other places that had holes with other settings, there are none now.

The survey ran before the newest main was merged, which brought effects that change with time. After that, one room of six was looked at again: 53 rooms, 159 pictures, of which only the one in `TheCastleAttackersHoldingCell` differs. A picture took 0.56 s without and 0.26 s with, on four threads.

`walls_hide_only_what_nobody_sees` in `crates/f4/src/view/tests.rs` looks from three places that had holes, in 40 s in debug on four cores. With `F4_ALL_ROOMS`, it does all of the above, and allows one picture in 100 to differ.

**Planted errors:** 15, of which 13 were found: ten by tests without the game, three by pictures. Missed:

- closed doors count as closed: with this leeway, no picture from 24 places showed it, in rooms where it was seen without. That the function for doors is asked is tested without the game.
- the first lamp is always left out: none of the places sees its light. That a cone is taken for smaller than it is was seen in two rooms, and one of them is in the test now.

## Not tested, not known

- **`f4 walk` was not run**, as this machine has no window. It compiles, and uses the same `Canvas::draw`.
- Nothing was timed on a graphics card. On the processor, most of the time goes to lamps with shadows. Two things are new for each picture there: asking the map (0.4 ms, see `1-umbra`) and a box for each part.
- All textures but the first archive were missing, so that much was purple. That changes nothing about what hides what.
- No mod was tried. The rule for maps that are out of date was tested with small plugins that were made by hand.
- To draw many pictures of a large room, llvmpipe needs more memory maps than Linux allows a process (`vm.max_map_count`), and crashes. The survey ran with a higher limit. The test that is in the repository needs none.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A plugin changes something that the map of a room is about | Uses the map anyway: things vanish where a wall was taken away | Does not use the map, and draws all | Who has such a mod: nothing vanishes, and pictures take longer | `maps_do_not_fit_rooms_that_were_changed_later` in `crates/f4-scene/src/visibility.rs` |
| Cameras in corners and close to walls | The map can hide what one should see, as its walls are thicker than the real ones | Looks with a leeway of 128 units | Nobody: more is drawn | `walls_hide_only_what_nobody_sees` in `crates/f4/src/view/tests.rs` |

## Ledger

No `mark` was run. The 145 rows of `Umbra` that are `todo` belong to joining maps and to shadows, and nothing of that was done. The functions that were read for this (`TESObjectCELL::LoadAndAttachVisibilityData`, `TESObjectREFR::RegisterWithPrecomputedVisibility`, `BSPrecomputedVisibility::DoorStateData`) are not among the rows of this task.

## Slices that should follow

1. **Join the maps of cells outside** (`TomeCollection::build`, 121 rows). `RoomMap` can then take the joined map.
2. **Shadows**: which things throw a shadow into what one sees (`queryStaticShadowCasters`, 24 rows). That is where most of the time goes now.
3. **Doors** that open and close: then `Scene::sight` has to say which are open.
4. `f4_formats::plugin::Record` could keep the date of a record. The game compares it for combined meshes, and it would tell which plugin is newer than a map.
