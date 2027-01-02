# 2-cells: which cells are there (W1b)

Dependencies: none that is new to the workspace. `f4-scene` uses `f4-world` now, for `LoadedCells`, so `Cargo.lock` changed.

Files beyond the brief, each with a few lines: `f4_formats::plugin` (`Items::new` and `Items::left`, to find a group again in a file), `f4_world::references` (`References::iter`), `f4_world::placing` (`can_be_locked` is visible in the crate), `f4_scene::distant` (uses the one `LoadedCells`).
In `cell.rs`, what was `Cells` is `CellStates` now, and `cells::Cells` holds it.

## What there is

`f4_world::cells::Cells`, which is the field `cells` of `Engine`. One calls it for each frame (`update`), for doors (`go_through`, `enter_room`, `enter_world`), and for everything that moved (`follow`, `move_to`) or was taken away (`delete`). It gives a list of `Change`s: loaded with what came, attached, detached, unloaded with what went.

| Module | What |
|---|---|
| `cells::nearby` | Which cells are loaded, attached, detached and forgotten, in which order. It only knows places |
| `cells::grid` | `Place` (a room, or a square in a world) and `LoadedCells`, which `f4_scene::distant` uses too |
| `cells::contents` | Where in the plugins the contents of cells are, and how they are read |
| `cells::reading` | Reads them with other threads |
| `cells::kept` | What is remembered about references whose cell is not loaded |
| `cells::reset` | When cells and areas with enemies are reset, and what that restores |

How the original chooses, in short:

- Crossing a border only asks for the next row of cells. The grid (5 by 5) moves when one is half a cell behind the border.
- After that, each frame attaches one cell. When all are attached, each frame detaches one, and then forgets one of those that are kept too long.
- At least 47 squares of land are kept with those of the grid, and 3 rooms. For a larger grid, there is room for (n + 4) * n + 2 squares.
- In a room, the squares around its door are detached but kept. Whoever goes to a place whose square is not loaded loses all that is only kept.
- In a room, and when one arrives somewhere, everything is attached at once.

## Proof

`crates/f4-oracle/tests/cells.rs`, all ignored, as they need the game or its files:

| Test | What it compares |
|---|---|
| `random_ways_have_the_same_cells` (C1) | 20 ways of 3,000 frames through three worlds, one of which never moves its grid, with doors into 8 rooms, out of them, and journeys. The game's own `TES` and `GridCellArray` load, attach, detach and forget the same cells in the same order, after each step |
| `other_settings_have_the_same_cells` (C1) | 60 ways of 1,000 frames with other sizes of the grid (also even and too small ones) and of both buffers, and with all five switches on and off |
| `areas_are_reset_at_the_same_time` (C1) | 2,000 times 12 visits to two areas with enemies, with other settings and factors. The game has the same times and the same answer whether an area is reset |
| `the_same_things_are_reset` (C1) | Which references are ever reset, for 9 bases and 4 kinds of references |
| `nothing_is_lost_on_a_way_through_the_commonwealth` (B) | A way over every square of the Commonwealth that the seven official plugins put something into. Everything comes exactly once, in the cell where a second reader in the test finds it. One in 500 is changed: taken away, switched off or on, or moved, also into cells that are not loaded. At the end each of them, and nothing else, is remembered, once. 150 of them are visited again, and are as they were left |
| `slow_files_change_nothing` (B) | The same way with files that take random times gives the same changes, with the same keys |

Of the game, these run as they are: `UpdateCurrentGridCell`, `HandleQueuedLoadedAreaShift`, `LoadInterior`, `LeaveInterior`, `SetWorldSpace`, `ClearAllCells`, `GridArrayLoad`, both buffers, the whole grid, and of each cell `AttachToWorld`, `AttachModels`, `Detach` and `UnloadCell`. What they call for drawing, physics, sound, people and files is replaced by nothing. Reading a cell is a stand-in that says that it was read.

Without the game, 12 tests in `crates/f4-world/src/cells/tests.rs` make plugins byte by byte: later plugins that move, change and delete things; plugins that are no masters; a file that cannot be read; changes that stay; resets; doors; things that move; what is only there with something else.

### Planted errors

25, one at a time: in the order of the grid, its border, both buffers, asking ahead, journeys, the plugin that counts, times of resets, links, reading and remembering. LAST
21 were found at once. Three were not, and have a test without the game now: something that is not always there any more in a later plugin, a cell that nobody asked for, and something without a record that nothing says has changed. The last one showed code for rooms that could never run, which is gone.

## Decisions, with reasons

- **Places have no number.** Most squares at the edge of a world have no record, and the original makes cells for them. `Place` names a cell by its room or its square, so it needs no form.
- **Read ahead by threads, used at a fixed moment.** The original attaches cells later if they are not read yet, so what happens depends on the disk (read in the C++). Here the grid always moves at the same place, and waits if a cell is not ready. It was asked for half a cell before, which is some seconds of running.
- **A thread for each row of cells** (`std::thread`) and no pool: crossing a border is rare, and `rayon` is in no crate that ships yet.
- **The record stays with each reference** (`Cells::record`), as nothing else has it. `Forms` does not keep placed things.
- **The records of what is always there stay in memory**: 98,675 in the seven official plugins, about 80 MB.
- **What is always there** is what has the flag 0x400 or is in the group for that, and **everything from plugins that are no masters**, as in the original: their references never go away, and mods may rely on it.
- **The last plugin that has a thing decides where it is and whether it is always there.** `f4_scene::cell::things` does not know this yet. It can use `CellRecords` later.
- **Nothing is noted as a change while a cell is read**, as in the original (a flag of the thread). Otherwise, what is switched off together with something else would be remembered, and would stay off after that was switched on.
- **Deleted records do not come into the world.** The original makes such references and marks them.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Cells that are not read in time | The grid moves up to 0.2 cells later, and the order depends on the disk | The grid moves at the same place, and the frame waits | Players with slow disks: a short halt instead of things that appear late | `slow_files_change_nothing` |
| Squares that were asked for when one goes to another world | Arrive afterwards, and take the place of others | Are forgotten | Nobody | none: not compared |

Found and not changed, as it is a matter of how the game plays: something that was carried to another cell gets the coordinates of its first place when that cell is reset, but stays in the cell (`HandleExpiredReferences`, read and not run). So it can be anywhere in it, also in a wall. Better would be to send it back to its own cell. Test: `a_room_is_reset_after_three_days` in `crates/f4-world/src/cells/tests.rs`.

## Not tested

- The running game.
- `HandleExpiredReferences`, which resets a cell, was read and not run. Compared with the game are only when an area is over and which things are ever reset.
- Which area with enemies and which location a cell belongs to (`Zones::around`).
- Plugins of mods and creations. Plugins that are no masters are only tested with made-up ones.
- The other worlds and all rooms with the owner's plugins: only the Commonwealth was walked through.
- Memory and time of a frame in the running program.

## Not done

Left `todo` in the ledger, although a part is here:

- **Cells read for a door that is a transition**, such as an elevator (`PreloadWorld`, `PreloadInterior`, `PreloadedExtCellA`, `TransitionCellA`). So all functions that also look into these lists stay open: `IsExteriorBuffered`, `FreeExteriorBuffer`, `AllCellsInGridLoaded`, `ClearOldestBufferedExterior`, `AddToInteriorBuffer`, `FreeInteriorBuffer`, `RemoveCellFromExteriorBuffer`.
- **The cell of the sky** (`GetSkyCell`): what flies there is in the squares for now.
- `bPreemptivelyUnloadCells` also forgets more around rooms with over 1,000 references (`iLargeIntRefCount`), `bProgressiveCellAttach` and `bProgressiveCellDetach` spread one cell over several frames, and `bOnlyQueueCellsWhenRefsLoaded` waits for models. All of these are off if no file says otherwise.
- Reset: destroyed things, ash piles, hazards, projectiles, and things from leveled lists. Things with a quest or an alias should stay when a script resets a cell at once.
- Land and meshes to walk on of a cell. `CellRecords` skips them.
- `UpdateCurrentGridCell`, `HandleQueuedLoadedAreaShift`, `LoadInterior`, `LeaveInterior`, `SetWorldSpace`, `InitGridCells`, `GridArrayLoad`, `PerformQueuedCellAttachDetach`, `MoveRefToNewSpace`, `LoadTempDataFromFile`, `UnLoadAllTempData`: what they do for drawing, physics, people and sound.

## For whoever uses it

- **Drawing, sound, physics:** follow the `Change`s in their order. Keys in `gone` are dead already. `Moved::Gone` and `Cells::delete` take single references away, which is in no list.
- **Everything that moves** has to call `Cells::follow`, and has to set `ReferenceChanges::MOVED`. A reference without changes is read from its plugin again.
- **Saves:** `Cells::kept` has what is remembered, `CellStates` and `Zones` the times. Nothing loads them yet.
- **People:** `Reset::people` lists everybody in a cell that the player comes back to. Who lives again is not decided here.
- **Containers:** `Reset::containers` are to be filled again.

## Ledger

34 rows, by `cargo xtask mark -` with these lines:

```text
ported	f4_world::cells::grid::Grid::move_to crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d27f0 0x1401d2840
ported	f4_world::cells::grid::Grid::clear crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d2770
ported	f4_world::cells::grid::Grid::shift_line crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d3100
ported	f4_world::cells::grid::Grid::set crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d2d70
ported	f4_world::cells::grid::Grid::forget crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d37c0
ported	f4_world::cells::nearby::Nearby::new crates/f4-oracle/tests/cells.rs::other_settings_have_the_same_cells	0x1401d2b20 0x1400fce20
ported	f4_world::cells::nearby::Nearby::fill_grid crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d2f40
ported	f4_world::cells::nearby::Nearby::come_out crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d2df0
ported	f4_world::cells::nearby::Nearby::go_on crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d2e40
ported	f4_world::cells::nearby::Nearby::attach_and_detach_waiting crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d38a0
ported	f4_world::cells::nearby::Nearby::unload crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401d3b90
ported	f4_world::cells::nearby::Nearby::bring_needed_forward crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1400fb9d0
ported	f4_world::cells::nearby::Nearby::move_behind_attached crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1400fbb00
ported	f4_world::cells::nearby::Nearby::keep crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x1401007a0
ported	f4_world::cells::nearby::Nearby::clear_grid crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x140100140
ported	f4_world::cells::contents::CellRecords::note_change crates/f4-oracle/tests/cells.rs::nothing_is_lost_on_a_way_through_the_commonwealth	0x140133170
ported	f4_world::cells::contents::CellRecords::read crates/f4-oracle/tests/cells.rs::nothing_is_lost_on_a_way_through_the_commonwealth	0x1401332a0
ported	f4_world::cells::reset::ResetHours::is_over crates/f4-oracle/tests/cells.rs::areas_are_reset_at_the_same_time	0x1403bc4e0
ported	f4_world::cells::reset::respawns crates/f4-oracle/tests/cells.rs::the_same_things_are_reset	0x14040ec60
generated		0x1401d2710 0x1401d2730 0x1401d2750 0x1401d2a70 0x1401d27e0 0x1401d47a0
crate	std	0x1401d2d00 0x1401d4370 0x1401d44b0 0x1401d4a40 0x1401d4aa0
ported	f4_world::cells::grid::LoadedCells::touch crates/f4-oracle/tests/distant.rs::ways_through_the_commonwealth_show_the_same_blocks	0x1407c5fa0
ported	f4_world::cells::nearby::Nearby::enter_world crates/f4-oracle/tests/cells.rs::random_ways_have_the_same_cells	0x140492f70
```

The four functions of arrays and the access to a place of the grid were read one by one, as were the six constructors and destructors.

## Slices that should follow

1. The frame (`f4_game`) calls `Cells::update` in the stage `Begin`, and drawing follows the changes instead of `f4_scene::cell::things`.
2. Transitions (elevators) and the cell of the sky.
3. Saves take over `kept`, `CellStates` and `Zones`.
4. Reset of containers and people.
