# 2-commands-people: commands that change people, their things and quests (S3b)

No new dependency, and no `Cargo.toml` changed. Begun at `claude/2-train11`.

## What is there now

Of the 151 commands in this slice, 146 are written and compared with the game's own code. Each looks at what was typed, and then does `Deed`s one after the other, through the trait `Society`. So they could be compared before the parts of the game exist that they need.

- **31 commands work in the running game**, as the port has all that they need. Their rows are `ported`.
- **115 are written and compared, but the running game cannot do them yet.** They say `SetValue is not there yet.` and fail, and their rows stay `todo`. Whoever builds the part writes lines in `people/society.rs`, and the command works. Nothing else has to change.
- **5 are not written**: `Say`, `SayTo`, `SexChange`, `PlaceLeveledActorAtMe` and `ShowInventory`. They say the same.

| File in `crates/f4-gameplay/src/commands/` | What is in it |
|---|---|
| `people.rs` | `carry_out` for the running game, `change` for any world, and how arguments are read |
| `people/deeds.rs` | `Deed`: all that commands do. `Society`: all that they ask. A question that nobody answers yet is `NotThereYet` |
| `people/society.rs` | What the running game answers and does. `Parts`: factions, relationships, law and quests, which are not in `Engine` yet |
| `people/{values,life,fights,factions,things,magic,looks,behavior,quests,player}.rs` | The commands, by what they are about |

**`f4_game` does not lend any `Parts` yet**, as nobody keeps them there. So in the program, the commands about factions, relationships, bounties and quests say that they are not there yet; those about owners and ghosts work. This is the first thing that should follow.

## What waits, and for what

| Commands | Wait for |
|---|---|
| `SetValue` `ModValue` `ForceValue` `DamageValue` `RestoreValue` `AdvancePCSkill` `IncrementPCSkill` `AdvancePCLevel` `SetLevel` `UpdateLevel` `SetClass` `DuplicateNPCStats` | `2-ai-values` has the rules; somebody has to keep the values, levels and records of each actor |
| `KillActor` `ResurrectActor` `KillAllActors` `KillAllHostile` `DisableAllActors` `SetUnconscious` `SetEssential` `SetCriticalStage` `SetNoBleedoutRecovery` | `2-ai-life` |
| `StartCombat` `StopCombat` `StopCombatAlarmOnActor` `SetAlert` `SetCombatStyle` `ForceFlee` `UseWeapon` `FireWeapon` `SetVATSTarget` `PushActorAway` `KnockAreaEffect` | `2-combat-groups` and `2-combat-weapons`; the last two for bodies that fall |
| `AddItem` `RemoveItem` `RemoveAllItems` `Drop` `EquipItem` `UnequipItem` `UnequipItemSlot` `DuplicateAllItems` `ResetInventory` `OpenActorContainer` `SetItemValue` `AddFormToLeveledList` `RevertLeveledList` | `2-inventory` has the rules; somebody has to keep an inventory for each reference. The last three change forms |
| `AddSpell` `RemoveSpell` `AddPerk` `RemovePerk` `Cast` `CastImmediateOnSelf` `DualCast` `EquipSpell` `SelectPlayerSpell` `InterruptCast` `DispelAllSpells` `EvaluateSpellConditions` | `2-casters`, and somebody who keeps the spells and perks of each actor |
| `PlayMagicShaderVisuals` `PlayMagicEffectVisuals` `StopMagicShaderVisuals` `StopMagicEffectVisuals` `PlayReferenceEffect` `StopReferenceEffect` `PlayImpactEffect` | Effects on references in the scene |
| `SetEnemy` `SetAlly` `SetFactionReaction` `ModFactionReaction` | Factions whose reactions change while the game runs |
| `SetPCFactionMurder` `SetPCFactionAttack` `SetPCEnemyofFaction` `SetPlayerResistingArrest` `ClearFactionPlayerEnemyFlag` `ClearActorsFactionsPlayerEnemyFlag` `SendAssaultAlarm` `SendTrespassAlarm` `SendStealAlarm` `GoToJail` `ClearArrestState` | `2-ai-crime` in the running game: who sees a crime, and a method by which a faction forgets one |
| `EvaluatePackage` `Wait` `StopWaiting` `SetPackDuration` `SetRestrained` `SetActorsAI` `ToggleActorsAI` `SetPlayerAIDriven` `SetPlayerTeammate` `Look` `StopLook` | `2-ai-choose`, and somebody who keeps what each actor does |
| `SetHorseActor` `MountActor` `DismountActor` | Riding, which has no slice |
| `PickIdle` `PlayIdle` `SendAnimEvent` `RecvAnimEvent` `SetAnimGraphVar` | Behavior graphs of the people in the world |
| `SetActorFullName` `SetActorAlpha` `SetActorRefraction` `MatchRace` `ShowLooksMenu` `SexChange` | Names and looks that change while the game runs; the menu for looks |
| `StartConversation` `AddTopic` `Say` `SayTo` `ShowSubtitle` `ShowDialogSubtitles` `SetTalkingActivatorActor` | `2-scenes` |
| `ResetQuest` | `Quests::begin`, which is private. Without it, the quest would be reset and never begin again |
| `SetQuestDelay` | A delay in the state of a quest |
| `ShowQuestObjectives` | Without a quest, it lists the objectives that the player has. Their texts ask the world. With a quest, it works |
| `EnablePlayerControls` `DisablePlayerControls` | The layers of `f4_platform::input`, lent to the console |
| `SetPCSleepHours` `SetShowQuestItems` | Sleep, and the menus of containers |
| `PlaceLeveledActorAtMe` | `2-commands-world` places things; leveled people need their own way in |
| `ShowInventory` | An inventory for each reference, and the lines of slice 47 |

**19 rows have no command of this slice** and stay `todo`:

- 14 are blocks of old scripts, such as `OnHit` and `OnDeath` (`0x1404f0670`, `0x1404f6320`, `0x1404f6360`, `0x1404f63a0`, `0x1404fb710`, `0x1404fbc20`, `0x1404fbc70`, `0x1404fbd20`, `0x1404fbdd0`, `0x1404fbed0`, `0x1404fc240`, `0x1404fc2f0`, `0x1404fc3a0`, `0x1404fc4a0`). Nobody can type them, and nothing tells such scripts of events yet.
- `0x1405147f0`, `0x140514d30` and `0x140515f60` belong to `ShowInventory`, `0x140514e50` to models of effects, and `0x1405165f0` to variables of behavior graphs.

Twenty commands of the group `People` are not compared: the five above, and 15 whose rows belong to slice 46, such as `SetRace` and `SetOutfit`. They say that they are not there yet.

## Changes in files of others

- `commands/running.rs`: the field `parts`, and `PLAYER` is open to the commands.
- `tests/commands/asking.rs`: `in_group` and `carry_out_in`, for a test that gives a command variables of a script.
- `tests/commands/running.rs`: `Stage::engine` is open to the other test, and `player.setghost 1` now answers `SetGhost >> 1`, as the command works.

## Proof

| Test | What it compares |
|---|---|
| `commands_change_people_in_the_same_way` in `commands_change_people` | 146 commands. The game's own code and ours, in 1500 made-up worlds, three times each. What the game's code calls is replaced by stand-ins that note a `Deed`. Both must do the same deeds in the same order with the same bits, print the same but for the format, and give the same value |
| `changing.rs` in `commands`, 4 tests | Lines typed into the running game with a made-up plugin: factions, ranks, bounties, relationships, owners, ghosts, quests, stages and objectives are then as expected. What is missing says so |

`F4_COMMAND_WORLDS` sets the number of worlds, and `F4_COMMAND_TRACE=1` prints each command before it runs.

### What the comparison found in the port

- `SetCombatStyle` redresses who follows the player, not who fights.
- `SetActorRefraction` asks about invisibility only after it set the strength.
- `SetAnimGraphVar` takes `0` for a value only if none was typed.
- `SetObjectiveCompleted` also leaves an objective alone that has failed.
- `SetRelationshipRank` fails without somebody else.
- `DamageValue` on the health of a child takes nothing. It only lets them die if they have none.
- `SetLevel` takes off all that is worn.
- `ForceFlee` does nothing in a fight.
- `CastImmediateOnSelf` stops the last spell before it looks for a place, and `Cast` after.
- `ShowQuestObjectives` writes a title again if the instance is not the one that the quest has now.

### Planted errors

42 different ones, one at a time: 25 in the commands and 1 in `carry_out`, which `commands_change_people` and `commands` find, and 13 in `society.rs`, which `changing.rs` finds. Three more were counted wrong by the script or not in the code, and are not among them.

- One cannot be seen: the rank that `AddToFaction` had if none was typed. The command always has one, so the number is gone.
- Three in `society.rs` were missed at first: which values are a choice, in which order quests hear who changed their mind, and that failing objectives is not completing them. `changing.rs` now checks all three, and finds them.


## Decisions

- **`ported` only if the running game does it.** A command that was compared, but whose deeds nobody can do, is `todo`. So the ledger does not say more than is true.
- **`Society` has one default for each question: it is not there yet.** A part of the game can come in with one method.
- **A command that fails without a word says `SetRelationshipRank failed.`** The original says nothing.
- **Names in lines are those of the editor**, as in `2-commands`.
- **`ResetQuest` does nothing rather than half of it.**

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| A command about people that fails without a word | Says nothing | Says that it failed | Whoever types it | `no_command_says_nothing` |
| `SetObjectiveCompleted`, `SetObjectiveDisplayed` and `SetObjectiveFailed` with `0` for the quest | Read what is left in memory | Do nothing | Nobody | None, as the original reads anything |
| `Wait` and `StopWaiting` for somebody who is far away | Crash | Do nothing | Whoever types it | None, as the original crashes |
| `EquipSpell`, `DualCast`, `SetCrimeFaction`, `SetActorsAI`, `EvaluateSpellConditions`, `PushActorAway`, `SetActorFullName` and `SetVATSTarget` about nothing | Crash | Do nothing | Nobody | None, for the same reason |
| `PlayMagicShaderVisuals` for an effect without a shader | Hands on a shader that is not there | Shows nothing | Nobody | None, for the same reason |

These faults of the original are kept, and could be repaired later:

- `EquipSpell` gives the spell to the player, whoever is selected.
- `DualCast` loses its target.
- `MatchRace` gives nobody the race of somebody else.
- `KillActor` adds to the condition of the torso what it should take.
- `SetActorRefraction` divides a strength between 0 and 1 by 100.

## Not tested

- What is inside the functions that the stand-ins replace. That a deed does the same as the function of the game belongs to the slice that builds it; the 31 commands use types that have such tests.
- `AddItem` and `RemoveItem` with a list of forms, and `RemoveItem` with a leveled list. Also how somebody dresses anew after `AddItem`, and that menus are told.
- Kills that wait until later: nobody waits in the made-up worlds.
- What the original says to a quest that it promotes or still loads: our quests have no such state to ask for.
- All of this with the plugins of the game. The made-up plugin has one or two of each thing.

## Slices that should follow

1. Small: `Factions`, `Relationships`, `Law` and `Quests` into `f4_game`, lent through `Parts` in its `typing.rs`. Then 20 more commands work in the program.
2. Values, perks, spells and an inventory for each actor in `Engine`. This is what most of the others wait for.
3. Small: `Quests::begin` open to the crate, for `ResetQuest`.
4. The five commands that are not written.

`Asked` in `people.rs` reads arguments, and the other groups have something like it in their branches. When all are in `main`, one is enough.

## Marks

Columns separated by tabs:

```text
ported	f4_gameplay::commands::people::factions::about_members crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1404f9bc0 0x1404f9c80 0x140504fa0 0x140505050 0x14050cbd0 0x140509ab0
ported	f4_gameplay::commands::people::factions::set_relationship crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x14050a600
ported	f4_gameplay::commands::people::factions::change_bounty crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x14050be10 0x14050bf60
ported	f4_gameplay::commands::people::factions::give crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1405019c0
ported	f4_gameplay::commands::people::factions::give_to_actor crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x140501b10
ported	f4_gameplay::commands::people::factions::about_owners crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x140505460
ported	f4_gameplay::commands::people::factions::give_cell crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x140501f10
ported	f4_gameplay::commands::people::life::set_ghost crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1405007b0
ported	f4_gameplay::commands::people::quests::start_or_stop crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1404f8830 0x1404f88c0
ported	f4_gameplay::commands::people::quests::set_stage crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1404f8940
ported	f4_gameplay::commands::people::quests::carry_out crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1404fd2b0 0x140506a10 0x140506a80 0x140507020
ported	f4_gameplay::commands::people::quests::set_objective crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1405064c0 0x1405065b0 0x140506680
ported	f4_gameplay::commands::people::quests::update_text crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1404f8ab0
ported	f4_gameplay::commands::people::quests::show_stages crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x140509d80
ported	f4_gameplay::commands::people::quests::accept_station crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x140506f10
ported	f4_gameplay::commands::people::looks::carry_out crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x1404fe2d0
ported	f4_gameplay::commands::people::player::carry_out crates/f4-oracle/tests/commands/changes/test.rs::commands_change_people_in_the_same_way	0x140503ab0 0x140502a10 0x1404f63e0
```
