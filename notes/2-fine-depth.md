# 2-fine-depth: depths so fine that signs no longer fight with their walls (R12)

Depths of the picture are 1 at the near limit and 0 far away now, in `Depth32FloatStencil8`. A sign 0.01 units before its wall is whole at all distances that were tried, up to 10,000 units.

Begins at `claude/2-train11`. No new dependency. Graphics cards need one more ability of `wgpu`, `DEPTH32FLOAT_STENCIL8`, which is in `f4_render::NEEDED`.

## What there is

| Where | What it does |
|---|---|
| `f4_render::depths` (new) | The one place that knows which way depths go: the format, the value where there is nothing, `NEARER_OR_SAME`, `BEHIND`, `BEHIND_OR_SAME`, the lead of decals, the part of the depths that the world has (0 to 0.99), and the factors that give a corner its depth |
| `shader::translate_for_picture` | Translates a shader of the game that draws into the picture or reads its depths. `translate` stays as it was, for shadows, whole screens and the comparison with Microsoft's compiler |
| `FrameBuffer` | Also has the factors for depths, in place 14 of the constants for corners. The game uses the places up to 13 |

**Who draws the player's own hands later** gives them the viewport from 0.99 to 1. Shaders of the game go on seeing them from 0 to 0.01.

**Who adds a pass** takes its comparison from `depths` and its shaders from `translate_for_picture`, with the slot of the depths if the shader for pixels reads them. Shaders of our own have to write and read depths as in `mark_pass/moving.rs`.

## Decisions

- **The depth comes from the distance.** The fourth number of a corner's place is the distance, and the depth is `near * (far - distance) / (far - near)`, before the card divides by the distance. A script compared how the game's shaders for corners compute both numbers, in all groups that draw into the picture: 859 multiply the same numbers with two rows that follow each other, 27 copy the third number into the fourth, and 6 for sprites add up all four numbers of a corner in the same way. The other 5 cover the whole screen and are not used.
- **Those that copy it draw the sky**, which the game puts at the far limit. The translation sees at run time that both numbers are the same, and gives them 0. So no pass has to say which kind its shader is.
- **Pictures without a perspective** have 1 as the fourth number. They get `w - z`, which is as fine as they can have it. So does a `FrameBuffer` that nobody has set yet.
- **Cubes around lamps** get `w - z` too, as their shader only has one matrix. They only mark which pixels a lamp may reach.
- **Shaders of the game read `1 - depth`**, which is as coarse as what they had. Their places are as exact as before, and no better.
- **Decals lead by what they lead by in the game**: three steps of the game's depths, `3 / 2^24`, added in the shader for corners, and 0.4 times the slope as before. That is 0.01 units at 1,000 and 1.2 at 10,000. I had tried the constant of the card's own bias first. Against rounding alone, 3 steps of it are enough together with the slope, and without it 16 were not quite enough close to the camera. But its steps are parts of the distance: for the game's 1.2 units at 10,000 it takes about 2,000. They also depend on the nearest corner of a triangle, so long decals that begin at the camera would shine through things far away. What is added in the shader has neither fault.
- **Things that move** are compared with what one sees by their own distance, and not by that from their own depth, so that a wrong depth shows. They may be off by 0.1 units and a thousandth of the distance. A third part, for the steps of depths far away, is not needed any more.

## Proof

`crates/f4-oracle/tests/drawing/fine_depth.rs`, on `llvmpipe`, about 8 seconds in debug. It is there and not in `f4-render`, as it draws with the game's shaders, which only tests in `f4-oracle` can read.

| Test | What it shows |
|---|---|
| `signs_are_before_their_walls` | A square 0.01 units before a larger one, both turned by 45 degrees, at the place of the sign in the world, from 40 directions up to 75 degrees beside the front, and the wall drawn last |
| `decals_are_before_their_walls` | Decals in the plane of a wall, with the same and with another place in the world, from 30 to 20,000 units. At 10,000 also half a unit inside of the wall, as in the game. What is 2 units behind it is hidden |
| `depths_say_how_far_away_things_are` | The distance of each pixel, computed from its depth, and by hand from the plane: within a millionth for ours. Computed as the game does, within 0.00007 at 10,000 |
| `pixels_see_the_depths_of_the_game`, `corners_get_our_depths` in `shader.rs`, and two in `depths.rs` | The same without the game, so that CI runs it |
| `every_shader_can_be_translated` | Now checks the other translation too, for all 2,013 shaders |

Pixels of the sign that showed the wall, of about 25,000 at each distance:

| Distance | 500 | 1,300 | 2,100 | 3,500 | 6,000 | 10,000 |
|---|---:|---:|---:|---:|---:|---:|
| Before | 0 | 3,067 | 6,100 | 18,329 | 14,291 | 17,439 |
| Now | 0 | 0 | 0 | 0 | 0 | 0 |

The pictures of the tests `drawing` and `corners` before and after, byte for byte: 957 of 1,057 are the same, among them all with water, fog, effects, particles, grass, cut limbs and the sky. 1,686 of 5.3 million pixels differ:

| What | Pixels | Why |
|---|---:|---|
| Light of lamps and the sun | 1,651 | Places are computed from depths that round in another way. Nearly all differ by the last bit of a color with 5 or 6 of them. One pixel is at the edge of a shadow and changed sides |
| Dark corners | 24 | One step of 256 |
| Marks | 11 | One step of 256 |

The brief asks for the same numbers to 0.0001 for fog, corners, lights, water and soft effects. The images with light have too few bits to show that, so this was measured on the distances that go into them, which is the third test above.

**The sign itself**, with `f4 view` and all textures of the game on `llvmpipe`, from the five places of `sign.py`:

| Distance | 1,300 | 1,700 | 2,100 | 2,700 | 3,500 |
|---|---|---|---|---|---|
| Before | whole | whole | stripes at one edge | gone | whole |
| Now | whole | whole | whole | whole | whole |

From 162 to 495 of 921,600 pixels differ by more than 12 steps in these pictures. At 1,300, 2,100 and 3,500 units I looked at the five places where most of them are: all are edges where two surfaces meet, such as letters, branches and far houses.

With all textures, lavapipe ends with a fault in this cell, before and now: it needs more mappings of memory than Linux allows. `sysctl -w vm.max_map_count=4000000` helps.

## Cost

On `llvmpipe`, 1280 by 720, 40 walls one behind the other and then light with four lamps, the middle of 25 runs, twice: drawing 39.2 ms before and 39.7 now, light 37.0 and 38.8. A graphics card was not measured.

Memory: 4 bytes for each pixel before. Now it is 8 where cards keep both parts together, and 5 where they do not. At 1920 by 1080 that is 8 MB more at most.

## Planted errors

Each was built, and `drawing` and `corners` ran without the three tests that only look for shaders.

Found 17 of 18: depths from 0 to 1 instead of 0.99; decals without their lead; the bias of decals the wrong way; the depth from the third number, as it was; effects, water, marks, light, corners and flares that read our depths as they are; boxes of marks that are before things; light where there is nothing; cubes of lamps with the game's depth; things that move, with the game's depth, with corners that are not turned around, and without any tolerance; and the next two, which at first nothing found:

- The sky at its distance instead of the far limit. `suns_are_counted_where_nothing_hides_them` now also has a sun that is closer than the wall.
- Our distance of what things that move hide behind, computed from a wrong depth. Both sides of the comparison had the same mistake, so the shader takes its own distance from the card now.

Not found by pictures: a shader for pixels that gets the depth of its own place as it is. Only three of the game's for clear surfaces use it. `pixels_see_the_depths_of_the_game` checks the text of the translation for it, in CI too.

## Not tested

- Any graphics card. `tools/checking/sign.py` on the owner's computer is still to be done.
- `shader_results` needs wine. It uses `translate`, whose text is the same as before but for how the place of a pixel is written.
- The player's own hands, which nobody draws yet.
- Distances beyond 10,000 units for the sign. Decals were tried up to 20,000, and depths up to 100,000.
- What a shader of the game reads beyond the edge of the depths: 0 was the nearest there and is the farthest now. It can only matter for corners in pictures whose size does not divide evenly.

## For the records

Row for `CHANGES.md`:

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Signs, posters and all else that hangs close before a wall, seen from afar | Fight with the wall: the no smoking sign of a Red Rocket station has stripes of it from 1,300 units on, and is gone beyond 2,100. Depths have steps that grow with the square of the distance | Are whole as far as one sees them. Depths are 1 near the camera and 0 far away, with steps that are a fixed part of the distance | Everybody, outside | `signs_are_before_their_walls` in `crates/f4-oracle/tests/drawing/fine_depth.rs` |

For `DECISIONS.md`: "Light skips pixels where there is nothing" still holds, but the passes compare with "less" now, through `depths::BEHIND`. Empty pixels are exactly 0, so no card can round them.

No `mark` commands: no function of the original was ported.

## What should follow

- `2-smooth-edges` translates more shaders that read depths, for focus and smooth edges. Whoever joins the two has to give these `translate_for_picture` with their slot. They compile without it, and are wrong then.
- Shaders of our own that compute places from depths can read them directly, without `1 - depth`, and are then finer than the game's.
