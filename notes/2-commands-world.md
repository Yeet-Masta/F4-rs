# 2-commands-world: commands about things, places, weather and time (S3c)

No new dependency, and no `Cargo.toml` changed. Begun at `claude/2-train11`, which is in `main` now.

Of the 153 commands of this group, 53 do now what they do in the released game, three have no meaning here and say so in a line, and 97 say `... is not there yet.`

## What is there now

`crates/f4-gameplay/src/commands/world.rs` finds the command, and a file below it carries it out:

| File | Commands |
|---|---|
| `things.rs` | `SetPos`, `ModPos`, `SetAngle`, `ModAngle`, `SetScale`, `ModScale`, `Enable`, `Disable`, `MarkForDelete`, `MoveToMarker`, `SetLinkedRef`, `SetDestroyed`, `SetIgnoreFriendlyHits` |
| `locks.rs` | `Lock`, `UnLock` |
| `markers.rs` | `AddToMap`, `ShowAllMapMarkers` |
| `places.rs` | `SetCellPublicFlag`, `SetCellFullName`, `ResetInterior`, `SetLocationCleared`, `SetKeywordDataForLocation`, `LinkLocations` |
| `sky.rs` | `SetWeather`, `ForceWeather`, `ReleaseWeatherOverride` |
| `game.rs` | `Sqrt`, `Log`, `Abs`, `ModPCMiscStat`, `AddFormToFormList`, `RevertFormList`, `CreateEvent`, `ExitGame`, and `SetINISetting`, which `2-settings` has compared |
| `elsewhere.rs` | `CenterOnCell`, `CenterOnExterior`, `CenterOnWorld`, `EnableFastTravel`, `PassTime`, `PipboyRadio`, `SetWetnessLevel`, `SetRainLevel`, `SetRumble`, `CameraShake` |
| `world.rs` itself | eight that only read their arguments in the released game: `EnterTrigger`, `SavePCFace`, `SetAllReachable`, `SetBroadcastState`, `SetNoAvoidance`, `ShowLockpickMenu`, `ShowLockpickMenuDebug`, `StartMisterSandMan` |

**What `Engine` does not have** is lent in `world::Parts`, a field of `Running`. Whoever has such a part sets it, and the command works. Until then it says that it is not there yet.

| Field | What it is | Commands |
|---|---|---|
| `places` | `f4_world::places::Places` | the three about locations |
| `lists` | `scripts::form_list::AddedForms` | the two about lists |
| `quests` | `quests::Quests` | `CreateEvent` |
| `elsewhere` | The small trait `Elsewhere`, which takes a `Wish` or gives it back | all of `elsewhere.rs`, and `MoveToMarker` about the player |

**In the program** (`f4_game::Game::type_line`), all work but for those that need `places`, `lists` or `quests`, the camera and the radio: nobody has these there yet. `coc`, `cow`, `coe`, `passtime`, `enablefast`, `setrumble`, `swl` and `srl` do what they say, and so do all that change `Engine`.

## What is not as one would expect

- **Pictures and bodies do not follow yet.** `f4_game` shows a cell as it was when it came, so a thing that was moved, turned, made larger, enabled, disabled or deleted looks the same until the cell comes again. What `Engine` says is right at once. So the rows of `Script::SetPosBase`, `SetAngleBase` and `MoveToFunctionBase` stay open, as they also move the model and the body.
- **The player is not in the world in `f4 walk`** (`notes/2-commands.md`), so `player.` is not found there.
- `Enable` and `Disable` do not fade, and nothing gets new items when it comes back (`TESObjectREFR::Enable`, which is not in this slice).
- Nobody is told yet that a lock, a location, a link of locations or a marker changed. `Engine` has no list for `f4_world::events`.
- `places::Fates` does not hear of `Enable` and `Disable`. The original tells it in `TESObjectREFR::Enable`.

## Changes in files of others

- `f4_gameplay::commands::Running`: the field `parts`.
- `scripts/form_list.rs`: `AddedForms::add`, and `scripts/reference/usage.rs`: `cells_at_door` and `set_cell_public`. Both were in functions for scripts, which call them now.
- `f4_world::cells::reset::Zones::around` is public.
- `f4_game`: `Game::visit` (it was `start` in `f4`'s `view.rs`, which calls it now), `Game::pass_time`, `Hands::shake`, `allow_fast_travel` and `may_fast_travel`, and the wishes in `typing.rs`.
- `f4_game`'s test `the_ground_of_cells_carries_the_player_until_they_fly` waits for the thread that reads bodies. In release it failed in 36 of 200 runs on `main`, as its frames were over before the last bodies were read.

## Proof

`crates/f4-oracle/tests/commands_that_change_the_world.rs`, with its parts in `commands/changing/`. 13 tests, 3 seconds in debug. The game's own code of each command runs. Its arguments come as `2-commands` does it. The game makes the things itself, with its own locks, doors and lists of extra data.

| Test | What it compares |
|---|---|
| `commands_change_the_same` | 17 commands, 24,000 lines about nine things in 400 made-up worlds. After each line, everything about all things and cells is the same, bit for bit: place, angles, size, flags, what has to be saved, lock, marker, cell. So is what is printed |
| `the_player_goes_to_the_same_place`, `cells_are_found_by_name`, `others_are_asked_for_the_same`, `it_gets_as_wet`, `the_radio_is_set_the_same` | What the game's function asks of its other parts, and our `Wish` |
| `places_change_the_same`, `weather_changes_the_same`, `lists_links_and_statistics_change_the_same`, `stories_hear_the_same` | What the game's function calls, and what is different here after that. What the called functions do was compared by other slices |
| `numbers_are_the_same`, `commands_that_do_nothing_do_nothing`, `blocks_for_the_game_wait_for_menus` | Values |

`lines_bring_the_player_elsewhere` in `commands/running.rs` types lines into `f4_game::Game` with `Fallout4.esm`: cells, worlds, hours, fast travel, a setting.

### What the comparison found in the port

- A number that is none counts as equal to any: a place or an angle does not change, a size becomes the smallest one, and the base of a logarithm is taken for 1.
- Radians become degrees with a factor whose last bit is not that of Rust.
- `ShowAllMapMarkers` leaves out those that are hidden, unless a 0 stands at the end.

### Planted errors

63, in all files of this task and in `f4_game`. 60 were found at once. Three were missed, and the tests have now what was missing: people who are turned by more than a full turn, a goal in another square than the thing beside which it is, and a change of the weather that goes on already.

## Decisions

- **A reference that is not in the world now** is none, and the console says that, as in `2-commands`.
- **What moved still belongs to the cell that it was in**, as in the original, also if its place is over another square.
- **`AddToMap` prints into the console** what the original shows at the edge of the screen, as nothing shows that yet.
- **`ExitGame` does not end the program.** In the original it only sets the global `PlayCredits` to 1.
- **`Wish::PassTime` is done at once**, with the weather, as the original does. Nobody heals, and nothing is saved.
- **A command of which nothing is left says that it does nothing.** The original says nothing.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| `SetWeather` and `ForceWeather` with `0` | Take away the weather, so that there is none | Do nothing | Whoever types it | None |
| `CenterOnCell` with a name of one letter, or none | Hands `go("x")` to a console for scripts that the released game does not have | Says that there is no such cell | Nobody | None |
| `CenterOnCell` with a name that there is not | Says nothing | Says so | Whoever types it | `cells_are_found_by_name` in `crates/f4-oracle/tests/commands/changing/asks.rs` |
| `MarkForDelete` | The thing stays until its cell comes again, or the next frame if the game made it | It is out of the world at once, and remembered as deleted | Nobody, once pictures follow | `commands_change_the_same` in `crates/f4-oracle/tests/commands/changing/things.rs` |
| `PurgeCellBuffers`, `SetAudioMultithreading`, `CopySaves` | Free memory, pause a thread, copy saves of a console | Say in a line why there is nothing to do | Whoever types them | `no_command_says_nothing` in `crates/f4-oracle/tests/commands/running.rs` |
| A rest whose steps take no time, as a mod can set `iSecondsToSleepPerUpdate` to 0 | `PassTime` never ends | Ends at once | Nobody | None |

## Commands that wait

Each says that it is not there yet, and its row is `todo`.

| What they wait for | Commands |
|---|---|
| Models in the world that can be changed, with their animations | `Rotate`, `SetAtStart`, `PlayGroup`, `LoopGroup`, `AddFlames`, `RemoveFlames`, `Reset3DState`, `ToggleMotionBlur`, `AddDecal` |
| Bodies that belong to a thing, and what walks | `SetRigidBodyMass`, `ApplyHavokImpulse`, `SetVel`, `SetSize`, `ResetFallDamageTimer` |
| Things that the game makes: their numbers, and who puts them into the world | `PlaceAtMe`, `PlaceThere`, `Spawn`, `SpawnDupe`, `AttachAshPile`, `PlayExplosion` |
| `activate::Activation` and `furnishings::opening` in `Engine` (`2-ref-actions` has both) | `Activate`, `CommandedActivate`, `SetOpenState`, `SetDefaultOpen`, `SetHarvested`, `SetMinimalUse` |
| How much is broken of a thing (`furnishings::destruction` has the rules) | `DamageObject`, `ClearDestruction` |
| Inventories in `Engine` | `RemoveMe`, `DropMe`, `AddToContainer`, `ResetContainer`, `ResetReference`, `UnequipAll`, `AddNote`, `AttachMod`, `RemoveMod`, `ShowBarterMenu` |
| Quests in `Engine`, and `SetConsoleScopeQuest` of `2-commands-state`, without which an alias cannot be typed | `ForceRefIntoAlias`, `EmptyRefAlias`, `ForceLocationIntoAlias`, `SetLocationAliasCleared`, `SetKeywordDataForAlias`, `StartScene`, `StopScene` |
| `crime::Law` in `Engine` | `PayCrimeGold`, `ServeTime`, `SetPCExpelled`, `ModAmountSoldStolen` |
| What people do | `CreateDetectionEvent`, `StartCannibal`, `SetForceRun`, `SetForceSneak`, `ResetAI`, `SetNoRumors`, `SetCommandState`, `SetAllowFlying`, `SetAllVisible`, `CalcLowPathToPoint`, `ResetHealth`, `Dispel`, `DoTrap`, `MatchFaceGeometry` |
| The player: sleep, travel, the last door | `WakeUpPC`, `FastTravel`, `SetLastExtDoorActivated` |
| A speed of time in `Game` | `SetGlobalTimeMultiplier` |
| `load::Requests` in `Game` (`2-save-load` has them) | `SaveGame`, `LoadGame`, `Autosave`, `ForceSave` |
| Sound and music in `Game` | `PlaySound`, `PlaySound3D`, `AddMusic`, `RemoveMusic`, `FadeSFX` |
| Messages, boxes and help on the screen | `ShowMessage`, `ShowHelpMessage` |
| Changes of the whole picture, and effects in front of the camera | `ApplyImageSpaceModifier`, `RemoveImageSpaceModifier`, both with `CrossFade`, `SetImageSpace`, `SetCellImageSpace`, `TriggerHitShader`, `TriggerScreenBlood`, `PlayShaderParticleGeometry`, `StopShaderParticleGeometry`, `SetSceneIsComplex` |
| `settlement` in `Engine` | `StartWorkshop`, `StoreInWorkshop`, `ScrapAll` |
| Settings that can change after the plugins are read | `SetGameSetting` |
| Flags of areas with enemies that can change | `SetZoneRespawns` |
| `scripts::reference::Marks` in `Engine`, and whether something has a keyword | `AddKeyword` |
| Marks in a cell for who makes mods | `PlaceLocationMarker`, `ClearLocationMarkers` |

The other open rows of slice 44 are no commands: blocks such as `OnActivate` for scripts of older games, which no plugin has (`notes/2-console.md`), and parts of the commands above.

## Not tested

- That the gamepad shakes, and the picture after `swl` and `srl`: only that the right thing is asked for.
- `f4 walk` and `f4 view` themselves, as they need models and a graphics card. `view.rs` calls `Game::visit` now.
- The name in the message of `AddToMap`, as the text of the game has no place for it. Only a mod can give it one.
- A cell whose area with enemies comes from its world or location, for `Lock` as the owner.

## Slices that should follow

1. **`Places`, `AddedForms`, `Marks`, `Quests` and `Law` as fields of `Engine`.** Six commands work at once then, and twelve more are small.
2. **Pictures and bodies that follow single things**, in `f4_game`. Nearly every command of `things.rs` is waiting to be seen.
3. **Things that the game makes** (`PlaceAtMe`), with numbers from `FF000000` on. Most used of all that is missing.
4. Small: a speed of time in `Game`, and `load::Requests` for `save` and `load`.

## Marks

Columns separated by tabs:

```text
ported	f4_gameplay::commands::world::things::set_position crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f31f0
ported	f4_gameplay::commands::world::things::move_along crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f3290
ported	f4_gameplay::commands::world::things::set_angle crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f35d0
ported	f4_gameplay::commands::world::things::turn crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f3670
ported	f4_gameplay::commands::world::things::set_scale crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f4600 0x1404f3e90
ported	f4_gameplay::commands::world::things::change_scale crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f4690
ported	f4_gameplay::commands::world::things::enable crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f6410
ported	f4_gameplay::commands::world::things::disable crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f65f0
ported	f4_gameplay::commands::world::things::delete crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x140506ce0
ported	f4_gameplay::commands::world::things::move_to crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404fdc70
ported	f4_gameplay::commands::world::things::set_destroyed crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404ff300
ported	f4_gameplay::commands::world::things::ignore_friendly_hits crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x140503da0
ported	f4_gameplay::commands::world::things::link crates/f4-oracle/tests/commands/changing/asks.rs::lists_links_and_statistics_change_the_same	0x14052ad70
ported	f4_gameplay::commands::world::locks::lock crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404fd320
ported	f4_gameplay::commands::world::locks::unlock crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404fd480
ported	f4_gameplay::commands::world::markers::show crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404fa1d0
ported	f4_gameplay::commands::world::markers::show_all crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f09f0 0x140516490
ported	f4_gameplay::commands::world::places::set_public crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x1404f9370
ported	f4_gameplay::commands::world::places::reset crates/f4-oracle/tests/commands/changing/things.rs::commands_change_the_same	0x140502b80
ported	f4_gameplay::commands::world::places::rename crates/f4-oracle/tests/commands/changing/asks.rs::places_change_the_same	0x140501fe0
ported	f4_gameplay::commands::world::places::set_cleared crates/f4-oracle/tests/commands/changing/asks.rs::places_change_the_same	0x14050af20
ported	f4_gameplay::commands::world::places::set_value crates/f4-oracle/tests/commands/changing/asks.rs::places_change_the_same	0x140510db0
ported	f4_gameplay::commands::world::places::link crates/f4-oracle/tests/commands/changing/asks.rs::places_change_the_same	0x14052ab00
ported	f4_gameplay::commands::world::sky::change_weather crates/f4-oracle/tests/commands/changing/asks.rs::weather_changes_the_same	0x1405013e0
ported	f4_gameplay::commands::world::sky::set_weather crates/f4-oracle/tests/commands/changing/asks.rs::weather_changes_the_same	0x140502de0
ported	f4_gameplay::commands::world::sky::release_weather crates/f4-oracle/tests/commands/changing/asks.rs::weather_changes_the_same	0x1405014a0
ported	f4_gameplay::commands::world::game::square_root crates/f4-oracle/tests/commands/changing/asks.rs::numbers_are_the_same	0x14050fc60
ported	f4_gameplay::commands::world::game::logarithm crates/f4-oracle/tests/commands/changing/asks.rs::numbers_are_the_same	0x14050fce0
ported	f4_gameplay::commands::world::game::size crates/f4-oracle/tests/commands/changing/asks.rs::numbers_are_the_same	0x14050fdc0
ported	f4_gameplay::commands::world::game::change_statistic crates/f4-oracle/tests/commands/changing/asks.rs::lists_links_and_statistics_change_the_same	0x1404fb160
ported	f4_gameplay::commands::world::game::add_to_list crates/f4-oracle/tests/commands/changing/asks.rs::lists_links_and_statistics_change_the_same	0x140511650
ported	f4_gameplay::commands::world::game::revert_list crates/f4-oracle/tests/commands/changing/asks.rs::lists_links_and_statistics_change_the_same	0x140511770
ported	f4_gameplay::commands::world::game::play_credits crates/f4-oracle/tests/commands/changing/asks.rs::lists_links_and_statistics_change_the_same	0x140507090
ported	f4_gameplay::commands::world::elsewhere::go_to_cell crates/f4-oracle/tests/commands/changing/asks.rs::cells_are_found_by_name	0x14051e790
ported	f4_gameplay::commands::world::elsewhere::go_to_square crates/f4-oracle/tests/commands/changing/asks.rs::others_are_asked_for_the_same	0x14051e8f0
ported	f4_gameplay::commands::world::elsewhere::go_to_world crates/f4-oracle/tests/commands/changing/asks.rs::others_are_asked_for_the_same	0x14051ea30
ported	f4_gameplay::commands::world::elsewhere::allow_fast_travel crates/f4-oracle/tests/commands/changing/asks.rs::others_are_asked_for_the_same	0x140501830
ported	f4_gameplay::commands::world::elsewhere::pass_time crates/f4-oracle/tests/commands/changing/asks.rs::others_are_asked_for_the_same	0x14052aa80
ported	f4_gameplay::commands::world::elsewhere::set_radio crates/f4-oracle/tests/commands/changing/asks.rs::the_radio_is_set_the_same	0x140506dd0
ported	f4_gameplay::commands::world::game::tell_story crates/f4-oracle/tests/commands/changing/asks.rs::stories_hear_the_same	0x14050a500
ported	f4_gameplay::commands::world::elsewhere::shake_gamepad crates/f4-oracle/tests/commands/changing/asks.rs::others_are_asked_for_the_same	0x140507a60
ported	f4_gameplay::commands::world::elsewhere::shake_camera crates/f4-oracle/tests/commands/changing/asks.rs::others_are_asked_for_the_same	0x14050ca90
ported	f4_gameplay::commands::world::elsewhere::wet crates/f4-oracle/tests/commands/changing/asks.rs::it_gets_as_wet	0x14051d400
ported	f4_gameplay::commands::world::elsewhere::rain crates/f4-oracle/tests/commands/changing/asks.rs::it_gets_as_wet	0x14051d480
ported	f4_gameplay::commands::world::carry_out crates/f4-oracle/tests/commands/changing/asks.rs::commands_that_do_nothing_do_nothing	0x140508850 0x140503000 0x1405030d0 0x140506fb0 0x140512070 0x1405059d0 0x140505a30 0x140506c80
ported	f4_gameplay::commands::running::Running::is_time_for crates/f4-oracle/tests/commands/changing/asks.rs::blocks_for_the_game_wait_for_menus	0x1404f62e0
dropped	frees cells that are kept for later in the memory of the original, and the port keeps none	0x1404f0c40
dropped	pauses the thread for sound of the original, and here sound always has one of its own	0x140506bf0
dropped	copies saves of a console and its memory stick, and the one for PC that should write them writes nothing	0x1404f74a0
```
