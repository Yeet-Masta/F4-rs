# 2-dark-corners: dark corners, flares, and what lies over the picture

Branch `claude/2-dark-corners`, begun at `claude/2-train9`. No new dependency.

## What is there

| File in `crates/f4-render/src/finish_pass` | Does |
|---|---|
| `corners.rs` | Ambient occlusion as the original has it on (`bSAOEnable`): five compute shaders of the game, in half the size, mixed with the last picture, and blurred |
| `flares.rs` | Flares of a lens: which light has which of 15 places, how much one sees of it over four pictures, and the pictures of each flare |
| `screens.rs` | The screen of the Pip-Boy, what glows in V.A.T.S. and in workshops, and chosen parts at a workbench |
| `screens/glass.rs` | Menus on glass (the displays over the world and in power armor): shadow, glow, and laying them over a picture |
| `screens/look.rs` | Looks of places (`IMGS`) that turn into others, and effects (`IMAD`) that change them. All that the original's `ImageSpaceData` does |
| `screens/shapes.rs` | Draws shapes with the game's shaders for corners and pixels |
| `../finish_pass.rs` | `Covers`: the color that effects fade to, and the one that a menu lays over everything |

Everything is off or clear by default: who does not ask for it gets the picture from before, to the pixel.

## What has to be connected

This slice may not touch `light.rs`, `lib.rs` and `f4 view`, so **nothing calls these passes yet**. It is little work, in this order:

1. **Dark corners.** `CornerPass::draw` after the geometry pass and its decals, before `LightPass::draw`. Its image goes to the last shader of `light.rs` (`composite`): number `0x268` in place of `0x68`, with the image in slot 9 and a sampler that reads between pixels, as the image has half the size. Red there is a factor for all light of a surface, before fog. Without an image (`None`), the shader `0x68` stays. The angle is a random number from 0 to half a turn for each picture.
2. **The device.** `to_the_sides` has groups of 972 threads and `up_and_down` of 552. `card.rs` asks for the limits of the adapter, which is enough; `wgpu`'s own defaults (256) are not.
3. **Flares.** `FlarePass::draw` after all that one can see through, as the original does at the end of `DrawWorld::Forward`, with a `FlareLight` for the sun and each lamp whose record names a `LENS`. `FlareLight` wants the color, place and radius of a lamp, its beam, and a key that stays the same from picture to picture. For the sun it wants its place seen from the camera, how much of it is not behind clouds, and the color that the weather gives its flares (`2-weather`). Textures come from `LensSprite::texture`, and `Habits::from_bits` takes its `flags`, of which `light.rs` in `f4-forms` says that nothing is known to use them: the first bit turns a picture, the second lets it shrink.
4. **Fading.** Set `FinishPass::covers` before `FinishPass::draw`.
5. **Effects (`IMAD`).** Who runs them evaluates their keys at a time, gives `Mix` the numbers, and takes `Look::finish` and `Change::fade` out. `Change` also has blur, double vision, focus and blur by movement for `2-smooth-edges`.
6. **Glass and Pip-Boy.** They want a picture of a menu with clear ground, and for glass the rectangles in which a menu shows something. The values of `Monitor` over time are those of the original's `OldScreenEffectControl` (`src/shared/misc`), which is not ported.

`f4-render::NEEDED` needs nothing more: distances have 32 bits, which not every card can smooth, so the shader reads between four pixels itself.

## What the brief names and what it turned out to be

- **Damage** has no pass of its own here. It is an effect (`IMAD`): `Mix`, and `Covers::fade`. The marks of a hit (`ImageSpaceEffectGetHit`) and blood on the screen belong to `2-smooth-edges` and to splatter.
- **Fading to black** is two things. Effects fade in the same shader that makes colors from light, before the table of colors. Menus (`FaderMenu`) lay a color over that, and the table exchanges that as well.
- **Scopes** have no pass either. `ScopeMenu` is a movie that lies over the picture; on the way there, the screen fades to black and back, and the scope's effect (`IMAD` of the weapon's zoom) begins.
- **Letterbox** is never on: nothing in the executable names the switch to set it, and it begins as off. What would happen is known: the picture gets a smaller viewport and the rest is black. Nothing was written for it.

## Beams of light through fog

The original uses Nvidia's library (`bVolumetricLightingEnable`), which draws the volume of each shadow with divided triangles. `wgpu` has no such stage, and HANDOFF.md leaves the library out. What would stand in for it:

- In an image of half or a quarter of the size, walk from the camera to each pixel in 16 to 32 steps, which begin at another place in each pixel. At each step, look into the image of the sun's shadows, which `shadow_pass` has already, and add what the record `GDRY` says: how much air scatters, in which color, and how much of it goes on in the same direction.
- Blur that where it is equally far away, as the corners are, and add it to the light after all that one can see through. The original adds it a little later, after flares and after heat that bends the picture.
- The record gives all numbers. Sizes and steps are free, so the look has to be compared with the running game.

`ImageSpaceEffectVLS` (an older way, off) and `ImageSpaceEffectSunbeams` (`bUseSunbeams`, off) stay `todo`. Sunbeams would be quick: two passes that smear what is bright around the sun.

## Decisions

- **Compute shaders, as in the original.** It also has the same five steps as shaders for pixels, in full size. They are off, and only the command `ToggleSAO` turns them on. See "Slices that should follow".
- **Nobody is without a place by mistake.** With more than 15 flares at once, the original draws those without a place by how much one sees of another light. Here they are not drawn.
- **A third is a third.** The original counts the newest of three pictures as 0.34 and the others as 0.33.
- **No history before the first picture.** The original begins with whatever is in the image. Here, it is white and far away, which changes nothing.
- **Glass is cleared before each picture.** The original clears only where menus are, to save time.

Two shaders of the original cannot draw at all: `ISMap` and `ISNoise...`. Their shaders for corners give no place (`SV_Position`) to the next stage. `ImageSpaceEffectMap` and `ImageSpaceEffectNoise` are `dropped` for that reason. Maps of the surroundings use `ISLocalMap`, which is in slice 25.

## Rows for CHANGES.md

| What | In the original | Here | Who notices |
|---|---|---|---|
| More than 15 flares in one picture | The others show as much as one sees of another light | They are not drawn | Hardly anybody: it needs 16 lamps with flares in view |

## Tests

`crates/f4-oracle/tests/corners/`, 26 tests. With the executable: constants, sizes, groups of threads and the order of steps; places of up to 24 lights over up to 8 pictures; constants of a flare; all constants of screens; rectangles of glass; mixing looks. With the shaders on `llvmpipe`: each pixel of dark corners against a computation from the published method, over three pictures; each pixel of a flare that goes behind a wall and comes back; the color of pixels under each thing that lies over a picture.

### Time

On `llvmpipe`, which draws on 4 cores of a processor, for 1024 by 1024 pixels in release. It only says how they compare; a graphics card is many times faster.

| What | Time |
|---|---:|
| Dark corners | 34 ms |
| Glass over the whole picture | 20 ms |
| Screen of the Pip-Boy | 38 ms |
| What is chosen in V.A.T.S. | 22 ms |
| Chosen parts at a workbench | 62 ms |

Flares cost what their pictures cover. A color over the picture is one more read and write of each pixel; fading costs nothing more, as it is in the shader that runs anyway.

### Planted errors

55 were planted, one after the other. 45 were found at once. Ten were missed at first, and each of them led to a better test: how corners move with the picture, near things before the first picture, the smallest images of distances, which half of a picture a light is in, 15 lights at once, repeated lines, the wider rectangles for blur, and laying over what is there. All 55 are found now.

## Not tested

- On a graphics card, and next to the running game.
- What `LENS`, `IMGS` and `IMAD` records of the game look like: only made-up ones were drawn.
- The glow around chosen parts when some are chosen and others not, its lines, and the thing that turns while the game loads: their numbers are compared, their pixels are not.
- How menus mix with what is under the glass: the original takes that from the mesh of the display (`NiAlphaProperty`). `lay_over` mixes by opacity, which is a guess.

## Slices that should follow

1. **Connect it** (above), when `2-lamps-draw` is merged. Small.
2. **Corners in full size** (`ToggleSAO`): `ImageSpaceEffectScalableAmbientObscurance` and the two `Activate...` of the other, 8 rows, five shaders for pixels (groups 122 to 126). Small.
3. **Beams through fog** (above), with `ImageSpaceEffectVLS` and `ImageSpaceEffectSunbeams`, 17 rows.
4. **`OldScreenEffectControl`**: bursts, flickering and the bar of old monitors over time, 2 functions, for the Pip-Boy and V.A.T.S.
5. Shader objects of slice 25 whose passes are here now: their rows are still `todo`, as that slice owns them.

## Records

145 rows of slices 22 and 24 are closed: 50 `ported`, 61 `dropped`, 18 `crate`, 16 `generated`. 25 stay `todo`: 8 for corners in full size, 6 for sunbeams, 11 for the older beams (`VLS`).

```bash
cargo xtask mark ported "f4_render::finish_pass::flares::FlarePass::new crates/f4-oracle/tests/corners/pictures.rs::flares_fade_behind_things" 0x1428185f0 0x142819f40 0x14281a100
cargo xtask mark ported "f4_render::finish_pass::flares::FlarePass::draw crates/f4-oracle/tests/corners/pictures.rs::flares_fade_behind_things" 0x1428189b0 0x1428192e0 0x142819de0 0x14281a180
cargo xtask mark ported "f4_render::finish_pass::flares::Row::arrange crates/f4-oracle/tests/corners/flares.rs::lights_are_looked_for" 0x142818b80
cargo xtask mark ported "f4_render::finish_pass::flares::FlareLight::shown crates/f4-oracle/tests/corners/flares.rs::sprites_look_the_same" 0x142819560
cargo xtask mark ported "f4_render::finish_pass::flares::sprite crates/f4-oracle/tests/corners/flares.rs::sprites_look_the_same" 0x142819b10
cargo xtask mark dropped "whoever makes the scene loads the textures of flares, and f4_render::finish_pass::flares::Sprite has them ready" 0x142818510 0x14281a770
cargo xtask mark dropped "each pipeline of wgpu has its own state, so nothing has to be put back" 0x14281a010 0x1428d75e0
cargo xtask mark generated "" 0x142819450 0x14282c290 0x14282ca00 0x142833a40 0x142833a80 0x14286b0f0 0x142890090 0x1428900d0 0x142895e70 0x142895eb0 0x1428a0de0 0x1428a0e10 0x1428c8290 0x1428ce190 0x1428d6810 0x142b4fc80
cargo xtask mark dropped "does nothing" 0x14281a490 0x14281a4a0 0x142834060 0x1428343b0 0x142890a80 0x1428964b0 0x1428a1060 0x1428d65d0 0x1428ce4d0
cargo xtask mark ported "f4_render::finish_pass::corners::CornerPass::new crates/f4-oracle/tests/corners/pictures.rs::corners_look_as_computed" 0x14286b020 0x14286b320
cargo xtask mark ported "f4_render::finish_pass::corners::corners crates/f4-oracle/tests/corners/main.rs::corners_are_as_dark" 0x14286c140
cargo xtask mark ported "f4_render::finish_pass::corners::CornerPass::draw crates/f4-oracle/tests/corners/main.rs::corners_take_the_same_steps" 0x14286c600
cargo xtask mark ported "f4_render::finish_pass::corners::CornerPass::draw crates/f4-oracle/tests/corners/pictures.rs::corners_look_as_computed" 0x14286c540 0x14286c570
cargo xtask mark dropped "only says whether steps may run beside drawing, which wgpu decides" 0x14286d8a0
cargo xtask mark dropped "another way to dark corners, which only DrawWorld::ImagespaceAO draws, and nothing calls that. The command ToggleAO only turns its switch" 0x142869ef0 0x142869f20 0x142869f90 0x14286a720 0x14286ab50 0x14286ac00
cargo xtask mark ported "f4_render::finish_pass::screens::look::Look::default crates/f4-oracle/tests/corners/screens.rs::looks_begin_the_same" 0x14284c680
cargo xtask mark ported "f4_render::finish_pass::screens::look::Look::plus crates/f4-oracle/tests/corners/screens.rs::looks_mix_the_same" 0x14284c700
cargo xtask mark ported "f4_render::finish_pass::screens::look::Look::toward crates/f4-oracle/tests/corners/screens.rs::looks_mix_the_same" 0x14284c8d0
cargo xtask mark ported "f4_render::finish_pass::screens::look::Mix::new crates/f4-oracle/tests/corners/screens.rs::effects_change_looks_the_same" 0x14284cb20 0x14284cb60
cargo xtask mark ported "f4_render::finish_pass::screens::look::Mix::finish crates/f4-oracle/tests/corners/screens.rs::effects_change_looks_the_same" 0x14284cc30
cargo xtask mark ported "f4_render::finish_pass::screens::look::Mix::scale crates/f4-oracle/tests/corners/screens.rs::effects_change_looks_the_same" 0x14284cd30
cargo xtask mark ported "f4_render::finish_pass::screens::look::Mix::add crates/f4-oracle/tests/corners/screens.rs::effects_change_looks_the_same" 0x14284cf90
cargo xtask mark ported "f4_render::finish_pass::screens::look::Mix::add_vignette crates/f4-oracle/tests/corners/screens.rs::effects_change_looks_the_same" 0x14284d0d0
cargo xtask mark ported "f4_render::finish_pass::FinishPass::new crates/f4-oracle/tests/corners/overlays.rs::pictures_fade_to_a_color" 0x1428a0e80
cargo xtask mark ported "f4_render::finish_pass::FinishPass::draw crates/f4-oracle/tests/corners/screens.rs::colors_cover_the_same" 0x1428a0ff0
cargo xtask mark ported "f4_render::finish_pass::screens::ScreenEffects::new crates/f4-oracle/tests/corners/overlays.rs::targets_glow" 0x142833b20
cargo xtask mark ported "f4_render::finish_pass::screens::targets crates/f4-oracle/tests/corners/screens.rs::targets_have_the_same_look" 0x142833f00 0x142834070 0x1428340f0 0x142834180
cargo xtask mark ported "f4_render::finish_pass::screens::ScreenEffects::new crates/f4-oracle/tests/corners/overlays.rs::chosen_parts_glow" 0x1428901d0
cargo xtask mark ported "f4_render::finish_pass::screens::parts crates/f4-oracle/tests/corners/screens.rs::chosen_parts_glow_the_same" 0x1428906b0
cargo xtask mark ported "f4_render::finish_pass::screens::ScreenEffects::new crates/f4-oracle/tests/corners/overlays.rs::pip_boys_have_lines" 0x142895fe0
cargo xtask mark ported "f4_render::finish_pass::screens::pip_boy crates/f4-oracle/tests/corners/screens.rs::pip_boys_have_the_same_screen" 0x142896320
cargo xtask mark ported "f4_render::finish_pass::screens::glass::GlassPass::new crates/f4-oracle/tests/corners/overlays.rs::menus_lie_on_glass" 0x1428d65e0 0x1428d68c0 0x1428d6a30
cargo xtask mark ported "f4_render::finish_pass::screens::glass::GlassPass::draw crates/f4-oracle/tests/corners/overlays.rs::menus_lie_on_glass" 0x1428d6bc0
cargo xtask mark ported "f4_render::finish_pass::screens::glass::shrink crates/f4-oracle/tests/corners/screens.rs::glass_is_blurred_the_same" 0x1428d6e60
cargo xtask mark ported "f4_render::finish_pass::screens::glass::shapes crates/f4-oracle/tests/corners/screens.rs::glass_is_in_the_same_places" 0x1428d6ff0
cargo xtask mark ported "f4_render::finish_pass::screens::glass::GlassPass::lay_over crates/f4-oracle/tests/corners/overlays.rs::menus_lie_on_glass" 0x1428d7370 0x1428d7660
cargo xtask mark dropped "its shader for corners says no place for them, so Direct3D 11 draws nothing with it. Maps of the surroundings have another shader" 0x1428d4e00 0x1428d4e30 0x1428d4ea0 0x1428d4fe0 0x1428d50b0
cargo xtask mark dropped "its shaders for corners say no place for them, so Direct3D 11 draws nothing with it, and nothing ever sets its numbers, which stay 0" 0x1428d50c0 0x1428d5270 0x1428d5360 0x1428d5590 0x1428d5870 0x1428d59b0 0x1428d6490 0x1428d64b0
cargo xtask mark ported "f4_render::screen_pass::ScreenPass::new crates/f4-oracle/tests/corners/overlays.rs::targets_glow" 0x1428c8150
cargo xtask mark ported "f4_render::screen_pass::ScreenPass::draw crates/f4-oracle/tests/corners/overlays.rs::targets_glow" 0x1428c83d0 0x1428c8520 0x1428c8b30
cargo xtask mark ported "f4_render::finish_pass::corners::Computation::run crates/f4-oracle/tests/corners/pictures.rs::corners_look_as_computed" 0x1428c8980 0x1428c8d90
cargo xtask mark dropped "each pipeline of wgpu has its own state and resources, so nothing has to be put back" 0x1428c8490 0x1428c8920
cargo xtask mark dropped "f4_formats::shader::read_shaders reads all shaders at once, and they stay" 0x1428c8b00 0x1428c8fb0 0x1428c8fd0
cargo xtask mark dropped "a name for tools of the developers" 0x1428c8b10
cargo xtask mark crate "wgpu" 0x1428c9120 0x1428cd920 0x1428cd940 0x1428cd980 0x1428cd9a0 0x1428cda50 0x1428cda60 0x1428cda90 0x1428cdab0 0x1428cdac0 0x1428cdad0 0x1428cdbd0 0x1428cdcb0 0x1428cdd90 0x1428cded0 0x1428cdfb0 0x1428ce4e0 0x1428ce5d0
cargo xtask mark dropped "the numbers for a shader are an array that a function gives back, and f4_render::resources::Constants puts them where it wants them" 0x1401e0c80 0x14282c200 0x14282c2f0 0x14282c3e0 0x14282c420 0x14282c460 0x14282c4a0 0x14282c4d0
cargo xtask mark dropped "each pass is a type of its own here, whose draw names the images that its steps read and write" 0x1428ce0b0 0x1428ce3a0 0x1428ce670 0x1428ce7e0 0x1428ce830 0x1428ce990 0x1428ceaf0 0x1428cedd0 0x1428cee80 0x1428cef40 0x1428cf010 0x1428cf0e0 0x1428cf2d0 0x1428cf3b0
```
