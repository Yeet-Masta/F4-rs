# 2-idles: which idle somebody plays, and animations of things

Slice 23 of `notes/2-map-forms.md`. **No new dependency.** Begun at `claude/2-train7`. No shared type was changed; the lines in `lib.rs` of `f4-animation` and `f4-world` are the only changes to files that were there.

## Result

| Where | What |
|---|---|
| `f4_animation::idles` | `IdleTrees`: the trees of idles of each behavior graph, in the order of the original, also for plugins that replace idles |
| `idles/choice.rs` | `choose` (what fits an action), `next` (the same, with idles of several steps), `all`, `possible` and `is_any_possible` (what a marker allows) |
| `idles/waiting.rs` | `Waiting`: the next step comes when the graph says that the one before has ended |
| `idles/interactions.rs` | `sets_for`: the sets of animations for a thing. `find`: all idles that somebody has for it, with graph, clip and file. `attacks`: the attacks of a weapon |
| `f4_animation::objects` | `Watch` and `Ended`: when a thing stops moving. `Saved` and `Resumed`: what a save keeps, and how a thing looks afterwards. `Reaction`: what events of its graph mean. `graph_of_project` |
| `f4_world::furniture` | `Site`: who may use which place, where one gets in and out, and with which idle one gets up. `nearest_exit`, `end_from`. `Use::sweep` and `Met`: what is in the way |
| `furniture/foresight.rs` | `Foresight`: which conditions of idles count before somebody is at the furniture |

Nothing of `f4_animation` knows about forms: idles, actions and labels are type parameters, as in `library::races`.

**How it fits together**, as the tests go it:

1. `IdleTrees::new` gets every record of an idle in load order, one that a later plugin replaces too. `Forms` only has the last version, and the original keeps the place for an action that an older version had. Where no plugin moves an idle, the last versions are enough.
2. `choose` gets the graphs of somebody: first those that take the place of their own, then their own. `holds` answers for an idle; `Conditions::hold` with `f4_ai::conditions::Scope` does that.
3. The event of the idle goes to `Graph::send`, and the file, if its name has a `*`, comes from `library::idles`.
4. For furniture: `sets_for` and `own_graphs`, made into `Graph`s by `Graph::of_set`, then `interactions::find` with `Foresight::holds`, for the action `ActionInteractionEnter` (place 138 among the default objects) or `ActionInteractionExit` (139). Each `Interaction` with its `Track` becomes a `Way`, and `Site::entries` or `exits` puts them into the world.

## What is needed from others

| What | Who has it |
|---|---|
| Which clip a graph plays after an event, its events for attacks, and the graph whose idles it uses (`Files::clip_for`, `GraphEvent`, `Graph::idles`) | `AnimEventInfo` in `AnimTextData`, which nobody reads yet: slice 28 of `notes/2-map-engine.md` |
| `Files::has_clip` | `library::Clips::find` |
| Whether something is in the way | `f4_physics::Physics::sweep` with `Use::sweep`. Lengths are in units of the game |
| The nearest ground | `f4_navigation` |
| Whether a graph moves anything (`Watch::update`) | `f4_animation::graph`. In the original, a graph is at rest if none of its active nodes is a sequence of a mesh, a transition, or a clip that is not `Play::ByUser` |
| `Ended::of` | `f4_scene::moving` of `2-node-animations`, whose `events` say which sequences are over |

## Proof

`crates/f4-oracle/tests/idles`, 18 tests, all against the game, 17 s in debug. Profiles: `exe plugins`. The game reads the idles and furniture of `Fallout4.esm` and the six add-ons itself, and runs its own functions; what these ask the rest of the world comes from stand-ins that answer both sides alike.

| What | Compared |
|---|---|
| Trees | 3,691 idles of the plugins and 1,500 made-up ones, 79 graphs, 1,136 trees: the same children in the same order |
| The idle that is chosen | 60,000 times with random conditions, resting idles, replaced graphs and steps: the same idle, the same place in the steps, and the same conditions asked in the same order |
| All idles for an action, and those of markers | 5,000 wishes |
| What can be done with a thing | 9,000 cases with up to 13 sets: the same idles, graphs and files |
| Conditions before somebody is there | 60,000 lists, each of the functions alone at first |
| Attacks | 4,000 cases |
| Places at furniture | All 1,856 pieces of furniture and terminals with places, four times each, in and out: 12,500 places with 36,414 points, and the nearest exit |
| Getting up | 12,000 cases |
| What is in the way | 10,000 cases: the ball, and what stops it |
| Things | 500 things for 60 steps; 10,000 saves; 3,000 meshes with sequences; loading; events; steps that wait |

**Tolerances:** positions within 0.02 units and angles within 0.002, as the game has faster stand-ins for the sine and the arc tangent, and multiplies matrices in another order. Everything else is the same.

**Made-up idles are needed**: no plugin of the game has an idle with steps, and only few are deleted or moved.

PLANTED

## Decisions

- **Trees are made once**, when all idles are read, and never changed. The original's functions that take an idle out of its tree run only when it reads a form again or ends.
- **The list of "loose" idles is not kept**: only what frees idles looks at it. Such idles are in no tree.
- **Conditions come in as one answer for each idle.** So the trees need neither forms nor the world. Only the list of the original for what to ask before somebody is at the furniture looks at single conditions; it is in `f4-world`, which knows forms.
- **What is in the way is a question with a `Passage`**, as `f4-world` does not use `f4-physics`.

## Differences from the original, for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Idles that follow each other in a circle, or are below themselves | Never ends, or crashes | They stay where they are, and one of them is below nothing | Mods that do so work | `circles_come_to_an_end` in `crates/f4-animation/src/idles/tests.rs` |

**Found and kept**, as they decide how people look or move:

- **The last step of a sequence can be lost.** If the last idle below another one names one that was not there yet, the original leaves a gap in front of it. Steps end at a gap. No plugin of the game has steps.
- **An idle stays the first one for an action, also if a later plugin puts it somewhere else.** It is then in both places.
- **Deleted idles** count in `all`, which collects what somebody could do, but not in `choose`.
- **Where a tilted animation ends**: the turn about the y axis comes out the wrong way around, as angles are taken apart in one order and put together in another. Nearly all animations of furniture end upright.
- **The size of somebody counts twice** where they leave furniture without a free exit (`end_from`).
- **A woman of a race whose men and women move alike** has no graph of her own in `own_graphs`. Whoever asks has to ask for a man or for no sex.
- A folder whose name is a single letter and a file below it are joined without `\` in the original. Ours puts one; no file has such a path.

## Ledger

LEDGER

**39 rows of the slice are left `todo`:**

| Rows | What they are |
|---|---|
| 17 of `TESObjectREFR_Animation` | The running graph of something in the world: it is made, updated, connected with sounds, feet and weapons, and thrown away (`InitAnimation`, `UpdateAnimation_GraphManager`, `GetBehaviorRootData` and others). They need the object that holds a `graph::Graph` in the world, which nobody has made yet |
| 5 of the same | Saves: `SaveAnimation`, `LoadAnimation` and what goes through clothes. `Resumed` is the part about sequences, and compared with `LoadAnimation`; the graph itself in a save is not read yet |
| 3 of the same | Whether a graph is at rest (0x140431690, 0x140432170, 0x140433ed0). What they look for is above; it needs the nodes of `graph`, which were not my files |
| 1 | `PlaySequenceSounds` 0x140431d00: `2-node-animations` has compared it. To mark when that is merged |
| 3 of `BGSInteractionUtils` | Copies of Havok's functions for convex shapes: they go with `2-solids` |
| 4 of `TESActorUtils` | Bones of weapons and parts of bodies, whether somebody never moves. They belong to what people wear |
| 5 | Numbers of form types (3), and the model that shows a marker if `bLoadMarkers` is set (2) |
| 1 | `TESIdleForm::CreateDuplicateForm`: who copies idles is not known |

**Compared, but of slice 3, so not marked:**

```text
ported	f4_animation::idles::choice::IdleTrees::possible crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x140140990
ported	f4_animation::idles::choice::IdleTrees::is_any_possible crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x1401408a0
```

## Not tested

- Nothing uses this yet, and nobody looked at it in motion. Real animations of furniture were not put through `Site`: the ways in the test are made up, as the files that say which clip belongs to an event are not read yet.
- Which idle of a marker comes next, in order or by chance, is decided by the AI (`PickPackageIdles`), and is not here.
- That the game gives idles to `IdleTrees` in the order of plugins was read, not run.

## Slices that should follow

1. **Read `AnimEventInfo`**, and implement `Files` with it and `Clips`. Then the ways into all furniture of the owner can be compared with the game from the files on.
2. **The graph of something in the world**: the 17 rows above, with `Watch`, `Reaction` and the trees.
3. **`PickPackageIdles`** and the use of markers, with `possible`.
4. **Who implements `activate::Surroundings`** can answer `knows_how_to_use` with `interactions::find`, and `has_free_place` with `Site::markers_for`.
