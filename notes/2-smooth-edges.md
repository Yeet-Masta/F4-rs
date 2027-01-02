# 2-smooth-edges: smooth edges, blur, focus, and what bends the picture

Branch `claude/2-smooth-edges`, begun at `claude/2-dark-corners` (#150), which it takes in. No new dependency.

## What is there

| File in `crates/f4-render/src/finish_pass` | Does |
|---|---|
| `smooth.rs` | Smooth edges over several pictures (TAA, as the game has it by default) or in each alone (FXAA). `History` is all that a picture keeps for the next one |
| `smooth/sky.rs` | Writes how the sky has moved. Solid things say it themselves |
| `focus.rs` | Depth of field without bokeh, blur away from a point, and seeing everything twice |
| `focus/blur.rs` | Blurs a whole picture by 1 to 7 pixels in a quarter of its size |
| `focus/bokeh.rs` | Depth of field with six-sided spots of light |
| `bend.rs` | Bends the picture behind hot air, glass, and somebody with a Stealth Boy |
| `../finish_pass.rs` | `FinishPass::draw` also comes in two halves, `light` and `colors`, as blur and bending belong between them. `forget` lets the eye get used to the light of another place at once |

Whoever asks for none of it gets the picture from before, to the pixel.

## What `crates/f4/src/view/` has to do in each picture

This slice may not touch the view, so **nothing calls these passes yet**. Steps 1 to 5 were tried in `canvas.rs` and gave the numbers below; they are about 20 lines. That was with train 11 in.

**Keep** in `Canvas`: a `SmoothPass`, a `History` (`default()`), and a `Smoothing` from `Smoothing::from_setting` with the value of `sAntiAliasing:Display` (`TAA` if there is none).

**Each picture:**

1. If nothing connects it with the last one, `history.forget()` and `finish.forget()`. That is: the first picture, after loading, after a door or a jump to another place, when a cut in a scene moves the camera, and if none was drawn for a while. Another size of the window needs nothing. `shot.is_first` says this today.
2. `let frame = history.begin(&still, size, smoothing)` with the frame that the view makes today, and `self.frame.set(&queue, &frame)`. `size` is that of the image to draw into.
3. **Draw everything with `&frame.view` from here on**, also what is sorted, culled or bent. That camera shakes by less than a pixel. If one pass takes the old `view`, its things tremble. What is not drawn (sounds, aiming, which cells are near) takes the old one.
4. After `GeometryPass::draw`: `smooth.move_sky(&mut commands, targets, &frame)`.
5. At the end, `let shown = smooth.draw(&mut commands, &mut history, &shown, targets)?`. Menus come after that.

```rust
if shot.is_first {
    self.history.forget();
    self.finish.forget();
}
let still = Frame { wetness, rain, ..Frame::still(view, moment.fog) };
let size = [self.lit.image.width(), self.lit.image.height()];
let frame = self.history.begin(&still, size, self.smoothing);
self.frame.set(&self.queue, &frame);
let view = &frame.view;
let shot = &Shot { view, ..*shot };
// ... geometry ...
self.smooth.move_sky(&mut commands, targets, &frame);
// ... light, sky, water, what one can see through ...
let picture = self.finish.light(&mut commands, &lit.image, (&finish, passed))?;
let picture = self.bend.draw(&mut commands, picture, &targets.depth, shot.view, &bending)?;
let picture = self.focus.draw(&mut commands, picture, &targets.depth, (&change, &now))?;
let shown = self.finish.colors(&mut commands, &picture, colors)?;
let shown = self.smooth.draw(&mut commands, &mut self.history, &shown, targets)?;
let shown = self.bokeh.draw(&mut commands, &shown, &targets.depth, (&change.focus, &now))?;
```

Without blur and bending, `finish.draw` stays as it is.

**Also:**

- **Things that move.** `GeometryPass::prepare` takes two poses, now and in the last picture. The view gives the same one twice. Then somebody who walks says that they stand still, and gets a faint trail. Keep each moving thing's place and bones for one picture, and give them as the second pose. The first picture of a thing has no other pose than its own.
- **Water.** The game's water marks its pixels in the last part of the image of materials (`images[3]`): 2 of 255, or 3 for the other kind. `WaterPass` does not write it, so waves near the camera leave a faint trail. In a test they are 3.2 of 255 away from the picture before with the mark, and 8.9 without it.
- **Menus.** With the pause menu or a workbench open, the game turns smoothing off: pass `Smoothing::Off`. For the Pip-Boy in power armor and for examining things, it takes `Smoothing::OverTimeInMenu`.
- **Focus.** Call `BokehPass::draw` only if `Sharp::has_focus` and `Sharp::has_bokeh` are on. `FocusPass::draw` looks at them itself and leaves focus to the other pass if `has_bokeh` is on.
- **What blurs.** `Change` of `2-dark-corners` has all numbers. Whoever runs effects (`IMAD`) fills it. `Moment` wants the camera, the hour, and the fog of water if the camera is in it. `focus::around` finds the center of blur that goes away from a thing.
- **What bends.** Meshes with `Look::BENDS` belong to `BendPass::prepare`, and no other pass draws them if they have `REFRACTION`. Things with `TEMPORARY_REFRACTION` are hidden for now: a Stealth Boy gives it to all parts of a body. The texture of directions is the one that has the color of other things. Surfaces bend less when they are far away: `Look::fade` goes from 1 to 0 between `fRefractionLODFadeStart` and `fRefractionLODFadeEnd` (`LightingShader`, 0.025 and 0.03).

The order of effects in the game: light, bending, focus without bokeh, blur from a point, blur of everything, double vision, V.A.T.S., a color over everything, the table of colors, FXAA or TAA, bokeh.

## How much it flickers

Bursts of five pictures, `hold 0.017 W` between them. A pixel counts if its brightness goes up and down again, or down and up, by more than 25 of 255.

### In Sanctuary

`f4 walk` in release with steps 1 to 5 in `canvas.rs`, 1280 by 720, on `llvmpipe`. Somebody stands in the street and walks in eight directions:

| Direction | Off | TAA | FXAA |
|---:|---:|---:|---:|
| 0° | 250,340 | 182,396 | 233,038 |
| 45° | 125,117 | 67,680 | 117,222 |
| 90° | 152,740 | 98,864 | 145,859 |
| 135° | 193,397 | 117,383 | 181,191 |
| 180° | 148,047 | 81,768 | 136,732 |
| 225° | 116,073 | 52,576 | 109,206 |
| 270° | 150,788 | 81,115 | 141,663 |
| 315° | 234,199 | 145,188 | 215,718 |

TAA takes away 27 to 55 of 100, FXAA 5 to 8. Steps are not equally long in each run, as they depend on how long a picture takes: an earlier run had 37 to 56. What is left is mostly grass and ground right before the camera, which moves by many pixels from one picture to the next. Two things that one could see are gone: white specks on roofs, and branches and wires that come and go in pieces. These counts are larger than others may get, as any up and down among the five pictures counts.

### In a made-up place

A fence of bars that are 0.4 to 2 pixels wide, and leaves with holes, 256 by 256 pixels:

| Walking | Off | TAA | FXAA |
|---|---:|---:|---:|
| ahead | 301 | 194 | 1,407 |
| ahead and to the side | 1,353 | 394 | 4,035 |
| to the side | 3,423 | 380 | 5,546 |

FXAA makes it worse here: it finds other edges in each picture. Against a picture in which each pixel is the mean of 64 places, TAA is 5.1 of 255 away on average, and 6.3 without it.

An edge that stands still does not come to rest completely. It gets up to 31 of 155 brighter and darker over the eight places of the camera. That is the game's: its weights say so, and they are the same to the bit.

## Time

On `llvmpipe`, which draws on 4 cores of a processor, for 1024 by 1024 pixels in release. It only says how they compare; a graphics card is many times faster.

| What | Time |
|---|---:|
| FXAA | 12 ms |
| TAA, with the movement of the sky | 16 to 22 ms |
| Blur of everything | 23 ms |
| Blur away from a point, with 5 pixels for each | 15 ms |
| Seeing twice | 6 to 8 ms |
| Spots of light (bokeh), with everything out of focus | 79 to 91 ms |
| Bending, for one thing | 14 ms |

Depth of field without bokeh was not measured; it blurs as much as the blur of everything, and mixes once more. What is not asked for costs nothing.

## Decisions

- **The first picture after a jump is not smoothed.** The game takes whatever it has from before. Here, the same shader hears that each pixel was outside of the last picture, and leaves it as it is.
- **The sky's movement has its own pass.** The game's shaders for the sky write it. Ours only draw color, and `sky_pass.rs` belongs to another slice.
- **Blur above 7 counts as 7.** The game has seven shaders and would take the one after them, which does something else.
- **Blur of movement is not there, as in the game.** The game has an effect with that name, and the shader that ships with it gives each pixel its own color back: a test shows it on pixels. A real one would be new work, and a decision for the owner. All it needs (movement of each pixel) is in `Targets::images[5]`.
- **Depth of field uses one shader** where the game has a quicker one if only what is far away is soft. Both give the same picture.
- **Images for blur** have 10 bits for each color, as in the game.
- **Bending gives no tint.** The game sets one, but its shader only uses it where an image has a certain fourth part, and that image has three.
- **No blur under double vision.** The shader could do it; the game never sets how strong.
- **What bends uses the shaking camera**, as all else, or its borders would tremble.

## Rows for CHANGES.md

| What | In the original | Here | Who notices |
|---|---|---|---|
| First picture after a jump | Smoothed with what was there before the jump | Not smoothed, and the next ones are | Nobody: one picture |
| Blur stronger than 7 | Takes a shader for something else | The same as 7 | Only mods that ask for it |

## Ledger

88 rows of `bsshader`, all with `cargo xtask mark - < marks.tsv`: 38 `ported`, 35 `dropped` and 15 `generated`. None of them is in `reports/picked.tsv`. `0x142b4eee0` has changed its path, as `focus::shares` took over from `finish_pass::spread`.

These stay `todo`:

- `ImageSpaceEffectDepthOfFieldSplitScreen` (10): for a camera half in water. It needs a mask that water draws.
- `ImageSpaceEffectWaterDisplacement` (10): drops on the picture after coming out of water.
- `ImageSpaceEffectUpsampleDynamicResolution` (6): draws fewer pixels when it is slow. It is off.

Others outside of this slice that `History` does the work of, for whoever owns them: `0x141d22a10`, `0x141d22af0`, `0x141d22bd0`, `0x141d23130`, `0x142857300`, and for bending `0x14282e820`.

## Tests

`crates/f4-oracle/tests/smooth_edges/`, 33 tests. With the executable: places of the camera, what it remembers, all constants, sizes, and the order of steps, for random settings, cameras and sizes. With the shaders on `llvmpipe`: pixels of made-up places that must have a certain color.

### Planted errors

47 were planted, one after the other. 39 were found at once, and eight were missed. Six of those led to better tests: which image marks water, which of three shaders blurs away from a point, where a mesh has the strength of bending (surfaces and effects), which shader has a limit for it, and that some things hide what bends behind them. The other two change nothing that one could see: blur with a shader for more pixels, whose shares are all 0, and the direction of what does not bend.

## Not tested

- On a graphics card, and next to the running game.
- Looks of places and effects of the game (`IMGS`, `IMAD`), and its meshes that bend: only made-up ones were drawn.
- People who walk, with their last poses: only squares that move were.
- Blur, focus and bending in the real world. Only TAA and FXAA were drawn there.

## Slices that should follow

1. **Connect it** in `crates/f4/src/view/`, with the steps above. TAA first: that is what one sees most.
2. **Last poses** of whatever moves.
3. **Water marks its pixels**, and draws the mask for a camera half in it. Then `DepthOfFieldSplitScreen`.
4. **Drops on the picture** (`WaterDisplacement`).
5. **Fewer pixels when it is slow** (`UpsampleDynamicResolution`), if somebody needs it. The constants already have a place for it.
6. **Real blur of movement**, if the owner wants one.
