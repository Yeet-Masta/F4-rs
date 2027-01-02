# 2-cut-limbs: limbs that are cut in the renderer

No new dependency, and no shared type is changed.

## What is there

- **`f4_render::limb_cut::Cutter`** runs the game's own shader `DismemberCS` on the data of `f4_scene::limbs::cut`, and reads back how many triangles each piece has. `Pieces` has whole triangles of the body and of the limb, divided ones for both ends, those near the cut for torn skin, and the middle and thickness of the limb there.
- **`f4_render::limb_cut::Ends`** draws both ends into the images of the geometry pass: flesh that closes the hole and stands out by a height map, and torn skin around it. Pixels come from the game's shaders. Corners of torn skin do too, and those of flesh from `end.wgsl`, as `wgpu` has no shaders that divide triangles. `EndMesh` divides them on the processor.
- **`f4 view … with <who> <animation> [<seconds>] without <bone> [<distance>]`** and the same for `f4 walk` take a limb off, and show it 20 units away along the bone. Limbs that only come off whole, such as heads, do that.

## Proof

`crates/f4-oracle/tests/drawing/limbs/` and `crates/f4-oracle/tests/cut_limbs/`, profiles `exe base meshes dlc` (pictures of `f4 view` also `plugins textures`), with `llvmpipe`. All of it takes 27 s in debug on 4 cores.

| Test | What |
|---|---|
| `each_triangle_is_in_one_piece_or_divided` | All bodies, clothes and armor with bones, each cut at all places that they allow and one more: 16,996 cuts, 333,484 divided triangles. Each triangle is once in one piece, on the right side of the plane, or is divided. Areas agree, whole and on each side, and so do the middle and the thickness |
| `the_shader_is_told_the_same` | The game's own `DoCut` runs on these meshes: the 84 numbers for the shader agree for 2,948 shapes, 700 of them in meshes with several. This also proves `cut::find` and `Cut::plane`, which `2-dismember` could only work out by hand |
| `ends_are_told_the_same` | 2,000 random cases: the constants of flesh and torn skin against `BSDFPrePassShader::SetupGeometry` |
| `cut_limbs_are_closed_and_fit_together` | Pictures of 40 shapes, far from the middle of the world, with bones a little out of place, and once more with four bones for each corner. Body, limb and both ends together look as before the cut; flesh closes both holes and stands out as far as it is told; torn skin ends 10 units from the cut |

9 tests in `f4-render` and 2 in `f4` do without the game.

**Pictures looked at:** a man without a forearm and without a leg, a super mutant without an arm, a dressed person without an arm, a foot and a head, and a raider's dog without a front leg. They showed three mistakes that are repaired: torn skin that was shifted far from the middle of the world, gloves and shoes that stayed behind, and flesh of a body part that cannot come off.

**Planted errors:** 24, each on its own: numbers for the shader, lists that are read back, the plane, the middle, both ends, flesh, textures and torn skin. 22 were caught at once. Two were missed: torn skin that is not see-through, and a fourth bone that moves nothing, as hardly any corner near a cut has one. `cut_limbs_are_closed_and_fit_together` now has both, and catches them. The viewer's own code (`view/limbs.rs`) had none planted: only pictures show what it does.

## Decisions

- **The shader of the game is run, not written anew.** DECISIONS.md says that shaders that divide triangles are left out. That still holds: their work for flesh is in `EndMesh` and `end.wgsl`.
- **`Cutter::cut` waits for the graphics card.** Only the shader knows the counts. The original waits too. A game that cuts in the middle of a fight may want to take the answer a frame later.
- **Only the triangles of the limb go to the shader**, so the places that it counts with 16 bits are enough. A segment with more than 21,845 triangles is an error.
- **Flesh is divided into whole rows, 16 at most, and not less far away.** The original divides into fractions, and less with the distance.
- **All shapes on a body share the middle of the first that is divided**, as in the original, so that their flesh is one.

## What others have to give

| What | From |
|---|---|
| Who loses which limb, and where it was hit | `f4_scene::limbs::fate`, and whoever calls it |
| The place of the limb in the world: here it only hangs beside the body | physics |
| The skeleton at rest. The viewer takes it from the actor before it moves | `f4-animation` |

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Gloves, shoes and other pieces that a cut does not divide | Vanish: no limb is made of a shape without a divided triangle (read in the machine code, not seen running) | Go with the limb | Whoever shoots off a gloved arm | none: seen in `f4 view` |
| Limbs of shapes with more than 21,845 triangles before them | The first triangle is cut to 16 bits, and the wrong ones are cut | Right | Mods with fine bodies | `each_triangle_is_in_one_piece_or_divided` |
| The ring of the cut on the limb | Corners in the plane can count as on the other side by rounding, and move to the middle | Stay where they are | Nobody, or a thin gap | `only_what_reaches_the_middle_is_divided` |
| Light on flesh | Directions are turned with perspective too | Only with the camera | Flesh at the edge of the picture is lit a little differently | none |
| The picture of the flesh at its edge | Starts again at one corner of the picture | Goes on | The edge has the right color | none |
| Reflections on torn skin | Its directions are written over the constants for reflections | Both are there | Torn skin of shiny clothes | none |
| Flesh far away | Has fewer triangles, in fractions | Always as many | Nobody | none |

## Not done or not tested

- Flesh casts no shadow, does not fade with its body, and is solid also where the surface has holes.
- A shape that is divided, but whose skin does not know the bone, gets no flesh. None was seen.
- The bits for parts of which nothing is left (number 14 of what the shader answers) and the part that was hit (15) are not used. `ShownSegments` of a body has to hide these parts when limbs are things in the world.
- The path of `DoCut` that looks at the bones below the one that was hit did not run. `cut::find` takes a list of bones for it.
- What the original does after the shader (`PostprocessCut`) was read, but not run.
- Linux with `llvmpipe` only, no real graphics card and no Windows.
- No face is there yet, so a person's head has only what is worn on it.

## For the main session

- Lines in files of others: `f4-render`: `lib.rs`, `Slot::number` and `BindingKind::first` are now `pub(crate)`; `f4`: `main.rs` (the option), `view.rs`, `view/mover.rs`, `view/draw.rs`, `view/canvas.rs`; `f4-oracle`: `tests/drawing/main.rs`.
- **Functions that are mostly here, but still `todo`:** reading back and hiding empty parts (0x1402b4a20), the pieces (0x1402b4b90), `PostprocessCut` (0x1402b14b0), the place of a shape in the skeleton (0x1402994a0, 0x14029c6b0; `Victim::origin` in the viewer), and `BSLightingShaderMaterialDismemberment` with its textures (0x142829220, 0x142829270).

## Slices that should follow

1. Limbs as things in the world, see `notes/2-dismember.md`.
2. Shadows and fading of flesh, together with more than one wound on a body.

## Check against the skill's rules

Over the whole diff: `own-`, `err-`, `mem-`, `api-`, `num-`, `type-`, `conv-`, `pat-`, `coll-`, `name-`, `doc-`, `test-`, `unsafe-`, `closure-`, `perf-`, `lint-`, then `anti-`, and `references/house-style.md`.

- **Repaired:** the number of a bone could be past the end of a broken mesh, and the numbers of an end's corners could run over (`num-overflow-explicit`, `err-no-unwrap-prod`); a test let clothes have no flesh for a reason that nobody had checked, and the reason was wrong (`test-no-tautological`).
- **Left aside:** `mem-reuse-collections`, as nobody has measured buffers that are made for each cut and each picture.
- **Left aside:** `unsafe-miri-ci`, as Miri cannot run the game.

## Ledger

Marked with `cargo xtask mark -`:

```text
ported	f4_scene::limbs::cut::find crates/f4-oracle/tests/cut_limbs/told.rs::the_shader_is_told_the_same	0x1402b1020
ported	f4_render::limb_cut::told crates/f4-oracle/tests/cut_limbs/told.rs::the_shader_is_told_the_same	0x1402accb0 0x1402b00b0
ported	f4_render::limb_cut::Cutter::cut crates/f4-oracle/tests/cut_limbs/told.rs::the_shader_is_told_the_same	0x1402b4200
ported	f4_render::limb_cut::Cutter::new crates/f4-oracle/tests/drawing/limbs/divided.rs::each_triangle_is_in_one_piece_or_divided	0x14283afd0
generated		0x1402ad390 0x1402ad440 0x1402bd880 0x14283b040 0x14283b060 0x14283a6d0 0x142828ec0 0x142829010 0x1428290d0
```
