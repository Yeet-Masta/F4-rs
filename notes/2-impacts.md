# 2-impacts: marks and sparks (G13)

What one sees and hears where something hits, decals, and effects that last for a time. Nothing is drawn or played yet: this slice chooses, places, cuts and counts. What drawing needs is below.

No new dependency. `f4-gameplay` now uses `f4-core` and `glam`, and the tests `half`, which the workspace had already.

## What there is

| Module | What it does |
|---|---|
| `f4_gameplay::impact` | Which impact a set has for a material (or the nearest one above it), where the effect points, which of the two sounds is heard |
| `impact::blow` | Which set and which material count when somebody is hit: weapon, fists, shield, bashes, limbs |
| `impact::step` | Gait, sets of the shoes, tags of the animation, from how far steps show an effect |
| `impact::collision` | Loud or soft, the pause before the same two materials sound again, which sound gives way to a nearer one |
| `f4_scene::decals` | Size, turn and picture of a decal, as it was hit |
| `decals::marks` | Decals on walls and things: how many, how near to each other, which goes first, how they fade |
| `decals::skin` | Decals on bodies: the triangles cut out of the mesh in its pose, with their place in the picture, and which decal goes first |
| `decals::spray` | Drops that fly off somebody who bleeds, and the marks that they leave |
| `f4_scene::temporary` | How long effects last, and how they follow what they hang on |
| `temporary::{blood, debris, glow, ground}` | Blood on weapons, pieces of broken things, shaders of magic that fade in and out, meshes that bend to the ground |

## Proof

All against the game's own functions in the process (C1), in `crates/f4-oracle/tests/impacts/`, 19 tests. Together they take 13 seconds in debug.

| Test | What was compared |
|---|---|
| `choice::impacts_of_all_materials_match` | 371 sets with each of 156 materials: 52,923 impacts, and none where the game has none |
| `choice::effects_of_all_impacts_match`, `directions_of_effects_match` | `PlayImpactEffect` for 863 impacts, 5 times each: ray, place and direction of the effect, and 886 decals |
| `blows::blows_match` | 23,034 blows with random arms |
| `steps::*` | 33,080 steps with 42 sets and 35 tags; distances |
| `sounds::*` | 78,582 collisions; slots for sounds, with 6,308 refused and 3,085 too far away |
| `marks::old_decals_give_way_as_in_the_game` | 3,000 decals with each of two limits; which are refused, which go, how they fade |
| `marks::decals_near_a_thing_match` | 20,000 pairs, 3,929 of them near |
| `skin::decals_on_bodies_are_cut_as_in_the_game` | A sample of 81 shapes with 324 decals: all 120,786 triangles are the same |
| `skin::old_decals_on_skin_give_way_as_in_the_game` | 4,000 frames with up to 119 decals at once |
| `spray::drops_match` | 1,725 drops that landed |
| `temporary::*` | 70 shaders in 27,339 steps, blood, debris, 95 meshes that move, followers, the ground |

Numbers are equal to the last bit, or else the test gives the reason for its tolerance beside it: places that the game turns into meters and back, its faster sine, and matrices that it inverts as a whole.

**All meshes:** `F4_ALL_DECALS=1` runs the cuts over every body, creature and piece of clothes: 3,110 shapes, 12,440 decals, 4,561,423 triangles in 38 seconds.
14 triangles differ. Each of them has a corner where the last bit of a number decides whether it is in. Meshes of newer versions, which the game refuses too, are left out.

**Planted errors:** 26, and the tests found all of them. In the choice: parents of materials not asked, effects from behind that bounce, a blocked bash without the shield, the bare arm taken for the limb, sprinting before sneaking, sets that count twice, a loud sound without the soft one in its place, a pause that is a millisecond short, the wrong sound that gives way, a ray that starts too late.
In the looks: the turn of decals, which decal gives way, how long they fade, the room between them, their size on skin, triangles that reach across a decal, the limit for edges, swapped quarters, which decal on skin fades, drops that fall at once, blood that fades too early, the count of debris, the least speed of fading, glows that were covered, bones that turn the other way, and the time of a mesh from its root only.

## Not tested

- Nothing was seen or heard, as nothing is drawn or played.
- Read only, without a comparison: `can_have_decals`, `Marks::remove_from_cell`, taking a lasting decal away, and making a new `Spray`. The ledger says so.
- The poses for cuts on skin are random turns of the bones, not animations.
- `Marks::remove_near` and the test whether a triangle is in the picture are as rough as in the original: they also take some that are just beside it.

## Decisions

- The choice is in `f4-gameplay` and the looks are in `f4-scene`. They do not know each other. `f4-game` will join them: it asks for the impact, then gives it to `decals::look` and `Decal::of_effect`.
- Decals on walls are boxes and not meshes, as in the original. Decals on skin are triangles, because a box would slide over somebody who moves. They keep the numbers of the corners of the mesh, so they move with its bones.
- Cuts are made on the processor. The original can also do it on the graphics card, with the same result by design. That was not compared.
- Decals on skin are half as wide as on walls. It looks like an oversight, but all data was made with it, so it stays.
- Things are known by a key that the caller chooses (`Marks<K>`, `SkinMarks<K>`, `Debris<K>`), so nothing here holds meshes or references.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| The picture of a decal on skin | Uses the rotation the wrong way round, which skews the picture, and turns it anew for each mesh of a body | The picture is straight, and goes on from one mesh to the next | Blood and holes on bodies | `pictures_are_not_skewed` in `crates/f4-scene/src/decals/skin.rs` |
| Decals of effects that scripts play on somebody | Go to the far side, as the direction has the wrong sign | Are where the effect is | Scripts with `PlayImpactEffect` on people | None against the game |
| How far decals on things that move are from each other | Compares a place in the world with one on the thing, so that the distance hardly ever counts | Compares both on the thing | Fewer holes on top of each other on doors and the like | `decals_on_things_that_move_keep_their_distance` in `crates/f4-scene/src/decals/marks.rs` |
| The last triangle of a decal on skin | Seems to be left out when it is drawn. This was only read | Is there | Nobody, as far as known | None |

## What drawing needs (the next slice)

**Decals on walls:** for each of `Marks::iter`, a box with `place`, `rotation` and `size`; its z axis goes into the surface.
- The box is projected on the depth of what is behind it, and writes into the buffers for color, normals and gloss before the light.
- It needs the textures 0, 1, 3, 4 and 7 of the set from `decals::look`, the `quarter` of the picture, and from the record: parallax with its steps, color, and the flags for blending, multiplying and holes.
- Decals with `on` move with that thing. They must not show on what stands before or behind it; the original marks the thing's pixels with the stencil for that.
- How much is seen comes with each decal from `iter`.

**Decals on skin:** each `Cut` is a mesh with the bones of the one under it. It is drawn with the effect shader and alpha blending, over what is there. Its strength comes from `SkinMarks::iter`.

**Glows:** `Shine` has the colors, strengths and the size of holes for the shader that lies over somebody.

**Sizes of buffers:** as many boxes as `Limits::most`. Cuts are worth a limit on how many are made in a frame: the original makes two.

## What comes in as plain data

| What | From |
|---|---|
| The corners of a mesh in its pose (`Pose`) | 2-view-animations |
| Weapon, fists and shield of somebody (`Arms`) | 2-weapons-made, and equipment |
| Hits, their material and speed | Physics |
| Blood and material of a limb | The race and its body parts |
| How far a sound is heard, and whether it repeats | `f4-audio` |
| Height and slope of the ground | `f4_scene::land` |

## For the ledger

Commands were run with `cargo xtask mark -`. The `ported` rows name the function that took over and its test.

`generated`: 223 rows of the files of this slice, chosen by name: destructors, factories and their start-up code, `GetRTTI` and `GetType`, and members of `BSTArray`, `BSTScatterTable`, `BSTBTree`, `NiPointer` and the lock-free queue. The whole list was read by name, and the code of 56.
This sample showed that `ConditionalRemove` has real conditions in it, so those stay `todo`, as do the lambdas.

Left as `todo`, although they are in the files of the brief:
- Saving and loading decals and effects.
- `RemoveAllDecals`, `RemoveAllDecalsFrom3D`, the nodes that hold decals in the scene, and how light falls on decals (`UpdateDecalLighting`).
- `RemoveStaticDecalsIntersecting` has a second form for boxes, which is not here. The one for spheres is `Marks::remove_near`; its row stays open until both are.
- `BGSImpactManager::DoFootstepFX`, the place of a foot on the ground, and playing sounds: they need a scene, physics and audio.
- `KnockAreaEffect`: people around a blast who stagger.
- `IsValidDecalImpact`: which things take no decals.
- Rain and snow that fade (`BSTempEffectSPG`) belong to 2-weather.
- Setting up `BSTerrainEffect` and `BSTempEffectParticle` with a model.

## Slices that should follow

1. Drawing decals and glows, as above.
2. Joining it in `f4-game`: a hit from physics becomes an impact, an effect, a decal and a sound.
3. Blood of a race and of limbs, and decals of projectiles and explosions.
4. Saving lasting decals.
