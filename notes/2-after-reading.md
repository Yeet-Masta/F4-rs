# 2-after-reading: what the game does with forms when it has read all plugins

No new dependency. Began at `claude/2-train5`, which is in `main` by now. Slice 1 of `notes/2-map-forms.md`.

## What is done

`Forms::finish` does for all forms what the game's `InitItem` does. It is called once, after the last `Forms::load`.

The game replaces numbers by pointers there. Here, links stay numbers, and following one that leads nowhere gives nothing. So only the rest is left, and each type has it beside its record, in `FormType::link`:

- **Lists lose what does not exist**: keywords, factions, perks, spells, items, effects, packages of scenes, tracks. Two kinds (models of armor, other races of a model) put the last entry in the place of a lost one, which changes the order, and the order counts.
- **Links whose type does not say enough** are taken away if the other form is none of the types that the game wants, such as what a plant gives.
- **Sounds**: a link to a sound in the world (`SOUN`) becomes one to what is heard (`SNDR`).
- **Labels** that are of another kind than the field asks for are taken away.
- **Values**: limits of weapons, explosions, projectiles, echoes and music; the flags of things that explode when they break, and of effects that make walls or bound weapons; decals that impacts take from textures.
- **From other forms**: levels of templates from the templates that they add to, and in `finish.rs` what depends on forms of the same type: armor from other armor, scrap at the price of its components, answers from their groups, extra parts of heads, and scenes in which the player talks.

`form/number.rs` has the numbers that the game has for types, and for types of objects. `finish::OBJECTS` are the 42 types of what the game calls bound objects.

What the brief wanted to be put right:

| What | Now | Compared in |
|---|---|---|
| `EncounterZone::highest_level` | `u8`, as `level_for` already took it | `simple.rs`, `levels.rs` |
| `SpecialPackages::default` | A link to a `FormList` | `people.rs` |
| `HeadPart::flags`, bit 8 | `HeadPart::IS_EXTRA`, and the constants for men and women | `head_parts.rs` |
| Order of `WorldLocation::cells` | `Forms::squares`: `Forms::load` notes for each square of land which location claimed it last. `Territories` uses it | `locations.rs`: 881 squares from 558 records, with `DLCRobot.esm` |

## For others

- **Nobody calls `Forms::finish` yet.** The places that load plugins (`crates/f4/src/view/load.rs`, `f4-world`, tests of other crates) are not files of this task. It is one line behind the last `load`. Until then, lists keep what does not exist, as before.
- `f4_world::places::Atlas` can take its squares from `Forms::squares`, and then be made from finished forms at once.
- Two rules are not built again, as they are in `f4-ai`: attacks for a race (`with_those_of_race`) and the packages of every day (`everyday`).
- `f4_gameplay::dialogue` leaves topics without a branch out by itself (`quest_of`). Finished topics have no quest then, so it does no harm twice.
- What tells others is left out, as the brief says: topics and scenes tell their quest about them, and effects tell the actor values.

## Proof

All C1, in `crates/f4-oracle/tests/record_values/`. It needs `exe plugins`.

`compare` has a second part, in `linked.rs`. All official plugins of the owner and a made-up one are read in their order, here and by the game: it makes each form, runs its own `Load` and then its own `TESForm::InitItem`. Then the same comparison runs again that the records have. For that, the memory of a form gets numbers in the place of addresses for a moment.

The made-up plugin (`linked/made_up.rs`) has 150 to 375 forms of each type, like those of the owner. Some links lead nowhere, some to another type, some to what the game nearly takes, and some to other made-up forms. Values are out of range. There are chains of armor, templates and scenes, groups of answers, and perks with lists of items. The first version of it had 40 of each type and passed; better ones then showed thirteen more rules, so its quality matters more than the number of the owner's forms.

- 102 types and about 260,000 forms are compared like this.
- It ran with 20 other random seeds, too. Seventeen had no difference. With three, the game itself crashed on a made-up condition.
- `form_numbers.rs` asks the game's factories for the numbers, and its own `dynamic_cast` for the objects.
- Seven unit tests (`finish.rs`, `store.rs`, `impact.rs`) run without the game, also in CI.
- **Which functions the tests reach was measured**, not guessed: each test ran once with a breakpoint on each of the 557 functions. Rows are `ported` only if their test ran them and compares what they write.

Not linked against the game, only compared as records: land, cells, what is placed in them, packages, regions, worlds, races, quests, nodes of the story manager, locations, actor values and default objects.

### Time

The whole suite took 3 min 53 s on four busy cores before (6 min 37 s of processor time), and takes 3 min 29 s (6 min 6 s) now with the second part. That is still more than the minute that `common.md` wants. Of large types, `compare` now changes only a share of the records, and always the first ones with each field; of types with more than 20,000 forms the second part takes every eighth, and all made-up ones. `F4_ALL_RECORDS=1` takes all. ALLRUN

`load_form` in `crates/f4-oracle/src/records.rs` counts its numbers from `0xfd000800` now. Before, a long run reached numbers of the owner's forms, and the game, which keeps some things by number, mixed them up.

### Planted errors

30 errors in the rules, one at a time. In the end, the tests found all of them. 14 slipped through at first, as no made-up form had such a case; each led to better made-up forms, and not to an exception. Two more changed nothing, because the code there was not needed; it is gone.

## Found on the way

- Conditions of an effect that does not exist go to the effect before it, even to that of another record if it was the first.
- Lists of pairs (damage, resistances, components, actor values, chances of labels) keep any form that exists, of whatever type.
- Armor that is made from other armor takes nearly all from it, also kinds of damage and actor values. Of models, it only takes the file and the color, not the swapped materials.
- Armor takes no places for parts that do not exist from its base, but keeps its own.
- A scene without its quest loses its actors, phases and actions. If it only lacks one actor, the others move up, and get the bits of those before them.
- An empty list of special packages counts as none.
- Collections do not use the path in their record, but `SCOL\<plugin>\CM<number>.NIF`.
- The reset time of a group of answers can lose 1 on the way to its answers, by rounding.
- The game keeps the number of a missing footstep of armor. Here it is a link to nothing.
- A topic that the player says belongs to no quest if it has no branch. The quest itself drops it.
- A compound sound and the radio of a scene take no sounds in the world, although nearly everything else does.
- For the game, an action is a keyword, a key is a misc item, and what physics can move is a static. Links here have one type, so `Link<Keyword>` to an action stays in such a list, and gives nothing when it is followed.
- An entry of a terminal for a terminal does not take a holotape, and the other way round. `MenuEntry::is_for_holotape` says which it is.
- Idles lose a parent that is an action. Here, `Idle::parent` keeps it: who looks for an idle there finds none.

## Rows for `CHANGES.md`

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Conditions of a magic effect that does not exist, if it is the first of its record | Count for the last effect of the record that was read before | Are lost | Mods with such a mistake | `linked.rs` empties that memory of the game |
| Armor that is made from itself, by way of others | Never ends, and crashes | Stays as it is in its record | Mods with such armor | `armor_takes_what_its_base_has_from_its_base` in `crates/f4-forms/src/finish.rs` |
| Scenes that are their own templates, by way of others | Never end, and crash | End. Whether the player talks is then what the last of them says | Mods with such scenes | `scenes_need_a_quest_with_their_actors`, same file |
| Templates of objects that add to each other in a circle | Never ends | Have no levels | Mods with such objects | None |

## The ledger

458 rows: 390 `ported`, 68 `dropped`. Of the 557 of the slice, 43 were closed by others, and 56 stay open:

| Open | How many | For |
|---|---|---|
| `CopyComponent` of parts of forms that no armor has, and `TESForm`'s | 14 | Who makes forms while the game runs. Here it is `Clone` |
| Icons: `BGSMessageIcon`, `TESTexture` | 5 | The interface. No type keeps them yet |
| Names of factories | 5 | `2-form-basics` or the console, which shows them |
| Soul gems, shouts, words, eyes, menu icons, old scripts | 13 | Nobody: none of the seven plugins has such a record |
| Tints of races and `TESRace::InitItemImpl` | 9 | `looks` and races |
| Locations, default objects | 3 | `2-places` and `2-form-basics`. They need references and all types |
| The rest: `OLD_PART_DATA` (old bodies), textures from materials, lists of weathers, loaders of cells, callbacks of scenes and quests, a link of terminals that `main` has opened again | 7 | The slices of their files |

`cargo xtask mark -` with these lines. `V` is `crates/f4-oracle/tests/record_values`.

```text
MARKS
```

## Not tested

- Scripts of records. Another test compares those.
- Light plugins (`.esl`) in the second part: the owner has none that it reads. `StaticCollection::file` has the rule for their numbers from the original's code.
- The setting `bLoadMarkers`, with which the game gives idle markers a model. It is left out: no player has it.
- Forms of which a later plugin only changes a part, or that it deletes, are left out of the second part. The first one has them.

## What should follow

`2-form-basics` and `3-components` (they use `Forms::finish`), then the line in `crates/f4`, with a look at one cell before and after.
