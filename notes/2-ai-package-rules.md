# 2-ai-package-rules: when a package runs (AI4)

No new dependency from outside. `f4-ai` uses `bitflags`, which the workspace has, and four crates of ours; `f4-oracle` has `f4-ai` and `f4-world` for tests. That changes `Cargo.toml` of the workspace and of both crates, and `Cargo.lock`, which were not in the brief.

## Result

| Module | What it says |
|---|---|
| `packages::rules` | Whether somebody can run a package now (`can_run`), and which ones of a person's list are for every day (`everyday`) |
| `rules::schedule` | Whether a schedule fits a time, also over midnight, and which one begins first |
| `rules::flags` | The 24 flags of a package that are known, the 11 for what people do besides, speeds, and what interrupts somebody. `Manner` is how somebody behaves now: as the package says, changed by steps, or taken over from the package that is interrupted |
| `rules::kind` | The 45 kinds of packages, which of them interrupt others, and which of 52 actions an older one leads to |
| `rules::objects` | The 29 kinds of objects that packages are about, such as any bed or any food |
| `rules::attacks` | The attacks of a person together with those of a race, the strongest one, and which events begin one |
| `rules::causes` | Who is to blame for something, by a number that saves have. `Causes` is the part `ActorCauses` of a save |
| `conditions` | Whom a condition is about, what its function gets, and whether it is true |

**The functions for conditions are not here.** Whoever has the world implements `conditions::Surroundings`, which answers 13 questions. For each function it says what its parameters are (`signature`), and asks it (`ask`).
So the game's table of 479 functions is not copied into the repository. Each function brings its own line with it when it is ported.

## Proof

19 tests in `crates/f4-oracle/tests/package_rules.rs`, all ignored, as they need the executable, and five of them the plugins. They take 7 seconds in debug, and all results are equal. 24 more in `f4-ai` need nothing.

Where the game asks the world, functions of the test answer. They make the answer out of the numbers in the question, and the test's `Surroundings` does the same.

| Test | What it compares with the game's own function |
|---|---|
| `packages_of_the_game_run_at_the_same_hours` | All 131 different schedules of the owner's 4,890 packages, as the game loaded them: each hour of a year, at the full hour and at another minute |
| `made_up_schedules_mean_the_same` | The same for 119 made-up ones: every number for days of the week and months, ends of months, over midnight, negative and very long times |
| `the_same_things_keep_a_package_from_running` | 79,488 combinations of each flag, each kind, a link, "once a day", and conditions of the package and its template |
| `schedules_begin_in_the_same_order` | Each pair of 212 schedules |
| `lists_keep_the_same_packages`, `the_same_packages_are_for_every_day` | 2,000 lists, and each kind with each interruption, with a quest and without |
| `flags_have_the_bits_of_the_game`, `steps_and_other_packages_change_the_same_flags` | The game's functions for single flags, and 20,000 changes |
| `older_packages_lead_to_the_same_actions`, `actions_want_the_same_targets` | Each kind with 98 aims, and each action with each kind of target |
| `objects_are_of_the_same_kinds` | 400 records of each of 26 types (all with `F4_ALL_OBJECTS`), and changed ones |
| `people_have_the_same_attacks`, `events_begin_the_same_attacks` | The 101 races with attacks, each together with 12 others |
| `causes_have_the_same_numbers_and_go_into_saves_alike` | 78 causes: their numbers, what is found and forgotten, and all bytes of their part of a save, written and read |
| `conditions_of_plugins_are_asked_the_same` | 14,736 different conditions of the owner's plugins: whom they are about, both parameters, and the result |
| `functions_are_asked_the_same` | 28,740 made-up ones: each of the 479 functions 60 times, with each subject and each meaning of the parameters |
| `several_conditions_are_joined_the_same_way` | 4,000 lists of up to four, also with one function left out |
| `forms_have_the_same_scope`, `three_parameters_and_other_forms_are_kept_the_same_way` | Quest and inputs by type of form, and the rest |

The comparison found one mistake in the port: to explore with a link to a person led somewhere, where the game does nothing.

### Planted errors

65 different ones, one at a time, in all files of the two modules. 59 were found by the tests against the game. The other six:

- **3 showed gaps, which the tests try now**: hours below -1, a global that is missing, and the number of an input above 255 for the subject.
- **1 is found by a test without the game**: which speed has which number. The game's functions only copy that number.
- **1 showed code that did nothing**, which is gone: a check for causes below 0.
- **1 changes nothing**: whether a package that ends at exactly 24 is one over midnight.

## Decisions

- **No bulk table of functions.** See above. A function of a later slice says what it wants to know in `Surroundings::signature`, for `GetVATSValue` depending on its first parameter. `GetEventData` has three parameters, of which two share a number: `conditions::halves`.
- **The kind of a parameter is one of four**: a reference, another form, text, a number. The game tells 88 apart, but conditions treat only these differently.
- **Quest, event and package come with the question** and not from a variable of the thread. The event itself stays with whoever implements `Surroundings`, because it belongs to the story manager.
- **Old packages are described by `Parts` and `Aim`**, as `f4_forms::package::Package` has no place or target of its own. Slice 5 makes them.
- **Causes have the actor's form number**, as saves do, and not their key. Nothing counts who uses a cause: whoever cleans up calls `Causes::retain`.
- **The next number of a cause is the one in the save.** The original then counts on by one for each cause that it loads, so that it leaves some numbers out. Nobody can see that.
- **`Moment` and `Weekday` stand in `schedule`** until the game's calendar is ported. They can move to `f4-core` then.

## Bugs of the original that are kept

Both are "feel", so changing them needs the owner's word. **None of the owner's 4,890 packages is affected**: 43 run past midnight, and none of these has a day or a month. Mods may have some.

- A package over midnight takes the whole next day for the day before. What begins on Monday at 22 for four hours also runs on Tuesday from 22 to 24. In the same way, the month before counts on every day of a month.
- Packages for any day of the month come before those for a certain one when they are put in order, as if any was the earliest. For the month, the day of the week and the hour, any is the last.

## Rows for CHANGES.md

| What | Original | Here | Who notices | Test |
|---|---|---|---|---|
| A condition about the killer of nobody | Crashes | Is about nobody | Nobody, unless a mod has one | `a_condition_says_whom_it_is_about` in `crates/f4-ai/src/conditions.rs` |
| A reference as a parameter, by the number of an alias, without a quest | Takes the number of the alias for an address | Is nothing | Nobody, unless a mod has one | `functions_are_asked_the_same` in `crates/f4-oracle/tests/package_rules.rs` |
| An input of a package that is no reference, where a function wants one | Takes its bytes for something else | Is nothing | Nobody, unless a mod has one | None, as the original does something else each time |
| Several attacks that do the same most damage | Any of them, as its table is sorted by addresses | The first one | Nobody | `the_first_of_equal_attacks_is_taken` in `crates/f4-ai/src/packages/rules/attacks.rs` |

## Ledger

131 of the 215 rows are closed: 85 `ported`, 40 `generated`, 6 `dropped`. The lines for `cargo xtask mark -` are at the end.

**84 rows belong elsewhere.** They are still `todo`. Nothing was ported of them here, and the map in `notes/2-ai-map.md` should have these numbers in "Left":

| Slice | Left in the map | Now | What |
|---|---:|---:|---|
| 3, places and targets | 314 | 338 | 24 of `Package`: where a package is, and whether somebody is there |
| 5, inputs | 268 | 285 | 17 of `Package`: the parts of older kinds (`CreatePackage`, `SetPackType`, `InitItemImpl`, second places) |
| 24, which package now | 196 | 232 | All 26 open ones of `ActorPackage` and `ActorPackageData`, which are `Errand`; of `Package`, saving, waiting, "never run", and when one begins or is destroyed |
| 30, talk | 244 | 248 | What is said when a package begins, ends or changes |
| 19, equipment | 229 | 231 | `GetObjectbyPackObjTypeFunctor` 0x14071eb10 and a walk over slots 0x1406a5190 |
| 17, what an animation triggers | 212 | 213 | `BGSAttackData::GetAttackClipData` 0x1406a3cd0 |
| 4, this one | 215 | 0 | |

`Errand` can use `Manner` for its flags and `Kind`, `Parts` and `Action` for older packages.

## Not tested

- Nothing uses these modules yet.
- No function for conditions was asked, only what it gets.
- Conditions whose inputs of a package are text, a scene or a part of `GetEventData`: the original reads something from memory there. Parameters that are magic items were only tried without one, as the game looks at the class of the form: 13 conditions of plugins were left out for this or for old numbers of actor values.
- Actions of older packages were compared with made-up targets, as no file has such packages.
- The day 0 before the first (-1) for the order of schedules. The original is not consistent there, and no file has it.

## For others

- `Condition::has_flag_16` in `f4_forms` **swaps the subject and the target**, if there are both. It could be called `swaps_target`.
- Flags that `f4_forms` says are not known, and that stand as constants in `objects.rs` until somebody moves them: furniture has places to sit (bit 30) and to lie (31), ingestibles and ingredients are food (1), ingestibles are poison (17), and records of activators and statics are for looking at (10).
- `Package::speed`, `interrupt`, `flags` and `behavior` could have the types of `flags.rs`, if those move down.

## Slices that should follow

1. Slice 24 (which package now), once the tree of procedures is there: it has the rules and the conditions now.
2. The functions for conditions, by topic and with the slices that know the answers. 479 are there, and the owner's plugins use 293 of them.

## Marks

Columns separated by tabs:

```text
ported	f4_ai::packages::rules::schedule::start_hour crates/f4-oracle/tests/package_rules.rs::packages_of_the_game_run_at_the_same_hours	0x140728f00
ported	f4_ai::packages::rules::schedule::is_between crates/f4-oracle/tests/package_rules.rs::packages_of_the_game_run_at_the_same_hours	0x14071ec30
ported	f4_ai::packages::rules::schedule::Weekday::is_in crates/f4-oracle/tests/package_rules.rs::made_up_schedules_mean_the_same	0x14071d7f0
ported	f4_ai::packages::rules::schedule::by_start crates/f4-oracle/tests/package_rules.rs::schedules_begin_in_the_same_order	0x14071d5b0
generated	f4_forms::package::Schedule	0x140728f30
ported	f4_ai::packages::rules::can_run crates/f4-oracle/tests/package_rules.rs::the_same_things_keep_a_package_from_running	0x14071dca0
ported	f4_ai::packages::rules::check_everyday crates/f4-oracle/tests/package_rules.rs::the_same_packages_are_for_every_day	0x140725ce0
ported	f4_ai::packages::rules::everyday crates/f4-oracle/tests/package_rules.rs::lists_keep_the_same_packages	0x140725a00
ported	f4_ai::packages::rules::everyday untested: goes through the list, as any loop does	0x140725df0
ported	f4_ai::packages::rules::flags::Manner crates/f4-oracle/tests/package_rules.rs::flags_have_the_bits_of_the_game	0x140deb8c0 0x140717c60 0x140717c90 0x140717cc0 0x140717cf0 0x140717da0 0x140717db0 0x140717dd0
ported	f4_ai::packages::rules::flags::Manner untested: the function that sets this flag was compared	0x140717d60
ported	f4_ai::packages::rules::flags::Manner crates/f4-oracle/tests/package_rules.rs::flags_have_the_bits_of_the_game	0x14071f830 0x140deb140 0x140deb1a0
ported	f4_ai::packages::rules::flags::Manner::inherit crates/f4-oracle/tests/package_rules.rs::steps_and_other_packages_change_the_same_flags	0x1407179d0
ported	f4_ai::packages::rules::flags::Manner::change crates/f4-oracle/tests/package_rules.rs::steps_and_other_packages_change_the_same_flags	0x140e223f0
ported	f4_ai::packages::rules::flags::Manner::from crates/f4-oracle/tests/package_rules.rs::steps_and_other_packages_change_the_same_flags	0x140e223c0 0x140718fc0
ported	f4_ai::packages::rules::flags::Interruption::from_number crates/f4-oracle/tests/package_rules.rs::the_same_packages_are_for_every_day	0x140718fa0
ported	f4_forms::package::Package untested: only writes a field of a package that the game makes	0x14071f7a0 0x140718f90 0x140718fb0 0x140718fd0
ported	f4_ai::packages::rules::kind::Kind::action crates/f4-oracle/tests/package_rules.rs::older_packages_lead_to_the_same_actions	0x14071c830
ported	f4_ai::packages::rules::kind::Kind::action untested: the action is worked out when it is asked for, and not kept	0x14071eac0
ported	f4_ai::packages::rules::kind::Kind::is_interruption crates/f4-oracle/tests/package_rules.rs::older_packages_lead_to_the_same_actions	0x14071c7d0
ported	f4_ai::packages::rules::kind::Action::reserves_target crates/f4-oracle/tests/package_rules.rs::actions_want_the_same_targets	0x14071d660
ported	f4_ai::packages::rules::kind::Action::targets crates/f4-oracle/tests/package_rules.rs::actions_want_the_same_targets	0x14071c730
ported	f4_ai::packages::rules::objects::ObjectKind::of crates/f4-oracle/tests/package_rules.rs::objects_are_of_the_same_kinds	0x14071e420
ported	f4_ai::packages::rules::objects::ObjectKind::has crates/f4-oracle/tests/package_rules.rs::objects_are_of_the_same_kinds	0x14071e0c0
ported	f4_ai::packages::rules::attacks::with_those_of_race crates/f4-oracle/tests/package_rules.rs::people_have_the_same_attacks	0x1406a4140
ported	f4_ai::packages::rules::attacks::strongest crates/f4-oracle/tests/package_rules.rs::people_have_the_same_attacks	0x1406a4a90
ported	f4_ai::packages::rules::attacks::find crates/f4-oracle/tests/package_rules.rs::people_have_the_same_attacks	0x1406a4990
ported	f4_ai::packages::rules::attacks::find untested: the same as HasAttackData, which was compared, but it also gives the attack	0x1406a4a30
ported	f4_ai::packages::rules::attacks::AttackEvent::of crates/f4-oracle/tests/package_rules.rs::events_begin_the_same_attacks	0x1406a4bf0 0x1406a4c60
ported	f4_forms::person::Attack crates/f4-oracle/tests/package_rules.rs::people_have_the_same_attacks	0x1406a64f0
ported	f4_forms::person::Attack untested: a link stays a number until somebody looks the form up	0x1406a5390
generated	f4_forms::person::Attacks	0x1406a5d30 0x1406a5aa0 0x1406a3dd0 0x1406a3e60 0x1406a5f70 0x1406a6570 0x1406a54f0 0x1406a4750 0x1406a5410 0x1406a58f0
ported	f4_forms::person::Attack untested: every attack in the files says all of its numbers, so none of these stays	0x1406a3a20
ported	f4_forms::person::Attacks::read crates/f4-oracle/tests/package_rules.rs::people_have_the_same_attacks	0x1406a5300
dropped	nothing here counts who uses a package	0x14071f550
ported	f4_ai::packages::rules::causes::Causes::add crates/f4-oracle/tests/package_rules.rs::causes_have_the_same_numbers_and_go_into_saves_alike	0x140699ae0
ported	f4_ai::packages::rules::causes::Causes::get crates/f4-oracle/tests/package_rules.rs::causes_have_the_same_numbers_and_go_into_saves_alike	0x140699d50
ported	f4_ai::packages::rules::causes::Causes::retain crates/f4-oracle/tests/package_rules.rs::causes_have_the_same_numbers_and_go_into_saves_alike	0x14069a290 0x14069a450 0x1406999d0
ported	f4_ai::packages::rules::causes::Causes::retain untested: nothing counts who uses a cause; whoever cleans up asks	0x140699cc0
ported	f4_ai::packages::rules::causes::Cause::save crates/f4-oracle/tests/package_rules.rs::causes_have_the_same_numbers_and_go_into_saves_alike	0x140699f60
ported	f4_world::references::References::key untested: an actor is there if their number is found	0x140699c30
ported	f4_ai::packages::rules::causes::Causes::save crates/f4-oracle/tests/package_rules.rs::causes_have_the_same_numbers_and_go_into_saves_alike	0x14069a0e0
ported	f4_ai::packages::rules::causes::Causes::load crates/f4-oracle/tests/package_rules.rs::causes_have_the_same_numbers_and_go_into_saves_alike	0x14069a1b0 0x1406998c0
ported	f4_ai::packages::rules::causes::Causes::revert crates/f4-oracle/tests/package_rules.rs::causes_have_the_same_numbers_and_go_into_saves_alike	0x14069a420
generated	f4_forms::package::PackageEvent	0x140725150 0x140725340 0x140725310
ported	f4_forms::package::PackageEvent untested: a link stays a number until somebody looks the form up	0x140725270
generated	f4_forms::person::Person	0x1407253a0 0x1407253c0 0x140725950 0x140725c90 0x140726340 0x140726010
dropped	only moves a package within a list; its one caller is never called	0x1407254d0 0x1407256d0
generated	f4_forms::store::Table	0x14071f250 0x142bbcb00 0x14071f330 0x142a62cb0
ported	f4_forms::package::Package untested: says the name and the number of the type of record	0x14071f4d0 0x14071f4c0 0x14071f510 0x14071f4f0 0x14071f500
dropped	only names the kind of a package; nothing calls it directly	0x14071e670
ported	f4_ai::conditions::Scope::all_hold crates/f4-oracle/tests/package_rules.rs::several_conditions_are_joined_the_same_way	0x14072afe0
ported	f4_ai::conditions::Scope::all_hold untested: the same with only a subject and a target	0x14072af80
ported	f4_ai::conditions::Scope::all_hold_but_for crates/f4-oracle/tests/package_rules.rs::several_conditions_are_joined_the_same_way	0x14072b810 0x14072aff0
ported	f4_ai::conditions::Scope::holds crates/f4-oracle/tests/package_rules.rs::functions_are_asked_the_same	0x14072c530
ported	f4_ai::conditions::Scope::holds untested: the same with only a subject and a target	0x14072c4f0
ported	f4_ai::conditions::Scope::holds untested: the value is compared where the condition is; only menus for perks ask for it alone	0x14072c440
ported	f4_ai::conditions::Scope::subject_and_target crates/f4-oracle/tests/package_rules.rs::functions_are_asked_the_same	0x14072bcd0
ported	f4_ai::conditions::Scope::argument crates/f4-oracle/tests/package_rules.rs::functions_are_asked_the_same	0x14072d4a0 0x14072db40
ported	f4_ai::conditions::ParameterKind crates/f4-oracle/tests/package_rules.rs::functions_are_asked_the_same	0x14072dca0 0x14072dd00 0x14072de10
ported	f4_ai::conditions::Signature crates/f4-oracle/tests/package_rules.rs::functions_are_asked_the_same	0x14072db20
ported	f4_ai::conditions::halves crates/f4-oracle/tests/package_rules.rs::three_parameters_and_other_forms_are_kept_the_same_way	0x14072e040
ported	f4_ai::conditions::OtherForms::add crates/f4-oracle/tests/package_rules.rs::three_parameters_and_other_forms_are_kept_the_same_way	0x14072a930
ported	f4_ai::conditions::Scope::of crates/f4-oracle/tests/package_rules.rs::forms_have_the_same_scope	0x14072a820
ported	f4_ai::conditions::Scope::of untested: fills in the subject and the target, and the rest as the function that was compared	0x14072a770
ported	f4_ai::conditions::Question untested: functions get the scope with the question, and not from a variable of the thread	0x14072b170 0x14072b1f0
generated	f4_ai::conditions::Scope	0x14072a720 0x14072a7d0 0x14072a8d0 0x14072a910 0x14072a980
generated	f4_forms::condition::Conditions	0x14072aa00 0x14072aa20 0x14072ac20 0x14072acd0 0x14072aec0
generated	f4_forms::condition::Condition	0x14072bb60 0x14072bd10 0x14072c080 0x14072c0d0
generated	f4_forms::condition::Parameter	0x14072d830 0x14072da30
ported	f4_forms::condition::Conditions::read crates/f4-oracle/tests/package_rules.rs::functions_are_asked_the_same	0x14072deb0
dropped	only fills in what the editor suggests for a new condition	0x14072c140
dropped	no function for conditions has a variable of an old script as a parameter	0x14072dd50
```
