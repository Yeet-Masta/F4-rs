# 2-heads: heads of people (S3a)

**New dependencies.** `f4-scene` uses `serde` and `serde_json`, as the regions of faces are JSON files. `HANDOFF.md`, section 4, names `serde_json`. The tests of `f4-oracle` use `half`, which the workspace has already.

**Files outside of the brief's list**, as nothing else could show people:

| File | Change |
|---|---|
| `crates/f4-scene/src/cell.rs` | `things`, `is_there` and `place` also take placed people, which were not read before |
| `crates/f4/src/view/people.rs` (new), `view.rs` | Add the heads, and say how many there are |
| `crates/f4/src/view/draw.rs` | `add_surface` takes the material, and what somebody has instead of it (`Changes`). `add_effect` no longer needs a placed thing. What the picture shows of other things is the same |
| `crates/f4/src/view/library.rs` | `Library::part` makes a part of a mesh ready that is not in a file |

Other branches change `draw.rs` and `library.rs` too, such as `2-view-visibility` and `2-particles-rest`, so whoever comes last has to merge.

## Result

`f4_scene::head` knows which head somebody has, and makes it if there is no finished one. `f4 view` and `f4 walk` show people with their heads where they stand in the plugins, in the pose of their skeleton's file.

- **`face_owner`** finds whose head somebody has, through templates.
- **`finished`** says whether the game takes a finished head, and names its files.
- **`HeadMaker::make`** gives the `Piece`s of a head: the part, its mesh with the corners where they are for this person, and its look (`PieceLook`).
- **`tints::layers`** gives what is painted on the face, the lowest first, and `Layer::paint_over` paints a point of it. `tints::body_tint` is the color of the skin.
- **`hide_covered`** hides hair and beards below what somebody wears.
- **`bones_in_skeleton`** puts a head onto the bones of a body.

### How the original decides between a finished head and a new one

It takes the file if all of this is true. If the file is then missing, there is **no head at all**.

- The setting `bUseFaceGenPreprocessedHeads:General` is on, as it is if no file changes it.
- The last plugin that changed the person is a master, and it is the first plugin, an add-on or a creation. So a mod that only changes the name of somebody makes the game build the head anew.
- It is not the player, the player's spouse or child.
- No saved game changed the looks. The port does not know about it yet.

The file is named by the plugin that made the person. Of the base game's people with an own face, eight have no file, and the game makes them: the player, both spouses, the three forms of Shaun, Kellogg in a memory, and Rusty Burton.

### How it makes one

1. **Parts:** those of the person, then those of the race for the kinds that are missing. Each can bring more.
2. **Changes of shape:** the one of the race and sex, then what the person has, by the numbers that the race gives to them. Blocks of four corners that move less than 0.01 are left out.
3. **Bones:** the same is done with a second file that has bones for the face (`_faceBones.nif`). The person's sliders move these bones, and where the corners land is put into the first mesh, which has few bones. Directions of the surface never change.
4. **Looks:** the line in the palette for hair, the tint of the skin, and the textures.

## Proof

Tests with the game are in `crates/f4-oracle/tests/heads.rs`. They take 10 seconds together in debug.

| Test | What it compares |
|---|---|
| `heads_are_as_the_finished_ones` | Every fifth person with a finished head, or all with `F4_ALL_HEADS=1` (21 s) |
| `the_editor_computed_the_same_skin` | The tint of the skin in the records with ours: 1,469 of 1,486 are equal. The others have no such tint, or one without strength, and the editor left what was there |
| `all_people_of_the_game_have_a_finished_head` | That `finished` names a file that exists for all others than the eight |
| `the_same_parts_are_chosen` | The game's `GenerateFlattenedHeadPartArray`, with all people and 3,000 whose parts do not go together |
| `shapes_of_faces_change_as_in_the_game` | The game's `ApplyDifferentialMorph`, bit for bit, with files that its own reader reads |
| `sliders_move_bones_as_far`, `bones_are_turned_and_made_larger_as_in_the_game` | The game's `CalcWeightedTransform` and `MorphFaceBone` |
| `hats_hide_the_same_hair` | The game's `HeadPart_HideShowHair`, with the groups of all hair and beards |
| `colors_of_tints_are_mixed_the_same_way` | The game's `GetBlendOpForColor`, with all colors of all races |
| `layers_are_mixed_as_by_the_games_shader` | The game's own shader for faces, translated and run, with made-up layers |

31 tests in `f4-scene` need nothing, with values worked out by hand.

### How far corners are from those in the files

Run over all 1,486 heads of the base game and its add-ons. Parts, triangles, directions, lines of the palette, tints and textures are all the same. Of 10,820,419 corners, 215,198 (2 %) are more than 0.01 away. This is the largest distance within a part, in game units:

| Kind of part | Parts | Half are within | 90 % | Furthest |
|---|---|---|---|---|
| Face | 1,469 | 0.002 | 0.004 | 0.033 |
| Eyes | 1,486 | 0 | 0.002 | 0.004 |
| Hair | 1,374 | 0.008 | 0.12 | 0.79 |
| Beard | 644 | 0.002 | 0.004 | 0.30 |
| Kind 7 | 1,397 | 0.001 | 0.004 | 0.008 |
| Kind 8 | 1,469 | 0.001 | 0.002 | 0.033 |
| Kind 9 | 1,452 | 0 | 0.022 | 0.068 |
| Others | 7,578 | 0 | 0.011 | 0.34 |

A half float of this size is 0.0078 from the next one. Hair is further away in the same corners for everybody who has it, and the more so the further the sliders are. So the likely reason is that the files with the bones of hair were changed after the heads were made. This cannot be proven with what we have.

### Planted errors

45, one at a time, in all files of `head` and in `cell.rs`: other limits, constants, orders, signs and fallbacks. The tests find 44. 25 of them make a test with the game fail; the others are about records that the game does not have, so only the plain tests find them.

- Two were missed at first: textures of the body for women whose clothes name none, and a tint of the skin with a strength of 1 %. Both have a test now.
- One is still missed: corners that are not rounded to half floats before the bones move them. This changes less than the steps between such numbers.

Reading the code again found two more faults that no test had seen. A skin tint above 100 % was cut off, where the original keeps the lowest byte, and a skeleton whose bones form a circle never ended. Both are repaired and have a test.

## Not tested

- **Which layers a face has** was only read in the C++. The mixing of colors and the color of the skin are compared. The finished textures were not compared, as the archives with textures were not on this machine.
- **Which places of the body count for hats** was only read, as the original asks a person in the world. The hiding itself is compared.
- **When a head is a finished one** was compared with the files that there are, and not with the game's function.
- Names of changes that are also among the 54 for speech and expressions.
- **How it looks.** One picture of an inn was checked by eye: heads are upright and where they belong. Textures were missing in it.
- `f4 view` with a cell outside. It crashes on this machine **also without this change**, in the software driver (`libvulkan_lvp.so`), which runs out of memory for the textures of so many things. The heads were added by then, but nobody has seen them outside.

## Not done

- **Faces that the game makes are not painted in `f4 view`.** The layers are there as plain data, but painting them on the graphics card needs a pass in `f4-render`. Only the eight people above and those of mods need it. Until then they show the plain texture of the face, and the program says so.
- Hats do not hide hair in `f4 view` yet, as nothing decides yet what people wear. `hide_covered` waits for that.
- People from lists have no head until something chooses them.
- People one can see through (bit 24 of the flags) are drawn solid, and other materials that a part has for its mesh are not used.
- `f4 view` takes each person to be changed last by the plugin that made them. That is right for the game's own plugins, which are all that it loads.

**375 rows of `shared-facegen` stay `todo`.** There were 614 at the start, and another branch has closed most of the others by rule since then: the cache and the loading of files in the background (`BSFaceGenDB`, `BSFaceGenModelMap`, most of `BSFaceGenManager`), and speech, expressions, blinking and wrinkles (`BSFaceGenAnimationData`, `BSFaceGenMorphData`, `BSFaceGenNiNode`, `BGShkPhonemeController`). Of the first, most will be `dropped` once somebody has read them, as `HeadMaker` keeps files itself.

## Decisions

- **Meshes are `Nif`s again.** Drawing, physics and tests have all they need for these.
- **The places of bones are those of the body's skeleton**, by name. The nodes in the files of heads are no pose: with them, heads lie on their side.
- **A bone that the body does not have** stays where the mesh has it. That is so for hair that swings.
- **Regions of faces are read in `f4-scene`**, as only heads need them. They could move to `f4_formats::face`.
- **Bulk rule for the ledger, for `DECISIONS.md`:** 52 functions of `shared-facegen` are `generated`, besides those that the rules in `main` already found: those that delete an object or free a constant at the end, those that give or ask for a type, and the members of containers from `bscore` and the C++ library. Of the 152 that this rule finds with those of `main`, 77 were read. Two members of `BSTArray` with a whole function inside were left out.

## For CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Parts of a head that belong to each other in a circle, and people who are each other's template for the face | Never ends | Ends | Nobody with the game's own files | `races_fill_what_people_do_not_say` and `circles_of_faces_end` in `crates/f4-scene/src/head` |

Kept, as this slice ports first: under a hat that only covers the top, hair without groups stays as it is, as the last place decides. Strengths above 100 % start again at 0 (`strengths_keep_their_lowest_byte`).

## `mark` commands

The lines for `cargo xtask mark -`, with tabs between the three parts:

```
ported	f4_scene::head::parts::parts crates/f4-oracle/tests/heads.rs::the_same_parts_are_chosen	0x1405b9050
ported	f4_scene::head::parts::usual_parts crates/f4-oracle/tests/heads.rs::the_same_parts_are_chosen	0x1405cd410
ported	f4_scene::head::morphs::changes crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x1405b5dc0 0x1405b5cd0
ported	f4_scene::head::morphs::apply_change crates/f4-oracle/tests/heads.rs::shapes_of_faces_change_as_in_the_game	0x140682a90
ported	f4_scene::head::regions::BoneChange::of crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x1405b4ad0
ported	f4_scene::head::regions::BoneChange::applied_to crates/f4-oracle/tests/heads.rs::bones_are_turned_and_made_larger_as_in_the_game	0x1405c09b0
ported	f4_scene::head::regions::RegionBone::change crates/f4-oracle/tests/heads.rs::sliders_move_bones_as_far	0x1402a3300
ported	f4_scene::head::regions::read_regions crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x140605ad0
ported	f4_scene::head::bones::bake crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x141d2b8b0
ported	f4_scene::head::bones::Skinning::simplified crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x141d2bd80
ported	f4_scene::head::HeadMaker::shaped crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x14068b6e0
ported	f4_scene::head::finished::finished crates/f4-scene/src/head/finished.rs::others_have_no_finished_head	0x140679b20
ported	f4_scene::head::finished::finished crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x1405b8f90
ported	f4_scene::head::finished::face_owner crates/f4-scene/src/head/finished.rs::circles_of_faces_end	0x1405b3770
ported	f4_scene::head::hats::hide_groups crates/f4-oracle/tests/heads.rs::hats_hide_the_same_hair	0x1405ae640 0x1405ae730
ported	f4_scene::head::tints::body_tint crates/f4-oracle/tests/heads.rs::the_editor_computed_the_same_skin	0x1405b58e0
ported	f4_scene::head::tints::mixing_of_color crates/f4-oracle/tests/heads.rs::colors_of_tints_are_mixed_the_same_way	0x1402a64c0
ported	f4_scene::head::looks::hair_color crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x1405b5040
ported	f4_scene::head::looks::body_textures crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones	0x1405b5bb0
ported	f4_scene::head::tints::layers untested: which layers there are was only read, as the game makes no list that a test could take	0x140689bb0
ported	f4_scene::head::tints::tint_layer untested: as for the function that calls it	0x14068f1b0
ported	f4_scene::head::hats::hide_covered untested: which places of a race count was only read, as it needs a person in the world	0x1403fecb0
generated	(nothing)	the 52 addresses of the bulk rule
```

## Slices that should follow

1. A pass in `f4-render` that paints the layers of a face with the game's shader. `heads.rs` already runs this shader, and says what it wants.
2. Bodies and clothes, which then decide about `hide_covered`. This needs `bones_in_skeleton` too.
3. Speech, expressions and blinking, with the rest of `shared-facegen`.
4. Changes of looks in saved games.
