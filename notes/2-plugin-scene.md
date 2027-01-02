# 2-plugin-scene: what plugins ask of the scene, its meshes and the renderer (F3)

Dependencies: none that is new.

Of 219 rows, 144 are closed: 101 `ported`, 25 `generated`, 18 `crate`. 75 stay `todo`, as the type that they work on is not in the port. Eight of the ported ones were there already under another name, and only got a path and a test: `Lamp::relative_distance` (now public), `lamps_on`, `Moving::update`, `Builder::place_mixer`, `Geometry`, `Texture`, `table_colors`, `Skinning::simplified`. One row that was not ours, 0x141c14c80, points to `Moving::advance` now, as its code moved there.

Files beyond the brief, each with a few lines or an `extra` of its own: `f4-core` (texts) and `f4-formats` (the types for meshes, materials, shaders and textures are there and not in `f4-scene`), `f4-oracle/src/scenes.rs` and `imports.rs`.

## What there is

| What | Where |
|---|---|
| A sequence that goes over into another: beside a third one, at a text, from where everything is now, from beat to beat; sequences from other files; taking sequences out | `f4_scene::moving::extra` |
| Changing a sequence of a mesh: adding and taking changes, the pace of a controller, priorities | `f4_formats::nif::animation::Sequence`, `f4_scene::moving::extra::{add_controller, set_priority}` |
| An object by name, all below one, flags for updates and drawing, shapes that were joined, bones taken off, the same structure | `f4_scene::mesh::extra` |
| Groups of triangles, levels, how a vertex is laid out | `Segments`, `LevelsTriShape`, `VertexLayout` and `Packing` in `f4_formats::nif::shape` |
| Materials as binary files, and what they say about seeing through | `f4_formats::material::{Surface, Effect}` |
| What water shows, hair of another color | `WaterShader::show`, `LightingShader::dye` |
| Shaders as files of their own | `f4_formats::shader::extra` |
| New textures, smaller levels, one put over another | `f4_formats::texture::extra` |
| Files and bones of heads, names of the changes of a face | `f4_scene::head::extra` |
| Matrices for shaders, whether lamps are sorted | `f4_render::camera::extra`, `f4_render::light::extra` |
| Parts of texts, and numbers, points and colors in them | `f4_core::text::extra` |

## For who leads plugins

- **By name or by number**: the original has most functions for sequences twice. Here they take the number of a sequence, and `Moving::find` gives it for a name.
- **By the name of a file**: read the file first, and give `add_from_file` the mesh in it.
- **`blend_from_pose`** needs the newest value of everything that moves, as plain data (`Change`). `Moving` does not keep that.
- **Numbers of sequences** become less by one behind one that is taken out. Poses are sequences too, and `forget_poses` takes them out.
- **`dye` and `show`** change the block of the mesh. Who has given it to the renderer already has to do that again.

## Why rows are `generated`

- Copies of an object and of what it has (`Clone`), and counting who refers to a text: 0x1428bcf10, 0x141c193f0, 0x141c16ab0, 0x140689380, 0x142974930, 0x142974a10, 0x142975070, 0x142975130.
- Room for lists, texts and things that are used again (`Vec`, `String`): 0x141d1e930, 0x141d1fd30, 0x141d1fdb0, 0x141d1fe30, 0x141d1ff30, 0x1429752d0, 0x1429754d0, 0x14285f320 (a copy of numbers).
- Comparing for a sort (`Ord`), and a sort by address, which means nothing here: 0x141bccea0, 0x141bcc080, 0x141c17040.
- Where something is in an object, a tag for memory, and the one instance of a class: 0x140668690, 0x1401ed410, 0x1427d5c60.
- The name of a file for messages, which a stream keeps: 0x141bba680.
- Nothing at all happens in it: 0x141d100d0, and 0x1427bc700, which looks at all objects and changes none.

Those with `crate` are texts and files of `std`, and targets, contexts, windows, slots and counts of `wgpu`. No library was added.

## What stays `todo`, and what is missing for it

| Missing | Rows |
|---|---|
| A blend that adds up where an animation has moved everything | 0x141c0e6e0, 0x141c0e7c0, 0x141c0e8b0 |
| The older class for sequences, `NiSequence` | 0x141c13520 |
| The older class for the corners of a mesh, `NiGeometryData` | 0x141baedc0, 0x141baef20, 0x141baf120, 0x141baf220, 0x141baf2c0, 0x141baf750, 0x141bafde0, 0x141bb0040, 0x141bb0720, 0x141bc7ac0 |
| The older classes for skins, `NiSkinData`, `NiSkinPartition`, `NiSkinInstance` | 0x141bccfe0, 0x141bcd1f0, 0x141bcd3d0, 0x141bcd670, 0x141bcbb20, 0x141bcf200 |
| Flags that objects only have while the game runs: a bound that has changed, a place without a change | 0x141ba4aa0, 0x1401c9830 |
| A shape with a second list of triangles for a second look (`BSMultiIndexTriShape` and the one with levels) | 0x1428dd400, 0x1428dd170, 0x1428dd480, 0x1428bde10, 0x1428be110, 0x1428be180, 0x1428be2e0, 0x1428be2f0, 0x1428bdd40, 0x14282fa50 |
| A shape whose corners change each frame (`BSDynamicTriShape`) | 0x141d28660, 0x141d2d580, 0x141bc3ca0 |
| What joins the shapes of a node, and the tints in it | 0x141d2c430, 0x142821d20 |
| The list of objects that each lamp keeps | 0x14285b4c0, 0x14285b560, 0x14285d690, 0x14285d4f0, 0x14285d8f0 |
| Simple shapes of lines and triangles for looking at something | 0x141ce1fb0, 0x141ce2050, 0x141ce2d00, 0x141ce2ee0, 0x141ce31e0, 0x141ce3620, 0x141ce3ed0 |
| From a material to the look of a shape | 0x1427bdea0, 0x1427bd9e0 |
| Readers for pictures that are not DDS, and for what a compiled shader says about itself | 0x141d0f050, 0x141d1ad40 |
| Passes, many copies of one thing, shapes that are culled one by one, less detail when it is slow | 0x14282e7a0, 0x1427bbd90, 0x1427d72a0, 0x1427d7170, 0x142977fb0, 0x141d363e0 |
| The store of files for heads, which loads them beside the game | 0x14066c110, 0x14066c400, 0x14066c460, 0x14066c8d0, 0x140680260 |
| Hair under hats, and the data for changes that a shape of a head keeps | 0x140678fa0, 0x140684130, 0x140685e30, 0x140687d10, 0x140687e10, 0x140687ea0, 0x14068dee0 |
| Faces as numbers of FaceGen, and textures of a face while one changes it | 0x140687fe0, 0x1406880f0, 0x14067a630, 0x1406936b0 |

## Proof

`crates/f4-oracle/tests/plugin_scene.rs`: 21 tests, each against the game's own functions at their addresses. Together they take about 40 s in debug.

| Test | What it compares |
|---|---|
| `sequences_go_over_into_others` | 85 meshes with 400 steps each: the state and time of each sequence and the place of each node, after 17 kinds of change at random |
| `sequences_come_from_files_and_go` | Sequences of the game's meshes as files of their own, added to a mesh one by one and all at once |
| `sequences_in_files_change` | 140 meshes: each place of a sequence, after 60 changes for each sequence |
| `objects_change` | 845 meshes: flags, thresholds, structure, and what undoing a joined shape leaves |
| `segments_answer` | 1,845 shapes: which triangle and which bone is in which group, and about 14,000 lists, right and wrong |
| `levels_layouts_and_points`, `names_of_files` | Made-up levels, layouts, places and names |
| `water_shows`, `materials_are_written`, `shaders_are_kept_in_files` | All flags, made-up materials and shaders: the bytes of the files |
| `textures_are_filled`, `levels_of_textures`, `sizes_of_textures`, `textures_are_put_over_others` | The bytes of made-up textures |
| `lamps_and_matrices` | 500 made-up things with up to three lamps |
| `bones_go_with_their_skin`, `files_of_heads`, `changes_of_faces`, `only_hair` | Names, one in four `.tri` files and a made-up one with 200 changes, and meshes |
| `parts_of_texts`, `numbers_in_texts` | Texts at random |

Most are bit for bit. Places of nodes and times of sequences may differ by 1e-4 of their size, as sums are in another order; distances of lamps by 1e-5; matrices by 0.02, with places up to 1,000 units away.

## Decisions

- **Each function is a method of the type that has the data.** So most are in `f4-formats`, which the brief did not name.
- **A leader**: a sequence keeps the number of the one to whose beats it keeps. The original keeps its address.
- **Sources of poses are used again.** Otherwise each change from a pose would need more memory.
- **The clock of a pose** starts anew when a pose is used again. In the original it goes on. A pose is the same at all times, so nobody sees it; the test leaves out the time of poses.
- **Material files**: the root material that the game takes without a name is not written, as in the original.
- **`is_last_nearer`** has the name of what it finds out, not of what the original's name says (whether lamps are sorted).
- **Nodes in circles** do not stop `below` and `has_same_structure`. The original never ends.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Two sequences with beats at the very start and end of a round | Divides 0 by 0 at that moment | The beat itself | Plugins | none |
| A morph without any time | Takes the end of an earlier fade | Ends at once | Plugins | none |
| A leader that has not run yet | Is asked for the beat before everything | Its time begins first | Plugins | none |
| A leader or a pose that was taken out | Is used after it is gone | Is forgotten | Plugins | `sequences_go_over_into_others` for the numbers of leaders |
| A sequence that goes over into itself | Starts, and is refused then | Is refused | Plugins | none |
| Replacing a part of a text with a shorter one | Stops before the end | Replaces all | Plugins | none |
| The time of an empty text in a sequence | Never ends | There is none | Plugins | none |
| A text without any word as a point or a color | Reads past its end | Nothing | Plugins | none |
| A triangle that is in no group | Is in group 0 | Is in none | Plugins | `segments_answer` |
| The file with bones for a mesh without an ending, in a folder with a dot | Cuts the name of the folder | Only looks for the ending in the name | Plugins | `files_are_beside_meshes` in `crates/f4-formats/src/body/extra.rs` |
| Smaller levels below one pixel | Reads beyond the picture | Ends | Plugins | `levels_are_made_from_the_one_before` in `crates/f4-formats/src/texture/extra.rs` |
| Nodes in a circle | Never ends | Each is looked at once | Plugins | `nodes_in_circles_end` in `crates/f4-scene/src/mesh/extra.rs` |

Kept though it is odd: whether lamps are sorted only depends on the last two.

## Planted errors

58 in all, each in one of the new modules. At first 43 were found. The tests then got what the game's files do not have: priorities, controllers that run backwards, flags that are off, parts with parts, lamps far inside and as near as each other, beats in another order, a face with 200 changes, and a sequence that goes while another leads. With that and three unit tests, 56 are found. The last two: `.NIF` instead of `.nif`, which is the same file for the game, and the time of an empty text, which cannot be compared as the original never ends.

Longer runs (400 steps instead of 200) also showed the clock of poses, see above.

## Not tested

- The running game, and any plugin.
- Against the game: `segment_bones` (the original reads its file from archives, which a test does not have) and `take_off_bones` (the original copies buffers on the graphics card). Both have unit tests.
- The rows for CHANGES.md above that say `none`: the tests leave out what the original does wrong.
- `BSPriority#` in the game's files: none has one, so the test writes them into others.
- Tests that need other files than the executable, plugins and meshes, such as `every_material_can_be_read` with the changed `material.rs`.

## Slices that should follow

- Simple shapes for looking at something (`BSGeometryConstructor`): seven rows, and useful for plugins that draw lines.
- Shapes that change each frame and those with a second look: needed for blood and snow on things too.
- From a material to the look of a shape: two rows, and plugins that change materials need it.
- The store of files for heads with what a head keeps for its changes, for menus that change a face.

## Commands

`cargo xtask mark - < marks.tsv` with the 144 rows, and `cargo xtask mark ported "f4_scene::moving::extra::Moving::advance crates/f4-oracle/tests/moving_meshes.rs::meshes_move_as_in_the_game" 0x141c14c80`.
