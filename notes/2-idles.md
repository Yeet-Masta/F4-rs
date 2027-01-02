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
4. For furniture: `sets_for` and `own_graphs`, made into `Graph`s by `Graph::of_set`, then `interactions::find` with `Foresight::holds`, for the action at place 138 among the default objects (in) or 139 (out). Each `Interaction` with its `Track` becomes a `Way`, and `Site::entries` or `exits` puts them into the world.

## What is needed from others

| What | Who has it |
|---|---|
| Which clip a graph plays after an event, its events for attacks, and the graph whose idles it uses (`Files::clip_for`, `GraphEvent`, `Graph::idles`) | `AnimEventInfo` in `AnimTextData`, which nobody reads yet: slice 28 of `notes/2-map-engine.md` |
| `Files::has_clip` | `library::Clips::find` |
| Whether something is in the way | `f4_physics::Physics::sweep` with `Use::sweep`. Lengths are in units of the game |
| The nearest ground | `f4_navigation` |
| Whether a graph moves anything (`Watch::update`) | `f4_animation::graph`. In the original, a graph is at rest if none of its active nodes is a sequence of a mesh, a transition, or a clip that is not `Play::ByUser` |
| `Ended::of` | `f4_scene::moving`, whose `events` say which sequences are over |

## Proof

`crates/f4-oracle/tests/idles`, 19 tests, all against the game, 20 s in debug and 5 s in release. Profiles: `exe plugins`. The game reads the idles and furniture of `Fallout4.esm` and the six add-ons itself, and runs its own functions; what these ask the rest of the world comes from stand-ins that answer both sides alike.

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

### Planted errors

46, one at a time, in every module. 44 were found at first. The two that were missed have cases now that find them: a step whose event has a single letter, and an event that only begins like an attack of two (`syncStart`).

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

## Checked against the rules of `rust-port`

The whole diff, for `own`, `api`, `type`, `trait`, `name`, `num`, `pat`, `closure`, `coll`, `doc`, `test`, `unsafe`, `lint` and `anti`. Repaired: a negated comparison of floats, a function of a test with more than 100 lines, a type that was hard to read, and functions of the game that one test replaced for all others. They are put back now (`Replaced`), but for those of the trees, which no other test needs.

Left aside:

- `test-proptest-properties`: the cases depend on the plugins and on each other (people in the middle of steps), so the tests draw them with `Random` and fixed seeds.
- `num-float-compare`: the tolerances above.
- `type-no-stringly`: events of things are compared as text, as `Reaction::to` is the place where the text becomes an enum.

## Ledger

132 rows closed by `cargo xtask mark -`: 69 `ported`, 36 `generated` (constructors, destructors, lists and names), 27 `dropped`:

| Dropped | Why |
|---|---|
| 0x1405a9940, 0x1405a9db0, 0x1405a9dd0 | F4_forms::Forms has the editor ids |
| 0x1405a8660, 0x1405a96a0, 0x1405aafb0, 0x1405aab00 | Takes an idle that goes out of its tree; trees are made once all idles are read |
| 0x1405aaac0, 0x1405aaf80 | Idles that are in no tree have a list that nothing reads |
| 0x1401995e0, 0x14019cba0 | Only says which animations to read early |
| 0x14019bee0, 0x14019bef0, 0x14019bf10, 0x14019bf20, 0x14019bf50, 0x14019bf60 | Gives one of the default objects; whoever needs the label gets it |
| 0x1404307e0, 0x1404307f0, 0x1404315c0 | Always the same answer: only other classes have a real one |
| 0x140430ad0, 0x1404314e0, 0x1404314f0 | Does nothing |
| 0x140568410 | One flag of the form |
| 0x1401a30d0, 0x1401a30e0 | The class of a shape is a variant of f4_physics::Shape |
| 0x140567ee0 | Only turns numbers of forms into pointers after reading; links are found here when they are followed |

The commands, with tabs between the columns:

```text
ported	f4_animation::idles::IdleTrees::new crates/f4-oracle/tests/idles/trees.rs::all_trees_are_the_same	0x1405aa220 0x1405aa330 0x1405aaa20 0x1405a8c90
ported	f4_animation::idles::order_of_hanging crates/f4-oracle/tests/idles/trees.rs::all_trees_are_the_same	0x1405aa3b0
ported	f4_animation::idles::IdleTrees::hang crates/f4-oracle/tests/idles/trees.rs::all_trees_are_the_same	0x1405a8de0
ported	f4_animation::idles::IdleTrees::pull_followers crates/f4-oracle/tests/idles/trees.rs::all_trees_are_the_same	0x1405a8f40
ported	f4_animation::idles::IdleTrees::root crates/f4-oracle/tests/idles/trees.rs::all_trees_are_the_same	0x1405aac80
ported	f4_animation::idles::IdleTrees::steps crates/f4-oracle/tests/idles/trees.rs::the_same_idle_is_chosen	0x1405a94c0 0x1405a94e0
ported	f4_animation::idles::choice::IdleTrees::choose crates/f4-oracle/tests/idles/trees.rs::the_same_idle_is_chosen	0x1405ab170 0x1405a9290
ported	f4_animation::idles::choice::Wish::roots crates/f4-oracle/tests/idles/trees.rs::the_same_idle_is_chosen	0x1405aad20 0x1405aabb0
ported	f4_animation::idles::choice::IdleTrees::next crates/f4-oracle/tests/idles/trees.rs::the_same_idle_is_chosen	0x1405ab070
ported	f4_animation::idles::choice::IdleTrees::step crates/f4-oracle/tests/idles/trees.rs::the_same_idle_is_chosen	0x1405abb00
ported	f4_animation::idles::choice::IdleTrees::pick crates/f4-oracle/tests/idles/trees.rs::the_same_idle_is_chosen	0x1405a92b0
ported	f4_animation::idles::choice::IdleTrees::pick_below crates/f4-oracle/tests/idles/trees.rs::the_same_idle_is_chosen	0x1405a93b0
ported	f4_animation::idles::choice::IdleTrees::all crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x1405ab4d0 0x1405ab520
ported	f4_animation::idles::choice::IdleTrees::gather crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x1405abd10 0x1405ac6e0
ported	f4_animation::idles::choice::IdleTrees::has_action crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x1405ab380
ported	f4_animation::idles::choice::IdleTrees::is_possible crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x1405a9450
ported	f4_animation::idles::choice::IdleTrees::all_of crates/f4-oracle/tests/idles/ways.rs::the_same_can_be_done_with_things	0x1405ab7c0 0x1405ad5a0
ported	f4_world::furniture::foresight::Foresight::holds crates/f4-oracle/tests/idles/ways.rs::the_same_conditions_are_asked_before	0x1405ac7c0
ported	f4_world::furniture::foresight::Foresight::verdict crates/f4-oracle/tests/idles/ways.rs::the_same_conditions_are_asked_before	0x1405ad120
ported	f4_animation::idles::waiting::Follows::after crates/f4-oracle/tests/idles/things.rs::the_same_steps_wait	0x14016ae90
ported	f4_animation::idles::waiting::Waiting::add crates/f4-oracle/tests/idles/things.rs::the_same_steps_wait	0x14016b150
ported	f4_animation::idles::waiting::Waiting::take crates/f4-oracle/tests/idles/things.rs::the_same_steps_wait	0x14016af20
ported	f4_animation::idles::interactions::sets_for crates/f4-oracle/tests/idles/ways.rs::the_same_can_be_done_with_things	0x1401a1fb0 0x1401a00d0 0x14019c020
ported	f4_animation::idles::interactions::sets_for crates/f4-oracle/tests/idles/ways.rs::the_same_attacks_are_found	0x14019c030 0x14019b3e0
ported	f4_animation::idles::interactions::own_graphs crates/f4-oracle/tests/idles/ways.rs::the_same_can_be_done_with_things	0x14019c110
ported	f4_animation::idles::interactions::Graph::of_set crates/f4-oracle/tests/idles/ways.rs::the_same_can_be_done_with_things	0x14019c380
ported	f4_animation::idles::interactions::find crates/f4-oracle/tests/idles/ways.rs::the_same_can_be_done_with_things	0x14019c530 0x14019ccf0 0x140198e80 0x140199140
ported	f4_animation::idles::interactions::find crates/f4-oracle/tests/idles/ways.rs::running_graphs_can_play_the_same	0x140199410
ported	f4_animation::idles::interactions::interaction crates/f4-oracle/tests/idles/ways.rs::running_graphs_can_play_the_same	0x14019c9d0 0x140199b60
ported	f4_animation::idles::interactions::attacks crates/f4-oracle/tests/idles/ways.rs::the_same_attacks_are_found	0x140199dc0 0x140199fd0 0x1401a17c0
ported	f4_world::furniture::Site::entries crates/f4-oracle/tests/idles/seats.rs::places_at_furniture_are_the_same	0x14019b1c0
ported	f4_world::furniture::Site::exits crates/f4-oracle/tests/idles/seats.rs::places_at_furniture_are_the_same	0x14019b2d0
ported	f4_world::furniture::Site::places crates/f4-oracle/tests/idles/seats.rs::places_at_furniture_are_the_same	0x14019cf10
ported	f4_world::furniture::nearest_exit crates/f4-oracle/tests/idles/seats.rs::places_at_furniture_are_the_same	0x14019b7b0
ported	f4_world::furniture::end_from crates/f4-oracle/tests/idles/seats.rs::leaving_leads_to_the_same_place	0x14019b3f0 0x14019b650 0x14019bb20 0x14019bd80
ported	f4_world::furniture::Site::way_up crates/f4-oracle/tests/idles/seats.rs::people_get_up_with_the_same_idle	0x14019a8e0
ported	f4_world::furniture::Use::sweep crates/f4-oracle/tests/idles/seats.rs::the_same_things_are_in_the_way	0x14019a200
ported	f4_world::furniture::Use::upright_cosine crates/f4-oracle/tests/idles/seats.rs::the_same_things_are_in_the_way	0x14019bf80 0x14019bf90
ported	f4_core::maths::transform::Transform::mul crates/f4-oracle/tests/idles/seats.rs::places_in_places_are_the_same	0x1401a0d00
ported	f4_animation::objects::Watch::update crates/f4-oracle/tests/idles/things.rs::things_come_to_rest_at_the_same_time	0x140431710
ported	f4_animation::objects::Watch::wake crates/f4-oracle/tests/idles/things.rs::things_come_to_rest_at_the_same_time	0x140431240
ported	f4_animation::objects::Ended::of crates/f4-oracle/tests/idles/things.rs::sequences_end_in_the_same_way	0x1404318e0
ported	f4_animation::objects::Saved::has_sequences crates/f4-oracle/tests/idles/things.rs::saves_keep_the_same_animations	0x140432270
ported	f4_animation::objects::Saved::when_unloading crates/f4-oracle/tests/idles/things.rs::saves_keep_the_same_animations	0x140431500
ported	f4_animation::objects::Saved::when_saving crates/f4-oracle/tests/idles/things.rs::saves_keep_the_same_animations	0x140431550
ported	f4_animation::objects::Reaction::to crates/f4-oracle/tests/idles/things.rs::things_react_to_the_same_events	0x1404305e0
ported	f4_animation::objects::graph_of_project crates/f4-oracle/tests/idles/things.rs::graphs_of_things_have_the_same_name	0x1405ab930
generated		0x14016a8f0 0x14016a940 0x14016a990 0x14016a9e0 0x14016adf0 0x14016b520 0x14016ba10 0x14019df80 0x14019e700 0x14019f1b0 0x1401a06a0 0x1401a11e0 0x1401a1240 0x1401a12a0 0x1401a3260 0x1405a8410 0x1405a9ce0 0x1405aa020 0x1405aa0f0 0x1405aa110 0x1405aa120 0x1405aa1b0 0x1405aa690 0x1405aa8a0 0x1405acf40 0x1405adaf0 0x1405add80 0x1405addb0 0x1405addd0 0x1405ade40 0x1405ae200 0x1405ae320 0x140431bf0 0x1404313b0 0x140431420 0x140433550
```

**39 rows of the slice are left `todo`:**

| Rows | What they are |
|---|---|
| 17 of `TESObjectREFR_Animation` | The running graph of something in the world: it is made, updated, connected with sounds, feet and weapons, and thrown away (`InitAnimation`, `UpdateAnimation_GraphManager`, `GetBehaviorRootData` and others). They need the object that holds a `graph::Graph` in the world, which nobody has made yet |
| 5 of the same | Saves: `SaveAnimation`, `LoadAnimation` and what goes through clothes. `Resumed` is the part about sequences, and compared with `LoadAnimation`; the graph itself in a save is not read yet |
| 3 of the same | Whether a graph is at rest (0x140431690, 0x140432170, 0x140433ed0). What they look for is above; it needs the nodes of `graph`, which were not my files |
| 1 | `PlaySequenceSounds` 0x140431d00: `2-node-animations` has compared it, and is in `main`. Not marked, as it is not work of this task, and its test needs meshes that were not there. The command is below |
| 3 of `BGSInteractionUtils` | Copies of Havok's functions for convex shapes: they go with `2-solids` |
| 4 of `TESActorUtils` | Bones of weapons and parts of bodies, whether somebody never moves. They belong to what people wear |
| 5 | Numbers of form types (3), and the model that shows a marker if `bLoadMarkers` is set (2) |
| 1 | `TESIdleForm::CreateDuplicateForm`: who copies idles is not known |

**Compared, but not marked:** the first two are of slice 3, the last is the work of `2-node-animations`.

```text
ported	f4_animation::idles::choice::IdleTrees::possible crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x140140990
ported	f4_animation::idles::choice::IdleTrees::is_any_possible crates/f4-oracle/tests/idles/trees.rs::the_same_idles_are_possible	0x1401408a0
ported	f4_scene::moving::Moving::events crates/f4-oracle/tests/moving_meshes.rs::meshes_move_as_in_the_game	0x140431d00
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
