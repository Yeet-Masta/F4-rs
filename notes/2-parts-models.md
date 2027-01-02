# 2-parts-models: things that consist of parts

**For who joins branches:** two shared crates got something new, and nothing of what they had changed. `f4-formats`: `Nif::append` takes another mesh in, for which each block can list its links (`Read::each_link`). `f4-scene`: `mesh::places` is public, and `moving::build` lets a sequence find its nodes through its own manager if that is another one than the mesh's. No new package. The branch began at `claude/2-train15`.

## What is there

`f4_scene::parts` hangs the meshes of parts on each other at their connection points, and gives **one mesh** for the whole. All that works with a mesh works with it: drawing, bodies, animations, size.

| Function | What it does |
|---|---|
| `put_together(base, &Thing, &forms, &files)` | The whole thing with an `Assembly`: places, numbers of places, scale, skins on the bones of the whole, hidden bones, finer meshes for who is near, materials, colors, sequences, nodes that labels move to another part, pistons |
| `muzzle`, `casing_exit`, `grip` | Where shots and flashes begin, where casings leave, and where a hand holds a weapon |
| `node_at(mesh, "P-AttachLight", number)` | The node for something that is put on a place, such as the light of a lamp |
| `joined_bodies(mesh, &blueprint)` | Which bodies of parts move as one |
| `Piston::apply` | Moves a shaft between two parts |

The original does all this with one function for the world, for hands and for menus, and so does this. What differs is in `Thing`:

| For | `viewer` | `order` | `paint` |
|---|---|---|---|
| Things in the world | `Anybody` | `ThingLast` | The swap of the reference, or else of the form |
| Weapons in hands of others | `Anybody` | `ThingLast` | Of the form |
| Weapons of the player, seen from outside | `Player` | `ThingLast` | Of the form |
| Weapons of the player, through the own eyes, and weapons in menus | `PlayersEyes` | `ThingLast` | Of the form |
| Armor and clothes that somebody wears | As above | `PartsLast` | Of the form |
| Robots, and frames of power armor | `Anybody` | `ThingLast` | Of the form |

`additions` come from `MadeWeapon` and its like in `f4_forms::instance`.

## What `crates/f4/src/view` has to call

It belongs to the session `wire`, so there is no command here. For each thing with an `Assembly`:

1. `impl Files` for the library of meshes: `mesh`, `has_mesh` and `has_material`, with paths in `Meshes` and `Materials`.
2. `put_together` in the place of the mesh of the form. `None` means that there is nothing to see. For a weapon that lies in the world, take off the sheath first, with `f4_scene::menus::scabbard`.
3. Make the model from `Whole::mesh`, as from any file. `Whole::colors` says for a block of a shape which line of its palette it has, in the place of that of its material.
4. A robot: give `Whole::mesh` to `Actor::new` in the place of its skeleton's mesh, so that its graph moves the parts.
5. When the thing comes into the world: `collision::blueprint` of the whole mesh, `joined_bodies`, and `f4_world::body::hold::attach` for each.
6. Shots, flashes, casings and the other hand: `muzzle`, `casing_exit`, `grip`.
7. After each step of an animation: `Piston::apply` for each of `Whole::pistons`. No mesh of the owner has one that works.

A thing with the same parts, paint and viewer looks the same, so its mesh can be kept.

## Proof

`crates/f4-oracle/tests/parts_models/`, 12 tests in 16 seconds in debug on 4 processors. Profiles `exe`, `plugins`, `base`, `meshes`, `dlc`. They pass without `dlc` too. C1: the game's `BGSObjectInstanceExtra::LoadAndAttach3D` with its own reader of meshes builds the same thing beside ours.

| Tests | What is equal |
|---|---|
| `whole` (4) | The tree with names, order, places (bit by bit), hidden objects, bones of skins, materials and colors, for 1230 weapons, 3064 pieces of armor, 874 robots and 296 frames of power armor, each with its usual and with random parts. Some parts get made-up materials and colors |
| `made_up` (2) | `DoAttach` with 6056 made-up parts: random points, numbers, scale, turns, skins. And 179 pistons, at random places |
| `spots` (3) | 217 muzzles and 80 exits of casings, 59 places on grips, 1017 nodes for places, 978 of them new |
| `joined` (1) | 878 groups of made-up bodies, which the game asks for what they are |
| `moving` (1) | 242 sequences of 28 things change the same nodes 9554 times |
| `taken_in` (1) | All links of 93 classes of blocks go along when a mesh is taken in. D: compared with the numbers in the files |

`F4_ALL_PARTS=1` takes all things in place of a sample. 13 tests in `f4-scene` need no game.

Pictures of seven weapons and frames of power armor and of four robots are in f4-private, `notes/2-parts-models`, on the branch `claude/2-parts-models`. All parts are where they belong. Nobody had pictures of the game to compare with.

**Where the game is not itself:** its lists of models, materials and textures are stand-ins that write down what is asked, and particles are not made.

**What reading alone had wrong**, and the tests corrected: parts that are turned off are attached all the same; a skinned shape loses its own place; a piston closes the gaps among the children of its part; sequences of the same name are all kept.

**44 errors were planted**, one at a time. 32 were found at once. Twelve were missed:

- Seven about materials, bones and sequences that hardly any thing of the owner has: hidden bones that a part brings, bones that hang on nothing, sequences that move an object of another part (two), renamed objects of sequences, circles in files. And the color of parts before that of a material. They have tests now.
- Four about materials: that a color stays, that a material has to be there, the materials of parts, and the second change of materials before parts are attached. The owner's parts have hardly any materials of their own, so the tests give some parts made-up ones, and the game decides.
- One line that had no effect. It is gone.

## What was not tested

- Addon nodes on parts, such as sparks and smoke: they are in the mesh, and nobody here compared what becomes of them.
- A bone with a body that is taken out, because the whole has the same bone. The original sorts the bodies of the mesh again.
- What one sees while the parts of a robot move. `moving` compares which nodes change, and not pictures.
- Templates of people who have robots as templates of their own: the tests take the record as it is, without `inheritance::People`.
- Brightness and look against the game.

## Decisions

- **One mesh comes out**, not a tree of meshes. So nothing that draws, collides or moves has to know of parts.
- **Changing a part means putting the thing together again.** The original also takes single parts off a model that is there, in the workbench and for robots. The result is the same thing, so its marks on objects (`ChildOrigin`) are not here. `Piece::blocks` says which blocks are whose.
- **Who reads files is a trait** of three functions, as the program, menus and tests keep them in other ways.
- **Combining triangles** of weapons and people after parts are attached only saves draws in the original, so it is left open for who measures.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Kinds of connection points in capitals and small letters | Are the same or not by what was loaded before | Are the same | Parts of mods that fit only sometimes | `capitals_do_not_matter` in `crates/f4-scene/src/parts/tests.rs` |
| A part that fits on a part that hangs on it | Makes a circle: the thing is gone, or the game stands still | Looks for another place | Mods with such parts | `nothing_hangs_on_itself` in `crates/f4-scene/src/parts/tests.rs` |
| A piston with less than three nodes | Keeps everything below it at its first place, or stops the game | Is no piston | Mods. The owner has none that works | None: the test leaves them out |

## Rows

90 are closed. These stay `todo`:

| Rows | Why |
|---|---|
| `KillOldBones` 0x141d6b950, 0x141d69fc0, and what it asks of Havok: 0x141d693f0, 0x141d696c0, 0x141d699b0, 0x141d6a2e0, 0x141d6a720, 0x141d6a800 | `remove_bones` does the half without bodies. The other half is not done |
| `TryAttach3DRecurse` 0x1402f3360, `AlreadyAttached` 0x14003cd00, `DetachParentsAddedByNode` 0x1402f3990, 0x1402f3f20, 0x1402f54d0 | Parts on and off a model that is there: the preview of workbenches |
| `PostAttach3D` 0x140324280, 0x140349740, 0x1405b2990 | Combining triangles |
| `AttachEmbeddedWeapon` 0x1404044f0 | Weapons in bodies of animals and robots |
| 0x1401c8250 | The places of several pieces of armor on one body |
| 0x1409ef4f0 | The robot workbench |
| 0x14128ef00 | Tells two weapons with other parts apart in the list of models that menus keep |
| 0x140322460, 0x1409c6870 | Call `node_at` for lamps, and for who rides along |

## Slices that should follow

1. **Parts in the program**: the list above, in `crates/f4/src/view`, and in `f4_scene::menus::exhibit`, which still shows things without parts.
2. **Workbenches**: the preview of a part, and the robot workbench.
3. **Lamps on weapons and helmets**, through `node_at`.
4. **Bodies of bones that are taken out**, once robots have bodies in the world.

## The `mark` commands

They have run. Each line is for `cargo xtask mark -`.

```text
ported	f4_scene::parts::put_together crates/f4-oracle/tests/parts_models/whole.rs::weapons_are_the_same	0x14003bc90 0x1400412b0 0x1402f3290 0x1402f3570 0x1402f4ca0
ported	f4_scene::parts::load crates/f4-oracle/tests/parts_models/whole.rs::weapons_are_the_same	0x1402f2f80 0x1400408a0 0x140040b60
ported	f4_scene::parts::seen_by crates/f4-oracle/tests/parts_models/whole.rs::weapons_are_the_same	0x1402f2030 0x1402f2150
ported	f4_scene::parts::put_together crates/f4-oracle/tests/parts_models/whole.rs::armor_is_the_same	0x1401c4cd0
ported	f4_scene::parts::paint::Painter::change crates/f4-oracle/tests/parts_models/whole.rs::weapons_are_the_same	0x1400532a0
ported	f4_scene::parts::paint::Painter::paint_over crates/f4-oracle/tests/parts_models/whole.rs::weapons_are_the_same	0x140053080 0x140053a70
ported	f4_scene::parts::paint::Painter::paint crates/f4-oracle/tests/parts_models/whole.rs::robots_are_the_same	0x1400531b0
ported	f4_scene::parts::connect::Tree::move_to crates/f4-oracle/tests/parts_models/whole.rs::weapons_are_the_same	0x1401b14f0 0x1401b1c00
ported	f4_scene::parts::connect::Tree::connect crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d67dc0 0x141d691e0
ported	f4_scene::parts::connect::Tree::connect_here crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d68ae0 0x141d67180 0x141d69050 0x141d69ee0
ported	f4_scene::parts::connect::Tree::point crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d67a30 0x141d67b50
ported	f4_scene::parts::connect::Tree::node_of crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d670b0
ported	f4_scene::parts::connect::numbered crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d68010
ported	f4_scene::parts::connect::Tree::number_all crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d68130 0x141d6a670
ported	f4_scene::parts::tree::Tree::top crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d68940
ported	f4_scene::parts::connect::Tree::take_over_bones crates/f4-oracle/tests/parts_models/made_up.rs::made_up_parts_find_the_same_places	0x141d68690 0x141d69ba0 0x141d6acd0
ported	f4_scene::parts::spots::node_at crates/f4-oracle/tests/parts_models/spots.rs::places_get_the_same_nodes	0x141d66e10 0x141d67e20
ported	f4_scene::parts::connect::Tree::take_over_sequences crates/f4-oracle/tests/parts_models/moving.rs::sequences_of_parts_move_the_same_nodes	0x141bbf9d0
ported	f4_scene::parts::piston::Tree::piston crates/f4-oracle/tests/parts_models/made_up.rs::pistons_point_at_the_same	0x141dcebb0 0x141dce550
ported	f4_scene::parts::piston::Piston::stroke crates/f4-oracle/tests/parts_models/made_up.rs::pistons_point_at_the_same	0x141dce7b0
ported	f4_scene::parts::spots::muzzle crates/f4-oracle/tests/parts_models/spots.rs::weapons_shoot_from_the_same_places	0x14034cf40
ported	f4_scene::parts::spots::casing_exit crates/f4-oracle/tests/parts_models/spots.rs::weapons_shoot_from_the_same_places	0x1403539d0 0x1403538e0
ported	f4_scene::parts::spots::grip crates/f4-oracle/tests/parts_models/spots.rs::hands_find_the_same_places_on_grips	0x140833c90
ported	f4_scene::parts::bodies::joined_bodies crates/f4-oracle/tests/parts_models/joined.rs::the_same_bodies_are_joined	0x140402d50 0x140402cb0 0x1404163c0 0x140416590 0x140423e80
dropped	writes, compares or copies a mesh of the original; nothing here writes meshes, and a mesh is copied with all that is in it	0x141d66700 0x141d668a0 0x141d668b0 0x141d66960 0x141d67420 0x141d67690 0x141d676a0 0x141d67790 0x141d67d10 0x141b966d0 0x141b966e0 0x141d6b930 0x141d6b940 0x141dce330 0x141dce410
dropped	registers readers by the names of their classes; the reader of meshes knows them	0x141d69340 0x141d693a0 0x141d66970 0x141d677a0 0x141d67870
dropped	asks the loader of the original for files ahead; whoever puts a thing together reads the meshes of its parts	0x14003b9e0 0x14003ba30 0x14003ba90 0x14003c840 0x1400407d0 0x1402f2cd0 0x1402f2df0 0x14128fc50
dropped	writes on objects which part they came from; Piece::blocks says it	0x1401b2030 0x1401b2c50 0x141d67d30 0x141d6bd70
generated		0x1401b27d0 0x141d6a420 0x141d6b3b0 0x141d6b7a0 0x141d6b7b0 0x141d6bcc0 0x141d6bf10 0x141d6c1e0 0x1409f2740 0x141dced10
```
