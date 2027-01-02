# 2-ai-choose: which package somebody has now

Slice 24 of `notes/2-ai-map.md`. No new dependency. It begins at `claude/2-train9`, which has `2-ai-procedures`, `2-ai-package-rules` and `2-ai-package-data`.

## What is done

`f4_ai::packages::choose`:

| Module | What it does |
|---|---|
| `choose` | `Candidates` has all lists from which somebody can have packages: those of aliases, their own, and the default one. `everyday` gives the one for this time, `special` the one for a moment, such as a fight |
| `choose::errand` | `Errand` is a package that somebody does: how they behave, what is kept of its steps, its step, when they began, and whom it is about |
| `choose::errands` | `Errands` is all that somebody has to do. `check` looks for another package if it is time, and changes to it |
| `choose::evaluation` | What others ask them (`ask`, `reconsider`, `restart`), and what happens when steps are done (`finish_step`) |
| `choose::interruptions` | Packages that the game gives them (`give`), fights, keeping what they did before (`remember`), and going on with that (`end_interruption`, `resume`) |
| `choose::commands` | What the player tells companions: going somewhere, using something, staying, listening |
| `choose::daily` | What they did today, and what they would have begun while nobody looked (`missed`) |
| `choose::chosen`, `choose::saves` | Packages that the game made, and packages in saves: version, inputs and steps together |

`Scope::inputs` in `conditions` takes `Inputs`. That changed what `target_of_input`, `has_value` and `is_at` get: all inputs and a number. So `f4-gameplay/src/conditions.rs`, `conditions/people/packages.rs` and three files of tests changed with it, which are not in the brief.
`Progress::stop` is public now, as whoever takes a package away has to stop its steps, and `schedule::days_in` is seen in the crate.

### What the running game has to call

Each actor has an `Errands`. Whoever has the world implements `Surroundings`, and does what it gets as `Request`, in that order.

| When | What | For whom |
|---|---|---|
| In each frame, first | `stay_for_command` | Companions |
| Then, if `asked` has something | `reconsider` or `restart` | Everybody. The original waits with it for somebody who is enabled until their model is there |
| Then | `check`. If it returns true, the package is new | Everybody but the player, unless the game leads them |
| Then, if `goes_on` | `rechecks`, and with it `tree::go_on` for `running_mut`. If the turn says that the package is done: `finish_step` | Everybody |
| After the steps, if `is_done` and the package has no length | `clear_interruption` if there is one. Otherwise, if the game made the package, `resume`, or no package if it is no interruption | Everybody near. This is in `AIProcess::UpdateHigh` and the like, slice 13 |
| At the end | `done_today.forget_old` | Everybody |
| When the day goes on without them | `missed(candidates.missable(own_package))`, sorted with `schedule::by_start`. Each one whose conditions are true takes them to its place | Who comes near again |
| When they move to another place without walking | `update_start` | Everybody |
| A script or a scene wants it | `ask` | Anybody |
| Before the game gives somebody a package that replaces theirs | `remember`, then `give` | |
| The player gives an order | `set_command_mode`, `go_for_command`, `use_for_command` | Companions |

`TellFight`, `ReconsiderCombat`, `StopFighting` are for slice 33, `Dress` and `TakeWeapon` for 19, `LookAway` for 7, `ForgetLeader` and `LeaveLeader` for 25, `Obey` and `GiveUpCommand` for whoever does commands.
Packages that interrupt others are made by slice 31 with `MadePackage`, and get their subject with `Inputs::name_subject`. `fight` and commands do that here.
`Errand::save` and `load` are one part of what a save has of an actor. Slice 62 puts it in its place, twice: for `current` and for `interruption`.

## Proof

`crates/f4-oracle/tests/package_choice.rs`, 5 tests, 2 s together in debug, with `exe pdb plugins`. The game makes the people, their processes and its packages itself. What it asks the world is answered by the same made-up facts as here.

| Test | What it compares |
|---|---|
| `people_have_the_same_packages` | 300 people of `Fallout4.esm` with their real lists, and up to two aliases of its quests, for 100 hours each: 30,000 times something of 13 kinds happens (they look, are asked, get one of 19 kinds of packages, get a command, finish a step, and so on), at any closeness. Compared after each: all that is wanted in its order, both packages with step, hour, flags and target, the one before, marks, timers, commands, what was done today, and where they began. Conditions are random. Most packages are changed in one way that is rare in the files, before both sides read them: a time of three hours from any hour on, alone or by order of a script; once a day at its place; doors that are unlocked at the end; an animation at the end; places and targets that mean the opponent or what a command is about. Every third time, the bytes of both packages in a save, what both read from them, and both again with an older version. `F4_ALL_PEOPLE` takes all people |
| `moments_and_missed_days_have_the_same_packages` | 500 people with lists for all six moments, 25 times each, and what they missed in up to 40 days |
| `made_up_schedules_are_missed_alike` | 20,000 times six packages with any time, between any two dates |
| `actions_have_as_many_steps` | After which step each of the actions ends, and the highest one that it can have |
| `the_same_packages_count_as_done` | 3,000 changes of what was done today |

`package_rules`, `package_inputs`, `package_tree` and `conditions_people` still pass.

### Planted errors

72 errors were planted one by one in `choose`, and the tests find all of them now. At first they missed 15: three in the rules for missed days and for what was done today, and twelve that need something rare in the files. For these the tests got made-up schedules, and packages changed as above.

Five more changed nothing, as the lines that they changed had no effect, so these were taken out: who is on a mount was asked twice, the workshop mode was set again, the marks of a package were joined with an empty one, the start was noted again right after it was forgotten, and packages that the game made were told apart before their inputs, of which their records have none.

The wider tests also found a real one: somebody who is put elsewhere keeps the heading that was noted when they began.

## Not tested

- Nothing was compared with the running game, and what saves of the owner have of it was not read: they need the parts around it, which slice 62 puts in order. Bytes come from the game's own writer.
- People are those of `Fallout4.esm`, without the add-ons.
- These requests are not compared: `LookAway`, `LeaveLeader`, `StopSprinting`, `CalmDown`, `ReportTheft`, `TellScene`, `FreePlayer`, `ForgetDoings` of people far away, and which package `ReconsiderCombat` names.
- What is kept of steps is only a number in this test. `package_tree` compares the rest.
- How close the player is stays the same for somebody during the test. What happens when that changes is slice 13.

## Not done

- Packages that the game made of these kinds keep more in saves, in classes of their own: alarm, dialogue, escort, flee, guard, conversation, patrol, spectator, trespass, use of a weapon. `Errand::save` writes that there is no package, so that the save stays whole, and `load` gives an error. Slice 31 has the classes. It should take `Kind::keeps_more` away then.
- The player's followers in an elevator, and while the camera shows a conversation: `SetCurrentPackageFromSchedule` (0x140e2d660) stays open for the second. The first is up to `everyday_package` of whoever has the world.
- The marker that somebody reserves at a target (0x140e701e0, 0x140e70310), the speed near a goal (0x140e307b0), and whom somebody fights unless they are interrupted (0x140d7f650).
- The menu side of commands: what the player can tell whom, and what companions do and say then. Here is only what it does to their packages.
- Being put where a missed package is, and looking for packages in turn: loops over all actors, slice 13.
- About 90 rows of the slice stay open. Most make packages for a purpose (slice 31), or fetch something (27).

## Decisions

- **What follows is a list of requests, in the order of the original.** A package change touches fights, furniture, doors, looks, scenes and scripts, and none of them is there yet. So the order can be compared, and no crate below needs to know those above.
- **`Errands` is one type for both, package and interruption.** The map proposes two. They change each other in nearly every function.
- **Somebody far away has no interruption and no command**, as the original has no data for them. It is checked with `Closeness`.
- **A package is a link or an `Arc`.** Plugins' packages stay in `Forms`. Those that the game makes have an owner each, and `before` and a command can have the same one.
- **Records never change.** The original writes into the record of a command's package whether the weapon is drawn, for the next person too.
- **Whoever asks last decides** whether somebody looks for a package or begins anew (`Asked`). The original has two bits, and the second only counts with the first.
- **`DoneToday` goes into the question for a package**, as what ends now has to count for the package chosen in the same moment.
- **The default list comes from the caller**: it is an entry of the game's default objects, at 0xf0.

`SpecialPackages::default` in `f4_forms::person` says `Package`, but the files have a list of forms there. `Candidates` turns the link into the right one. The type is shared, so it was not changed here.

## Rows for CHANGES.md

Changed:

| What | Original | Here |
|---|---|---|
| Saving somebody who got the steps of another package with one of an older kind | Crashes | Leaves these steps out |
| Saving somebody with a package of the kinds under "Not done" | Writes all | For now writes none, so that they look for another one |

Kept as in the original:

| What | |
|---|---|
| What was done today | Minutes are taken for hours, so that a package with a length is forgotten at once, and can be done again the same day |
| Packages that end after 23 o'clock | 23 hours are taken off and not 24. One that ends at midnight is over at one |
| Somebody who is asked to look while their package has to be completed | Gets another one without an announcement and without beginning anew |
| A fight | Ends interruptions twice, and the second time can end what was found the first time |
| Missed packages | The weekday of the last day counts for all days, and after the end of a month comes a day 0 |
| Number of steps | Two tables differ for accompanying, dialogue and bumping |
| Steps of the package before | Go to another package, if the one before had none |
| Place where somebody began | Noted again, it takes the new position but keeps the old heading |
| After loading | Only three of the packages that the game makes have their steps again |

## Ledger

132 rows: 117 ported, 9 generated, 6 dropped. Each line is `cargo xtask mark <state> "<note>" <addresses>`:

```
ported	f4_ai::packages::choose::Candidates::everyday crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x1400bf3e0 0x1405bdac0 0x140df5520 0x1405b4f00 0x140098c90
ported	f4_ai::packages::choose::Candidates::special crates/f4-oracle/tests/package_choice.rs::moments_and_missed_days_have_the_same_packages	0x1400bf500 0x1400bf690 0x1400bf820 0x1400bf9b0 0x1405b37d0 0x1405b3830 0x1405b3890 0x1405b38f0 0x1405b3950 0x1405b3970
ported	f4_ai::packages::choose::daily::Candidates::missable crates/f4-oracle/tests/package_choice.rs::moments_and_missed_days_have_the_same_packages	0x140d8ca80 0x140de5b00 0x140df54f0
ported	f4_ai::packages::choose::daily::missed crates/f4-oracle/tests/package_choice.rs::made_up_schedules_are_missed_alike	0x140dba630
ported	f4_ai::packages::choose::daily::DoneToday::add crates/f4-oracle/tests/package_choice.rs::the_same_packages_count_as_done	0x140da6e10 0x140088970 0x1400b9930
ported	f4_ai::packages::choose::daily::DoneToday::forget_old crates/f4-oracle/tests/package_choice.rs::the_same_packages_count_as_done	0x14008bc20
ported	f4_ai::packages::choose::daily::DoneToday::contains crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x14008be50
ported	f4_ai::packages::choose::errands::Errands::look_now crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e28f80
ported	f4_ai::packages::choose::errands::Errands::look crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2f1c0
ported	f4_ai::packages::choose::errands::Errands::check_high crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e54780
ported	f4_ai::packages::choose::errands::Errands::check_middle_high crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e80650
ported	f4_ai::packages::choose::errands::Errands::package_for_now crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d6e850
ported	f4_ai::packages::choose::errands::Errands::set_current crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2a5f0
ported	f4_ai::packages::choose::errands::Errands::clear_current crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2a670 0x140e217d0 0x140e22470
ported	f4_ai::packages::choose::errands::Errands::reset crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e39fd0
ported	f4_ai::packages::choose::errands::Errands::announce_begin crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e438f0
ported	f4_ai::packages::choose::errands::Errands::announce_change crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x14071dfa0 0x140e43a10
ported	f4_ai::packages::choose::evaluation::Errands::goes_on crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2cc80
ported	f4_ai::packages::choose::errands::Errands::running crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140da8e60 0x140e2a740 0x140e2a710 0x140e72d30 0x140e72b90 0x140e72bb0 0x140d9c270 0x140e738e0
ported	f4_ai::packages::choose::errands::Errands::running untested: what is kept of the steps is a part of it	0x140e2a6b0 0x140e72d10
ported	f4_ai::packages::choose::errands::Errands::set_target crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2a2a0 0x140e2a310
ported	f4_ai::packages::choose::errands::Errands untested: only reads a field	0x140e2a230 0x140d7f750 0x140d9a110 0x140e3d0a0 0x140e72cd0
ported	f4_ai::packages::choose::errands::Errands crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e3bf50 0x140e3d0c0
ported	f4_ai::packages::choose::errands::Errands crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2a1f0 0x140e2a210 0x140e2adf0 0x140e2ba80 0x140e2baa0 0x140e2d170 0x140e2b850
ported	f4_ai::packages::choose::errands::Errands::remember_start crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140daa180
ported	f4_ai::packages::choose::errands::Errands::update_start crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140daa230
ported	f4_ai::packages::choose::errands::Errands::is_done crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2a570 0x140e2a970
ported	f4_ai::packages::choose::errand::Errand::new crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e219a0
ported	f4_ai::packages::choose::errand::Errand::set_step crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2a770 0x140e72cb0 0x140e72cf0
ported	f4_ai::packages::choose::errand::Errand untested: only reads or changes a field	0x140e2a690 0x140e2a6a0 0x140e21bc0 0x140e21be0
ported	f4_ai::packages::choose::errand::Action::last_step crates/f4-oracle/tests/package_choice.rs::actions_have_as_many_steps	0x140f02c80
ported	f4_ai::packages::choose::errand::Doing crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e21bb0 0x140e21b40
ported	f4_ai::packages::choose::interruptions::Errands::put crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d96c70 0x140e72bd0
ported	f4_ai::packages::choose::chosen::MadePackage::set_created crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140717d00
ported	f4_ai::packages::choose::interruptions::Errands::remember crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2bb90 0x140087ed0
ported	f4_ai::packages::choose::interruptions::Errands::resume crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2bcb0
ported	f4_ai::packages::choose::interruptions::Errands::end_interruption crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d892e0
ported	f4_ai::packages::choose::interruptions::Errands::fight crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e7a900
ported	f4_ai::packages::choose::interruptions::Errands::clear_interruption crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e72c50
ported	f4_ai::packages::choose::evaluation::Errands::reconsider crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d7f980
ported	f4_ai::packages::choose::evaluation::Errands::own_package crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d7f780
ported	f4_ai::packages::choose::evaluation::Errands::rechecks crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e3bfc0 0x140e3bfe0
ported	f4_ai::packages::choose::evaluation::Errands::finish_step crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e2a800
ported	f4_ai::packages::choose::evaluation::Errands::end_package crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e43b10
ported	f4_ai::packages::choose::commands::Errands::set_command_mode crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e3af60
ported	f4_ai::packages::choose::commands::Errands::go_for_command crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d82300
ported	f4_ai::packages::choose::commands::Errands::use_for_command crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d82540
ported	f4_ai::packages::choose::commands::Errands::stay_for_command crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140d8bb70
ported	f4_ai::packages::choose::commands::CommandKind::ends_by_itself crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e3b0f0
ported	f4_ai::packages::choose::commands::Command crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e3b010 0x140e3b030 0x140e3b050 0x140e3b070 0x140e3b0b0 0x140e3b0d0
ported	f4_ai::packages::choose::commands::Command untested: whether they do a command is whether it has a package	0x140d8a610 0x140e39070 0x140e39090
ported	f4_ai::packages::choose::saves::Errand::save crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e21c20 0x140f51f90
ported	f4_ai::packages::choose::saves::Errand::load crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140e21e90
ported	f4_ai::packages::choose::saves::load_doing crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x140f52080 0x140f52320
ported	f4_ai::packages::choose::saves::load_doing untested: whether steps still fit is compared in package_tree	0x140e22180 0x140f52210
ported	f4_ai::packages::choose::saves::MadePackage::save crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x14071d990
ported	f4_ai::packages::choose::saves::MadePackage::load crates/f4-oracle/tests/package_choice.rs::people_have_the_same_packages	0x14071dab0
generated	f4_ai::packages::choose::errand::Errand	0x140e21720 0x140e21760 0x140e218b0 0x140e223b0
generated	f4_ai::packages::choose::errand::Doing	0x140e22530 0x140f51ee0 0x140f52360 0x140f52370
generated	f4_ai::packages::choose::daily::DoneToday	0x1400b9740
dropped	all packages of plugins are of one kind, so none can change it	0x140e222a0
dropped	only puts two arguments side by side	0x140e22b70 0x140e22b90
dropped	empty	0x140da9640
dropped	sorting is that of the standard library	0x140e32470 0x140e32560
```

## Slices that should follow

1. **31, packages that the game makes**, with what they keep in saves. They use `MadePackage`, `remember` and `give`.
2. **13, levels**: the turn of each actor, in the order of the table above, and what changes between near and far.
3. **25 to 28, procedures**: they go on with `running_mut`.
4. **33, fights**: `fight` and the requests about fights.
5. **Commands of companions**: a brief of its own, with the menu. It uses `go_for_command`, `use_for_command` and `Command`.
6. **62, saves**: puts `Errand::save` in its place.
