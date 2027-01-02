# 2-dismember: limbs that come off

No new dependency, and no shared type is changed. Nothing was missing in `f4_formats::nif`.

## What is there

All of it is in `f4_scene::limbs`, as plain data without a renderer, physics or the running game.

- **`segments`**: `ShownSegments` keeps which segments of a skinned mesh (`BSSubIndexTriShape`) and which of their parts are shown, and gives the triangles to draw as ranges. `Slot` says what a part is for: a place where clothes are worn (30 to 61),
  the end of a limb that came off (100), the end of the body (101), the wound of a crippled limb (102), or the arm around a Pip-Boy (160).
- **`worn`**: which parts of skin, clothes and armor are shown under what else is worn, for the own arms in first person, and for a Pip-Boy. Everything of a lost limb is hidden, also of armor.
- **`swap`**: limbs that come off as they are in the mesh: heads, and the limbs of insects and synths. `sever` gives the shape of the limb and hides it on the body, `burst` leaves nothing of it. Both show the right ends. `show_gore` and `heal` are for crippled limbs.
- **`cut`**: arms and legs of people and most animals are cut between two joints. `find` gives the place that the meshes allow next to the hit, `Cut::plane` the plane, `sides` what becomes of each part, `pieces` which new shapes appear, `Flesh` how the end looks.
- **`bones`**: the small skeleton that a cut limb gets.
- **`fate`**: which limbs a deadly hit breaks, and how, also for explosions, for Bloody Mess, and for weapons that insist on something.
- **`lost`**: what is written down about an actor, as it is in saves.
- **`wound`**: explosions, pieces, marks and textures of a body part, or else of its race; what its blood counts as; where effects are, and how fast limbs fly.

`limbs.rs` has the names of the bits in `BodyPartNumbers::flags`, which were unknown so far, except for 2 and 4, which are about reactions to hits.

## Proof

`crates/f4-oracle/tests/limbs/`, profiles `exe plugins base meshes`. All of it takes 26 s in debug on 4 cores. The game loads the meshes and the records itself, and runs its own functions on them.

| Test | Compared |
|---|---|
| `the_same_triangles_are_drawn` | All 15,390 shapes with segments of people, creatures, clothes and armor, each with 30 random steps: show and hide segments and parts, gore, wounds. After each, the ranges of triangles and the state of each part |
| `limbs_come_off_the_same` | The same shapes lose all their limbs in random order: 8,230 come off and 6,228 burst. Triangles of the body and of the limb |
| `the_same_is_covered` | The same shapes with 4 random outfits each, with lost limbs, a Pip-Boy or first person |
| `cuts_are_the_same` | All segments of these shapes with each bone of their `.ssf` file: the nearest place for a cut, and what the game would tell its shader about each part |
| `limbs_are_cut_where_they_are_hit` | 14,900 hits on all 58 kinds of bodies. The owner's parts have no limits for cuts, so half of them got made-up ones |
| `the_same_limbs_break` | 3,000 hits on each of the 58 kinds of bodies, with random settings, abilities, chances and limbs that are off. Also that as many dice were thrown |
| `the_same_limbs_can_come_off` | All 26 kinds of limbs |
| `the_same_bones_go_with_a_limb` | All skeletons (`skeleton.nif`), each with 60 random limbs: bones, their places, and bodies for physics |
| `the_same_is_written_down` | 3,000 actors who lose up to 11 limbs, with outfits that change |
| `the_same_effects_appear` | All 110 races, each with 6 kinds of bodies: 20,961 events, textures, and what blood counts as |
| `effects_are_in_the_same_place` | 5,000 random bones. Tolerance 1e-5 of the largest number, as the game computes sines and roots in another way |

22 tests in `f4-scene` show the same without the game, with values worked out by hand.

**Planted errors:** 49, each on its own. 47 were caught at once. The other two were: the end of the body shown on a limb, as all gore was shown at the start; and a model inside a model, as there was none. The tests now have both, and catch them.

**What the game showed while this was written:** blood sprays along the bone out of the body, and not the other way around; and the bit for armor that breaks first is in the second flags of a race. Both were wrong here at first.

## Decisions

- **The cut itself is left to a renderer.** The original divides triangles and makes the flesh at the ends on the graphics card, with a shader of `Shaders011.fxp` (`DismemberCS`, the group with the number 183 counted from 0, and the only one with 11 bindings). `f4_render::shader` translates it
  already, and naga accepts the result. Writing it anew would be 5,800 lines of WGSL to read for the same triangles. `cut` gives what it needs.
- **Shapes are changed one by one.** The original decides for each object that hangs on an actor: if any shape in it has triangles of the limb, all are copied. For shapes without triangles of the limb that makes no difference, except that a shape without segments appears twice. Who builds the scene has to ask `has_triangles`.
- **`fate::Victim` is a small trait**, as actors are not there yet: parts, conditions, and which limbs are off.
- **`LostLimbs<W>` does not know what things are**, so that the scene does not need the inventory. `f4_save::extra::LostLimbs` has the same fields. `offset` is how far along the bone the limb was cut, in game units (its comment says that the unit is not known).
- **Lost limbs with a kind above 15 are written down each time**, as in the original, whose list of bits is too short. That is in saves, so it stays.

## What others have to give

| What | From |
|---|---|
| Whether an actor can lose limbs: gore is on (`bDisableAllGore`), not essential or protected, and the player only when dead | `f4-ai`, `f4-gameplay` |
| Conditions of limbs, Bloody Mess, and the spell of entry point 136 when a trunk bursts | `f4-ai` |
| Models that are worn at each place, and the Pip-Boy | inventory |
| The skeleton at rest, for `Cut::plane`. The original takes it from the file of the skeleton | `f4-animation` |
| The head: after it is off, `show_only` with `Slot::BODY_CAP` on the shape of the face. Whose hair is hidden is a matter of heads | `2-heads` |
| Marks and blood on what is near | `2-impacts` |

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Skin that was covered and is not any more | Can stay invisible until something else of the mesh changes, and triangles that are in a segment but in none of its parts do not come back | Is there again | Whoever takes off clothes while the model stays. The original mostly makes a new model then | `the_same_is_covered`, which counts how often: 4,232 of 61,560 times with random outfits |
| A part that is hidden 256 times in a row | Is shown, as the count is a byte | Stays hidden | Nobody, as far as known | none: one sees that there is no count |
| Segments whose triangles are not in order, and that touch | Can draw hidden triangles between two ranges, or leave out the last range | Draws what is shown | Mods with such meshes. The owner has none | `ranges` sorts them; no mesh shows it |

## Not done or not tested

- **No limb comes off in a picture yet.** Nothing calls this.
- `cut::find`, `Cut::plane` and `pieces` are only tested by hand-worked values: in the original they are in the middle of `BGSDismembermentManager::DoCut` and `PostprocessCut`, which need the graphics card.
- **Mostly here, but still `todo` in the ledger**, as a part is missing. Whoever adds that marks them:

| Function | Here | Missing |
|---|---|---|
| `DismemberLimbs` 0x140d9da90 | `fate::Odds::broken_limbs` | Whether the actor can lose limbs, and the spell |
| its step for each limb 0x140dc9b40 | `cut::wanted_offset`, `cut::Flesh::of` | Which bone was hit |
| `BGSDismembermentManager::QueueDismemberment` 0x1402adb30 | `can_come_off` | The list, 2 actors in a frame (`iActorsDismemberedPerFrame`) |
| `Actor::HideDismemberedLimb` 0x140d9e3b0 and its step 0x140dca5c0, 0x140dd5ee0 | `swap::sever`, `swap::burst` | Copies of objects, cloth |
| `BipedAnim::HideShowSkinParts` 0x1401c3530 | `worn::Outfit::dress` | Hair and beards under hats |
| `Actor::GetBloodImpactMaterial` 0x140d716f0 | `wound::blood_material` | Power armor, whose race counts then |
| `BGSDismembermentManager::AddDismembermentVelocityToLimb` 0x1402af2d0 | `wound::velocity` | Physics |
| `BGSDismembermentManager::SpawnGoreEffects` 0x1402ae970 | `wound::effects`, `spray_rotation`, `place_on_bone` | Explosions, pieces and particles in the world |

- Armor that breaks in pieces, as of robots (`BGSObjectInstanceExtra::UpdateLimbSubsegmentDamage` 0x14003d120), is not there.
- The tool that finds places for cuts (`BSDismember::CalculateValidDismembermentLocations` and what it calls, in `BSDismemberUtils`) was not looked at closely. In the game, only a console command calls it: its results are in the meshes.
- `f4_formats::body::SegmentBones` says that the number of a part has the index of the segment in its lower 16 bits. It is the other way around: the segment is in bits 16 to 23, and the part in bits 8 to 15. `cut` does it right; the comment is in a file of others.

## Slices that should follow

1. **Cut limbs in the renderer**: run `DismemberCS` with the data of `cut`, read back how many triangles each piece has, and draw the pieces with flesh (`BSLightingShaderMaterialDismemberment`, `BSShaderDismembermentData`). Proof: the same numbers as the shader gives when wine runs it, and `f4 view` with a limb off.
2. **Limbs as things in the world**: bodies for physics (needs M6.4), flying away, the home run with its head, limbs of actors that are loaded from a save (`RestoreDismembermentData` 0x140d9d510).
3. **Armor of robots in pieces** (see above), with `2-weapons-made`.

## Ledger

71 rows with the list below through `cargo xtask mark -`, and 4 for the bones. `0x140dca3e0` was marked by mistake and is `dropped` again, as it was.

```text
ported	f4_scene::limbs::segments::ShownSegments::show_all crates/f4-oracle/tests/limbs/worn.rs::the_same_is_covered	0x141b9cd00
ported	f4_scene::limbs::segments::ShownSegments::show_part crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x141b9d370
ported	f4_scene::limbs::segments::ShownSegments::hide_part crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x141b9d510
ported	f4_scene::limbs::segments::ShownSegments::is_part_shown crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x141b9d650
ported	f4_scene::limbs::segments::ShownSegments::ranges crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x141b9ddb0 0x141b9ded0 0x141b9df50 0x141b9e0b0
ported	f4_scene::limbs::segments::ShownSegments::new crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x141cd57e0 0x141b9e210
ported	f4_scene::limbs::segments::ShownSegments::slots crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x141b9d810 0x141b9d860
ported	f4_scene::limbs::segments::ShownSegments::len crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x140043820
ported	f4_scene::limbs::segments::ShownSegments::has_triangles crates/f4-oracle/tests/limbs/swapped.rs::limbs_come_off_the_same	0x140d9cc00
ported	f4_scene::limbs::segments::ShownSegments::triangles_of_part crates/f4-oracle/tests/limbs/cuts.rs::cuts_are_the_same	0x141b9d730 0x141b9d7a0 0x141b9d6c0
ported	f4_scene::limbs::worn::Outfit::dress crates/f4-oracle/tests/limbs/worn.rs::the_same_is_covered	0x141b9d300 0x141b9d8c0
ported	f4_scene::limbs::segments::ShownSegments::hide crates/f4-oracle/tests/limbs/swapped.rs::limbs_come_off_the_same	0x14055d060 0x14055d510 0x14055e040
ported	f4_scene::limbs::swap::sever crates/f4-oracle/tests/limbs/swapped.rs::limbs_come_off_the_same	0x14055d0e0 0x14055d720 0x14055df80
ported	f4_scene::limbs::swap::show_gore crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x14055d120 0x14055d7d0 0x14055e100
ported	f4_scene::limbs::swap::heal crates/f4-oracle/tests/limbs/drawn.rs::the_same_triangles_are_drawn	0x14055d0a0 0x14055d5a0 0x14055e1c0
ported	f4_scene::limbs::cut::Shape::closest_cut crates/f4-oracle/tests/limbs/cuts.rs::cuts_are_the_same	0x141b9dc40 0x141b9f180 0x141b9ce60
ported	f4_scene::limbs::cut::sides crates/f4-oracle/tests/limbs/cuts.rs::cuts_are_the_same	0x141b9d950
ported	f4_scene::limbs::fate::Odds::breaking crates/f4-oracle/tests/limbs/breaking.rs::the_same_limbs_break	0x140dc9790
ported	f4_scene::limbs::fate::Odds::broken_limbs crates/f4-oracle/tests/limbs/breaking.rs::the_same_limbs_break	0x140dd9b00
ported	f4_scene::limbs::lost::LostLimbs::add crates/f4-oracle/tests/limbs/lost.rs::the_same_is_written_down	0x1400b7490
ported	f4_scene::limbs::lost::LostLimbs::set_removed crates/f4-oracle/tests/limbs/lost.rs::the_same_is_written_down	0x1400b76a0
ported	f4_scene::limbs::lost::LostLimbs::get crates/f4-oracle/tests/limbs/lost.rs::the_same_is_written_down	0x1400b76f0
ported	f4_scene::limbs::lost::LostLimbs::has_burst crates/f4-oracle/tests/limbs/lost.rs::the_same_is_written_down	0x1400b7760
ported	f4_scene::limbs::lost::LostLimbs::set_shown crates/f4-oracle/tests/limbs/lost.rs::the_same_is_written_down	0x140409a20
ported	f4_scene::limbs::lost::LostLimbs::is_shown crates/f4-oracle/tests/limbs/lost.rs::the_same_is_written_down	0x140409a60
ported	f4_scene::limbs::wound::effects crates/f4-oracle/tests/limbs/effects.rs::the_same_effects_appear	0x140603b40 0x140603b70 0x140603ba0 0x140603bd0 0x140603c00 0x140603c30 0x140603c60 0x140603c90 0x140603cc0 0x140603cf0 0x140603d20 0x140603d50 0x140603d80 0x140603db0 0x140603de0 0x140603e10 0x140603e40 0x140603e70
ported	f4_scene::limbs::wound::flesh_textures crates/f4-oracle/tests/limbs/effects.rs::the_same_effects_appear	0x140603a60
ported	f4_scene::limbs::wound::cuff_textures crates/f4-oracle/tests/limbs/effects.rs::the_same_effects_appear	0x140603ad0
ported	f4_scene::limbs::wound::blood_material crates/f4-oracle/tests/limbs/effects.rs::the_same_effects_appear	0x1406039a0
ported	f4_scene::limbs::wound::place_on_bone crates/f4-oracle/tests/limbs/effects.rs::effects_are_in_the_same_place	0x140d9ed50
generated		0x1400a8bb0 0x1400b72e0 0x1400b7350 0x1400d5f40 0x1400cc0d0 0x141b9dea0
ported	f4_scene::limbs::bones::limb_bones crates/f4-oracle/tests/limbs/skeletons.rs::the_same_bones_go_with_a_limb	0x1402bec40 0x1402bee90 0x1402b2510 0x1402b20e0
```
