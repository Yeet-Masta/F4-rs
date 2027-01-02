# 2-decals-draw: marks of hits and glows, drawn (R10)

What `f4_scene::decals` and `f4_scene::temporary` choose is drawn now: marks on walls and on things that move, marks on skin, and what magic lays over somebody. `f4 view` shows some with `--hits <impact>`.

`f4` now uses `half`, which the workspace had already. No other new dependency.

## What there is

| In `f4_render::mark_pass` | What it does |
|---|---|
| `MarkPass::draw` | Draws boxes into the images for color, direction and gloss, after the geometry pass and before the light. The game's compute shader finds out where the boxes are, and its composite shader puts the pictures on what is in them |
| `Moving` | Something that moves, with its meshes and poses. The pass gives each such thing with marks a number in the stencil, and all others one in common. So marks stay on their own thing |
| `Look`, `Relief`, `Slot` | How marks look: whether they darken, how deep they look, their textures |
| `light_from_lamps` | Where the light comes from that throws shadows in a deep mark in a room |
| `skin::mesh`, `skin::look` | The mesh and look of a mark on skin. `EffectPass` draws it, with the pose of the mesh below |
| `glow::GlowPass` | What lies over somebody: color, edges, holes that grow, palettes. It gives a `Layer`, as effects do |
| `glow::blend` | The factors of an `EFSH` record as the passes want them |

In `f4`: `view/marks.rs` looks for surfaces in seven directions and puts a mark on each. The lines in `view.rs`, `canvas.rs`, `draw.rs`, `library.rs` and `main.rs` are few.

## For whoever joins it with the game

Each frame, after `GeometryPass::draw` and before `LightPass::draw`:

1. For each of `Marks::iter`, a `Mark` with `place`, `rotation`, `size` and `quarter as u8` of its decal, and how visible it is. `on` is the number of its thing in the list of `Moving`.
2. `light` is the direction of the sun outside, and `light_from_lamps` in rooms. Only marks with a `Relief` that has shadows use it.
3. The list of `Moving` has **everything that moves or has bones**, also without marks. Otherwise marks on a wall are also on somebody who stands before it. What no mark comes close to costs next to nothing.
4. Marks with the same `Material` that follow each other are drawn at once.

For each of `SkinMarks::iter`: make `skin::mesh` from `cut.corners` and `cut.triangles` once, then each frame `EffectPass::prepare` with `skin::look(layout, visibility)` and the pose of the body.

For a glow: `glow::Look` takes `fill`, `fill_scale`, `edge`, `texture_offset` and `hole_size` from `Shine`, and the rest from `EffectShader`: `Kind::from_bits_truncate(flags)`, `blend(blend[0], blend[2])`, `edge_falloff` and `texture_scale`. `Pose::place` has to be that of the mesh, also if it has bones: the shader finds the edges with it. With `SKIN_ONLY` and `NO_WEAPONS` the caller chooses the meshes.

## Proof

`crates/f4-oracle/tests/drawing/marks.rs` and the two files beside it: 12 tests that need the game or its files, in 3 seconds together in debug. `f4_render` has 5 new tests without the game, and `f4` has 5.

| Test | Oracle | What it shows |
|---|---|---|
| `shaders_learn_where_marks_are` | C1 | `ComputeShaderDecalsInput::Set` for 2,000 random marks, on walls and on things: the same bits |
| `shadows_in_rooms_are_those_of_the_closest_lamp` | C1 | `GetWorldLightDirForDecal` for 2,000 rooms with up to 7 lamps |
| `shaders_learn_how_marks_look` | C1 | `SetupDecalGeometry` for 2,000 looks: numbers of the shaders, constants, textures and how colors mix |
| `glows_match` | C1 | `GetRenderPasses` and `SetupGeometry` for 2,000 random glows on random surfaces: shader, constants, textures |
| `factors_of_glows_match` | C1 | `ResetEffectShaderData` for all 121 pairs of factors |
| `marks_on_skin_look_as_in_the_game` | C1 | The game makes a mark on a real body: flags, blending, and all numbers of its material |
| `marks_fall_on_what_is_in_their_box` | `llvmpipe` | Computed colors and gloss, a quarter of a picture, a mark that darkens, and boxes that end before the wall or begin behind it |
| `later_marks_are_over_earlier_ones` | `llvmpipe` | Order, and 75 marks at once |
| `marks_stay_on_what_moves` | `llvmpipe` | A thing with a mark in two places, turned and larger. A mark on the wall behind it is neither on the thing nor on somebody with bones, and that of the thing is not on the wall. Each pixel that is not at an edge is compared |
| `deep_marks_have_their_shaders` | `llvmpipe` | Deep marks with and without shadows, dry and wet |
| `marks_on_skin_go_along_with_bones` | `llvmpipe` | Computed colors on a mesh that bones bend |
| `glows_are_over_what_they_are_on` | `llvmpipe` | Computed colors of fill and edges, and holes |

**Pictures** of a vault with holes of bullets in concrete and metal, and with blood of an insect, were looked at. They are on the right surfaces, have the right size, and those in concrete look deep.

**Planted errors**: 45, one at a time, such as boxes seen from the wrong side, no stencil, one bone of four, the farthest lamp, wrong factors, or the wrong bit for a shader. 44 are found.

- Six were missed at first, and the tests became better: the scale of a thing, more than 64 marks in sight, a mark whose middle is outside the picture, a thing that is partly hidden, where hits face in `f4 view`, and the eye for glows on bodies.
- The last of these had hidden a real mistake: the edges of glows on bodies were in the wrong places.
- Missed still: another `DECAL_BIAS` for glows. Glows have the same corners as what is below them, so a picture of a flat surface is the same.

## Not tested

- No picture of the original was compared with ours.
- Glows were only seen in the test, not on somebody, as nobody is drawn in this branch.
- The light that falls on lit glows (`IS_LIT`): the game sets no numbers for lamps here, and neither do we. One sees no difference then, but the original may have left numbers of the last effect.
- The 7 lamps of a room in the test. The original looks at 8 at most, and we at all.
- Shadows in rooms for a mark on something that moves: the original asks for the lamps near that thing, and we ask for those near the mark.
- Speed on a graphics card.

## Decisions

- **Only the far sides of boxes are drawn**, where something is in front of them. The original draws the near sides unless the camera may be in the box. The picture is the same, and no test for the camera is needed.
- **Marks are drawn in the order in which they came.** The original sorts them by the addresses of their textures, so that it can draw many at once, and which of two marks is on top is then chance.
- **The stencil is written by the pass itself** and only for what is close to a mark. The original writes it with every thing that it draws. The pass draws such things again and keeps the pixels that are as far away as what one sees there, so holes stay holes.
- Things without own marks have a number too. In the original they count as walls, so that marks of the wall behind are on them.
- Marks on skin multiply, and do not mix as `notes/2-impacts.md` says: the game sets the factors "nothing" and "color of the source".
- Glows with the flag for alpha are sorted with what one can see through. All others are drawn before, as in the original.
- `depth_test` of `EFSH` is not used: the original keeps it and then always draws what is not behind something.

## What is wrong elsewhere

- `f4_scene::temporary::glow::Shine::hole_size` says that there is a hole where the texture is **darker** than this. It is the other way around: the shader leaves out what is **more solid** than this. The number itself is right.
- `f4_scene::decals::skin`: that decals on skin are alpha blended, see above. Only the note says so.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Marks that darken what they are on | Multiplies also where the surface faces, its gloss and its reflections, so that light on them is wrong | Only the color is multiplied | One kind of blood on walls | `marks_fall_on_what_is_in_their_box` in `crates/f4-oracle/tests/drawing/marks.rs` |
| Marks on something that is larger or smaller than its mesh | Forgets the size when it moves them back, so that they are beside their place | Are where the hit was | Hits on things that were placed with another scale | `marks_stay_on_what_moves`, the same file |
| Which of two marks is on top | The one whose textures have the lower address | The newer one | Places with many hits | `later_marks_are_over_earlier_ones`, the same file |
| Marks of walls on what stands before them | On everything that has no marks of its own and no bones | On the wall only | Things that were thrown in front of a wall | `marks_stay_on_what_moves`, the same file |
| Dark edges of glows (`DARK_EDGE`) | The power of a negative number, which is none | The color keeps its sign | No record of the game has them. Mods can | `dark_edges_stay_dark` in `crates/f4-render/src/mark_pass/glow.rs` |

## For the ledger

These are done: 10 functions are ported and 19 dropped.

```bash
cargo xtask mark ported "f4_render::mark_pass::boxes::placement crates/f4-oracle/tests/drawing/marks/game.rs::shaders_learn_where_marks_are" 0x1428598a0
cargo xtask mark ported "f4_render::mark_pass::boxes::pixel_geometry crates/f4-oracle/tests/drawing/marks/game.rs::shaders_learn_how_marks_look" 0x142877750
cargo xtask mark ported "f4_render::mark_pass::boxes::light_from_lamps crates/f4-oracle/tests/drawing/marks/game.rs::shadows_in_rooms_are_those_of_the_closest_lamp" 0x1428518b0
cargo xtask mark ported "f4_render::mark_pass::boxes::MarkPass::draw crates/f4-oracle/tests/drawing/marks.rs::marks_fall_on_what_is_in_their_box" 0x142851bd0 0x142852590 0x1428527c0 0x142857f70
cargo xtask mark ported "f4_render::mark_pass::boxes::MarkPass::new crates/f4-oracle/tests/drawing/marks.rs::marks_fall_on_what_is_in_their_box" 0x142860300
cargo xtask mark ported "f4_render::mark_pass::boxes::MarkPass::draw crates/f4-oracle/tests/drawing/marks.rs::marks_stay_on_what_moves" 0x140182c10
cargo xtask mark ported "f4_render::mark_pass::glow::pixel_geometry crates/f4-oracle/tests/drawing/marks/game.rs::glows_match" 0x142887f70
cargo xtask mark dropped "marks are drawn in the order in which they came" 0x1428517f0 0x142857ec0
cargo xtask mark dropped "textures are on the graphics card before a mark is drawn" 0x142852520
cargo xtask mark dropped "the numbers of things in the stencil are given anew for each picture" 0x140183ac0 0x140183b50 0x1427cf860
cargo xtask mark dropped "the buffers for marks are made for each picture and freed by wgpu" 0x1428dd770 0x1428dd880 0x1428dd8a0 0x1428dd920 0x1428dd950 0x1428dd9a0 0x142b4c260 0x142c097c0
cargo xtask mark dropped "shaders are not loaded again, and wgpu frees them" 0x142860370 0x142860390
cargo xtask mark dropped "marks on skin are cut on the processor, in f4_scene::decals::skin" 0x1428604b0 0x142860520 0x142860540
```

Left as `todo`: `GetRenderPasses` and `BSEffectShader::SetupGeometry`, of which this slice has only the part for glows, and `ResetEffectShaderData`, whose other numbers are in `f4_scene::temporary::glow`.

## Slices that should follow

1. Joining it in `f4-game`, as above: hits of bullets, blood on bodies, and glows of magic effects.
2. Reflections of what is around in marks: the shader can do it, but no record of the game has a texture for it, and the light pass has no reflections yet. `pixel_geometry` says where the number goes.
3. Marks in the first person, such as blood on the player's hands.
