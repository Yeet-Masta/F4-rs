# 1-particles-draw: smoke, steam and dust in `f4 view` and `f4 walk`

**New dependency of `f4-render`: `half`**, which HANDOFF.md section 4 names and `f4-scene` has already. Corners keep their places in numbers of 16 bits.

## Done

- `f4_render::effect_pass::Sprites` makes four corners for each particle as a camera sees it, the farthest first, with its color, frame and how much of its life is over. It fades near the camera and far away.
- `Technique` knows particles, their frames, and particles that reflect light where a texture says so. 334 of the 1,706 systems in the meshes do that.
- **`Look::of_mesh`: a look without a material file.** Only 10 of the 1,706 systems name one. The others say all about their look in the mesh. This was not in the list of PROGRESS.md.
- `f4 view` and `f4 walk` show the systems that run by themselves (`view/clouds.rs`). A single picture lets 10 seconds go by first, in steps of 1/30 s; a walk starts from there and goes on with its own time. What is random starts from the same number each time, so that a picture is the same each time.
- Outside, the wind is that of the weather (`view/scene.rs`), and 0 in rooms, as in `TES::UpdateCellAnimations`.

## Proof

| What | How | Test |
|---|---|---|
| Corners: place, color, frame, age and order | The game's `PackDynamicParticleData` for 5,000 made-up clouds of up to 19 particles and cameras, also with particles that stand still | `corners_of_particles_match` in `tests/layers/effects.rs` |
| The choice of the shader | The game's `GetRenderPasses`, `GetVertexShaderID` and `GetPixelShaderID`, for 5,000 random looks, of which half are particles | `techniques_match`, there |
| The numbers that shaders get, and the rectangles of the frames | The game's `SetupMaterial` and `SetupGeometry`, 5,000 random looks | `constants_match`, there |
| The look that a mesh gives its particles, and the shader for it | The game loads 1,022 systems of real meshes, half of the meshes without the number for how much lights change a color, and its own objects are compared with ours | `particles_of_meshes_have_the_same_look`, there |
| The picture | On `llvmpipe`: computed colors and places, near over far, not seen behind a wall, turned, lit by a lamp, each quarter of the texture where it belongs | `particles_look_as_computed` in `tests/drawing/particles.rs` |
| Shaders for all | 1,703 systems need 73 looks, and each can be drawn. The other three, sparks of braziers in an add-on, refer to no shader | `all_particles_have_their_shaders`, there |

Planted errors: 23 in the corners, the technique, the looks and the numbers. 22 were found. The one that was missed, a look that does not say how much lights change it, is found since half of the meshes are changed to be like that.

Run, all with the executable and all archives but the sounds: `cargo fmt --check`, clippy with `-D warnings`, `xtask tidy`, `xtask ledger`, `cargo test --workspace`, and with `--include-ignored` the programs `layers`, `particles` and `drawing`, each in debug and release.
Profiles: `exe base meshes plugins textures-1`, and also `textures-2` to `textures-9` to look at pictures and `dlc` because `every_mesh_has_its_shaders` counts the shapes of add-ons. The other tests that need the game were not run, as nothing that they use has changed.

Three pictures of rooms and one of Sanctuary were looked at, beside those without particles, and two of `f4 walk` in a virtual display, three seconds apart: the steam has moved, and nothing else. In the pictures, steam rises from a vent in `WarehouseIndustrialMachines`, things in front of it stay in front, and a place where all steam is behind a wall looks the same to the pixel.
Moving all particles of a room takes less than 0.07 ms for a picture, in the room with the most of them.

## Decisions

- **Particles are not in `Things`**, which stays as it is from picture to picture. `Clouds` is a part of its own that changes.
- **What the particles of a system have in common is in `Look`** (`Look::sprites`), as it decides about the shader.
- **The mesh of the particles is made anew for each picture**, as in the original. `Mesh::from_corners` and `layer.rs` needed no change: the free parts of `VertexLayout` are enough.
- **The distance for `BSPSysLODModifier` is that to the place of the mesh.**
- **The direction of the wind is the middle of its range.** The original picks one at random when the weather changes (`Sky::UpdateWind`), and here the weather never does.

## For CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Colors of particles below 0 or above 1 | Keeps the lowest byte, so that 1.5 becomes 0.49 | Takes the nearest of 0 and 1 | Nobody: no emitter and none of the 1,705 changes of colors in the owner's meshes is outside | `colors_end_where_screens_do` in `crates/f4-render/src/effect_pass/sprites.rs` |

And under "Found, and not changed yet", to be fixed with point 2 of PROGRESS.md, as it is in the same function:

| What | Why it waits |
|---|---|
| `PackDynamicParticleData` sorts particles by a direction in the world, but their places are in the space of their system. If this is turned, they are drawn in a wrong order | It is ported as it is, and the comment at `depth` in `Sprites::corners` says so. The fix is to turn `forward` with `to_space`; the test then has to compare turned systems without their order |

## Not done and not tested

- **Nothing was compared with the running game** (oracle D).
- Looks that change with time (`BSEffectShaderPropertyFloatController` and `...ColorController`) stay as they start. 454 of the 1,706 systems have one, as other effects do.
- Systems under a node that turns to the camera do not turn, as `System::new` takes fixed places. Particles that only editors would show by the name of their node are shown.
- At most 1,024 particles of a system are drawn, as in the original. 35 systems may have more at once.
- The order of a cloud among other things is that of its middle, as for all effects. How the original sorts them was not compared, as before.
- `BSStripParticleSystem` and emitters that reflect (bits 8, 24 and 25 of the technique) are not there.
- The game's own numbers for how textures go on past their edges (`texture_clamp`) were only seen as 3, which is on in both directions. What 1 and 2 mean is from the description of the format.
- **`f4 view` ends with a segmentation fault on `llvmpipe` in large places** (`SanctuaryExt`, `DLC01Lair01`), also without this change: it needs more than the 65,530 areas of memory that Linux allows a program. With `sysctl vm.max_map_count=1048576` Sanctuary is drawn. Cards with memory of their own were not tried.
- The comment at `ParticleData::aspect` in `f4-formats` says "height as a part of the width". It is the width as a part of the height.

## Rows of the ledger

```
cargo xtask mark ported "f4_render::effect_pass::sprites::Sprites::corners crates/f4-oracle/tests/layers/effects.rs::corners_of_particles_match" 0x141d24ad0 0x141bd3270 0x141bd3460
cargo xtask mark ported "f4_render::effect_pass::sprites::DistanceFade::at crates/f4-oracle/tests/layers/effects.rs::corners_of_particles_match" 0x141bb7110
cargo xtask mark ported "f4_render::effect_pass::sprites::Sprites::squares crates/f4-oracle/tests/drawing/particles.rs::particles_look_as_computed" 0x141d18450
cargo xtask mark generated "" 0x141bd31a0 0x141d2f3e0
```

7 rows are not `todo` any more. `DetermineTechniqueID` (0x1427cb800), `GetRenderPasses` (0x1427cae10), `SetupMaterial` (0x142885b20) and `SetupGeometry` (0x142886600 and 0x1427cab60) stay `todo`: particles are in, but each does more that is not ported.

## Slices that should follow

1. Point 2 of PROGRESS.md, with the order of turned systems above.
2. Looks of effects that change with time.
3. Looks that only a mesh has for the other effects: `Look::of_mesh` can do it, and `Painter::add_effect` has to ask for it.
4. `f4_scene::mesh` should list the particle systems that one can see, with their places that turn. `view/clouds.rs` goes through the nodes itself now, as that crate belonged to nobody in this task.

## Checked against the skill rust-port

In its version of 1 January 2027 with the house style: `own-`, `err-`, `num-`, `type-`, `api-`, `pat-`, `name-`, `doc-`, `mem-`, `perf-`, `test-`, `unsafe-`, `lint-`, `proj-` and `anti-`.

- Repaired: `Painter::add_particles` and the test of pictures did too much in one function each.
- Left aside, `num-cast-try-from`: colors become bytes as Rust does it and not as x86 does, see the row for CHANGES.md.
- Left aside, `num-float-compare`: the corners are compared with a tolerance, as they have 11 binary digits and the game's sines are approximations.
- Left aside, `mem-reuse-collections`: the corners of each picture are in a new list. The buffers on the graphics card are new as well, as for all effects, and that was not measured on a card.
