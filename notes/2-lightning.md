# 2-lightning: lightning, ropes, fading and wind (R6)

Nothing of this is in `f4 view` or `f4 walk` yet: these files belong to others. "To be connected" lists what each part needs. No new dependency from outside.

Small changes outside of the files of the brief:

- `f4-scene`, `facing.rs`: `bound_of_all_turns`, the sphere around something that turns to the camera. The rest of turning was there already.
- `f4-render`, `grass.rs`: `waved` is `pub(crate)` now, as leaves use the same formula.
- `f4-oracle`, `imports.rs`: the function `div` of the C library, which the noise of the game calls.

`shared-speedtree` has no brief, but holds the wind in trees. I ported what moves leaves and branches from there. Its rows are not mine and stay `todo`: see "Rows of others".

## Result

- **Bolts** (`f4_scene::lightning`): `Lightning` follows the controller of a mesh. It says when a bolt is shown, when it gets a new form and when it only bends. `Bolt` has the corners, triangles and branches.
- **Ropes** (`ropes`): `Rope::new` takes the record of a cable and the `Wire` of a reference, which those have that the player puts up too. `Rope::tube` makes its triangles, and `Rope::features` says how to draw it. `ropes::curve` has the curve, which also serves for the way of a grenade.
- **Fading** (`fade`): `Fading` follows one thing from frame to frame: how solid it and its decals are, by its kind, size and distance. `Detail` says how many of the three groups of triangles of a mesh are drawn, and which of them fades.
- **Wind** (`wind`): the waves of the wind, how far leaves move, and how the branches turn of trees that have bones. `f4_render::sway` has the constants of shaders for leaves and cables.
- **Flicker** (`wind::noise::Noise`): random numbers that go over into each other. They came with the slice, and the game uses them for the flicker of old screens, not for wind.

## Proof

All in `crates/f4-oracle/tests/swaying.rs`, 24 tests against the game's own functions:

| Test | What it shows |
|---|---|
| `bolts_have_the_same_corners` | Corners, triangles, colors and spheres of made-up bolts, bit for bit, also while they bend |
| `the_same_bolts_cannot_be_made` | Which divisions give no bolt |
| `meshes_have_the_same_lightning` | The owner's meshes: each sequence runs in both for 2.8 seconds. The same bolts are shown, struck and bent in the same frames, and corners differ by 1e-5 at most |
| `bolts_are_packed_the_same`, `ropes_are_packed_the_same` | The bytes for the graphics card, by `PackVertexData` |
| `ropes_have_the_same_corners`, `special_ropes_are_the_same` | Made-up ropes, with features, repetition and speed. Also those that hang straight down, are very short, or have no length |
| `records_make_the_same_ropes` | What a record and a reference make of a rope |
| `the_sphere_around_a_rope_is_the_same` | Its sphere |
| `curves_are_the_same`, `lines_are_the_same` | Curves and lines through points, bit for bit |
| `things_fade_the_same` | All kinds, frame by frame, with random distances, settings, opacity and gaps without a look. Solidity, decals, distance for materials and groups of triangles are the same bit for bit |
| `things_are_found_again_the_same` | What fades in or not after nobody has looked, and what is near enough to move |
| `ranges_are_the_same`, `distances_for_details_are_the_same`, `groups_have_the_same_triangles` | Distances by size, and the triangles of each group |
| `what_turns_has_the_same_sphere` | The sphere of what turns to the camera |
| `wind_has_the_same_waves`, `noise_is_the_same` | The strength of the wind at a moment, and the flicker |
| `leaves_move_the_same`, `surfaces_sway_the_same` | The constants of both groups of shaders for leaves and cables |
| `branches_sway_the_same`, `trees_have_the_same_branches`, `trees_are_as_flexible` | How branches turn, for made-up trees and for the only tree of the game with such branches |

**Tolerances**, each with its reason in the test: the game takes square roots from a table with 256 entries, and sines from an approximation. Ours are exact. Keys of animations can differ in the last bit, which adds up in a bolt that bends in each frame.

**Samples**: the meshes with lightning come from `Fallout4 - Meshes.ba2`. Without `F4_ALL_MESHES`, the test reads the 20 under `Effects`; with it, all 27.

**Planted errors**: 48, one at a time, of which `swaying` alone found 44 at once. The other four:

- A mesh whose bend stands still bent nevertheless. A test without the game finds it now (`bolts_change_when_the_mesh_says_so`), as all meshes of the owner let it move.
- A wrong feature of ropes. The test now compares all four that are known.
- Something half faded in became solid after a while without a look. `things_fade_the_same` now has that too.
- The wrong beginning for the group of triangles that fades. `triangles_are_in_groups` finds it, which needs no game.

## Not tested

- **Nothing was drawn.** There is no picture of a bolt, a rope or leaves in the wind, as nothing of it is connected. A real graphics card was not used either.
- How fast it is.
- `Fading` with the real references of a cell. The test makes its things up, with the game's own constructor.
- Trees with `SetTreeFlexibility` for the trunk: nothing was found that uses that number, so it is left out.

## Decisions

- **A bolt is there at once.** The original makes it on another thread, and it appears a frame later. So the three functions for that thread are `dropped`.
- **Ropes keep positions as 32-bit floats**, and the original has 16-bit ones, whose steps are 1 unit at 1,024 units from the middle. The bytes behind the positions are the same.
- **Sines and square roots are exact.**
- **Two things of the original are kept although they look like mistakes.** Leaves only calm down far away while the wind has a positive sign. And a rope that goes straight up from its first end has its rings one piece too low, so that its last piece is missing. Both can be fixed in a commit of their own.
- **Details step once in a frame.** For nodes with leaves, the original steps twice. This is not taken over.

## For CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| When a bolt appears | A frame after the mesh says so | At once | Nobody | `bolts_change_when_the_mesh_says_so` |
| A branch that grows from one without points between its ends | Begins at a random place in memory | Begins where that one begins | Those who make such a mesh: none of the owner's has one | None |
| Bolts and ropes with more than 65,535 corners | Numbers of corners start again, and triangles go across | No such bolt, and a rope that goes straight to its end | Nobody, as far as known | None |
| How far a straight rope swings | 0 divided by 0 | Not at all | Those whose graphics card shows it | `special_ropes_are_the_same` |
| Repetition of pictures on a rope of extreme length | Goes on forever | Stops | Nobody | None |
| Places of corners of ropes | 16-bit floats | 32-bit floats | Those who look at long cables from near by | `ropes_are_packed_the_same` |
| Normals of ropes, and the wind in trees | From a table, and by an approximation of sines | Exact | Nobody | `ropes_have_the_same_corners`, `wind_has_the_same_waves` |
| How fast groups of triangles fade on plants with leaves | Twice as fast | As on all else | Those who compare plants side by side | None |

## To be connected

- **Bolts**: a `Lightning` for each `LightningController` of a mesh, with the values that `Moving` changes. `Bolt::vertices` has the layout `Bolt::LAYOUT`. It is drawn with the effect shader that the controller links to, at the place of its target. After `Happened::Struck` or `Bent`, the corners go to the graphics card again.
- **Ropes**: for each reference whose base form is a `Spline`, `Rope::new` with its `Wire`, at the place of the reference. It needs the texture set of the form, `Rope::features`, pictures repeated `tiles` times along it, and `swing_rate` as `Sway::cable_rate`. For a wire that the player puts up, the node has to be in the middle between both ends.
- **Fading**: a `Fading` for each object, with `Range::for_size`. `solidity` goes to the materials, `decal_solidity` to decals, `material_distance` to where materials lose their reflections, and `Detail::triangles` to what is drawn. The camera has to give the seconds and the number of the frame.
- **Wind**: `sway::vertex_geometry` in place of `surface::vertex_geometry` for surfaces with `Features::WIND`, and `sway::forward_numbers` for the shaders that light surfaces right away. `view/scene.rs` has the `Wind` already, and `Waves::for_leaves` has to be asked once in each frame.
- **Branches**: `Branches::of_mesh` once, and `sway` in each frame, whose turns go to the bones.

## Rows

95 rows are closed, by `cargo xtask mark -` with these lines:

```text
ported	f4_scene::lightning::bolt::Bolt::new crates/f4-oracle/tests/swaying/bolts.rs::bolts_have_the_same_corners	0x141cdae80 0x141cdc6e0 0x141cdc6c0
ported	f4_scene::lightning::bolt::Bolt::strike crates/f4-oracle/tests/swaying/bolts.rs::bolts_have_the_same_corners	0x141cdb2d0 0x141cdc830
ported	f4_scene::lightning::Lightning::update crates/f4-oracle/tests/swaying/bolts.rs::meshes_have_the_same_lightning	0x141cf5950 0x141cf6510 0x141cf7500
ported	f4_scene::lightning::Lightning::change crates/f4-oracle/tests/swaying/bolts.rs::meshes_have_the_same_lightning	0x141cf62e0 0x141cf63a0
ported	f4_scene::moving::changes::LightningNumber::name crates/f4-oracle/tests/swaying/bolts.rs::meshes_have_the_same_lightning	0x141cf5e10 0x141cf5e30 0x141cf5ea0
ported	f4_formats::nif::animation::LightningController crates/f4-oracle/tests/meshes.rs::every_mesh_can_be_read	0x141cdab20 0x141cdad00
ported	f4_scene::lightning::bolt::Bolt::vertices crates/f4-oracle/tests/swaying/packed.rs::bolts_are_packed_the_same	0x141cd90d0
ported	f4_scene::ropes::Rope::tube_along crates/f4-oracle/tests/swaying/ropes.rs::ropes_have_the_same_corners	0x141cd94a0 0x141cdbdd0
ported	f4_scene::ropes::Rope::tube crates/f4-oracle/tests/swaying/ropes.rs::ropes_have_the_same_corners	0x141cd9200
ported	f4_scene::ropes::curve::Curve::new crates/f4-oracle/tests/swaying/ropes.rs::curves_are_the_same	0x141cf7ae0 0x141cf8440
ported	f4_scene::ropes::curve::Curve::at crates/f4-oracle/tests/swaying/ropes.rs::curves_are_the_same	0x141cf7b50 0x141cf8220
ported	f4_scene::ropes::curve::Curve::at_distance crates/f4-oracle/tests/swaying/ropes.rs::curves_are_the_same	0x141cf7c40
ported	f4_scene::ropes::curve::Curve::direction_at crates/f4-oracle/tests/swaying/ropes.rs::curves_are_the_same	0x141cf7e00
ported	f4_scene::ropes::curve::Curve::length crates/f4-oracle/tests/swaying/ropes.rs::curves_are_the_same	0x141cf7ea0
ported	f4_scene::ropes::curve::Curve::push crates/f4-oracle/tests/swaying/ropes.rs::lines_are_the_same	0x141cf7ed0
ported	f4_formats::nif::particles::ScaleModifier crates/f4-oracle/tests/meshes.rs::every_mesh_can_be_read	0x141d09600
ported	f4_scene::wind::noise::Noise::at crates/f4-oracle/tests/swaying/wind.rs::noise_is_the_same	0x141cd3650
ported	f4_scene::fade::Fading::new crates/f4-oracle/tests/swaying/fading.rs::things_fade_the_same	0x1427d0ab0
ported	f4_scene::fade::Fading::update crates/f4-oracle/tests/swaying/fading.rs::things_fade_the_same	0x1427d1000 0x1427d0ba0 0x1427d1370 0x1427d2710
ported	f4_scene::fade::Fading::enter crates/f4-oracle/tests/swaying/fading.rs::things_fade_the_same	0x1427d1d50
ported	f4_scene::fade::detail::Detail::update crates/f4-oracle/tests/swaying/fading.rs::things_fade_the_same	0x1427d1660
ported	f4_scene::fade::detail::DetailSettings::distances crates/f4-oracle/tests/swaying/fading.rs::distances_for_details_are_the_same	0x1427d1870 0x1427d2240
ported	f4_scene::fade::Range::new crates/f4-oracle/tests/swaying/fading.rs::ranges_are_the_same	0x1427d1cf0
ported	f4_scene::fade::Fading::note_seen crates/f4-oracle/tests/swaying/fading.rs::things_are_found_again_the_same	0x1427d12f0
ported	f4_scene::fade::Fading::show_if_forgotten crates/f4-oracle/tests/swaying/fading.rs::things_are_found_again_the_same	0x1427d1310
ported	f4_scene::fade::Fading::is_in_range crates/f4-oracle/tests/swaying/fading.rs::things_are_found_again_the_same	0x1427d1c20
ported	f4_scene::wind::Leaves::reach crates/f4-oracle/tests/swaying/wind.rs::leaves_move_the_same	0x1427d3bc0
ported	f4_scene::wind::branches::Branches::of_mesh crates/f4-oracle/tests/swaying/wind.rs::trees_have_the_same_branches	0x1427d3f80
dropped	bolts are made at once, so no thread has to be started, stopped or waited for	0x141cf6190 0x141cf6280 0x141cf62c0
generated		0x141cda9f0 0x141cdabb0 0x141cdae20 0x141cd8fc0 0x141cdd070 0x141cf5110 0x141cf51d0 0x141cf5700 0x141cf5830 0x141cf5dc0 0x141cf5dd0 0x141cf5e00 0x141cf5ed0 0x141cf5ef0 0x141cf6010 0x141cf6180 0x141cf68e0 0x141cf69a0 0x141cf6c40 0x141cf7040 0x141cf7130 0x141cf7a60 0x141cf7b10 0x141cf8a00 0x141cf8ac0 0x141d094b0 0x1427d0380 0x1427d0450 0x1427d04c0 0x1427d0560 0x1427d0a00 0x1427d1d40 0x1427d1f80 0x1427d2190 0x1427d2a50 0x1427d38b0 0x1427d3940 0x1427d3a10 0x1427d3ca0 0x1427d3cb0 0x1427d3cc0 0x1427d4230 0x1427d4510 0x1427d4d30
ported	f4_scene::ropes::Rope::middle crates/f4-oracle/tests/swaying/ropes.rs::ropes_have_the_same_corners	0x141cda910
dropped	does nothing	0x141cf5f30 0x141cf5f40 0x141cf6000
```

**Rows of both slices that stay `todo`**, 28 in the original files that this touches:

- Writing meshes (`SaveBinary`, `RegisterStreamables`): 0x141cdaa90, 0x141cdabe0, 0x141cf53e0, 0x141cf5480, 0x141d096d0, 0x1427d3970, 0x1427d3990, 0x1427d4020, 0x1427d40d0. They belong to the slice for saving meshes.
- Lists of the shapes below a node, and passes that update them: 0x1427d1970, 0x1427d1aa0, 0x1427d1b60, 0x1427d1bf0, 0x1427d2570, 0x1427d25f0, 0x1427d26b0, 0x1427d2840, 0x1427d28d0, 0x1427d2950, and 0x1428844e0 and 0x1428844f0 of the culler. They belong to the scene tree, and only make things faster.
- What draws: 0x1427d3b10, 0x1427d44b0 (when leaves are seen), 0x1427d44f0, 0x141cf64c0 (the shader of a bolt). They follow once this is connected.
- 0x141cf5f50, mixing of lightning from several sequences; 0x1427d1f40, sound of what moves; 0x1427d4a40, which plugins ask for.
- `BSMultiStreamInstanceTriShape` is the store for grass, and `NVFlex` belongs to `2-debris`. I did not look at their rows.

### Rows of others

These functions are ported and compared as well, but their rows are in files of other slices, so I left them alone. The lines are ready for `mark -`:

```text
ported	f4_scene::ropes::Rope::new crates/f4-oracle/tests/swaying/ropes.rs::records_make_the_same_ropes	0x14040b230
ported	f4_scene::fade::Range::for_size crates/f4-oracle/tests/swaying/fading.rs::ranges_are_the_same	0x1401cfac0
ported	f4_scene::fade::Fading::is_solid crates/f4-oracle/tests/swaying/fading.rs::things_fade_the_same	0x1406c9360
ported	f4_scene::fade::detail::Detail::triangles crates/f4-oracle/tests/swaying/fading.rs::groups_have_the_same_triangles	0x1428bd160 0x1428bd270
ported	f4_scene::facing::bound_of_all_turns crates/f4-oracle/tests/swaying/fading.rs::what_turns_has_the_same_sphere	0x141bb7ba0
ported	f4_scene::wind::Waves::for_branches crates/f4-oracle/tests/swaying/wind.rs::wind_has_the_same_waves	0x1406962f0
ported	f4_scene::wind::strength crates/f4-oracle/tests/swaying/wind.rs::trees_are_as_flexible	0x140696160
ported	f4_scene::wind::branches::Flexibility::new crates/f4-oracle/tests/swaying/wind.rs::trees_are_as_flexible	0x1406961c0
ported	f4_scene::wind::branches::Branches::sway crates/f4-oracle/tests/swaying/wind.rs::branches_sway_the_same	0x1406968e0
ported	f4_scene::wind::branches::Branches::of_mesh crates/f4-oracle/tests/swaying/wind.rs::trees_have_the_same_branches	0x140695000 0x140695b20
ported	f4_render::sway::forward_numbers crates/f4-oracle/tests/swaying/wind.rs::leaves_move_the_same	0x14289fe40
```

`GetWindNoise` (0x1406962f0) has four kinds of waves. The two that something calls are ported.

## Slices that should follow

1. **Connect bolts, ropes, fading and wind to `f4 view` and `f4 walk`**, as said above. Fading also saves time, as far fewer triangles are drawn.
2. **Cables while the player puts them up** (`TESObjectREFR::RebuildBendableSpline`, 0x14040a860): a shape for collision, and the node in the middle. The form of the cable is done.
3. **The rest of the wind in trees** (`shared-speedtree`): which trees move at all, by distance and by the time that a frame has.
4. The way of a thrown grenade (0x140ec7e60) with `Curve` and `Rope::tube_along`.

