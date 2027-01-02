# 2-combined: joined meshes, and many copies with one draw (R8)

Begun at `claude/2-train8`, which is in `main` now. No new dependency from outside. Besides the files of the brief, the viewer has a file of its own for this, `crates/f4/src/view/joined.rs`, and a few lines elsewhere in `crates/f4/src/view`. Of the ledger, seven rows are not of slice 13 but are the rule that the brief asks for: see "Ledger".

## Result

- **The viewer draws the meshes that the editor joined**, in place of the things in them. Around `MassFusionExt`, the cell with the most of them, 56,894 solid draws become 9,268, and 49,000 things that throw shadows 8,025.
- **`f4_scene::combined`** says which joined meshes of a cell still show what is there (`history::Standing`, `usable`), and reads their triangles (`shapes`).
- **`f4_render::batch`** makes one shape of many copies. Its corners are those of the game, byte for byte, but for one repair.
- **One thing that holds the viewer up was found in `wgpu`**, and is not solved: see "What `wgpu` does with buffers". It costs more than half of the processor's time of a frame downtown, with joined meshes or without.

## What the original does

1. **A cell has lists** of joined meshes and of the things in each (`XCRI`), and the day when they were made (`PCMB`). Each thing is in one mesh at most, or nowhere.
2. **None of them is used** if a record in the cell has a later day, or none, and is land or a thing in a mesh (`TESDataHandler::ConstructObject` calls this for each that it reads). The thing and the cell must have the same highest byte in their numbers. Where people can walk does not count. So it is always the whole cell, and never a single mesh.
3. **A plugin that is no master** throws them away too if it has the cell without a day (`LoadCell`, `LoadAllTempData`). A master without a day does not, and then days are not compared at all.
4. Later plugins with lists of their own bring new meshes, also after the old ones were thrown away.
5. **While the game runs, nothing takes a thing out.** A thing in a mesh has no model of its own (`CheckRefWants3D`), so switching it off or moving it shows nothing. Nine functions ask whether a thing is in a joined mesh, and none of them moves things or switches them off.
6. **Copies are drawn in two ways.** If a shape is there more than once and the whole has at least 64 corners and 96 triangles, shaders put each copy in its place (`BSMergeInstancedTriShape`). Else, and that is what was ported, the corners are moved once (`BuildTriShapeData`). One sees the same.
7. **Nothing else is drawn many times at once** but grass and debris of NvFlex. The shader manager has code that would collect things with the same triangles (`StartMapForInstancing`, `BSInstanceGroup`), and nothing calls it.

`f4_scene::visibility` (`2-view-visibility`) has another rule for its maps, as the original has none there: a map is not used if any later plugin has one of its things. For joined meshes, the original has a rule, and ours is that plus the one of the maps, for a single mesh.

## What we do in place of point 5

A mesh is left out if a thing in it is not where its record says, is switched off or gone, or comes from a later plugin that the days did not give away. The same if its file is missing. Then the things in it are drawn one by one: about eight, as a cell has many small groups. The rest of the cell stays joined.

The viewer then joins once more what looks the same in a cell. Things that one sees through are left out of that, as the nearest have to be drawn last.

## Proof

| Test in `crates/f4-oracle/tests/joined_shapes.rs` | Against |
|---|---|
| `copies_become_the_same_corners` | The game's own `BuildTriShapeData`, for 500 random meshes that it loads from a file: with and without colors, for each use of a palette. Places, triangles and spheres are the same bits. Directions and colors are the same byte or one more, as we take the nearest (see "Rows for CHANGES.md"). Before that repair, all bytes were the same |
| `the_same_changes_make_joined_meshes_useless` | The game's own comparison of days, with a cell that it has read, for 300 random changes |
| `joined_meshes_show_the_things_that_are_in_them` | The things themselves. One in 30 is taken away, and no mesh is used that has it. Each copy in the others has to be a part of a thing in it: the same triangles, and each corner at the same place, up to 0.1 |

With `F4_ALL_CELLS`, the last one looks at all 4,600 cells of `Fallout4.esm` that have joined meshes, in 160 s in release: **900,195 parts of things are the same. 6 have no copy, and 6 copies have no thing**, as a few models were changed later. 3,060 have another material in the mesh than the thing has by its record. Why was not looked at. Colors are compared in the sample only, where all are the same, 184 of them with a line of a palette.

In the viewer, `a_room_looks_the_same_with_joined_meshes` draws a room with the game's `.csg` files and without them. Pictures of 1280 by 720, with and without joined meshes:

| Place | Pixels that differ | By more than 8 steps of 255 |
|---|---:|---:|
| The museum of Concord | 59,739 | 36 |
| Vault 111, where the cryo pods are | 3,139 | 1 |
| Sanctuary | 90,066 | 287 |
| The room of the test, `3C0F0` | 37,247 | 416 |

These have the textures of the game, which were fetched for them, and are drawn as the program is now. The test wants fewer than one byte in 2,000 to differ by more than 8 steps.

Four facts about the files came out of this:

- A thing is in its mesh with **all** that one sees of it, or not at all.
- **The transform of the root of a mesh file does not count.** The game puts the root where the thing is (`TESObjectREFR::Set3D`), and the editor did the same. `f4_scene::mesh::parts` still uses it, so desk lamps, posters and others are turned or sized wrongly when they are drawn one by one: 1,352 of 19,113 parts in a sample are in such files.
- Things of a static collection are in the mesh one by one, and not as the model of the collection.
- Places within joined meshes always need 32-bit floats, and those of the shared shapes always have 16.

## Measured

On four cores without a graphics card, so that the processor draws too (llvmpipe). 1280 by 720, half of six pictures below this. Only draws can be compared with a real graphics card. The times of the processor were not measured on one.

**`MassFusionExt`, 25 cells:**

| | Solid draws | In view | Throw shadows | Processor | Whole picture | Program from start to end |
|---|---:|---:|---:|---:|---:|---:|
| One by one, as before | 56,894 | 19,109 | 49,000 | 780 ms | 2.8 s | 87 s |
| The editor's meshes | 20,617 | 7,619 | 17,456 | 1,300 ms | 3.2 s | 101 s |
| **Joined once more by look** | **9,268** | **3,811** | **8,025** | **774 ms** | **2.5 s** | **54 s** |
| The same in blocks of 2,048 units | 12,865 | 4,945 | 10,937 | 932 ms | 2.5 s | 69 s |

**Rooms, with the editor's meshes:** the museum of Concord has 2,319 solid draws in place of 5,709, Vault 111 1,448 in place of 3,592.

### What `wgpu` does with buffers

Why more draws can take less time: whenever a buffer is dropped, `wgpu` 31.0.1 goes through the list of **all** buffers that are alive (`Drop for MapContext` in `src/api/buffer.rs`). `Resources::bind_with` makes and drops a buffer for each group of constants, thousands in a frame. Things that share a model share its buffers, and joined meshes do not, so there were more alive.

With a copy of `wgpu` that only goes through the list when it is full, which was not committed:

| `MassFusionExt` | Processor, with `wgpu` as it is | With the changed copy |
|---|---:|---:|
| One by one | 780 ms | 360 ms |
| The editor's meshes | 1,300 ms | 155 ms |

So this is worth a slice of its own: see the end.

## Planted errors

34, one after the other, in `batch`, `combined`, `history`, `shapes` and the viewer's `joined`. 31 were found, two of them only after the test over the files looked at the lines of palettes too. One showed that a filter did nothing, which is gone now.

Missed are two in `joined.rs` of the viewer:

- **The line of a palette is used twice**, once in the corners and once by the material. Nothing in the picture of the test has a line of its own. The test over the files looks at the lines in the corners, but not at what the viewer does with them.
- **Things that one sees through are joined once more too.** No such things are behind each other in the room of the test.

## Not tested, not known

- **Nothing ran on a graphics card**, and `f4 walk` opened no window.
- **The times under "Measured" are without textures**, which were fetched later. Nobody looked for a picture in which a thing has its own line of a palette.
- No mod was loaded. Changes by plugins were tested with small ones that were made by hand, and against the game's function. The order in which the original goes through several plugins (points 3 and 4) was read in the C++ and not run.
- Cells of the add-ons were not compared with their things. That each of their joined meshes finds its shapes, `combined_meshes_find_their_shapes` tests.
- What a joined mesh has for physics (`_Physics.NIF`) is not used. Things keep their own collision.
- A plugin or loose file that gives a thing **another model or material** is not noticed, as in the original: the joined mesh has the old one.
- For small plugins (`.esl`), the original puts their place in the load order into the name of the file. We do the same. Whether the editor writes such files was not found out.
- A mesh becomes wrong when something in it is moved while its cell is there. Nothing in the viewer moves things yet. Whoever does has to make the cell ready anew, or keep the things in joined meshes in mind: `joined::add` knows them.
- Triangles of things far away could be left out by level. The levels are in the files, and nothing uses them yet, as before.

## Decisions

1. **Join corners, and do not let shaders place copies.** It is one of the two ways of the original, needs no other shaders, and works for shadows and depth too. The price is memory: corners of copies are there once for each. Around `MassFusionExt`, joined meshes have 10.2 million triangles.
2. **Join by look for a whole cell.** Blocks of half a cell hide more behind the edges of the picture, but were slower.
3. **A whole mesh is left out, and not a single copy in it.** The files do not say which copy belongs to which thing. One would have to read the models of all of them to find out.
4. **The day of a record** is read in `history`, as `f4_formats::plugin::Record` does not keep it and is shared. A field there would save about 40 lines. So would `is_master` on `Plugin`, which `f4_world` has too.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A thing in a joined mesh is moved, switched off or deleted while the game runs | One goes on seeing it, and it is not where it is now | The mesh is not used, and its things are drawn one by one | Who uses the console or a mod that takes such things away: they vanish | `a_mesh_is_used_if_all_in_it_is_as_it_was` in `crates/f4-scene/src/combined.rs` |
| A plugin changes a thing in a joined mesh, and its record has an older day than the mesh | One sees the thing as it was | That one mesh is not used | Who has such a plugin | `later_plugins_change_things_or_make_meshes_anew` in `crates/f4-scene/src/combined/history/tests.rs` |
| The file of a joined mesh is missing, or a list names one that does not exist | The things in it are not there to see | They are drawn one by one | Who has such a plugin | `a_mesh_is_used_if_all_in_it_is_as_it_was`, as above |
| Directions and colors of joined corners | Rounds down to a byte, so surfaces face a bit to the side | Takes the nearest byte | Nobody | `copies_are_at_their_places` in `crates/f4-render/src/batch/tests.rs` |

## Ledger

166 rows with `cargo xtask mark -`: 13 `ported` and 153 `dropped`.

| Path or reason | Rows |
|---|---:|
| `f4_render::batch::join` | 3 |
| `f4_scene::combined::history::Standing::of` | 4 |
| `f4_scene::combined::usable` | 1 |
| `f4_scene::combined::shapes::SharedFiles::open` | 2 |
| `f4_scene::combined::shapes::parts` | 1 |
| `f4_formats::combined::SharedShapes::read` | 2 |
| Dropped: the way with shaders that place copies | 19 |
| Dropped: only whoever makes joined meshes writes them | 13 |
| Dropped: joined meshes with triangles of their own, which no file is | 6 |
| Dropped: an index and a cache for shared shapes | 64 |
| Dropped: joining while the game runs, for speed (`BSMeshCombiner`) | 25 |
| Dropped: joining the parts of a weapon, for speed (`BSCombinedTriShape`) | 23 |
| Dropped: `BSInstanceGroup` | 3 |

**Not of slice 13**, but the rule of the brief: `0x14011edc0`, `0x140401940`, `0x1403b34c0`, `0x1403bcfc0` and `0x14036a220` in `shared-fileio` and `shared-tesforms`.

**Left `todo`:** 18 rows of `BSDistantObjectInstanceRenderer` and its data. `2-far-draw` left them so, as no file of the game has such objects.

## Slices that should follow

1. **Buffers for constants that live longer than a frame**, or one large one for each frame, in `crates/f4-render/src/resources.rs`. By the numbers above, this halves the processor's time downtown at once, and makes what joined meshes save visible. Reporting the loop to the makers of `wgpu` would help too.
2. **Ignore the transform of the root** in `f4_scene::mesh::parts`, as said under "Proof". Whoever uses `places` for collision or bones has to be looked at.
3. **Static collections without a model** (`BGSStaticCollection::Build3D`, in slice 16 of `2-map-forms`): the original puts them together while it runs. `f4_render::batch` can do that.
4. **Physics of joined meshes**, when things have bodies.
