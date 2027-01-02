# 2-view-animations: somebody who moves in `f4 view` (M6.2, second half)

New dependencies between our own crates: `f4-scene` and `f4` use `f4-animation`, and `f4-scene` uses `bitflags`, which is in the workspace already. None from outside.

Built on `2-animations`, which is in `main` by now.

## Result

```text
f4 view <Data folder> <cell> <picture.bmp> [<place> [<hour>]] with <who> <animation> [<seconds>]
f4 walk <Data folder> <cell> [<place> [<hour>]] with <who> <animation>
```

- **Who** is the name or number of a person, a race, or a thing with a behavior of its own, such as a workbench. They stand before the camera, as far away as their size asks for, and look at it.
- **The animation** is a name such as `WalkForward`, with or without folders before it. It is looked for in the folder of the project and then in those that the race names. It plays again and again, and the actor stays in place.
- **People** wear their skin and the pieces of their outfit that do not come from a list. Creatures have their body.

Looked at: Piper, Dogmeat and a man of `HumanRace` who walk, a deathclaw that leaps, a workbench for armor, and Dogmeat in the window of `f4 walk`, where two pictures 1.3 s apart show him in two steps. That was with `llvmpipe`, and in the window without a keyboard.

### For other tasks

| Type | What it gives |
|---|---|
| `f4_scene::actor::Body` | From a person or race: skeleton, file with the behavior, models that one sees, folders with animations |
| `f4_scene::actor::Project` | From a file with a behavior: the skeleton, and where an animation can be |
| `f4_scene::actor::Actor` | The bones: `take` a pose, `move_to` a place, `wear` more meshes, `find` a bone by name and ask with `bone` where it is in the world |
| `f4_scene::actor::models_on` | What one sees of several pieces of armor on top of each other |
| `f4_render::skin` | The sphere around what bones move, and corners that the processor has moved |
| `f4_render::mesh::Mesh::with_bones` | Lets a mesh know what each bone moves, so that it is left out when the camera does not see it |

## Proof

`cargo test --workspace --test skinning -- --include-ignored`, 13 s in debug. All six need the owner's files. The brief names `tests/skinning.rs`; it became the folder `tests/skinning/`, as it has four parts.

| Test | Oracle | What it shows |
|---|---|---|
| `races_move_as_in_the_game` | C1 | 81 different bodies in 3 poses each, at random places and sizes. The game loads both meshes, finds the bones, takes the pose and moves the skin. The matrices of all bones, the sphere around the skin and each corner are the same |
| `clothes_move_as_in_the_game` | C1 | The same for every piece of armor in the game and its add-ons on a human, ten at a time: 2,312 skins. 2,563 bones came with the clothes, as the human does not have them |
| `things_move_as_in_the_game` | C1 | 111 doors, machines and other things: 1,584 places of parts and the matrices of 160 skins |
| `flags_of_nodes_keep_places` | C1 | Nodes with random flags that keep their place along an axis, or their size, whatever an animation says |
| `clothes_cover_each_other_as_in_the_game` | C1 | 4,000 times up to four made-up pieces on somebody of four made-up races. The game's `TESObjectARMO::AddToBiped`, with what it calls, shows the same models |
| `skins_are_drawn_where_their_corners_are` | | On `llvmpipe`, with the game's shaders: 35 real skins that the shader moves look like the same triangles whose corners `skin::corners` has moved before. At most 1 % of the pixels differ, or 50 for thin parts; these are at edges. Cameras that see nothing but a corner see the mesh, and one that looks past it does not |

Places may be off by 0.005 units. They are up to 1,000 units from the middle and up to twice as large, and both sides compute them from several products with 32 bits.

Pictures of three rooms without a guest (`DmndDugoutInn01`, `Vault111Cryo`, `InstituteConcourse`) have the same pixels as those of `main`.

### Planted errors

24, one at a time. 22 were found at once, and the other two after the tests got stricter.

- **Places** (found): an actor who stays in the middle of the world, the size of parents left out, the top node where its file has it, anchors on the wrong side of a bone, a node for the size that changes.
- **Bones of clothes** (found): added twice, added to the top of the skeleton, the first bone not taken from `BodyParts`, parts without a skin shown beside those with one, all bones of a thing taken for the first.
- **What covers what** (found): the number of a piece compared wrongly, priorities that always count, of two equal ones the later, another race whose armor fits, all of a piece taken off instead of one model, equal ones taken off, the textures of women.
- **Skins** (found): the last factor as the file has it, small factors left out, spheres that do not grow, spheres on the wrong side of the bone, a mesh with bones that is seen from everywhere.
- **Missed at first:** the wrong bit for the place along x, as the plain test used the constant itself; now it has the numbers, and the game is asked too. And only the sphere of the first bone, which was in every picture; since then there are the cameras that only see a corner.

## Decisions

- **Bones are found by name**, as in the original, which also has them for the nodes of a mesh. Bones of the skeleton that are in no mesh move nothing; people have some for parts of weapons.
- **Bones that clothes bring along** hang on the bone that `BodyParts` names as the first one, with their place from the file of the clothes.
- **The top node of a mesh stands exactly where the actor is**, whatever place the file gives it. See "For the main session".
- **A part without a skin in a mesh with skins is not seen**, as in the original (`BipedAnim::AttachSkinnedObject`).
- **A mesh with bones is only left out if its sphere is not seen.** This replaces "Each thing with bones is drawn even if the camera does not see it" in DECISIONS.md. The spheres are kept in the space of the mesh, so that whoever draws still gives one place for each bone. In all real skins, no corner is more than 0.2 units and a thousandth of the radius outside.
- **The actor stays in place** in `f4 view`, also if the animation leads away, so that one can look at it. `Animation::motion` has the way for whoever wants it.
- **`f4 walk` prepares moving things anew for each picture**, like those that turn to the camera.

Changes outside of the files of the brief, each a few lines, as it cannot be shown otherwise:

- `f4-scene/src/mesh.rs`, `f4/src/view/library.rs`: a part knows which block of its file it is.
- `f4-scene/src/model.rs`: `Appearance::of_model`, for models that are not from a placed thing.
- `f4-render/src/mesh.rs`, `layer.rs`: the spheres of bones.
- `f4/src/view/canvas.rs`, `window.rs`, `main.rs`: draw the guest, move them, and read who it is.
- `f4-oracle/src/scenes.rs`: `SceneObject::address`.

## What is not there yet

- **Heads** (`2-heads`): a cap hangs in the air over Piper's shoulders.
- **Pieces from lists** in an outfit, and instances of armor with their parts (`2-weapons-made`, `2-who-appears`). `models_on` takes any pieces.
- **Robots**: their bodies are parts that are attached to each other. Protectrons and the like have no skin, so nothing is seen.
- **Textures of the skin** that armor and people change, and bones that differ with the build of a body (`ScaleSkinBones`).
- **How tall** somebody is.
- **Animations inside of meshes** (`2-node-animations`): of 1,190 meshes with a behavior, 134 have animations in `.hkx` files. The others use sequences, and `f4 view` says that there is no such animation.
- Events, movement between pictures for shaders (each picture takes the place of now for that of before), and cloth.

Nothing was made that another running task makes. Nothing is missing that had to come in through a trait.

## Not tested

- Meshes without a skin that somebody wears, such as some hats: the original's `AttachToParent` was read and not called. A plain test covers the bone that they hang on.
- Three things whose top node is a bone of their skeleton. As I read the original, a pose would move them away from where they stand; here they stay there.
- Parts that turn to the camera do not turn on somebody who moves. Two meshes of things with animations have such nodes.
- `f4 walk` with a real graphics card, a keyboard and a mouse. How long a picture with a guest takes was not measured.
- The normals of corners are not worked out on the processor, so `ApplySkinningToGeometry` is not marked.
- `shader_results` needs wine.

## Rows for CHANGES.md

None.

## For the main session

- **Found, not repaired, as it is not my file: things are turned twice if the top node of their mesh is turned.** `mesh::Place` begins with the place of that node in the file. The original replaces it with the place of the reference (`TESObjectREFR::Load3D` and `Update3DPosition`; read, not run). Of 36,735 meshes that are not parts of land or faces, 1,505 have such a top node, `DeskLamp01OnOff` for example.
- DECISIONS.md: the line about things with bones, see above.
- HANDOFF.md, section 7: M6.2 is done with this, "a character plays an animation in `f4 view`".
- These were ported only in part, so their rows are still `todo`: `TESObjectARMA::AddToBiped` and `BipedAnim::SetBipedPart` (no first person, no textures of the skin), `BipedAnim::AttachSkinnedObject` and `InitNaked` (no face, no cloth), `BSGeometry::UpdateWorldBound` (the sphere, but not what it keeps of the last one), and `LoadCharacterData` and `LoadRig` (only which files they name).

## Slices that should follow

1. The place of the top node in `f4_scene::mesh`, see above.
2. Textures of the skin, build and height of a person, together with `2-heads`.
3. Robots out of their parts, after `2-weapons-made`.
4. People who stand in a cell, each with an `Actor`, as soon as a behavior graph chooses their animation.

## Check against the skill's rules

Over the whole diff: `own-`, `err-`, `mem-`, `api-`, `num-`, `type-`, `conv-`, `pat-`, `coll-`, `name-`, `doc-`, `test-`, `unsafe-`, `closure-`, `perf-`, `proj-`, `lint-`, then `anti-`, and `references/house-style.md`.

- **Repaired:** a plain test that took its numbers from the code (`test-no-tautological`); a pair with a `bool` that said whether a mesh has the bones itself, now a named field (`type-enum-states`, house style); a pair of a bone and a place that was in four signatures, now `Anchor` (`api-newtype-safety`);
  a type `People` that is always one (`name-weasel-words`, now `Mover`); a distance that was a bare number (house style, now named and tested); a constant of `Actor` that only one function used; a comment in a test that gave a wrong reason for differing pixels, which the shader's own code disproved ("what is not known is said").
- **Left aside:** `mem-reuse-collections`. Each moment makes a new pose, as `f4_animation` gives it. Nobody has measured that it matters.
- **Left aside:** `coll-map-choice` for `Actor::find`, which looks through a list. An actor has about a hundred bones, and names are only looked up when something is put on.
- **Left aside:** `unsafe-miri-ci`, as Miri cannot run the game.
- **`Holds` has addresses of meshes as keys** and never follows them: `view/draw.rs` is another task's, and its things know their mesh but not where that came from.

## Ledger

Marked with `cargo xtask mark -`:

```text
ported	f4_scene::actor::Actor::new crates/f4-oracle/tests/skinning/main.rs::races_move_as_in_the_game	0x141704610
ported	f4_scene::actor::Actor::take crates/f4-oracle/tests/skinning/main.rs::flags_of_nodes_keep_places	0x141704940
ported	f4_scene::actor::Actor::find crates/f4-oracle/tests/skinning/main.rs::races_move_as_in_the_game	0x141ba1420 0x141ba2810
ported	f4_scene::actor::Actor::bone_of crates/f4-oracle/tests/skinning/main.rs::clothes_move_as_in_the_game	0x1401c4fc0
ported	f4_scene::actor::Actor::places crates/f4-oracle/tests/skinning/main.rs::races_move_as_in_the_game	0x141d23a20 0x141d2cf80
ported	f4_render::skin::bound crates/f4-oracle/tests/skinning/main.rs::races_move_as_in_the_game	0x141bb3090
ported	f4_scene::actor::body::fits crates/f4-oracle/tests/skinning/clothes.rs::clothes_cover_each_other_as_in_the_game	0x14032eb00
ported	f4_scene::actor::body::models_for crates/f4-oracle/tests/skinning/clothes.rs::clothes_cover_each_other_as_in_the_game	0x140332ac0
```
