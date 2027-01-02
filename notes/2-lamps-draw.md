# 2-lamps-draw: lamps drawn as the game chooses them (R7b)

No new dependency. Built on `claude/2-train9`, which has `2-lamps`.

## Result

| Point of the brief | What it does now |
|---|---|
| 1. Lamps with shadows | Stay until 200,000 units away (`reach::SHADOW_DISTANCE`), in what is chosen and in the shader |
| 2. `Lamp::sphere`, `is_near`, `shadow_size` | Gone, for `bound`, `is_in_view` and `shadow_image_size` |
| 3. `layer::near_lamps`, `WaterPass::LAMPS` | Gone, for `lamps_on` with the limits of `reach` |
| 4. Lamps that the camera does not see | Are not drawn and cost no images. Images leave out things that they cannot show: what a cone does not see, and what is behind a half |
| 5. Flickering | `f4::view::lamps::PlacedLamp` keeps a `Flicker` for each placed lamp, and `Around::go_on` updates it each frame, if its cell is attached |
| 6. Sharper shadows of the sun | `LightPass::draw` takes `focus::Casters`: what throws the usual shadows, and a `Subject` for each who has a sharper one. **The viewer names nobody yet**, as there is no body of the player |

**The sharper shadows, in short.** The images of the sun leave these people out. The sun is drawn without the light from all sides. Then each person gets an image, in the place of the sun's first one, and a shader multiplies the light in a long box behind them by how much is left. The light from all sides comes after that, and then the lamps, whose shadows these people throw like anybody else.

**What one sees.** Panes, smoke and fog do not glow any more beside lamps with shadows. In Vault 81 two dirty panes were the brightest thing in the picture, and now one sees through them.

## What the viewer has to call

- **Each frame, for the lamps:** nothing more. `Around::go_on` and then `Around::lamps`, as `Viewer::draw` does.
- **For sharper shadows**, once the player has a body (and people in a talk): collect who with `Focused::new(MOST)`, or `MOST_IN_TALKS` while the camera shows a talk, as `Main::SetupShadowFocus` does: the player if they can be seen; in a talk then who speaks, who listens, and the others by distance until `fMaxFocusShadowMapDistance`, without children. Then give `LightPass::draw` a `Casters`, with the `Caster`s of each in a `Subject` and **not** in `usual`. An iterator of `Caster`s still works and means that nobody has a sharper shadow.

## What it costs

`f4 walk ... by` without a window, 1280 by 720, in release, on `llvmpipe` with 4 processors, so the graphics card is the processor too. 12 pictures in three directions from where visitors stand. Images and draws are those for shadows, in the picture that has the most.

| Place | Lamps, with shadows | Images and draws before | After | Processor, half below | Whole, half below |
|---|---:|---:|---:|---:|---:|
| Museum in Concord (36 pictures) | 285, 3 | 3, 514 | 0, 0 | 29.7 to 10.7 ms | 284 to 210 ms |
| Dunwich Borers | 225, 14 | 5, 6,352 | 2, 907 | 34.5 to 12.7 ms | 357 to 251 ms |
| Vault 114 | 302, 21 | 11, 9,603 | 10, 2,075 | 84.6 to 49.1 ms | 973 to 810 ms |
| Mayoral shelter | 213, 24 | 6, 1,752 | 7, 2,161 | 21.9 to 12.1 ms | 579 to 608 ms |
| Vault 111 | 817, 8 | 3, 1,491 | 13, 916 | 61.7 to 29.5 ms | 867 to 730 ms |
| Vault 81 | 494, 5 | 2, 3,570 | 3, 1,197 | 76.0 to 34.3 ms | 614 to 526 ms |
| House before the war, outside | 23, 1 | 3, 1,034 | 3, 841 | 23.6 to 22.5 ms | 804 to 741 ms |
| Corvega plant, outside | 228, 0 | 2, 2,350 | 2, 2,350 | 164 to 143 ms | 958 to 1,000 ms |

One run each, with few pictures, so a difference of a tenth says nothing. The last row has the same work before and after.

**The longer distance alone**, with all other changes: compared with an end at 3,000 units.

| Place | Images and draws until 3,000 | Until 200,000 | Processor | Whole |
|---|---:|---:|---:|---:|
| Vault 111 | 3, 268 | 13, 916 | 28.3 to 29.5 ms | 686 to 730 ms |
| Vault 114 | 9, 1,998 | 10, 2,075 | 48.9 to 49.1 ms | 787 to 810 ms |
| Mayoral shelter | 6, 970 | 7, 2,161 | 9.2 to 12.1 ms | 525 to 608 ms |

So it costs up to ten more images, and about 3 ms of the processor where it costs most. Leaving out what nobody sees saves more than that. Rooms (`RoomLamps`) will save more.

## Proof

| Test | What it compares |
|---|---|
| `lights`: `sharper_shadows_know_the_same` (new) | The game's `UpdateCameraFocused`, `ComputeProjection` and `SetupGeometry` for 3,000 random people: where the image is, the size of a pixel, what the image shows, where shadows end, and the box that gets darker |
| `lights`: `constants_match` | The same as before, with the new end of shadows |
| `lamps` (11 tests) | What is chosen, as in `2-lamps` |
| `drawing`: `lamps_with_shadows_shine_far_away` (new) | A wall 8,000 units away. Before, neither lamp was drawn there. Now what is beside the shadow is as bright as with a lamp without one |
| `drawing`: `sharper_shadows_are_where_the_others_are` (new) | Each pixel of a wall with the line to the sun: six kinds of things, two people at once, and one beside things with the usual shadow |
| `drawing`: `sharper_shadows_are_sharper` (new) | Less than two thirds of the pixels at edges are neither dark nor light |
| `drawing`: `sharper_shadows_only_take_the_light_of_the_sun` (new) | The darkest place has all the light from all sides. Lamps throw the same shadows of these people, also at night |
| `drawing`: `what_is_not_solid_gets_the_lamps_of_the_game` (new) | A lamp with a shadow does not change a pane and an effect. Of seven lamps, both get the ones that `lamps_on` names |
| `drawing`: `lamps_throw_shadows`, `far_lamps_use_smaller_images`, `the_sun_throws_shadows` | As before |
| Without the game | `far_lamps_with_shadows_are_gone` (moved to `light/reach.rs`), `lamps_behind_the_camera_cost_nothing`, `only_lamps_that_flicker_change` |

### Planted errors

25, one at a time, with the tests without the game, `lights`, `lamps`, and those of `drawing` for lamps, shadows, clear things, effects and water. 24 are found.

- **Reach:** the old end of 3,000 in what is chosen, and in the shader; lamps behind the camera.
- **Images for lamps:** a cone that leaves out what it sees, halves swapped, halves without what reaches over their border, and a sphere that moves with the scale of the lamp.
- **Clear things, effects and water:** all lamps, one too few on clear things and on effects, and one or none on water.
- **Sharper shadows:** light that is added or replaced and not multiplied, light from all sides too early or not at all, no shadows of lamps for these people, only the first person, and five numbers of the shader and the box.
- **Flicker** that is not shown.
- **Missed at first:** effects with one lamp, as the nearest of four is then right as well. Now the test also draws with one lamp less.
- **Missed, without effect:** five lamps on effects, as the shader has room for four.

## Decisions

- **`Casters` instead of one more argument**: every caller of `LightPass::draw` stays as it is.
- **`Focus` has a `SunPart`** and no camera and size of its own, as it is used in the same way.
- **The light from all sides is only drawn apart if somebody has a sharper shadow**, as in the original. Otherwise it stays in the shader of the sun, which is one pass less.
- **Flickering has its own random numbers** (`Around`), which touch nothing that is saved. The original takes them from those of the whole game.
- **A paused picture does not flicker**, as no time goes by.
- **Clear things still get six lamps at most**: the game chooses up to 15, and its shader has room for the first six.

## Files outside of the brief

- `crates/f4/src/view/lamps.rs` (new), and about 20 lines in `cells.rs` and one in `view.rs`.
- `screen_pass.rs`: `Area::Shaded`, which multiplies. `water_pass.rs`, `forward_pass/draw.rs`, `effect_pass/draw.rs`: the calls of `lamps_on`.
- Tests that used what is gone: `lamps.rs`, `lights/main.rs`, `layers/water.rs`, `drawing/shadows.rs`. The new ones need the helpers of `drawing` and `lights`, so they are `drawing/drawn_lamps.rs` and `lights/focus.rs`, and not a program of their own.

## Changes for the shared files

- `CHANGES.md`, row "Lamps with a shadow and a cone that never fade": its test is in `crates/f4-render/src/light/reach.rs` now. No new row.
- `DECISIONS.md`: "Shadows have the values of a game without settings files" says "shadows up to 3,000 units away". That only holds for the sun; lamps have 200,000. "Cones that never fade are on" names `Lamp::is_near`, which is `Lamp::is_in_view` now.
- `PROGRESS.md`: "What draws the picture does not use it yet" of `2-lamps` is done, but for rooms and the people with sharper shadows.

## Ledger

`cargo xtask mark -` with three rows of `bsshader`: `0x1428d95a0` and `0x1428d9650` are `ported`, and `0x1428d9510` is `generated`. `DeferredLightsImpl` (`0x1428529b0`) stays `todo`: beams of light, the light that follows people, and lamps that only change the light from all sides are missing. So does `Main::SetupShadowFocus` (`0x140d3dc10`), which needs the player and the camera of a talk.

## Not tested, and open

- No picture was compared with one of the running game.
- That the images of the sun leave people with sharper shadows out, how the pass multiplies, and the order of the passes were read in `DeferredLightsImpl` and not compared, as they need a graphics device.
- On a real graphics card nothing was measured.
- The two tests of the viewer with the real game (`f4`, `view::tests`) pass one after the other, in 7.5 minutes on `llvmpipe`. Side by side they need more than the 15 GB of this machine, and the system ends them. `f4 view` needs `vm.max_map_count` above its usual value outside.
- `drawing` takes 117 s in debug on 4 processors, of which the older tests are the most.
- Lamps without shadows that the camera sees nothing of behind walls are still drawn: that needs rooms.

## Slices that should follow

1. Who has sharper shadows: `SetupShadowFocus`, once the player has a body in the picture.
2. `RoomLamps` in the viewer, with the rooms of `2-view-visibility`.
3. Lamps that only change the light from all sides (39 placed ones).
