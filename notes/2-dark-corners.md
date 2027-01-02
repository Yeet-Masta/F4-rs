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
| More than 15 flares in one picture | The others flicker with another light | They are not drawn | Nobody |

## Tests

`crates/f4-oracle/tests/corners/`, 22 tests. With the executable: constants, sizes, groups of threads and the order of steps; places of up to 24 lights over up to 8 pictures; constants of a flare; all constants of screens; rectangles of glass; mixing looks. With the shaders on `llvmpipe`: each pixel of dark corners against a computation from the published method, over three pictures; each pixel of a flare that goes behind a wall and comes back; the color of pixels under each thing that lies over a picture.

MEASURED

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

MARKS
