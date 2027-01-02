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

| Test | Compared | Time, all in release |
|---|---|---|
| `objects_get_the_same_parts` | All templates of all weapons, armor, people and furniture, each with 40 different conditions and settings: 191,400 assemblies with 798,487 parts. Parts with places and ranks, what they change, names, and that as many dice were thrown. For the same objects, 63,800 choices of a template | 8 s |
| `parts_fit_and_change_the_same` | 1,401 objects with places for parts, 15 times each: seven random parts attached, taken off or switched off, whether each fits, and what is left on them | 2 s |
| `rules_for_names_merge_the_same` | 1,500 merged lists of rules | 1 s |

These are the numbers with `F4_ALL_INSTANCES=1`. Without it, a fifth of them is tried, which takes half a minute in debug.

13 tests in `f4-forms` show the same without the game, with values worked out by hand.

59 errors were planted, one at a time, in every part: the choice of templates and parts, ranks, places, the order of changes, what each operation does, numbers of properties, and names. The tests with the game found 58:

- One of them was found only after the made-up rules for names looked at how weapons shoot more often: a weapon without shooting has 0 there, and not what is usual.
- The one that is left changes nothing: where a part is optional, there are never parts of which nothing is known, so it does not matter whether they are looked at.

The game's own files have no templates that add to each other in a circle, so only a test without the game covers that. It failed before the repair, when the circle was not among all templates of the weapon.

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

324 rows with one call of `cargo xtask mark -`. `O`, `P` and `N` are the tests `objects_get_the_same_parts`, `parts_fit_and_change_the_same` and `rules_for_names_merge_the_same` in
`crates/f4-oracle/tests/record_values/instances.rs`. Long lines are broken here.

```text
ported | f4_forms::instance::choice::Assembler::choose O | 0x1400517b0
ported | f4_forms::instance::choice::Assembler::assemble O | 0x14003b5c0 0x14004a8d0
ported | f4_forms::instance::choice::Assembler::fits O | 0x140050810 0x1400529a0 0x1400521e0 0x140050ae0
ported | f4_forms::instance::choice::levels O | 0x140050a40 0x140050a90 0x140050ef0
ported | f4_forms::instance::Buildable::lineage O | 0x140050bd0 0x140051370 0x14003b950
ported | f4_forms::instance::choice::Collecting::collect O | 0x14004baa0
ported | f4_forms::instance::choice::Collecting::pick_from O | 0x14004c2f0
ported | f4_forms::instance::choice::Collecting::chance O | 0x1402f1ce0 0x1402f49c0
ported | f4_forms::instance::choice::Collecting::remove_loose O | 0x14004d200
ported | f4_forms::instance::choice::Assembler::rank O | 0x1402f2b10
ported | f4_forms::instance::Assembly::can_have P | 0x1402f1b70 0x1402f3a90 0x1402f3b30 0x1402f4b10 0x1402f4910 0x1402f6790
ported | f4_forms::instance::Assembly::attach P | 0x14003bf70
ported | f4_forms::instance::Assembly::detach P | 0x14003c3f0 0x140041150
ported | f4_forms::instance::Assembly::remove_loose P | 0x14003c640
ported | f4_forms::instance::Assembly::first_loose P | 0x14003e510 0x14003e330 0x1400404c0 0x1400409a0
ported | f4_forms::instance::Assembly::group_of P | 0x140047310 0x140047980
ported | f4_forms::instance::change::Assembly::changes O | 0x140355ed0 0x1403343d0 0x1405c7a40 0x140333910 0x1403339e0 0x140333ba0 0x140334210 0x1403342e0 0x140334880 0x140354300 0x1403543d0
  0x140354630 0x140355c80 0x140355d50 0x140356420 0x1405c3ea0 0x1405c41d0 0x1405c7880 0x1405c7950 0x1405c7f50
ported | f4_forms::instance::weapon::MadeWeapon::new O | 0x140324450 0x1403591a0
ported | f4_forms::instance::armor::MadeArmor::new O | 0x140335350
ported | f4_forms::instance::person::MadePerson::new O | 0x1405ce9b0 0x1405c14d0
ported | f4_forms::instance::weapon::MadeWeapon::without_parts O | 0x14034c570
ported | f4_forms::instance::armor::MadeArmor::without_parts O | 0x140331650
ported | f4_forms::instance::person::MadePerson::without_parts O | 0x1405b2d50
ported | f4_forms::instance::person::MadePerson::change_contents O | 0x1405c11c0
ported | f4_forms::instance::change::Change::apply_to O | 0x1402fbc50 0x1402fbcc0
ported | f4_forms::instance::change::Change::apply_to_flag O | 0x1402fbdb0
ported | f4_forms::instance::change::Change::apply_to_amounts O | 0x140155580 0x1402fbe50
ported | f4_forms::instance::change::Change::form O | 0x1402fc330
ported | f4_forms::instance::change::Change::apply_to_list O | 0x140073ab0 0x1402d6cf0
ported | f4_forms::instance::change::Change::apply_to_color O | 0x1405c1570
ported | f4_forms::instance::change::Labels::apply O | 0x140141880 0x140141640 0x140141840 0x1401416e0
ported | f4_forms::instance::change::Block::set_impacts O | 0x140138fc0
ported | f4_forms::instance::change::Block::set_material O | 0x140139080
ported | f4_forms::instance::change::Tuned::change O | 0x14034f070 0x14034eb20
ported | f4_forms::naming::name_of O | 0x14003cdc0
ported | f4_forms::naming::NamingRules::name O | 0x1402d3120
ported | f4_forms::naming::NamingRule::is_met_by O | 0x1402d37f0 0x1402d4e60
ported | f4_forms::naming::NamingRules::merge N | 0x1402d3310 0x1402d3ad0
ported | f4_forms::instance::weapon::MadeWeapon::apply O | 0x14034f240 0x14034f3a0 0x14034f450 0x14034f500 0x14034f5b0 0x14034f710 0x14034f7c0 0x14034f870 0x14034f960 0x14034fa10 0x14034fbb0
  0x14034fc20 0x14034fd00 0x14034fde0 0x14034fe50 0x14034ffa0 0x140350010 0x140350160 0x140350240 0x1403502b0 0x140350320 0x140350400 0x140350470 0x140350520 0x1403505d0 0x1403506b0
  0x1403507d0 0x1403508f0 0x140350a10 0x140350b30 0x140350c50 0x140350d70 0x140350e90 0x140350fb0 0x1403510d0 0x1403511f0 0x140351310 0x140351430 0x140351550 0x140351670 0x1403519e0
  0x1403518e0 0x140351a50 0x140351c50 0x140351790 0x14034ec10 0x14034ed20 0x14034ee30 0x140352190 0x14034f2f0 0x140352240 0x1403523a0 0x1403525b0 0x140351b50 0x140352450 0x140350080
  0x1403500f0 0x140352500 0x14034fac0 0x140352620 0x14034fd70 0x14034f160
ported | f4_forms::instance::weapon::MadeWeapon::apply_other O | 0x14034f920 0x14034fb70 0x14034e890 0x14034e9a0 0x140351d40 0x140351d90 0x140351de0 0x140351e30 0x140351e80 0x140351ed0
  0x140351f20 0x140352150 0x140351fc0 0x140352010 0x140352100 0x14034f050 0x14034f060 0x14034e980 0x14034ea00 0x14034ef40 0x14034efd0 0x1403520b0 0x140352060 0x14034e8a0 0x14034f200
  0x140352690 0x1403526d0 0x14034e990 0x140351f70 0x14034e8f0
ported | f4_forms::instance::weapon::MadeWeapon::property O | 0x14034f2d0 0x14034f430 0x14034f4e0 0x14034f590 0x14034f640 0x14034f7a0 0x14034f850 0x14034f900 0x14034f940 0x14034f9f0
  0x14034faa0 0x14034fb90 0x14034fc00 0x14034fc70 0x14034fd50 0x14034fe30 0x14034fea0 0x14034fff0 0x140350060 0x1403501b0 0x140350290 0x140350300 0x140350370 0x140350450 0x140350500
  0x1403505b0 0x140350660 0x140350680 0x140350770 0x140350890 0x1403509b0 0x140350ad0 0x140350bf0 0x140350d10 0x140350e30 0x140350f50 0x140351070 0x140351190 0x1403512b0 0x1403513d0
  0x1403514f0 0x140351610 0x140351730 0x140351a30 0x140351980 0x140351b10 0x140351d10 0x140351d60 0x140351db0 0x140351e00 0x140351e50 0x140351ea0 0x140351ef0 0x140351f40 0x140352170
  0x140351fe0 0x140352030 0x140352120 0x140351850 0x1403518b0 0x14034ef70 0x14034f010 0x14034ecc0 0x14034edd0 0x14034eee0 0x1403520d0 0x140352220 0x140352080 0x14034f380 0x1403522d0
  0x140352430 0x140352600 0x1403526b0 0x140351c10 0x1403524e0 0x1403500d0 0x140350140 0x140352590 0x140352760 0x14034fb50 0x140351f90 0x140352670 0x14034fdc0 0x140359b50
ported | f4_forms::instance::armor::MadeArmor::apply O | 0x1403330c0 0x1403330e0 0x1403330f0 0x140332fb0 0x140333100 0x1403331a0 0x1403332e0 0x140333380 0x140332fc0 0x140333040 0x140333240
  0x140333420 0x1403330d0 0x140334df0
ported | f4_forms::instance::armor::MadeArmor::property O | 0x140333180 0x140333220 0x140333360 0x140333400 0x1403332c0 0x1403334a0 0x140335780
ported | f4_forms::instance::person::MadePerson::new O | 0x1405c11b0 0x1405c14b0 0x1405c14c0
generated | f4_forms::instance::change::Additions | 0x140331110 0x140331230 0x140331240 0x1403312b0 0x1403312e0 0x1403312f0 0x140331390 0x1403313a0 0x140331430 0x1403314d0 0x1403314e0
  0x140331570 0x140349070 0x1403492e0 0x1403492f0 0x140349370 0x1403493b0 0x1403493c0 0x140349430 0x140349460 0x140349470 0x140349500 0x1403495a0 0x1403495b0 0x140349640 0x1405b2a10
  0x1405b2a20 0x1405b2ac0 0x1405b2ad0 0x1405b2b60 0x1405b2c00 0x1405b2c10 0x1405b2ca0 0x140330dc0 0x140348550 0x1405cc9f0
dropped | Sorts changes by operation in advance. They are applied by operation anyway, so it changes nothing | 0x14004b240
```
