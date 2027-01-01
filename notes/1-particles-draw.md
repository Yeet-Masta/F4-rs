# 1-particles-draw: smoke, steam and dust in `f4 view` and `f4 walk`

**New dependency of `f4-render`: `half`**, which HANDOFF.md section 4 names and `f4-scene` has already. Corners keep their places in numbers of 16 bits.

## Done

- `f4_render::effect_pass::Sprites` makes four corners for each particle as a camera sees it, the farthest first, with its color, frame and how much of its life is over. It fades near the camera and far away.
- `Technique` knows particles, their frames, and particles that reflect light where a texture says so. 226 of the 1,370 systems in the meshes do that.
- **`Look::of_mesh`: a look without a material file.** 1,365 of the 1,370 systems have none, and say all about their look in the mesh. This was not in the list of PROGRESS.md.
- `f4 view` and `f4 walk` show the systems that run by themselves (`view/clouds.rs`). A single picture lets 10 seconds go by first, in steps of 1/30 s; a walk starts from there and goes on with its own time. What is random starts from the same number each time, so that a picture is the same each time.
- Outside, the wind is that of the weather (`view/scene.rs`), and 0 in rooms, as in `TES::UpdateCellAnimations`.

## Proof

| What | How | Test |
|---|---|---|
| Corners: place, color, frame, age and order | The game's `PackDynamicParticleData` for 5,000 made-up clouds of up to 19 particles and cameras, also with particles that stand still | `corners_of_particles_match` in `tests/layers/effects.rs` |
| The choice of the shader | The game's `GetRenderPasses`, `GetVertexShaderID` and `GetPixelShaderID`, for 5,000 random looks, of which half are particles | `techniques_match`, there |
| The numbers that shaders get, and the rectangles of the frames | The game's `SetupMaterial` and `SetupGeometry`, 5,000 random looks | `constants_match`, there |
| The look that a mesh gives its particles, and the shader for it | The game loads 847 systems of real meshes, and its own objects are compared with ours | `particles_of_meshes_have_the_same_look`, there |
| The picture | On `llvmpipe`: computed colors and places, near over far, not seen behind a wall, turned, lit by a lamp, each quarter of the texture where it belongs | `particles_look_as_computed` in `tests/drawing/particles.rs` |
| Shaders for all | All 1,370 systems need 71 looks, and each can be drawn | `all_particles_have_their_shaders`, there |

Planted errors: see the end.

Three pictures of rooms and one of Sanctuary were looked at, beside those without particles: steam rises from a vent in `WarehouseIndustrialMachines`, things in front of it stay in front, and a place where all steam is behind a wall looks the same to the pixel.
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
| Colors of particles below 0 or above 1 | Keeps the lowest byte, so that 1.5 becomes 0.49 | Takes the nearest of 0 and 1 | Nobody: no emitter and no color of the owner's meshes is outside | `colors_end_where_screens_do` in `crates/f4-render/src/effect_pass/sprites.rs` |

And under "Found, and not changed yet", to be fixed with point 2 of PROGRESS.md, as it is in the same function:

| What | Why it waits |
|---|---|
| `PackDynamicParticleData` sorts particles by a direction in the world, but their places are in the space of their system. If this is turned, they are drawn in a wrong order | It is ported as it is, and the comment at `depth` in `Sprites::corners` says so. The fix is to turn `forward` with `to_space`; the test then has to compare turned systems without their order |

## Not done and not tested

- **Nothing was compared with the running game** (oracle D).
- Looks that change with time (`BSEffectShaderPropertyFloatController` and `...ColorController`) stay as they start. 302 of the 1,370 systems have one, as other effects do.
- Systems under a node that turns to the camera do not turn, as `System::new` takes fixed places. Particles that only editors would show by the name of their node are shown.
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
