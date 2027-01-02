# 2-weapons-made: what weapons, armor and people are with their parts

No new dependency. No shared type is changed. Outside the brief's paths, `lib.rs` has two new `mod` lines and the test's `main.rs` has one.

## What is there

- **`f4_forms::instance::Assembly`**: which parts an object has, each with its place, its rank and whether it is switched off, and the template that it was made from. It is all that differs from one object of a form to another one,
  and what a save has to keep. `can_have`, `attach`, `detach` and `remove_loose` say what fits where, as at a workbench.
- **`Assembler`** makes an assembly by chance: it chooses a template by the `Conditions` of a leveled list, then the parts of its collections, by level and keywords, and then the rank of each. `Buildable` is what a form says
  about its parts: weapons, armor, people and furniture.
- **`MadeWeapon`, `MadeArmor`, `MadePerson`**: the object with what its parts change. All 91 properties of weapons that the game changes, 13 of armor and 6 of people. They are calculated from a form and an assembly, and borrow what no part changes.
- **`f4_forms::naming`**: the name of an object with its parts, from its template or by rules (`INNR`), and merging of rules, which scripts can do.

## Proof

Tests are in `crates/f4-oracle/tests/record_values/instances.rs`, with `instances/made_up.rs` for made-up records. They need the profiles `exe` and `plugins`. The game reads the owner's records, links them itself and runs its own functions.
The made-up records are 1,500 parts, 650 objects and their rules for names. They use every property with every operation, ranks, priorities, groups of places and missing forms, much of which the owner's files do not have.

| Test | Compared | Time in release |
|---|---|---|
| `objects_get_the_same_parts` | All templates of all weapons, armor, people and furniture, each with 40 different conditions and settings: 189,920 assemblies with 778,963 parts. Parts with places and ranks, what they change, names, and that as many dice were thrown. For the same objects, 64,120 choices of a template | 8 s |
| `parts_fit_and_change_the_same` | 1,413 objects with places for parts, ten times each: seven random parts attached, taken off or switched off, whether each fits, and what is left on them | 2 s |
| `rules_for_names_merge_the_same` | 1,500 merged lists of rules | 1 s |

13 tests in `f4-forms` show the same without the game, with values worked out by hand.

PLANTED

## Decisions

- **The result is not kept.** The original stores the numbers of each object beside it. Here only the `Assembly` is kept, and `MadeWeapon::new` makes the rest from it. Whoever needs it each frame can keep it for as long as the forms are borrowed.
- **Lists are borrowed from the form** until a part changes them (`Cow`, `Labels`, `Tuned`).
- **`PropertyChange::property` stays a number.** What it means depends on the type of the object, so each type has one table of them (`numbers!`), and a `match` for the rest.
- **Conditions that say nothing and none at all are the same**, so `Assembler::choose` always takes some.
- **Rank 0 counts as 1.**

## What the decompiled text gets wrong

The machine code decided in each of these. Each showed up as a difference in the test.

- `ForEachObjectModPropertyModAndRank` begins its list of priorities with 0. So a template always changes something, also without parts.
- It leaves collections out of the list of priorities only. What they change themselves counts if something else has the same priority.
- `MakeInstance` takes loose parts out of the list and keeps the order of the others, although the text says `RemoveFast`.

## Found and kept

These are "feel", and nobody asked for a change.

- If no level was said, a template is made for its least level plus half the sum of its least and highest one, which is often above the highest.
- A part can take away a label only if another one was added before, and if the last label goes, all of the form are back.
- Parts cannot multiply the color or the experience of people: the original takes 0 for what they had. It can only matter to mods.
- Actor values of weapons and armor (`AVMG`) are read as numbers with a point and then used as whole ones. The owner's files have none.
- Large whole numbers wrap around, such as a damage above 65,535.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| Parts that come with themselves, by way of others | Never ends, and crashes | If they are more than 200 deep, the object has no parts | Mods with such parts. The owner has none | `parts_and_templates_in_a_circle_end` in `crates/f4-forms/src/instance.rs` |
| A template that adds to itself, by way of others | Never ends, and crashes | Each of them counts once | Mods with such a template. The owner has none | the same |
| A part that sets a form of a wrong type, such as a sound where ammunition belongs | Uses it as if it were right, and crashes sooner or later | Sets nothing | Mods with such parts | none |

## For those who own the types

- **`Part::fits` and `Part::associations` have each other's meaning.** An object must have all labels of `associations` (`MNAM`). Those of `fits` (`FNAM`) say how likely the part is where a leveled list names them. The tests of this slice show both.
- **`Attachment::index`** is the least level for the parts of a collection, and only for the others which place they are at.
- **`NamingRules::object_type`**: 0 is not any type. Such rules never give a name.
- **`Equipment::properties`** of weapons and armor are whole numbers for the game, see above.
- `Keyword` has no name for the flag `1 << 15` of its record (only parts that a leveled list names), which `draw.rs` and `instance/choice.rs` both need now.

## Not done or not tested

- **Nothing in the world has an assembly yet**: `CreateInstanceDataForReference`, `AttachModToReference` and `SetDisplayNameFromInstanceData` are `todo`. Reading and writing it in saves (`BGSObjectInstanceExtra::SaveGame`, `LoadGame`) belongs to the saves.
- **Weapons and armor made from another one** (`CNAM`, `TNAM`): the original copies nearly everything from that. The owner's files have none, and it is not done.
- **The player's weapon** gets its times from the animations (`PostApplyMods`). The test has a player without that flag.
- **Models**: which materials and which model of armor is known, but not where a part is put (`Attach3D`, connect points).
- **The rank of parts made at a workbench** (`CalculateRankForPlayerMadeMod`), loose items of parts, and limbs that lose parts (`RemoveModsOnLimb`).
- The filters for a menu (`BGSMod_Filter`), and the names, units and directions of properties for it.
- Changes whose value is no number, a broken link where the original does not look, and comparisons with values that are no number. The original reads an address or takes either branch.
- The owner's texts are not in the test, which needs only the plugins: made-up ones stand in for them.

## Slices that should follow

1. Assemblies in the world and in saves, with the name that is kept.
2. Where parts are put on a model, and their materials.
3. The workbench: which parts one can make (`COBJ`), ranks and loose items.
4. Weapons and armor made from others, if a mod needs them.

## Ledger

LEDGER
