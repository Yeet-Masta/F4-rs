# 2-races: what races give their people, and what perks answer

No new dependency. Needs `2-map-forms`, which is merged into the branch. Slice 26 of its note.

## What is done

All of it is in `f4-forms`, in new files beside the types that were there. Nothing that was there changed its meaning.

| File | What it says |
|---|---|
| `race/movement.rs` | `Way` (walk, swim, fly, sneak), the movement type of a race for it or the usual one, and the highest speeds of a race for a movement type |
| `race/figure.rs` | Skeletons by sex and with bones for the face, the project that moves somebody, parts of the body, slots, usable weapons, and how bones differ with the build |
| `race/face.rs` | Changes of the face, their groups, pairs of opposite changes, regions and parts of heads, by number, name or kind |
| `race/attack.rs` | How many seconds ordinary attacks take, from the animations that somebody can use |
| `body/slots.rs` | Which slots cover which others: base slots, choices, conflicts, what is for items |
| `body/find.rs` | Parts of a body by kind or condition, the usual body and that of the player, which parts can be crippled, and which effects end when one is healed |
| `movement/names.rs` | Movement types by the names that animations use |
| `perk/place.rs` | The 158 places that ask perks: name, what they ask for, and who and what they are about |
| `perk/answer.rs` | For whom an entry works, what it answers, what scripts are told, and old records that name actor values by number |

## Proof

`crates/f4-oracle/tests/races/`, all C1. It needs `exe plugins`, and takes about a second in debug.

The game reads all records of races, slots, movement types, bodies, parts of heads and actor values itself, finds the forms that they link to, and runs its own `InitItemImpl` on each race, slot, movement type and body. Then both sides are asked the same questions, for the owner's plugins and for a made-up one. That has 60 each of slots, movement types, bodies and races with what the owner's do not have: links to nothing and to forms of another type, the same type or number twice, names that differ only in case.

| Test | Asks |
|---|---|
| `links` | 50 links of each race after `InitItemImpl`: the same form, or none |
| `movements` | Speeds and data of each race with each movement type, the four ways, and all names, also of deleted forms |
| `bodies` | Files, projects, slots, weapons, parts by kind, condition and slot, bones, length of attacks with random animations, effects of wounds |
| `faces` | Changes by number, for both sexes and for one; groups; regions; parts by kind |
| `slots` | Each slot with each other one: covers, needs, conflicts, places and numbers |
| `perks` | The table of places; each entry of all perks of the owner and of 3,000 made-up ones, through the game's own `HandleEntryPoint` with its conditions, scripts and answers; old records |

What is cut off: the lists of animations, the files with bones of faces, and what an answer does in the world (items, spells, variables), which the test remembers instead. Conditions are true or false at random.

**Planted errors:** 23 in the code, and the tests found all of them. Two needed better data first: nothing in the made-up plugin was deleted, and hardly any race had speeds for the same type twice. Making movement types deleted also showed a mistake in the port: a deleted one was to hide others with its name, and in the original it does not.

## Found on the way

- **Lists lose forms that do not exist by putting the last entry in their place.** So which of two speeds for one movement type counts can change when a mod is missing.
- **"Can use weapons" leaves out guns, grenades and fists.** It is asked when somebody looks for a weapon to pick up.
- **Attacks count for the average if their chance is above 0.** The decompilation calls that field the factor for damage.
- **Items of a perk are left out if they are no objects.** The decompilation says "not playable".
- **A perk's choice has two flags that were not known:** 1 happens without a choice, 2 takes the place of what one usually does. `Operand::Choice::flags` can say so now. I left its comment, as `2-after-reading` is in these files.
- **The player's body has no record** in the owner's plugins. The original makes an empty one, and then uses that of the race. `BodyParts::of_player` gives nothing.

## Wrong in files that are not mine

- `f4_forms::combat::EquipSlot` drops two flags of `DATA`: 2 (parents are optional) and 4 (for items). `slots::needs` and `slots::is_for_items` take them as functions. With two more fields these parameters go away.
- `f4_ai::perks::change_number` (`2-ai-values`) looks at `entry.operand`. It should look at `entry.works_with()`, or entries of old records do nothing. No perk of the owner has one.
- `record_values/body.rs` means to try all kinds of parts, but writes the kind into bytes 60 and 61 of `BPND`. These belong to a scale; flags and kind are at 64 and 65. So its made-up parts all have kind 0.

## What others have, or need

- `2-who-appears` has the parts of heads and the usual changes of the face. `face::slider`, `group_of_slider` and `part_of_kind` take lists, so that its `face_sliders`, `face_shapes` and `default_head_parts` fit. The test leaves out races without changes of their own for the first two.
- `f4_ai::perks::Place` is a number. `PerkPlace::new(place.0)` says what it is about, and `PerkChange::holds` is the closure that `Perks::ask` wants.
- `average_seconds` needs the animations of `2-clips`, and `effects_of_wound` the list of effects in the world.

## Decisions

- **The table of places is in the code**, as the settings are, with names, because the program does not read the executable. A test compares all of it.
- **A slot that is made of itself is left out** where it comes up again. The original never ends.
- **Loading models early is dropped** (`QueueModels`): it changes nothing that one sees, and `f4_scene` reads what it shows.
- **Body parts of records before version 78** of the format stay unread, as before. All of the owner's have 131.

## Rows for `CHANGES.md`

| What | Original | Here | Who could notice | Test |
|---|---|---|---|---|
| A slot for equipment that is made of itself | Never ends | Left out | Mods with such a slot | `body::slots::tests::a_slot_made_of_itself_ends` |

## Not tested, and open

- **`TESRace::InitItemImpl` stays `todo`.** Its links, lists, names and project are here and compared, the usual changes of the face are in `2-who-appears`, and the bones of faces in `2-heads`. Missing is the height of the head (`fDefaultHeadHeight`) from the files in `AnimTextData`, which belong to `2-clips`.
- **Six rows of shouts stay `todo`**: `0x140558460`, `0x1405589d0`, `0x140558a50`, `0x140558bd0`, `0x140558bf0`, `0x140558c80`. The owner's plugins have none, and `2-map-forms` asks the owner whether they are to be read for mods.
- **Entries that work with actor values of the owner** were not run in `perks`; their arithmetic is compared in `2-ai-values`. That scripts are told about them was read in the code only.
- Asking a place for each graph of an actor (`0x140563000`) stays `todo`: it needs the actor's graphs. `works_when_gained` says when.
- Real names of regions of faces are in the files with texts, so regions were found by name only in made-up races.
- Five rows were done by branches that came into `main` meanwhile, and are marked with their tests: their only callers are. They were not called by themselves.

`0x14060a1d0` walks tints for the menu of faces and goes with slice 25. Loading, `InitItem`, `ClearData` and numbers of types are slice 1.

## Checked against the rules

Categories `own`, `err`, `name`, `pat`, `api`, `type`, `trait`, `conv`, `doc`, `num`, `coll`, `test`, `unsafe`, then `anti`. Repaired: the table of places was a `const` and is a `static`; three comments said more than is known or something wrong; a test of 130 lines was cut. Left aside:

- `type-no-stringly` and `type-enum-states` for the sex: it is 0 or 1, as in all of `f4_forms::race`.
- `coll-set-membership`: slots have at most three parents, so a list of those that the walk is in is enough.

## Ledger

`cargo xtask mark -` with these lines, 145 rows: 70 `ported`, 59 `dropped`, 16 `generated`, and then five more. `main` had closed 12 of them too, as nothing reaches them: `ported` stayed where the two differ, and `0x14055e660` became `dropped`. `T` is `crates/f4-oracle/tests/races`, and `V` is `crates/f4-oracle/tests/record_values`.

```text
ported  f4_forms::body::find::BodyPart::can_be_crippled T/bodies.rs::bodies_have_the_same_parts  0x14055d030
ported  f4_forms::body::find::BodyPart::effects_of_wound T/bodies.rs::effects_of_wounds_end  0x14055d170 0x14055dcc0
ported  f4_forms::body::find::BodyParts::part T/bodies.rs::bodies_have_the_same_parts  0x14055f600
ported  f4_forms::body::find::BodyParts::part_with_condition T/bodies.rs::bodies_have_the_same_parts  0x14055f620
ported  f4_forms::body::slots::BodyParts::part_for_slot T/bodies.rs::bodies_have_the_same_parts  0x14055f660
ported  f4_forms::body::find::BodyParts::usual T/bodies.rs::bodies_have_the_same_parts  0x14055f7a0
ported  f4_forms::body::slots::is_for_items T/slots.rs::the_same_slots_are_for_items  0x140563aa0 0x140564860 0x1405656e0
ported  f4_forms::body::slots::conflict T/slots.rs::slots_cover_the_same  0x1405640f0
ported  f4_forms::body::slots::uses T/slots.rs::slots_cover_the_same  0x1405641b0
ported  f4_forms::body::slots::base_slots T/slots.rs::slots_cover_the_same  0x140564240 0x1405642f0 0x1405643b0 0x1405652e0 0x1405653a0 0x140565630
ported  f4_forms::body::slots::choices T/slots.rs::slots_cover_the_same  0x140564470 0x140564530 0x1405645f0 0x140565890 0x140565930 0x1405659f0
ported  f4_forms::movement::names::MovementNames::get T/movements.rs::names_mean_the_same_movement_types  0x14056cf30
ported  f4_forms::race::movement::Way::usual T/movements.rs::races_move_at_the_same_speeds  0x14056cfe0
ported  f4_forms::race::movement::Race::movement T/movements.rs::races_move_at_the_same_speeds  0x140602ac0
ported  f4_forms::race::movement::Race::top_speeds T/movements.rs::races_move_at_the_same_speeds  0x140602a40 0x140606de0
ported  f4_forms::race::movement::Race::movement_type T/movements.rs::races_move_at_the_same_speeds  0x1406029d0
ported  f4_forms::movement::MovementType::default V/simple.rs::more_records_mean_the_same  0x14056c7c0
ported  f4_forms::race::Race::default V/races.rs::races_mean_the_same  0x1405fde60
ported  f4_forms::perk::Perk::default V/perks.rs::perks_mean_the_same  0x1405703f0
ported  f4_forms::race::figure::Race::skeleton T/bodies.rs::races_have_the_same_files  0x1405fe450
ported  f4_forms::race::figure::Race::project T/bodies.rs::races_have_the_same_files  0x140603780
ported  f4_forms::race::figure::Race::bone_scales T/bodies.rs::bones_differ_the_same  0x140602910
ported  f4_forms::race::figure::Race::bone_limits T/bodies.rs::bones_differ_the_same  0x1406064f0
ported  f4_forms::race::figure::Race::parts T/bodies.rs::bodies_have_the_same_parts  0x140602970
ported  f4_forms::race::figure::Race::can_use T/bodies.rs::races_can_hold_the_same  0x140603f90
ported  f4_forms::race::figure::Race::can_use_weapons T/bodies.rs::races_can_hold_the_same  0x140603fb0
ported  f4_forms::race::figure::Race::can_use_melee_weapons T/bodies.rs::races_can_hold_the_same  0x140603fd0
ported  f4_forms::race::figure::Race::is_playable T/bodies.rs::races_can_hold_the_same  0x14060f810
ported  f4_forms::race::face::part_of_kind T/faces.rs::changes_of_the_face_are_found_alike  0x140602bf0
ported  f4_forms::race::face::slider T/faces.rs::changes_of_the_face_are_found_alike  0x140604490
ported  f4_forms::race::face::Head::region T/faces.rs::changes_of_the_face_are_found_alike  0x140604a90
ported  f4_forms::race::face::Race::face_shape T/faces.rs::changes_of_the_face_are_found_alike  0x140604da0 0x140606590 0x140609ed0
ported  f4_forms::race::face::Head::shape T/faces.rs::changes_of_the_face_are_found_alike  0x140604e20
ported  f4_forms::race::face::group_of_slider T/faces.rs::changes_of_the_face_are_found_alike  0x140604e80
ported  f4_forms::race::attack::Attacks::average_seconds T/bodies.rs::attacks_take_as_long  0x140606ba0
ported  f4_forms::perk::place::PerkPlace::new T/perks.rs::places_ask_for_the_same  0x1429d2d30
ported  f4_forms::perk::place::PerkPlace::things T/perks.rs::entries_work_for_the_same_and_answer_alike  0x140560f00 0x140570270
ported  f4_forms::perk::answer::PerkChange::holds T/perks.rs::entries_work_for_the_same_and_answer_alike  0x140560d00 0x140561220 0x14056fb10
ported  f4_forms::perk::answer::PerkChange::answer T/perks.rs::entries_work_for_the_same_and_answer_alike  0x1405613f0 0x140561be0 0x140561db0 0x140561eb0 0x140561f20 0x140561ff0
ported  f4_forms::perk::answer::PerkChange::id_for_scripts T/perks.rs::entries_work_for_the_same_and_answer_alike  0x140562b90 0x1405620e0 0x140570250
ported  f4_forms::perk::answer::PerkChange::works_when_gained T/perks.rs::entries_work_for_the_same_and_answer_alike  0x140562780 0x1405620d0
ported  f4_forms::perk::answer::PerkChange::works_with T/perks.rs::old_records_name_values_alike  0x1405623c0 0x140563810
dropped  nothing in the executable refers to it  0x14055f6d0 0x140565510 0x140565460 0x1405655a0 0x1405657f0 0x1405720e0 0x1405721e0 0x140572a90 0x140572b70 0x140602c50 0x140602eb0 0x140604f90 0x140606780 0x1406098e0
dropped  only functions that nothing reaches refer to it  0x1406030a0 0x1406083e0 0x140608540 0x1406038c0
dropped  only says which models to read early; f4_scene reads them when they are shown  0x14055d2f0 0x14055f980 0x140607c60
dropped  only for records older than version 78 of the format, which no plugin of the game has  0x14055e6f0
dropped  PerkEffect and Operand are enums, so nothing asks for the class  0x140563860 0x140563870 0x140563880 0x140563890 0x1405638a0 0x1405638b0 0x1405638c0 0x1405638d0 0x14056f540 0x1405734c0 0x140573750 0x140573760 0x140573770 0x140573780 0x140573800 0x140573820 0x1405742b0
dropped  entries are found by way of their perk, and need not know it  0x1405620f0 0x140562100 0x14056f530 0x140570230
dropped  whoever gives a perk tells the others itself; nobody registers for it  0x14056f2d0 0x14056f300 0x140571890
dropped  whoever loads the plugins checks the chains of perks; nothing registers for it  0x140570580 0x140573f90
dropped  lets go of the reference that conditions about objects borrow; here the caller says what they are about  0x1405705a0
dropped  MovementNames only has forms that are there  0x14056c830 0x14056d040
dropped  f4_forms::Forms has the editor ids  0x140606ac0 0x14060f5a0 0x14060f5e0
dropped  one field of the form: its tags for sounds  0x1406029a0 0x1406029b0
dropped  one field: RaceNumbers::part_explosion  0x140603ea0
dropped  one look into a list: whether it has a part, or what is at a place  0x140603140 0x140604a50
generated    0x14055c1b0 0x14055e660 0x14055f080 0x140563310 0x1405639f0 0x140565db0 0x1405704c0 0x1405731c0 0x1405735e0 0x1405fe110 0x140607030 0x140607b20 0x140608fd0 0x14060c630 0x14060ec60 0x1406106e0
ported  f4_ai::perks::Perks::rank crates/f4-oracle/tests/actor_values/perks.rs::ranks_come_and_go  0x140571740
ported  f4_ai::perks::Perks::raise crates/f4-oracle/tests/actor_values/perks.rs::ranks_come_and_go  0x140571770
ported  f4_ai::perks::Perks::apply_all_again crates/f4-oracle/tests/actor_values/perks.rs::people_have_their_perks  0x1405717f0
ported  f4_scene::head::regions::BoneChange::of crates/f4-oracle/tests/heads.rs::heads_are_as_the_finished_ones  0x140604cd0
ported  f4_forms::looks::Race::tint crates/f4-oracle/tests/record_values/templates.rs::people_take_the_same_from_templates  0x14060a0a0
```

## Slices that should follow

- Two more fields in `EquipSlot`, and `works_with` in `f4_ai`: small repairs, see above.
- What somebody wears and holds: `BGSEquipType` and the equip manager can use `base_slots`, `choices` and `conflict`.
- The head's height and the animations of attacks, in `2-clips`.
