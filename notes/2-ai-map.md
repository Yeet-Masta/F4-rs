# 2-ai-map: a map of the AI, before anybody ports it

Nothing was ported, and there is no new dependency. `game-ai` had 26,399 open rows and `shared-ai` 3,542. This note says what they are, cuts them into 62 slices, proposes types for the state of an actor, and has the rules by which 16,130 rows were closed.

| | `game-ai` | `shared-ai` | Both |
|---|---:|---:|---:|
| Open before | 26,399 | 3,542 | 29,941 |
| `merged`: copies of another instance of the same template | 9,253 | 445 | 9,698 |
| `generated`: destructors, start-up code, factories, containers | 5,310 | 1,122 | 6,432 |
| Open now | 11,836 | 1,975 | 13,811 |

**The 13,811 that are left are about 8,700 different functions with work to do.** The others are instances of one template, getters of a few bytes, and things of the compiler that no rule could prove.

What matters most for the plan:

- **Combat is the largest part, but mostly made of templates.** Paths exist in 140 combinations and magic items in 64. In Rust these are enums and a few generic functions.
- **There are two ways to run a package.** Packages of plugins are trees of procedures, run from one place (`AIProcess::ProcessCustom`). Beside them, `AIProcess::UpdateHigh`, `UpdateMiddleHigh`, `UpdateMiddleLow` and `UpdateLow` still call some 80 older functions, by type of package and level.
  All packages in the owner's files are of the newest kind (`f4_forms::package`), so the older ones can only run for packages that the game makes itself. Some of those are trees as well (`TESCustomPackageData::CreateEscortFollowerPackage`). Do the trees first.
- **Saves name the classes of combat by number**: the CRC of a class's name, for paths of all their parts combined with XOR (`CombatObjectBase::GenerateClassType`, 0x14108a550). So these names are part of the format, and the 272 open functions that give them must not be closed without a table and a test.
- **The names of functions here are the real ones.** The owner's program database has the mangled name of 27,456 of the 29,941 open functions. They say which class of a template a function belongs to, which the names in the decompiled source often do not.


## 1. Groups

Columns: **open** rows before this task; **marked** by it; **made** are left, but still come from the compiler, containers or start-up code, and need only a look; **small** have at most 24 bytes of code; **real** are different functions with work to do, where copies of one template count once. Open = marked + made + small + the rows behind "real".

| Group | Slices | Open | Marked | Made | Small | Real | Calls most | Is called most by |
|---|---|---:|---:|---:|---:|---:|---|---|
| Processes | 13, 10, 62, 2 | 941 | 211 | 61 | 128 | 514 | Packages and procedures; `shared-tesforms`; Animation's side of actors; Equipment and magic of an actor; Movement | Packages and procedures; `shared-tesforms`; Combat: behavior tree; Combat: frame, groups, targets; The player |
| Packages and procedures | 4, 5, 3, 24, 23, 25, 26, 27, 28, 31, 32 | 3,926 | 1,576 | 325 | 666 | 1,342 | `shared-tesforms`; Movement; `game-savegame`; Animation's side of actors; `bspathfinding` | `shared-tesforms`; Processes; Factions and crime; Animation's side of actors; Conversation |
| Movement | 9, 8, 11, 12 | 1,212 | 359 | 75 | 146 | 610 | `bspathfinding`; `shared-tesforms`; Animation's side of actors; `bshavok`; `shared-pathfinding` | Packages and procedures; Combat: paths and cover; Animation's side of actors; The player; Combat: behavior tree |
| Combat: frame, groups, targets | 33, 35, 37, 36, 45, 6, 1 | 4,726 | 2,972 | 195 | 161 | 1,073 | `shared-tesforms`; Processes; `game-savegame`; `bspathfinding`; Movement | Combat: behavior tree; Combat: paths and cover; Combat: weapons; The player; Equipment and magic of an actor |
| Combat: behavior tree | 34, 46, 47, 48, 49, 50, 51 | 4,568 | 2,952 | 206 | 86 | 913 | Combat: frame, groups, targets; Combat: paths and cover; Combat: weapons; `shared-tesforms`; `game-savegame` | Combat: paths and cover; Combat: weapons; Combat: frame, groups, targets; Equipment and magic of an actor |
| Combat: paths and cover | 43, 44, 41, 42 | 5,577 | 4,120 | 105 | 86 | 636 | Combat: frame, groups, targets; `bspathfinding`; Movement; `game-savegame`; Combat: behavior tree | Combat: behavior tree; Combat: frame, groups, targets |
| Combat: weapons | 39, 40, 38 | 2,149 | 1,431 | 57 | 111 | 474 | Combat: frame, groups, targets; `shared-tesforms`; `game-savegame`; `shared-magic`; Processes | Combat: behavior tree; Combat: frame, groups, targets; Combat: paths and cover; `shared-tesforms`; `game-interface` |
| What flies and explodes | 52, 53, 54, 22 | 842 | 177 | 62 | 117 | 481 | `shared-tesforms`; `bshavok`; `shared-misc`; `gamebryo-corelibs`; `Havok-physics` | `shared-tesforms`; Processes; The player; `game-misc`; Combat: frame, groups, targets |
| Detection | 14 | 199 | 55 | 12 | 18 | 114 | `shared-tesforms`; Combat: frame, groups, targets; Factions and crime; Processes; Movement | Combat: frame, groups, targets; `shared-tesforms`; Packages and procedures; Factions and crime; The player |
| Conversation | 30 | 312 | 68 | 11 | 89 | 144 | Packages and procedures; `shared-tesforms`; Animation's side of actors; Movement; `game-dialogue` | `shared-tesforms`; Packages and procedures; Processes; Movement; Animation's side of actors |
| Factions and crime | 29 | 245 | 34 | 7 | 28 | 176 | Packages and procedures; `shared-tesforms`; `shared-extradata`; Combat: frame, groups, targets; `shared-formcomponents` | `shared-tesforms`; Packages and procedures; `game-script`; Processes; Combat: frame, groups, targets |
| Animation's side of actors | 15, 16, 17, 7, 20 | 2,781 | 1,485 | 147 | 221 | 901 | `shared-tesforms`; Movement; `shared-animation`; `shared-misc`; `bsanimation` | Packages and procedures; Processes; Movement; `shared-tesforms`; The player |
| Equipment and magic of an actor | 19, 18, 21, 60 | 848 | 130 | 12 | 73 | 510 | `shared-tesforms`; `shared-extradata`; `shared-misc`; Processes; Animation's side of actors | Processes; `game-interface`; Combat: frame, groups, targets; `shared-tesforms`; `game-magic` |
| The player | 55, 56, 57, 58, 59, 61 | 1,615 | 560 | 72 | 85 | 816 | `shared-tesforms`; Movement; Animation's side of actors; Combat: frame, groups, targets; `bshavok` | `game-interface`; `shared-tesforms`; `game-misc`; Processes; Equipment and magic of an actor |
| **All** | 1 to 62 | 29,941 | 16,130 | 1,347 | 2,015 | 8,704 | | |

Calls are direct ones in the machine code, from functions with work to do. Calls through tables of virtual functions are not seen, nor are containers, strings and memory. Names in code marks are ledgers.

What each is for:

- **Processes.** How closely each person is looked at, whether they live, and what is saved of them. An "AI process" has up to four parts; a person far away has only the smallest.
- **Packages and procedures.** A package says what to do, where and when: sleep here from 22 to 6. Plugins' packages are trees of procedures. The game makes some packages by itself (alarm, flee) and runs them in an older way.
- **Movement.** From "go there" to speed and direction in each frame. The search itself is in `bspathfinding`.
- **Combat: frame, groups, targets.** Who fights whom, what each knows of the target, and where it is dangerous.
- **Combat: behavior tree.** 30 trees that choose what to do next, several threads at once.
- **Combat: paths and cover.** Ways that keep out of the line of fire, from cover to cover, or around a target.
- **Combat: weapons.** What to use and where to aim.
- **What flies and explodes.** Not AI, but in its folder.
- **Detection.** Who sees and hears whom.
- **Conversation.** Greetings, chatter and packages to talk.
- **Factions and crime.** Who is a friend, who owns what, and what happens to a thief.
- **Animation's side of actors.** Variables into the behavior graph, events out of it, eyes and faces, furniture.
- **Equipment and magic of an actor.** What one wears and holds, and casts.
- **The player.** Controls, cameras, travel, progress, V.A.T.S.

### How rows were sorted

A row belongs to the slice of its original file: the file in which its line is, if that is in `game/ai` or `shared/ai`, and otherwise the file that uses it. Seven files of large classes (`Actor`, `AIProcess`, `AIProcess_High`, `AIProcess_MiddleHigh`, `PlayerCharacter`, `PlayerCharacter_Combat`, `ProcessLists`) were cut by what a function is about: by words in its name, and for lambdas and the like by the function beside them in the file or by their caller. The appendix lists their rows.

All 29,941 rows are in exactly one slice. The cut of the large classes is by name, and nobody read each function: expect some in the wrong slice, and let the first one that needs a function take it.

`BGSProcedureRange.cpp` and `BGSAIWorldLocation.cpp` also hold helpers from headers that the whole game uses (settings, locks, picks with rays), only because the linker kept the copy there. They count as rows of slices 3 and 23, but not as calls.


## 2. Slices in order

**Real** is the number to plan with. **Left** is how many rows the slice has to close, and **KB** the machine code behind "real", which says more about the effort than the number of functions.

- Every slice has files of its own. `f4-ai` does not exist as a crate yet. Before the first slice, somebody should add it empty, with `lib.rs` and all `mod` lines, so that slices do not collide there. It belongs above `f4-world`, `f4-navigation`, `f4-animation` and `f4-physics`, and below `f4-gameplay`, whose `Engine` holds it.
- Paths without a crate are in `crates/f4-ai/src`. Slices marked `f4-gameplay` change what somebody owns or how the player stands, and use the AI.
- What the AI wants from above (fire, equip, say a line, explode) goes out as a list of requests, like `Engine::requests`.
- Slices inside one part can run side by side if the column "Needs first" allows it.
- `saves` is below 60 functions on purpose, as it joins everything. `combat-shapes`, `combat-search-ways` and `combat-paths` look long only because one template counts many times in KB. `old-procedures` (95 KB) and `player-controls` (90 KB) may take two sessions.

**About the proofs.** "Stand alone" means: the machine code calls nothing through a table, and reaches at most ten functions, all of them in the executable. These are the candidates for C1 with made-up memory. They were found by reading the code and **none was called yet**. "D" is play side by side.

Three ways of proof come back in many slices:

1. **Plain functions**: same numbers into both.
2. **Small machines** (procedures, nodes of the tree, attack states): a made-up object for the game, where what it asks an actor is replaced with `Game::replace` by answers from a table. Compare state and requests after each step.
3. **The owner's files and saves**: what the game has in memory after it loaded a package, a style or a save.


### A. Needs only records, settings and maths. All seven can run at once

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 1 | **Shapes of combat** (`combat-shapes`) | 86 | 334 | 147 | `combat/shapes.rs`, `combat/shapes/` | f4-core maths |
| 2 | **Values of an actor** (`values`) | 189 | 265 | 36 | `values.rs`, `perks.rs` | f4_forms::actor_value, perk |
| 3 | **Places and targets of packages** (`package-places`) | 144 | 314 | 27 | `packages/places.rs`, `packages/targets.rs` | f4_forms::package, f4-world |
| 4 | **Rules of a package** (`package-rules`) | 140 | 215 | 41 | `packages/rules.rs`, `conditions.rs` | f4_forms::package, condition |
| 5 | **Inputs of a package** (`package-data`) | 117 | 268 | 23 | `packages/inputs.rs` | package-places |
| 6 | **Numbers of combat behavior** (`combat-formulas`) | 105 | 119 | 14 | `combat/formulas.rs`, or f4_core::formulas | records of combat styles |
| 7 | **Eyes and faces** (`faces`) | 158 | 194 | 35 | `faces.rs`, `looking.rs` | f4_formats::face |

**1. Shapes of combat.** Boxes, balls, capsules, cones, half spaces and the same swept along a line: distance, overlap, closest point, line through shape. Used for lines of fire, threats and areas.
- Proof: C1, the best case of all: pure functions of numbers, for every pair of the 7 shapes and their swept forms. Write the search for the closest point once, generic over a support function; the C++ has it hundreds of times.
- 273 functions stand alone, such as `CombatMathUtilities::UpdateClosestPoint` 0x1408cc960, `CombatMathUtilities::CalculateDistanceSquared` 0x1408c61b0, `CombatMathUtilities::UpdateSimplex` 0x1408cc180, `CombatMathUtilities::CalculateDistance` 0x1408ef0c0, `CombatMathUtilities::CheckIntersection` 0x140970da0.
- Longest: `CombatMathUtilities::UpdateClosestPoint` 2,272 bytes, `CombatMathUtilities::CalculateDistanceSquared` 2,174 bytes, `CombatMathUtilities::UpdateSimplex` 1,996 bytes.
- Original files, with rows left: combat/CombatMathUtilities 333; parts of PlayerCharacter 1.

**2. Values of an actor.** Health, skills and all other actor values: base, three kinds of changes, what a perk entry or an effect adds, events when one changes, and cached values.
- Proof: C1: `ActorValueStorage` is small enough to let the game construct one and do the same changes to both. Then the getters of a made-up actor with that storage.
- 50 functions stand alone, such as `ActorValueStorage::Compare` 0x140e264c0, `ActorValueStorage::AddModifiers` 0x140e25f50, `ActorValueStorage::DeleteModifiers` 0x140e260a0, `ActorValueStorage::RemoveBaseActorValue` 0x140e25d20, `MiddleHighUtil::ClearPerks` 0x140e85250.
- Longest: `Actor::ConditionModifiedCallback` 1,367 bytes, `Actor::GetRestoreActorValueRate` 1,102 bytes, `Perks::LoadGame` 1,079 bytes.
- Original files, with rows left: Actor_ActorValueOwner 77; shared/ActorValue 52; ActorValueStorage 27; Perks 17; CachedValues 15; shared/ActionPoints 8; shared/ActorValueOwner 2; parts of Actor 45, AIProcess_MiddleHigh 10, PlayerCharacter 8, AIProcess_High 2, AIProcess 1, ProcessLists 1.

**3. Places and targets of packages.** Near a reference, in a cell, in a primitive, at a linked reference, a list of objects: is a point inside, pick a point, which reference is meant.
- Proof: C1 for compare, inside and distance; the references are made by the game from records of the owner.
- 33 functions stand alone, such as `PackageLocation::Compare` 0x140726b70, `PackageTarget::Compare` 0x1407298c0, `ObjectListItem::Validate` 0x1406ae8d0, `BGSAIWorldLocationPointRadius::GetWorldLocation` 0x140007f90, `PackageLocation::GetAsInteriorCell` 0x1407270d0.
- Longest: `PackageLocation::AllocateLocation` 2,036 bytes, `PackageLocation::IsRefAtLocation` 1,100 bytes, `PackageLocation::GetDescription` 1,040 bytes.
- Original files, with rows left: shared/BGSAIWorldLocation 75; shared/BGSPackageDataObjectList 60; shared/BGSAIWorldLocationPrimitive 38; shared/PackageLocation 27; shared/BGSAIWorldLocationRefRadius 26; shared/BGSAIWorldLocationCell 25; shared/BGSAIWorldLocationPointRadius 24; shared/PackageTarget 21; shared/BGSSceneFiller 10; shared/IAIWorldLocation 5; shared/BGSAIWorldLocationUtils 2; shared/IAITarget 1.

**4. Rules of a package.** Flags, schedule, conditions, interrupt flags, which attack data fits, causes of damage, and the parameters that conditions get.
- Proof: C1: packages loaded by the game from the plugins, asked for each hour and day; conditions with a made-up value from the function.
- 53 functions stand alone, such as `TESPackage::CopyAllFlags` 0x1407179d0, `TESParameters::Copy` 0x14072d830, `ActorCause::InitLoadActorCausesList` 0x14069a290, `TESParameters::SetParameter` 0x14072deb0, `TESParameters::GetParamDataIsRemapped` 0x14072db40.
- Longest: `TESConditionItem::IsTrue` 2,184 bytes, `TESPackage::CalculateProcedureType` 2,021 bytes, `BGSAttackDataMap::InitItem` 1,546 bytes.
- Original files, with rows left: shared/Package 94; shared/BGSAttackData 22; ActorPackage 21; shared/TESCondition 19; shared/ActorCause 12; shared/PackageList 11; shared/TESParameters 11; ActorPackageData 9; shared/TESConditionItem 9; shared/PackageEventAction 5; shared/PackageSchedule 2.

**5. Inputs of a package.** The named inputs of a package (place, target, topic, number, yes or no), what a template gives and a package overrides, and the older data of eat, escort, follow, patrol, use weapon.
- Proof: C1: names, order and types of inputs for every package of the owner, as the game has them after loading.
- 25 functions stand alone, such as `BGSPackageDataList::Add` 0x1406a7320, `BGSPackageDataNameMap::Compare` 0x1406a7db0, `BGSPackageDataNameMap::Copy` 0x1406a7e90, `BGSPackageDataList::GetNextUID` 0x1406a7c20, `BGSPackageDataNameMap::SetPublic` 0x1406a8030.
- Longest: `TESCustomPackageData::CreateEscortFollowerPackage` 1,657 bytes, `TESCustomPackageData::InitFleePackageData` 1,089 bytes, `TESCustomPackageData::BuildWaitForDialogueProcedureTree` 729 bytes.
- Original files, with rows left: shared/BGSPackageData 81; shared/BGSNamedPackageData 50; shared/IPackageData 21; shared/PackageDataCustom 18; shared/BGSPackageDataRef 17; shared/PackageDataUseWeapon 14; shared/BGSPackageDataTopic 12; shared/PackageDataPatrol 11; shared/PackageDataDialogue 7; shared/PackageDataEscort 7; shared/PackageDataFollow 7; shared/PackageDataAmbush 6; shared/PackageDataEat 6; shared/PackageDataUseItem 6; shared/packagedata 5.

**6. Numbers of combat behavior.** How long to wait, how far to go, how likely to throw, block, flank or change cover, from the combat style and settings.
- Proof: C1, like `combat_formulas.rs` today. Most take the controller and read a few values of it: give those as plain numbers, and fill them into a made-up controller for the game. `Interpolate` needs nothing at all.
- 6 functions stand alone, such as `CombatAIFormulas::Interpolate` 0x14123bad0, `CombatAIFormulas::CalcPathRefLocationUpdateTime` 0x14123f090, `CombatAIFormulas::CalcSearchStartWaitTime` 0x14123f170.
- Longest: `CombatAIFormulas::CalcTimeUntilReload` 799 bytes, `CombatAIFormulas::CalcRangedGunSuppressionBurstFireTime` 632 bytes, `CombatAIFormulas::CalcRangedGunBurstFireTime` 620 bytes.
- Original files, with rows left: combat/CombatAIFormulas_CloseMovement 20; combat/CombatAIFormulas_Ranged 18; combat/CombatAIFormulas_Cover 14; combat/CombatAIFormulas_Melee 14; combat/CombatAIFormulas 13; combat/CombatAIFormulas_RangedMovement 12; combat/CombatAIFormulas_Misc 11; combat/CombatAIFormulas_Flight 10; combat/CombatAIFormulas_Magic 7.

**7. Eyes and faces.** Where the eyes look, blinking, expressions and how they blend, and whom the head turns to (six kinds of targets with a rank).
- Proof: C1: the steps of eyes and of blending are functions of numbers. The choice of the target with a made-up list.
- 58 functions stand alone, such as `UpdateState` 0x1409bf0e0, `CalculateTargetTexCoordOffsets` 0x1409be800, `CatmullRomInterpolate` 0x1409c1f20, `GetNormalizedEyeToTargetInEyeSpace` 0x1409be500, `BlendInHelper` 0x1409c1820.
- Longest: `EyeTrackingService::UpdateEyeTracking` 1,746 bytes, `UpdateState` 1,276 bytes, `CalculateTargetTexCoordOffsets` 1,194 bytes.
- Original files, with rows left: FaceEmotionalIdles 33; EyeTracking 31; NonMorphFaceManagement 12; VATSEmotions 4; parts of AIProcess_High 64, Actor 30, AIProcess_MiddleHigh 15, PlayerCharacter 4, ProcessLists 1.

### B. The body: needs M6 (graphs, characters) and N1a (paths)

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 8 | **Helpers of movement** (`movement-agents`) | 121 | 198 | 22 | `movement/agents.rs`, `movement/avoid.rs` | N1a, bspathfinding's agents |
| 9 | **Who moves an actor** (`movement-control`) | 163 | 223 | 59 | `movement/controller.rs` | movement-agents, N1a |
| 10 | **Life and death** (`life`) | 129 | 202 | 49 | `life.rs` | values |
| 11 | **Speed, size and direction** (`movement-actor`) | 229 | 302 | 67 | `movement/body.rs`, `movement/speed.rs` | values, life |
| 12 | **Go there** (`pathing-actor`) | 97 | 130 | 31 | `movement/travel.rs` | movement-control, movement-actor |
| 13 | **How closely an actor is looked at** (`levels`) | 138 | 198 | 74 | `levels.rs`, `lists.rs` | life |
| 14 | **Who sees and hears whom** (`detection`) | 114 | 144 | 35 | `detection.rs`, `detection/` | values, f4_core::formulas::perception |
| 15 | **Variables of the graph** (`animation-channels`) | 175 | 266 | 43 | `f4-animation or animation/channels.rs` | M6.5, movement-actor |
| 16 | **An actor and their graph** (`actor-graph`) | 247 | 380 | 77 | `animation/graph.rs`, `animation/fade.rs` | animation-channels, M6.5 |
| 17 | **What an animation triggers** (`animation-events`) | 147 | 212 | 47 | `animation/events.rs` | actor-graph |
| 18 | **The weapon that is out** (`weapon-in-hand`) | 120 | 205 | 39 | `weapon.rs` | values, actor-graph |
| 19 | **What an actor wears and carries** (`equipment`) | 174 | 229 | 69 | `f4-gameplay: equipment.rs` | weapon-in-hand, F1a, extra data |
| 20 | **Chairs, beds, mounts, passengers** (`furniture`) | 174 | 244 | 54 | `interaction.rs` | pathing-actor, actor-graph |
| 21 | **An actor and magic** (`magic-target`) | 98 | 130 | 25 | `f4-gameplay: magic/actor.rs` | values, game-magic |
| 22 | **Hurt bodies** (`hurt`) | 93 | 123 | 40 | `f4-gameplay: wounds.rs` | life, M6.6, explosions |

**8. Helpers of movement.** Turning by hand, warping, sprint, stairs, avoiding others and fixed places to avoid, and streams that save a path.
- Proof: C1: fixed avoid nodes and ramps of speed are plain numbers. The streams: bytes that the game wrote.
- 32 functions stand alone, such as `MovementAvoidanceManager::GetNClosestActorsWithinRangeOfPoint` 0x140f24f60, `StaticAvoidNodeManager::IsLocationInAvoidNode` 0x140f4da60, `StaticAvoidNodeManager::Clear` 0x140f4dd70, `MovementPlannerAgentWarp::ResetStateToIdle` 0x140f3dd00, `RampValueAndDecrementTimer` 0x140f386d0.
- Longest: `MovementPlannerAgentWarp::UpdateSmallDelta` 2,243 bytes, `MovementHandlerAgentSprintActionTrigger::UpdateSmallDelta` 1,186 bytes, `MovementPlannerAgentWarp::BuildBackwardRequest` 1,164 bytes.
- Original files, with rows left: movement/PathingStreamSaveLoadGame 55; movement/MovementPlannerAgentWarp 23; movement/MovementHandlerAgentDirectControl 18; movement/MovementHandlerAgentSprintActionTrigger 17; movement/MovementPlannerAgentDirectControl 16; movement/StaticAvoidNodeManager 13; movement/MovementTweenerAgentNodeFollower 13; movement/MovementAvoidanceManager 12; movement/MovementHandlerAgentPlayerControlsActionTrigger 9; movement/MovementHandlerAgentStairsHelper 9; movement/MovementMessageActorCollision 9; movement/CharacterCollisionHandler 4.

**9. Who moves an actor.** The controller that joins path, animation and physics, its sets of agents for near, far, flying and mounted actors, and its messages.
- Proof: C1: which agents each set has, and what a message does to a controller that the game constructed.
- 28 functions stand alone, such as `ActorMovementMessageMap::RegisterMessageHandler` 0x140ddc310, `ActorMovementMessageMap::UnregisterMessageHandler` 0x140ddea40, `MovementControllerActiveSetDescription::AddArbiter` 0x140f360a0, `MovementControllerNPC::PostMessageA` 0x140f2ae50, `MovementControllerNPC::PostWarpToMessage` 0x140f2add0.
- Longest: `ActorMover::AddFurnitureExitOptionalPathStarts` 3,373 bytes, `MovementControllerNPC::SaveGame` 1,624 bytes, `ActiveSetForAnimationDrivenAllowPlannerRotationActorDescription::ActiveSetForAnimationDrivenAllowPlannerRotationActorDescription` 1,566 bytes.
- Original files, with rows left: movement/MovementControllerNPC 106; movement/ActorMover 43; movement/MovementControllerNPCSetDescriptions 35; movement/movementmessagemap 13; movement/GameMovementAgentSaveLoadCompatibility 9; movement/MovementParametersFixed 9; ActorMediator 7; parts of Actor 1.

**10. Life and death.** Life state, essential and protected, bleeding out, kill, resurrect, reanimate, commanded actors, drowning.
- Proof: C1 for the changes of state on a made-up `ActorState`. Kill and resurrect touch everything: D.
- 37 functions stand alone, such as `ActorState::SetGunState` 0x140e22eb0, `ProcessLists::InsertAliveActor` 0x140f06210, `AIProcess::InvalidateCommandedActorEffect` 0x140e77d90, `AIProcess::GetDeathTimeStamp` 0x140e2bae0, `AIProcess::RemoveCommandedActor` 0x140e7c040.
- Longest: `Actor::KillImpl` 8,219 bytes, `Actor::Update` 5,883 bytes, `AIProcess::ProcessSandman` 2,981 bytes.
- Original files, with rows left: ActorState 21; ActorStateManager 7; parts of Actor 79, AIProcess_MiddleHigh 46, PlayerCharacter 21, AIProcess_High 12, AIProcess 10, ProcessLists 6.

**11. Speed, size and direction.** What others ask an actor about movement: speeds for walk, run and sneak, radius and height, pitch, which movement type holds, fall damage.
- Proof: C1: changes of `Movement::MaxSpeeds` and the formulas of speed are plain. Sizes with the owner's races.
- 45 functions stand alone, such as `AdjustPosition` 0x140dc82d0, `Actor::IsFalling` 0x140d729f0, `AIProcess::GetCachedMovementSpeeds` 0x140e479e0, `GetVATSPickFilter` 0x140dcac70, `Actor::IsOnCeiling` 0x140da75d0.
- Longest: `Actor::InitHavok` 3,617 bytes, `PlayerCharacter::UpdateActor3DPosition` 3,556 bytes, `Actor::Move` 3,114 bytes.
- Original files, with rows left: parts of Actor 211, AIProcess_High 26, AIProcess_MiddleHigh 24, PlayerCharacter 24, ProcessLists 16, PlayerCharacter_Combat 1.

**12. Go there.** Set a goal, build the request, follow, fail, warp, fly, land, and what to do when a door or an actor is in the way.
- Proof: The request that the game builds for the same goal, field by field (C1, needs an actor with a cell). Flying: D.
- 2 functions stand alone, such as `AIProcess::ClearDesiredPathingData` 0x140e48c30, `Actor::OnAddCellPerformQueueReference` 0x140d77bb0.
- Longest: `Actor::MoveToSafePoint` 3,841 bytes, `NavMeshMovement::Move` 2,237 bytes, `Actor::InitiateProceduralFlightCrashLanding` 1,812 bytes.
- Original files, with rows left: parts of Actor 105, AIProcess_High 13, ProcessLists 9, PlayerCharacter 2, AIProcess 1.

**13. How closely an actor is looked at.** High, middle high, middle low, low: who is in which list, when it changes, how often each is updated, and the lists of temporary effects.
- Proof: C1 for lists, handles and the time of the next update. Which level an actor gets from distance and cell: the game's `GetDesiredProcessLevel` with a made-up place.
- 27 functions stand alone, such as `ProcessLists::RemoveStaleHandles` 0x140f04650, `ProcessLists::RemoveTempEffectsForCell` 0x140f0d960, `ProcessLists::AddReference` 0x140f03850, `ProcessLists::UpdateGlobalEffects` 0x140f0db90, `ProcessLists::AddToSyncQueue` 0x140f11100.
- Longest: `AIProcess::UpdateHigh` 8,976 bytes, `ProcessLists::ReferDestructorNullOut` 3,169 bytes, `AIProcess::UpdateHigh` 3,164 bytes.
- Original files, with rows left: HighActorCuller 7; AITimer 5; parts of ProcessLists 115, Actor 29, AIProcess 17, AIProcess_MiddleHigh 12, AIProcess_High 11, PlayerCharacter 2.

**14. Who sees and hears whom.** Knowledge that an actor has of another, line of sight, light, sound, the level of detection, events that are heard, and listeners.
- Proof: The formula is done in `perception`. C1: `DetectionState::SetDetectionData` and `Copy`, and levels for the same data.
- 28 functions stand alone, such as `DetectionState::SetDetectionData` 0x140f61f30, `ActorKnowledge::QueueDetectionListenerUpdate` 0x140f5e030, `GetActorKnowledge_Util` 0x140e64270, `DetectionState::Clear` 0x140f62040, `DetectionState::Copy` 0x140f62120.
- Longest: `GatherDetectionFormulaData` 3,801 bytes, `AttractionObjectLOSManager::ProcessAttractionObjectLOSQueue` 1,611 bytes, `Actor::CalculateDetectionFormula` 1,323 bytes.
- Original files, with rows left: detection/ActorKnowledge 18; detection/DetectionManager 15; AttractionObjectLOS 10; detection/DetectionState 6; detection/DetectionListener 5; detection/DetectionDefs 5; parts of Actor 41, AIProcess_High 33, PlayerCharacter 6, AIProcess_MiddleHigh 3, ProcessLists 2.

**15. Variables of the graph.** Numbers that the game gives to the behavior graph each frame (speed, turn, pitch, damage), smoothed, and how animation changes bones.
- Proof: C1: the smoothing functions are plain numbers.
- 41 functions stand alone, such as `BGSAnimationSystemUtils::SwapSubGraphContainers` 0x140f91f80, `StripPrefix` 0x140f93e30, `RotationSpeedQuadraticSmoother` 0x140f63440, `BSDoorHavokController::ReleaseDoor` 0x140e90e20, `MirrorTransform` 0x140833b70.
- Longest: `GetDynamicIdleFullFilePath` 2,699 bytes, `BSAlignBoneModifierInterface::GetTargetInfoImpl` 1,876 bytes, `BGSAnimationSystemUtils::LoadUnrecoverableSubgraphsForActor` 1,539 bytes.
- Original files, with rows left: animation/BGSAnimationSystemUtils 77; animation/ActorAnimationChannels 54; animation/BSRagdollContactListenerModifierInterface 48; animation/AnimationStreamSaveLoadGame 29; BSDoorHavokController 10; BSPlayerDistanceCheckController 8; animation/BSAlignBoneModifierInterface 7; BSSimpleScaleController 7; animation/BSDirectAtModifierInterface 5; animation/BSPassByTargetTriggerModifierInterface 5; animation/FootIKUtils 5; animation/BSLookAtModifierInterface 4; animation/BGShkMatFadeController 3; parts of AIProcess_MiddleHigh 4.

**16. An actor and their graph.** Load and change graphs and their parts, send events, react to variables, fade, sounds that follow an actor, clothes.
- Proof: C1 for fading and for which project belongs to race, weapon and furniture. The rest: D.
- 57 functions stand alone, such as `Actor::CreateAnimationChannels` 0x140dbb9d0, `AIProcess::GetSubGraphRootData` 0x140e71aa0, `AIProcess::GetSubGraphIdleManagerRoots` 0x140e71920, `ProcessLists::AddActorToInitAnimPositionQueue` 0x140f10ef0, `AIProcess::AddSubGraphIdleManagerRoot` 0x140e71390.
- Longest: `Actor::CreateAnimationChannels` 3,478 bytes, `Actor::ProcessEvent` 2,585 bytes, `MiddleHighProcessData::MiddleHighProcessData` 2,444 bytes.
- Original files, with rows left: parts of Actor 186, AIProcess_High 80, AIProcess_MiddleHigh 58, PlayerCharacter 39, ProcessLists 15, AIProcess 2.

**17. What an animation triggers.** 144 named events ("weaponFire", "FootLeft", "MountEnd"), each with a handler. One enum and one `match`.
- Proof: C1: the table of names from the factory of the game, and each handler that only changes the state of a made-up actor.
- 10 functions stand alone, such as `AnimationObjects::GetUsingAnimationObject` 0x140f8d510, `WeaponBeginSheatheHandler::executeHandler` 0x140f6b7b0, `DisableCharacterPitchHandler::executeHandler` 0x140f6e090, `PitchOverrideStartHandler::executeHandler` 0x140f6e2d0, `PitchOverrideEndHandler::executeHandler` 0x140f6e310.
- Longest: `AnimationEventHandlers::InitSDM` 15,411 bytes, `LoadResponseDefinition` 1,927 bytes, `LoadResponseDefinition` 1,751 bytes.
- Original files, with rows left: animation/AnimationEventHandlers 163; animation/AnimationObjects 24; animation/ActorEventSystem 12; TESActionData 6; animation/AnimationGraph 3; ActionInterpreter 1; parts of Actor 3.

**18. The weapon that is out.** Draw and sheathe, ammunition, sounds and flash, fire position, torch, shouts.
- Proof: C1: changes of `ActorState`, ammunition and timers. Sounds and flashes as a list of requests, compared by name.
- 48 functions stand alone, such as `AIProcess::FinishCurrentShout` 0x140e46d90, `ProcessListJobs::AddMuzzleFlashJob` 0x140f125d0, `AIProcess::GetWeaponSubgraphID` 0x140e38f40, `AIProcess::CullWeapons` 0x140e7cdf0, `EquippedWeaponData::ClearFireLocationData` 0x140e6f100.
- Longest: `AIProcess::UpdateGunState` 1,902 bytes, `PlayerCharacter::CanEnterIronSights` 1,715 bytes, `AIProcess::ComputeShouldUseTorch` 1,453 bytes.
- Original files, with rows left: shared/bgsailockutils 1; parts of AIProcess 71, AIProcess_MiddleHigh 57, AIProcess_High 29, Actor 26, PlayerCharacter 10, PlayerCharacter_Combat 6, ProcessLists 5.

**19. What an actor wears and carries.** Equip and unequip with slots, the queue for it, outfits, armor rating, weight, adding and dropping objects.
- Proof: C1: `GetItemsInSlot`, armor rating and weight for the owner's armor and outfits.
- 21 functions stand alone, such as `InitCachedFormData` 0x140e8f510, `AIProcess::GetItemsInSlot` 0x140e2c220, `ProcessLists::FindBipedAnimHitEffect` 0x140f111f0, `Actor::HasObjects` 0x140d90410, `AIProcess::UncullWeapons` 0x140e7ce80.
- Longest: `Actor::EquipObject` 3,702 bytes, `Actor::ProcessTracking` 2,950 bytes, `Actor::AddWornItem` 2,398 bytes.
- Original files, with rows left: ActorEquipManager 35; BGSFootstepManager 9; parts of Actor 115, PlayerCharacter 25, AIProcess_MiddleHigh 17, AIProcess_High 14, AIProcess 11, ProcessLists 3.

**20. Chairs, beds, mounts, passengers.** Enter and leave, reserve a place, entry points, riding, vertibirds, two actors in one animation.
- Proof: C1 for reservations, markers and the list of interactions. Entry points against the game for the owner's furniture.
- 25 functions stand alone, such as `Actor::GetUpdateTimeSinceLastUpdate` 0x140dc1320, `PassengerInteraction::ActorsGettingOnOrOff` 0x1409c56f0, `Actor::IsEating` 0x140d728a0, `Actor::CanUseMount` 0x140db61a0, `RefrInteraction::ClearAllInteractions` 0x140f1d380.
- Longest: `AIProcess::SetSitSleepState` 2,308 bytes, `AIProcess::CalculateFurnitureEntryPointandAnimation` 1,947 bytes, `DoGetUp` 1,853 bytes.
- Original files, with rows left: PassengerInteraction 37; RefrInteraction 37; Actor_Interaction 21; Interactions 19; parts of AIProcess_MiddleHigh 52, Actor 50, AIProcess_High 14, PlayerCharacter 11, AIProcess 2, ProcessLists 1.

**21. An actor and magic.** Casters for each hand, power to cast, lights, which effects reach an actor, resistances.
- Proof: C1: casting power and resistance with the game's own effects.
- 17 functions stand alone, such as `Actor::AddCastPower` 0x140e11ac0, `Actor::UpdateCastPowers` 0x140e15ad0, `Actor::RemoveCastPower` 0x140e11810, `Actor::DeleteCastPowers` 0x140e15bd0, `Actor::ReAddCasterLights` 0x140e144b0.
- Longest: `Actor::FindASpellToUse` 1,260 bytes, `Actor::Eat` 1,195 bytes, `Actor::DispelPermanentMagic` 1,076 bytes.
- Original files, with rows left: Actor_Magic 130.

**22. Hurt bodies.** Limbs that come off, blood, ragdolls, knocked down, stagger, recoil, critical stages.
- Proof: C1 for timers, direction and force, and which limb a hit belongs to. Ragdolls: D.
- 18 functions stand alone, such as `Actor::SetupDismembermentGoreTransform` 0x140d9ed50, `ProcessListJobs::AddRagdollVelocityUpdateJob` 0x140f12690, `AIProcess::StoreDismemberedLimbNode` 0x140e784b0, `AIProcess::SetDeathForceDirection` 0x140e45fb0, `Actor::GetRagdollInstant` 0x140d787c0.
- Longest: `Actor::CreateBlood` 5,131 bytes, `AIProcess::ProcessBumpReaction_High` 3,135 bytes, `Actor::DismemberLimbs` 2,318 bytes.
- Original files, with rows left: parts of Actor 66, AIProcess_High 26, AIProcess_MiddleHigh 23, ProcessLists 5, PlayerCharacter 2, AIProcess 1.

### C. Daily life: needs levels, pathing-actor and furniture

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 23 | **Run a package's tree** (`procedure-tree`) | 184 | 546 | 64 | `packages/tree.rs`, `packages/range.rs` | package-rules, package-data, pathing-actor |
| 24 | **Which package now** (`choose-package`) | 139 | 196 | 66 | `packages/choose.rs` | procedure-tree, levels |
| 25 | **Walk with others** (`procedures-walk`) | 110 | 132 | 63 | `packages/procedures/walk.rs` | procedure-tree |
| 26 | **Spend time** (`procedures-live`) | 89 | 120 | 48 | `packages/procedures/live.rs` | procedure-tree, furniture |
| 27 | **Do something with an object** (`procedures-use`) | 117 | 172 | 52 | `packages/procedures/use_object.rs` | procedure-tree, equipment |
| 28 | **Keep away or keep watch** (`procedures-guard`) | 102 | 132 | 35 | `packages/procedures/guard.rs` | procedure-tree |
| 29 | **Crime and factions** (`crime`) | 176 | 211 | 61 | `f4-gameplay: crime.rs`, `factions.rs` | detection, values, f4_core::formulas::stealing |
| 30 | **Talk** (`conversation`) | 144 | 244 | 55 | `conversation.rs` | faces, choose-package, game-dialogue |
| 31 | **Packages made by the game** (`old-packages`) | 94 | 126 | 28 | `packages/made.rs` | package-rules, crime |
| 32 | **What made packages do** (`old-procedures`) | 106 | 129 | 95 | `packages/old.rs` | old-packages, procedures-walk |

**23. Run a package's tree.** Steps in sequence, stacked, random, at once, while a condition holds. Plus travel, wait, hold position, and keeping in a range.
- Proof: C1: the game's tree of a package from the owner's plugins, with procedures that only say "done", "failed" or "not yet": the same step is next.
- 54 functions stand alone, such as `BGSRangeFormationsSingleton::GetOrCreateFollowerInfo` 0x14001af00, `BGSProcedureRangeExecState::UpdateInvalidWaypoints` 0x1400189c0, `BGSRangeFormationsSingleton::RemoveFollower` 0x14001a5d0, `BGSProcedureRangeExecState::AddInvalidWaypoint` 0x140018810, `BGSRangeFormationsSingleton::Revert` 0x14001ae50.
- Longest: `BGSPackageProcedureSDM::InitSDM` 9,717 bytes, `BGSProcedureRange::DoDynamicRanging` 7,916 bytes, `BGSProcedureTravelExecState::ProcessHigh` 3,267 bytes.
- Original files, with rows left: shared/BGSProcedure 191; shared/BGSProcedureRange 146; shared/BGSProcedureTree 77; shared/BGSProcedureTravel 22; shared/BGSDeferredPathHelper 21; shared/BGSProcessContext 15; shared/IProcedureTreeItem 14; shared/BGSPackageProcedureSDM 13; shared/BGSProcedureHoldPosition 12; shared/BGSTypedItem 10; shared/BGSAIOpsMeter 9; shared/BGSProcedureWait 8; shared/IProcedure 5; shared/ActorDefShared 2; Procedure 1; parts of .

**24. Which package now.** Look through the list, aliases and the stack, change, interrupt, run once, the place where a package began, commands to companions.
- Proof: C1: the same choice for a made-up time and the owner's people, if conditions are answered from a table. Saves of the owner say what people were doing (B).
- 25 functions stand alone, such as `Actor::GetEditorLocation` 0x140d75610, `AIProcess::SetProcedureIndexRunning` 0x140e2a770, `Actor::EvaluatePackageAfter3DLoaded` 0x140d7ff20, `AIProcess::IsPackageDone` 0x140e2a570, `AIProcess::SortObjectListByType` 0x140e2d220.
- Longest: `Actor::DoCommand` 3,167 bytes, `AIProcess::GetTargetForPackage` 3,136 bytes, `AIProcess::ProcessEscortOneHour_High` 2,161 bytes.
- Original files, with rows left: parts of Actor 63, AIProcess 54, AIProcess_High 36, AIProcess_MiddleHigh 32, ProcessLists 9, PlayerCharacter 2.

**25. Walk with others.** Follow, escort, patrol, wander, pursue.
- Proof: C1 for the next point of a patrol and when to wait or warp. The way itself: D. Follow's update has 9.8 KB of machine code: cut it first.
- 13 functions stand alone, such as `CompanionWarpUtil::CheckSphereOutOfLos` 0x1408389c0, `BGSProcedurePatrol::GetWaitTimeForPatrolPoint` 0x1406f00a0, `BGSProcedureFollow::InitActorLocation` 0x1406da5b0, `BGSProcedureFollowTo::InitActorLocation` 0x1406dac10, `BGSProcedurePursue::InitActorLocation` 0x1406f24b0.
- Longest: `BGSProcedureFollowExecState::ProcessHigh` 9,793 bytes, `BGSProcedureEscort::ProcessHigh` 4,080 bytes, `BGSProcedureEscort::ShouldWaitForEscortTarget` 2,661 bytes.
- Original files, with rows left: shared/BGSProcedureFollow 39; shared/BGSProcedurePatrol 35; shared/BGSProcedureEscort 20; shared/BGSProcedureWander 16; BGSProcedureCompanionUtils 12; shared/BGSProcedurePursue 10.

**26. Spend time.** Sandbox, sleep, eat, idle markers. Chooses among activities by weight.
- Proof: C1: weights and the next activity with the same random numbers. Places with the owner's cells.
- 11 functions stand alone, such as `BGSProcedureSandboxExecState::SetUpNextActivity` 0x1406f65b0, `BGSProcedureSandboxExecState::IsActivityFinished` 0x1406f6440, `BGSProcedureSandboxExecState::IsActivityActive` 0x1406f6500, `BGSProcedureSit::InitExecState` 0x1406ff200, `BGSProcedureSleep::InitExecState` 0x1406ffb30.
- Longest: `BGSProcedureSandboxExecState::ProcessHigh` 5,112 bytes, `BGSProcedureSandboxExecState::GenerateAndSubmitPathRequestToRandomFurniture` 3,933 bytes, `BGSProcedureSandboxExecState::EvaluateReferenceforUse` 3,260 bytes.
- Original files, with rows left: shared/BGSProcedureSandbox 46; shared/BGSProcedureSleep 36; shared/BGSProcedureUseIdleMarker 22; shared/BGSProcedureEat 16.

**27. Do something with an object.** Activate, lock, find, acquire, play an idle, cast, use a weapon, look at.
- Proof: C1 for the states of each procedure, step by step, as they are small machines.
- 13 functions stand alone, such as `BGSProcedureActivateExecState::Init` 0x1406c3d20.
- Longest: `BGSProcedureUseWeapon::ProcessHigh` 8,533 bytes, `BGSProcedureActivateExecState::ProcessHigh` 7,318 bytes, `BGSProcedureUseMagic::ProcessHigh` 4,040 bytes.
- Original files, with rows left: shared/BGSProcedureActivate 32; shared/BGSProcedureHeadtrack 27; shared/BGSProcedurePlayIdle 22; shared/BGSProcedureLockUnlock 20; shared/BGSProcedureUseMagic 19; shared/BGSProcedureUseWeapon 18; shared/BGSProcedureFind 17; shared/BGSProcedureAcquire 16; parts of Actor 1.

**28. Keep away or keep watch.** Guard, flee, stay away, keep an eye on, hover, orbit, grab in flight.
- Proof: As above; whom to avoid is a list that C1 can compare.
- 11 functions stand alone, such as `BGSProcedureStayAwayExecState::AddAvoidedRef` 0x140028260, `BGSProcedureFleeExecState::AddAvoidedRef` 0x1406d6070, `BGSProcedureStayAwayExecState::RecycleChildren` 0x140027cc0, `BGSProcedureFlightGrab::InitActorAnimPose` 0x1406d8a10, `BGSProcedureOrbit::InitActorAnimPose` 0x1406ea4c0.
- Longest: `BGSProcedureFleeExecState::BuildPath` 2,945 bytes, `BGSProcedureFleeExecState::ProcessHigh` 1,873 bytes, `BGSProcedureHover::ProcessHigh` 1,224 bytes.
- Original files, with rows left: shared/BGSProcedureFlee 26; shared/BGSProcedureGuard 26; shared/BGSProcedureStayAway 17; shared/BGSProcedureHover 17; shared/BGSProcedureOrbit 16; shared/BGSProcedureFlightGrab 14; shared/BGSProcedureKeepAnEyeOn 11; shared/BGSAIGuardUtils 5.

**29. Crime and factions.** Who owns what, witnesses, alarms, bounty for each faction, arrest and prison, bribes, reactions between factions, traders.
- Proof: C1: reactions of factions and bounties with the owner's factions are close to plain functions.
- 56 functions stand alone, such as `Actor::GetFactionReaction` 0x140da2800, `Actor::IsTargetInAggroRadius` 0x140dac410, `Actor::GetFactionFightReaction` 0x140da3040, `PlayerCharacter::RemoveOwnerFactionFriendship` 0x140eb7400, `PlayerCharacter::AddOwnerFactionFriendship` 0x140eb72d0.
- Longest: `PlayerCharacter::AttemptYield` 3,479 bytes, `Actor::StealAlarm` 3,119 bytes, `Actor::InitiateAlarm` 2,155 bytes.
- Original files, with rows left: parts of Actor 95, PlayerCharacter 53, AIProcess_High 32, ProcessLists 21, AIProcess_MiddleHigh 7, AIProcess 3.

**30. Talk.** Greetings, idle chatter, say a line, dialogue packages, who talks with whom and when they stop.
- Proof: C1 for timers, queues and who may talk. The choice of lines belongs to `game-dialogue`.
- 38 functions stand alone, such as `ProcessLists::InsertRandomDialogueActorList` 0x140f068b0, `AIProcess::CleanUpGreetingInfo` 0x140e3a690, `Actor::IsFleeing` 0x140d97220, `Actor::SayToCallBack` 0x140da9880, `AIProcessUtils::UpdateCanDoGreetingIdleChatter` 0x140e634a0.
- Longest: `Actor::UpdateSoundCallBack` 3,730 bytes, `Actor::UpdateInDialogue` 3,182 bytes, `BGSProcedureDialogueActivateExecState::ProcessHigh` 2,401 bytes.
- Original files, with rows left: shared/BGSProcedureDialogueActivate 17; shared/BGSProcedureDialogue 13; custompackages/DialoguePackage 11; shared/BGSProcedureForceGreet 8; shared/BGSProcedureSay 8; parts of AIProcess_High 107, Actor 49, ProcessLists 15, PlayerCharacter 11, AIProcess 3, AIProcess_MiddleHigh 2.

**31. Packages made by the game.** Alarm, spectator, flee, trespass, guard, patrol, escort: made while the game runs, with data of their own that is saved.
- Proof: C1 for the center that spectators keep away from and the lists of an alarm. Bytes of saves (B).
- 18 functions stand alone, such as `SpectatorPackage::ComputeCenterPoint` 0x140f5a890, `SpectatorPackage::CreateAvoidNodeArray` 0x140f5a2d0, `PatrolActorPackageData::GetFutureReference` 0x140f578b0, `SpectatorThreatInfo::GetAvoidNode` 0x140f590e0, `Crime::AddtoActorKnowList` 0x140f50410.
- Longest: `SpectatorPackage::ComputeCenterPoint` 1,592 bytes, `SpectatorPackage::Update` 1,528 bytes, `PatrolActorPackageData::StartAtNearestPoint` 893 bytes.
- Original files, with rows left: custompackages/SpectatorPackage 28; custompackages/AlarmPackage 24; custompackages/FleePackage 17; custompackages/PatrolPackage 16; custompackages/GuardPackage 11; custompackages/TrespassPackage 11; custompackages/CustomPackage 10; custompackages/EscortPackage 7; parts of AIProcess_High 1, ProcessLists 1.

**32. What made packages do.** The older way to run a package: one large function for each kind and level ("ProcessFollow_High"). `UpdateHigh`, `UpdateMiddleHigh`, `UpdateMiddleLow` and `UpdateLow` choose one by the package's type.
- Proof: Least provable. First find out with the executable which kinds can still be reached (see "Questions"). Then C1 for states, D for the rest. Few but long functions: 95 KB, take two sessions.
- 9 functions stand alone, such as `Actor::IsFollowing` 0x140d97480, `PlayerCharacter::GetNumberOfFollowers` 0x140eb1840, `ClearAvoidAreas` 0x140e61930, `AIProcess::RemoveAvoidPathingNode` 0x140e3a3a0, `Actor::IsWaiting` 0x140d72820.
- Longest: `AIProcess::ProcessTravel_High` 9,820 bytes, `AIProcess::ProcessFlee_High` 6,253 bytes, `AIProcess::ProcessActivate_High` 6,013 bytes.
- Original files, with rows left: parts of AIProcess_High 39, Actor 30, AIProcess 29, AIProcess_MiddleHigh 15, PlayerCharacter 12, ProcessLists 4.

### D. Combat: needs detection, pathing-actor and weapon-in-hand

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 33 | **Frame of combat** (`combat-base`) | 227 | 440 | 67 | `combat.rs`, `combat/state.rs`, `combat/board.rs` | detection, combat-shapes |
| 34 | **Machine of the behavior tree** (`combat-tree`) | 228 | 692 | 74 | `combat/tree.rs`, `combat/tree/` | combat-base |
| 35 | **Who fights together** (`combat-groups`) | 142 | 200 | 56 | `combat/group.rs` | combat-base, detection |
| 36 | **Threats** (`combat-threats`) | 198 | 238 | 72 | `combat/threat.rs`, `combat/questions.rs` | combat-shapes, combat-base |
| 37 | **Choose a target and a place** (`combat-targets`) | 147 | 198 | 45 | `combat/target.rs`, `combat/area.rs` | combat-groups, combat-shapes |
| 38 | **Aim and look** (`combat-aim`) | 143 | 192 | 43 | `combat/aim.rs` | combat-base, weapon-in-hand |
| 39 | **Choose a weapon** (`combat-weapons`) | 174 | 335 | 59 | `combat/weapons.rs` | combat-base, equipment |
| 40 | **Choose magic and potions** (`combat-magic`) | 157 | 191 | 36 | `combat/magic.rs` | combat-weapons, magic-target |
| 41 | **Search for a way in combat** (`combat-search-ways`) | 170 | 484 | 116 | `combat/ways.rs`, `combat/ways/` | N1a, combat-threats |
| 42 | **Cover** (`combat-cover`) | 204 | 261 | 70 | `combat/cover.rs` | combat-search-ways |
| 43 | **Paths of a fighter** (`combat-paths`) | 183 | 593 | 92 | `combat/path.rs` | combat-search-ways, combat-cover |
| 44 | **Kinds of paths** (`combat-path-kinds`) | 79 | 119 | 31 | `combat/path/kinds.rs` | combat-paths |
| 45 | **An actor who fights** (`combat-actor`) | 168 | 225 | 57 | `combat/actor.rs` | combat-groups, weapon-in-hand, crime |
| 46 | **Attack** (`combat-attacks`) | 139 | 178 | 65 | `combat/behavior/attack.rs` | combat-tree, combat-aim, combat-weapons |
| 47 | **Close and in the air** (`combat-near`) | 73 | 80 | 41 | `combat/behavior/close.rs`, `flying.rs` | combat-tree, combat-paths |
| 48 | **Charge** (`combat-charge`) | 103 | 162 | 63 | `combat/behavior/charge.rs` | combat-near |
| 49 | **Keep a distance** (`combat-far`) | 81 | 114 | 54 | `combat/behavior/ranged.rs`, `flank.rs` | combat-paths, combat-aim |
| 50 | **Use cover, flee, avoid** (`combat-use-cover`) | 136 | 187 | 79 | `combat/behavior/cover.rs`, `flee.rs` | combat-cover, combat-far |
| 51 | **Search and the whole tree** (`combat-search`) | 153 | 203 | 76 | `combat/behavior/search.rs`, `combat/trees.rs` | all other behaviors |
| 52 | **Things that fly** (`projectiles`) | 135 | 195 | 62 | `f4-gameplay: projectile.rs` | M6.3, values |
| 53 | **Kinds of projectiles** (`projectile-kinds`) | 123 | 166 | 44 | `f4-gameplay: projectile/` | projectiles |
| 54 | **Explosions, hazards, hits** (`explosions`) | 130 | 181 | 58 | `f4-gameplay: explosion.rs`, `hit.rs` | projectiles, hurt |

**33. Frame of combat.** Controller of one fighter, state of the target, blackboard with typed keys, events, start and end of a fight.
- Proof: C1: `CombatState` and blackboard can be made by the game without an actor.
- 61 functions stand alone, such as `CombatEventSource::Unregister` 0x14087ecd0, `CombatEventSource::Register` 0x14087a350, `CombatDialogueManager::CheckDialogueTimer` 0x1410237c0, `CombatState::IsLocationUnreachable` 0x14108e0e0, `CombatController::GetAimTarget` 0x1408a0320.
- Longest: `CombatController::LoadGame` 1,835 bytes, `CombatController::CombatController` 1,586 bytes, `CombatController::SaveGame` 1,544 bytes.
- Original files, with rows left: combat/CombatController 109; combat/CombatObject 90; combat/CombatBlackboard 84; combat/CombatManager 56; combat/CombatState 46; combat/CombatDialogueManager 23; combat/CombatDefs 11; combat/CombatEvent 9; combat/CombatPtr 5; combat/combatdelegate 3; combat/CombatEvents 2; parts of Actor 1, PlayerCharacter 1.

**34. Machine of the behavior tree.** Threads, stack, nodes that choose, repeat, run in parallel or only if a condition holds, and resources that only one thread may have.
- Proof: C1: small trees of nodes that only count, run by both machines. Then the structure of each of the game's 30 trees, as the game builds it.
- 156 functions stand alone, such as `CombatBehaviorParallel::Update` 0x1410c4330, `CombatBehaviorController::AddThreads` 0x1410bfd60, `CombatBehaviorParallel::Abort` 0x1410c4520, `CombatBehaviorResource::AcquireResource` 0x1410c5940, `CombatBehaviorTree::AddRandomNode` 0x140854910.
- Longest: `CombatBehaviorController::LoadGame` 1,228 bytes, `CombatBehaviorThread::LoadGame` 799 bytes, `CombatBehaviorResource::LoadGame` 595 bytes.
- Original files, with rows left: combat/CombatBehaviorTreeNode 440; combat/CombatBehaviorFlowControl 68; combat/CombatBehaviorStack 32; combat/CombatBehaviorController 32; combat/CombatBehaviorResource 31; combat/CombatBehaviorThread 27; combat/CombatBehaviorTree 24; combat/CombatBehaviorExpression 12; combat/CombatBehaviorTreeManager 11; combat/CombatBehavior 10; combat/CombatBehaviorContext 5.

**35. Who fights together.** Groups with targets and members, search areas, clusters, strength of both sides, music.
- Proof: C1: `MergeData`, levels and clusters with made-up members.
- 21 functions stand alone, such as `CombatTarget::MergeData` 0x141024350, `CombatGroup::GetMaxTargetDetectionLevel` 0x141029010, `CombatGroup::InvestigatedSearchLocation` 0x14102d5a0, `CombatCluster::CheckStraightLine` 0x141025280, `CombatCluster::GetPosition` 0x141025390.
- Longest: `CombatGroup::ComputeSearchArea` 2,565 bytes, `CombatGroup::UpdateDetection` 2,562 bytes, `CombatGroup::UpdateCombatStrength` 2,304 bytes.
- Original files, with rows left: combat/CombatGroup 200.

**36. Threats.** Lines of fire, explosions, grenades and bodies to keep away from, and questions that all of combat asks (between, beside, reachable).
- Proof: C1: sides, angles and distances are functions of points.
- 42 functions stand alone, such as `CombatUtilities::IsActorUsingMagic` 0x1410b1ef0, `CombatUtilities::CalculateRelativeDistance` 0x1410b7720, `CombatUtilities::CheckLocationSide` 0x1410b8840, `CombatUtilities::IsOffensiveItem` 0x1410b8170, `CombatUtilities::CheckLocationBetween` 0x1410b87a0.
- Longest: `CombatUtilities::FindValidNavmeshLocation` 5,147 bytes, `CombatUtilities::CheckStraightPathNavmesh` 3,577 bytes, `CombatThreat::CreateCollisionShape` 2,372 bytes.
- Original files, with rows left: combat/CombatUtilities 143; combat/CombatThreatMap 65; combat/CombatTacticalUtilities 30.

**37. Choose a target and a place.** Target selectors, angles that are taken around a target, areas to stay in, map of taken positions.
- Proof: C1: `CheckPosition`, `GetReservedAngle`, and the score of targets with the done formula.
- 43 functions stand alone, such as `CombatPositionMap::UnreservePosition` 0x1408c08d0, `CombatPositionMap::CheckPosition` 0x1408bfc40, `CombatTargetMap::GetReservedAngle` 0x141095a70, `CombatTargetMap::GetReservedTargetLocation` 0x141095ce0, `CombatAreaHoldPosition::FinishLoadGame` 0x140ffd3f0.
- Longest: `CombatPositionMap::CalculateUnreservedArc` 2,962 bytes, `CombatTargetLocationSearch::CalculateGoalLocations` 2,541 bytes, `CombatTargetSelectorStandard::CalculateTargetScore` 2,226 bytes.
- Original files, with rows left: combat/CombatTargetMap 64; combat/CombatArea 57; combat/CombatTargetSelector 41; combat/CombatPositionMap 31; combat/combatdelegate 5.

**38. Aim and look.** Where to aim, spread, lead a moving target, what to look at while walking.
- Proof: C1: each controller's direction for a made-up target; the spread with the same random numbers.
- 39 functions stand alone, such as `CombatAimController::GetTarget` 0x140898120, `CombatProjectileAimController::SetAim` 0x140ff1f90, `CombatAnimation::SetEvent` 0x140ffb1c0, `CombatAimController::CalculatePriority` 0x140fef520, `CombatViewControllerPath::ClearCombatController` 0x1409bca70.
- Longest: `AimModelPlayerComponent::Update` 2,501 bytes, `CombatProjectileDebugData::SaveGame` 2,173 bytes, `AimModel::CalculateFireVecs` 1,198 bytes.
- Original files, with rows left: combat/CombatAimController 108; combat/CombatAnimation 32; combat/CombatViewController 28; combat/AimModelPlayerComponent 12; combat/AimModel 11; combat/combatdelegate 1.

**39. Choose a weapon.** What can be used, its range, rating and cost, and when to change it.
- Proof: C1: slots, order and rating for the owner's weapons.
- 100 functions stand alone, such as `CombatInventoryItemDataMap::DecrementCount` 0x14104b4f0, `CombatInventory::CanChangeEquipment` 0x14103fb50, `CombatSortedInventoryItemArray::InsertItem` 0x14104c030, `CombatInventory::CheckSlot` 0x14103f950, `CombatInventory::GetSlots` 0x14103fa80.
- Longest: `CombatInventory::DetermineEquipment` 7,159 bytes, `CombatInventory::UpdateInventory` 3,556 bytes, `CombatInventory::LoadGame` 1,237 bytes.
- Original files, with rows left: combat/CombatInventoryItem 222; combat/CombatInventory 113.

**40. Choose magic and potions.** 16 kinds of casters as an enum: when to begin and stop each. Four containers (spell, scroll, staff, potion) times 16 kinds made 1,500 rows.
- Proof: C1: `CheckStartCast` and `CheckStopCast` for each kind with a made-up state.
- 33 functions stand alone, such as `CombatMagicEffectDataManager::AddEffectData` 0x141076160, `CombatMagicCasterCloak::CheckStopCast` 0x141057910, `CombatMagicCasterReanimate::GetCategory` 0x141058c40, `CombatMagicCasterTargetEffect::GetCategory` 0x141058840, `CombatMagicItemSkillChecker::CheckValid` 0x1410544c0.
- Longest: `CombatBehaviorTreeMagic::Initialize` 3,497 bytes, `CombatBehaviorTreeUsePotion::Initialize` 1,177 bytes, `CombatBehaviorContextMagic::CombatBehaviorContextMagic` 956 bytes.
- Original files, with rows left: combat/CombatMagicCaster 159; combat/CombatBehaviorMagic 27; combat/CombatBehaviorUsePotion 5.

**41. Search for a way in combat.** The search on the navmesh with a goal and a cost of its own (policies), tunnels, requests.
- Proof: As N1a proves paths: the same way for the same start, goal and policy on the owner's navmesh. A* of N1a may serve, if the order of equal costs is the same.
- 109 functions stand alone, such as `CombatNavmeshSearch::CreateSearchNode` 0x14086e7c0, `CombatTunnelPathController::CalculateTunnelCost` 0x1409b9eb0, `CombatPathingRequest::AddAvoidNode` 0x1411edb70, `CombatPathingRequest::CheckLocationBlocked` 0x1411edd60, `CombatRayCastPath::CopyToPath` 0x1411e3440.
- Longest: `CombatNavmeshSearch::SetupSearch` 1,810 bytes, `CombatPathingDebugData::LoadGame` 1,690 bytes, `CombatTunnelPathController::ExitTunnel` 1,583 bytes.
- Original files, with rows left: combat/CombatPathBuilder 251; combat/combatpathingrequestgeneric 112; combat/CombatPathingRequest 80; combat/CombatTunnelPath 32; combat/CombatPathingPolicy 9.

**42. Cover.** Edges that protect, which are free, how good each is, and walking from cover to cover.
- Proof: C1: reservation and quality of cover for the owner's navmesh, which has the cover data.
- 63 functions stand alone, such as `CombatCoverReservation::FindCoverReservations` 0x141003d30, `CombatCoverLocation::Initialize` 0x14100bba0, `CombatCoverUtilities::CheckLedgeCover` 0x14100dc80, `CombatCoverReservation::ReserveCoverSegment` 0x141004a40, `CombatCoverReservation::UnreserveCover` 0x1410044e0.
- Longest: `CombatCoverUtilities::FindCoverEdgeSegments` 5,982 bytes, `CombatPathBuilderCovered::BuildPathStep` 4,371 bytes, `CombatCoverSearchData::CombatCoverSearchData` 2,412 bytes.
- Original files, with rows left: combat/CombatCoverUtilities 157; combat/CombatCoveredPath 80; combat/CombatCoverMap 23; combat/combatdelegate 1.

**43. Paths of a fighter.** A path that has a goal, a request and a way to share it with a partner. 140 combinations of 4 kinds of path, 29 requests and 7 destinations: here three enums.
- Proof: C1 for states of a path. The numbers that saves have for each combination (CRC of names) against all 140.
- 198 functions stand alone, such as `AcquirePartnerLock::Lock` 0x140878bf0, `CombatPathT::GetPathDestination` 0x140874de0, `CombatPathT::GetPathRequest` 0x1408bba90, `CombatPath::StartRetryWaitTimer` 0x1411dbea0, `CombatPathT::GetPathType` 0x140875500.
- Longest: `CombatPath::BuildRequest` 1,054 bytes, `CombatSharedPathT::UpdatePartner` 971 bytes, `CombatSharedPathT::UpdatePartner` 947 bytes.
- Original files, with rows left: combat/CombatPath 549; combat/CombatSharedPath 44; parts of .

**44. Kinds of paths.** Straight, follow, retreat, land, hover, orbit, several goals, and speed along the way.
- Proof: C1: closest point on a path, straight path and heuristics.
- 21 functions stand alone, such as `CombatPathingSolution::FindClosestPoint` 0x1411f9780, `CombatPathUtilities::BuildStraightPath` 0x1411f8a10, `CombatPathingGoalPolicyRetreat::GetHeuristic` 0x1411fabc0, `CombatPathUtilities::CheckUseSharedPath` 0x1411f96f0, `CombatPathingGoalPolicyRetreat::IsGoal` 0x1411fab70.
- Longest: `CombatPathingGoalPolicyFollow::Setup` 3,066 bytes, `CombatFollowTargetPathController::Update` 1,166 bytes, `CombatApproachTargetPathController::Update` 1,141 bytes.
- Original files, with rows left: combat/CombatPathUtilities 119.

**45. An actor who fights.** Attack, start and stop combat, damage per second, who may attack whom, hit and be hit.
- Proof: C1 for attack states and damage per second. Hits need `explosions`' `HitData`.
- 26 functions stand alone, such as `Actor::GetStanceLocationOffset` 0x140e04ce0, `Actor::ResetDamagePerSecond` 0x140dfe930, `Actor::GetAttackEquipIndex` 0x140e00090, `Actor::GetRangedWeaponEquipIndex` 0x140dfff60, `Actor::GetStanceLocationHeight` 0x140e04dd0.
- Longest: `Actor::DoHitMe` 8,381 bytes, `Actor::ObjectHit` 4,899 bytes, `Actor::AttackedBy` 1,830 bytes.
- Original files, with rows left: Actor_Combat 167; parts of Actor 27, PlayerCharacter 12, AIProcess 7, AIProcess_High 5, PlayerCharacter_Combat 5, AIProcess_MiddleHigh 1, ProcessLists 1.

**46. Attack.** Gun, bow, grenade, throw, melee, block, equip, and behavior before a fight is certain.
- Proof: For all behaviors: the same answers of a made-up controller go into the game's node and ours, and the same status and requests come out (C1). Formulas are done by then.
- 8 functions stand alone, such as `CombatBehaviorEquipContext::GetEquipmentType` 0x141106180, `CombatBehaviorContextGun::CalcFireChargeTime` 0x1408902a0, `CombatBehaviorContextGun::GetAttackType` 0x14088efe0.
- Longest: `CombatBehaviorTreeBlock::Initialize` 3,964 bytes, `CombatBehaviorTreeGun::Initialize` 3,942 bytes, `CombatBehaviorTreeMelee::Initialize` 2,126 bytes.
- Original files, with rows left: combat/CombatBehaviorRangedGun 48; combat/CombatBehaviorMelee 41; combat/CombatBehaviorRangedGrenade 24; combat/CombatBehaviorBlock 22; combat/CombatBehaviorEquip 14; combat/CombatBehaviorRangedThrow 13; combat/CombatBehaviorRangedBow 12; combat/CombatBehaviorLowCombat 4.

**47. Close and in the air.** Melee distance, circling, and flying attackers.
- Proof: as `combat-attacks`
- 5 functions stand alone, such as `CombatBehaviorContextCloseMovement::CheckShouldFallbackToRanged` 0x1410f7a60, `CombatBehaviorAdvance::Exit` 0x1410f83e0.
- Longest: `CombatBehaviorTreeFlight::Initialize` 5,871 bytes, `CombatBehaviorTreeCloseMovement::Initialize` 4,548 bytes, `CombatBehaviorHover::Enter` 1,745 bytes.
- Original files, with rows left: combat/CombatBehaviorFlight 42; combat/CombatBehaviorCloseMovement 38.

**48. Charge.** Run at the target, sideswipe, push objects out of the way.
- Proof: as `combat-attacks`; the goal test of the policy is plain
- 23 functions stand alone, such as `CombatProblematicTargets::Update` 0x1408460d0, `CombatBehaviorFlipDynamicObject::FailAndWaitBeforeRetry` 0x14084df20, `CombatPathingGoalPolicyWithdraw::IsGoal` 0x140876b80, `CombatProblematicTargets::Add` 0x140845fc0, `CombatProblematicTargets::QContains` 0x140846050.
- Longest: `CombatBehaviorTreeChargingMovement::Initialize` 6,890 bytes, `CombatBehaviorTreeChargingCloseMovement::Initialize` 4,976 bytes, `CombatPathingSearchPolicyCharge::GetNodeConnections` 4,399 bytes.
- Original files, with rows left: combat/CombatBehaviorChargingMovement 162.

**49. Keep a distance.** Choose a place to shoot from, flank.
- Proof: as `combat-attacks`
- 14 functions stand alone, such as `CombatBehaviorCrouch::Exit` 0x14118c350, `CombatPathingGoalPolicyFlankDistant::IsGoal` 0x141134590, `CombatPathingGoalPolicyFindAttackLocation::GetHeuristic` 0x1411081f0, `CombatPathingSearchPolicyFlank::GetNodeKey` 0x14111af30.
- Longest: `CombatPathingSearchPolicyFlank::GetNodeConnections` 4,586 bytes, `CombatBehaviorTreeRangedMovement::Initialize` 4,323 bytes, `CombatBehaviorMaintainOptimalRange::CreatePath` 3,611 bytes.
- Original files, with rows left: combat/CombatBehaviorFlankingMovement 49; combat/CombatBehaviorFindAttackLocation 37; combat/CombatBehaviorRangedMovement 28.

**50. Use cover, flee, avoid.** Go behind cover, look out, suppress, run from danger.
- Proof: as `combat-attacks`; chances to change cover are plain
- 11 functions stand alone, such as `CombatBehaviorContextCover::CalcChangeStanceChance` 0x1411bab60, `CombatBehaviorContextCover::CalcChangeCoverChance` 0x1411bb150, `CombatBehaviorContextCover::CheckShouldFail` 0x1411bbbc0.
- Longest: `CombatBehaviorMoveInCover::Initialize` 4,268 bytes, `CombatBehaviorTreeFlee::Initialize` 3,646 bytes, `CombatBehaviorTreeAvoidThreat::Initialize` 3,582 bytes.
- Original files, with rows left: combat/CombatBehaviorUseCover 92; combat/CombatBehaviorAvoidThreat 34; combat/CombatBehaviorFlee 33; combat/CombatBehaviorMovementRequest 28.

**51. Search and the whole tree.** Look for a lost target, take objects, go back, wait. Then the tables that put all trees together.
- Proof: as `combat-attacks`, then whole fights: D
- 30 functions stand alone, such as `CombatPathingGoalPolicyFindValidLocation::IsGoal` 0x14116ffb0, `CombatBehaviorCheckUnreachableTarget::Enter` 0x14116d8f0, `CombatBehaviorTreeReturnToCombatArea::Initialize` 0x1411803c0, `CombatPathingGoalPolicyInvestigateLocation::GetHeuristic` 0x1411afeb0, `CombatPathingGoalPolicySearch::GetHeuristic` 0x1411aff30.
- Longest: `CombatBehaviorTreeActionEquipmentSelector::Initialize` 7,508 bytes, `CombatBehaviorTreeSearch::Initialize` 5,179 bytes, `CombatBehaviorTreeMovement::Initialize` 4,347 bytes.
- Original files, with rows left: combat/CombatBehaviorMisc 68; combat/CombatBehaviorSearch 67; combat/CombatBehaviorAcquire 55; combat/CombatBehaviorActionTree 7; combat/CombatBehaviorMovementTree 6.

**52. Things that fly.** Life of a projectile: launch, move, hit, stick, and the list of all.
- Proof: C1: gravity, speed and distance for the owner's records. A whole flight without hits, step by step.
- 13 functions stand alone, such as `Projectile::Manager::ForceCleanup` 0x140fc9740, `Projectile::Manager::ContainsProjectile` 0x140fddd10, `Projectile::SetMovementDelta` 0x140fd5350, `Projectile::SetActorCause` 0x140fce8b0, `Projectile::GetGravity` 0x140fceec0.
- Longest: `Projectile::ProcessTargetPick` 3,395 bytes, `Projectile::ApplyDecals` 3,263 bytes, `Projectile::ProcessImpacts` 3,262 bytes.
- Original files, with rows left: combat/Projectile 194; parts of Actor 1.

**53. Kinds of projectiles.** Arrow, beam, cone, flame, grenade, missile, barrier, and the flash.
- Proof: C1 as above, for each kind
- 15 functions stand alone, such as `ScaleBeamUtil::UpdateBound` 0x140fa5c00, `BeamProjectile::InitializeImpl` 0x140fa4ef0, `ArrowProjectile::GetWeaponSpeedMult` 0x140fa2360, `ArrowProjectile::GetGravity` 0x140fa2300, `GrenadeProjectile::IsMine` 0x140fb9950.
- Longest: `MissileProjectile::UpdateImpl` 3,060 bytes, `MissileProjectile::ProcessStick` 2,502 bytes, `BeamProjectile::UpdateImpl` 2,499 bytes.
- Original files, with rows left: combat/BeamProjectile 31; combat/GrenadeProjectile 30; combat/MissileProjectile 27; combat/ConeProjectile 19; combat/BarrierProjectile 18; combat/ArrowProjectile 16; combat/FlameProjectile 16; combat/MuzzleFlash 9.

**54. Explosions, hazards, hits.** Who is hit and how hard, chains, clouds that stay, and the record of one hit.
- Proof: `f4_core::formulas::explosions` and `hits` exist. C1: fill `HitData` for made-up hits.
- 8 functions stand alone, such as `Explosion::UpdateAudioLifetime` 0x140fafc30, `Explosion::SetActorCause` 0x140fad140, `IExplosionFactory::UnregisterFactory` 0x140fa9d50, `IExplosionFactory::RegisterFactory` 0x140fa9d10, `HitData::SetAllDamageToZero` 0x140fbf360.
- Longest: `Explosion::ApplyImpactDecals` 4,273 bytes, `Explosion::Explosion` 3,322 bytes, `HitData::SetTargetedLimb` 2,314 bytes.
- Original files, with rows left: combat/Explosion 84; combat/Hazard 41; combat/HitData 35; combat/ChainExplosion 21.

### E. The player, and what needs everything

| # | Slice | Real | Left | KB | Files of ours | Needs first |
|---:|---|---:|---:|---:|---|---|
| 55 | **Controls** (`player-controls`) | 201 | 241 | 90 | `f4-gameplay: player/controls.rs`, `player/activate.rs` | brief 2-input, movement-control |
| 56 | **Camera** (`player-camera`) | 142 | 163 | 40 | `f4-gameplay: player/camera.rs` | player-controls |
| 57 | **Views** (`camera-states`) | 120 | 140 | 48 | `f4-gameplay: player/camera/` | player-camera |
| 58 | **Travel and rest** (`player-places`) | 81 | 117 | 35 | `f4-gameplay: player/travel.rs` | W1, levels |
| 59 | **Progress** (`player-story`) | 145 | 243 | 41 | `f4-gameplay: player/progress.rs` | values, M9 quests |
| 60 | **Power armor** (`power-armor`) | 118 | 154 | 47 | `f4-gameplay: power_armor.rs` | equipment, furniture |
| 61 | **V.A.T.S.** (`vats`) | 127 | 151 | 55 | `f4-gameplay: vats.rs`, `vats/` | combat-actor, projectiles, player-camera |
| 62 | **Save and load actors** (`saves`) | 58 | 65 | 73 | `save.rs in f4-ai and f4-gameplay` | all of the above, V1b |

**55. Controls.** Handlers of buttons and sticks, smoothing, what the player looks at and can activate, grab and throw, commands to companions, help with aiming.
- Proof: C1: curves of the sticks and smoothing are plain numbers.
- 44 functions stand alone, such as `PlayerControls::RegisterHandlers` 0x140f44cc0, `PlayerControls::InitLerpGraph` 0x140f44040, `PlayerControls::GetLerpGraphValue` 0x140f42cd0, `PlayerControls::RegisterHandler` 0x140f455e0, `PlayerControlsUtils::SnapToAxis` 0x140f45e90.
- Longest: `ViewCaster::UpdatePickRef` 6,750 bytes, `PlayerCharacter::UpdateAutoAimActor` 4,485 bytes, `PlayerCharacter::ApplyAutoAimActor` 4,139 bytes.
- Original files, with rows left: movement/PlayerControls 110; ViewCaster 34; ActivateChoiceListener 4; parts of PlayerCharacter 66, PlayerCharacter_Combat 26, Actor 1.

**56. Camera.** Which view, field of view, aim of the first person view, and staying out of walls.
- Proof: C1 for positions from a made-up state. Walls: rays (M6.3).
- 21 functions stand alone, such as `PlayerCamera::IsInFurnitureMode` 0x14124b0f0, `PlayerCamera::IsInVATSState` 0x140ee3cf0, `FirstPersonState::Revert` 0x1412443f0, `PlayerCharacter::SetBlendingOutFirstPersonRotationOffset` 0x140eba350, `PlayerCamera::CanActivateObjects` 0x14124d340.
- Longest: `FirstPersonState::Update` 2,204 bytes, `PlayerCharacter::TryDialogueCamera` 2,119 bytes, `PlayerCamera::SetCameraRoot` 1,959 bytes.
- Original files, with rows left: camera/PlayerCamera 100; camera/FirstPersonState 20; camera/WorldCameraMode 14; camera/PlayerCameraTransitionState 5; parts of PlayerCharacter 24.

**57. Views.** Third person, dialogue, free, furniture, mounted, bleeding out, idle. One enum.
- Proof: C1: angle and distance after each step of input
- 24 functions stand alone, such as `CalcCameraDistanceFromSearchHitPoint` 0x1412556a0, `TweenMenuCameraState::UpdateInterpolation` 0x141256120, `ThirdPersonState::HandleFreeRotationInput` 0x1412538e0, `FreeCameraState::Revert` 0x141245b30, `IronSightsState::GetTranslation` 0x1412486a0.
- Longest: `DialogueCameraState::Update` 4,541 bytes, `ThirdPersonState::Update` 3,223 bytes, `ThirdPersonState::HandleCameraCollision` 3,198 bytes.
- Original files, with rows left: camera/DialogueCameraState 40; camera/ThirdPersonState 34; camera/HorseCameraState 15; camera/FreeCameraState 14; camera/FurnitureCameraState 13; camera/TweenMenuCameraState 8; camera/AutoVanityState 6; camera/BleedoutCameraState 6; camera/IronSightsState 4.

**58. Travel and rest.** Fast travel, move to a cell, sleep and wait, last safe place, map markers, music of a region.
- Proof: C1 for hours and markers. Travel: D.
- 19 functions stand alone, such as `PlayerCharacter::RequestPositionPlayer` 0x140e9c100, `PlayerCharacter::ClearMapMarkerArray` 0x140eb7830, `PlayerRegionState::CurrentBorderRegionPointTest` 0x140f01c70, `PlayerCharacter::GetMapMarkerArray` 0x140eb78b0, `PlayerRegionState::GetRegionSoundsCopy` 0x140f01c20.
- Longest: `PlayerCharacter::HandlePositionPlayerRequest` 4,466 bytes, `PlayerCharacter::Update` 3,916 bytes, `PlayerCharacter::PositionPlayer` 2,680 bytes.
- Original files, with rows left: PlayerRegionState 11; BGSPlayerMusicChanger 6; parts of PlayerCharacter 100.

**59. Progress.** Experience and level, quest targets, holotapes, radio, lights, events for statistics, lines that were said.
- Proof: C1: experience and lists of lines. `f4_core::formulas::experience` exists.
- 27 functions stand alone, such as `PlayerCharacter::UpdateTopicInfoSayOnce` 0x140eb82a0, `PlayerCharacter::RemoveSayOnceTopicInfo` 0x140eb8090, `PlayerCharacter::AddSayOnceTopicInfo` 0x140eb7f80, `PlayerCharacter::RemoveQuestObjectives` 0x140ea4d70, `PlayerCharacter::RemoveQuestTargets` 0x140ea53f0.
- Longest: `PlayerCharacter::PlayerCharacter` 4,744 bytes, `PlayerCharacter::UpdateInstancedQuestObjective` 2,090 bytes, `PerkUtilities::CalculateGrenadeTrajectory` 1,897 bytes.
- Original files, with rows left: parts of PlayerCharacter 243.

**60. Power armor.** Enter, leave, pieces on the frame, fusion core, damage.
- Proof: C1: damage to a piece and use of the core; pieces for the owner's frames.
- 21 functions stand alone, such as `PowerArmor::GetItemRequiredToConstructMod` 0x1409d1460, `GetArmorDamageResistance` 0x1409d0500, `PowerArmor::GetInternalHeadCondition` 0x1409cb7a0, `GetModConstructedByObject` 0x1409d3390, `PowerArmor::GetFirstRequiredItem` 0x1409d1400.
- Longest: `PowerArmor::SwitchToPowerArmor` 3,814 bytes, `PowerArmor::EventHandler::ProcessEvent` 1,727 bytes, `PowerArmor::SwitchFromPowerArmorStart` 1,418 bytes.
- Original files, with rows left: PowerArmor 154.

**61. V.A.T.S..** Targets and parts, chance to hit, commands, playback, its cameras.
- Proof: C1: chance to hit and cost. Cameras: D.
- 14 functions stand alone, such as `VATS::SetMagicTimeSlowdown` 0x140fe39f0, `VATSCamera::Modifier::Call` 0x140840960, `VATS::RemoveLastCommand` 0x140fe3f00, `VATS::QueueAction` 0x140fe2070, `VATSCameraContext::GetNextCamera` 0x140fec340.
- Longest: `VATS::Update` 4,735 bytes, `VATS::SetProjectileLaunchData` 3,137 bytes, `VATSCameraContext::UpdateCamera` 2,476 bytes.
- Original files, with rows left: combat/VATS 112; camera/VATSCameraStates 21; camera/VATSCameraState 9; camera/VATSCamera 8; parts of ProcessLists 1.

**62. Save and load actors.** What of an actor, their levels, packages and fights is in a save.
- Proof: B: the owner's saves without an unread byte, and C1: the game's own writer for the same state. Each slice writes the part of its own types; this one puts them in order.
- Longest: `AIProcess::LoadGame` 10,434 bytes, `AIProcess::SaveGame` 9,951 bytes, `PlayerCharacter::LoadGame` 8,894 bytes.
- Original files, with rows left: aiprocesspriv 1; parts of Actor 16, PlayerCharacter 14, AIProcess_High 13, AIProcess_MiddleHigh 12, ProcessLists 7, AIProcess 2.

## 3. The state of an actor

In the original, an actor is one object of 1,168 bytes with pointers to others. `AIProcess` (232 bytes) is always there. `MiddleHighProcessData` (1,216) and `HighProcessData` (1,440) exist only while the actor is near enough, `MiddleLowProcessData` is a single number, and `CombatController` (400) is there during a fight. The player adds 2,400 bytes. Fields of one topic are spread over all of them: the package is in `AIProcess`, its run-once sibling in middle high, the timers for it in high.

**Proposal: cut by topic, not by level.** Each topic is a small type in a `SecondaryMap<ActorKey, _>` that belongs to the slice which changes it. Which entries exist says how near an actor is, so "no high data" needs no null pointers.

```rust
/// What the AI knows of all actors. Each map belongs to one module, which is the only one that changes it.
pub struct Actors {
    pub values: SecondaryMap<ActorKey, Values>,
    pub life: SecondaryMap<ActorKey, Life>,
    pub errands: SecondaryMap<ActorKey, Errand>,
    // one for each row of the table below
}
```

| Type of ours | Holds | Where it is in the original | For whom | Slice |
|---|---|---|---|---|
| `Values` | Base values, permanent, temporary and damage changes | `AVStorage`, and apart from it the changes of health, action points, stamina and rads in `Actor` | All | 2 |
| `CachedSizes` | Radius, width, length, eye level, speeds. Worked out again when asked for after a change | `CachedValues` | All, never saved | 2, 11 |
| `Life` | Life state, essential or protected, killer, time of death, bleeding out, essential down, deferred kill, commanding actor and commanded ones | `ActorState`, flags of `Actor`, `AIProcess`, middle high | All | 10 |
| `Closeness` | High, middle high, middle low or low, last time looked at, hours made up for | `AIProcess`: `ucProcessLevel`, `fHourLastProcessed`, `iDateLastProcessed` | All | 13 |
| `Posture` | Sneaking, running, stance, sitting or sleeping, flying state, knocked down, staggered, recoil | The two words of bits in `ActorState` | All | 10, 11 |
| `Errand` | Current package with its data, target, step and start time, place where it began, targets, objects to fetch | `CurrentPackage` and lists in `AIProcess`, editor location in `Actor` | All | 24 |
| `Interruption` | The package that runs once, and the one from a command | `RunOncePackage` in middle high, `pCommandPackage` in high | Near | 24 |
| `Motion` | Wanted speed and direction, last output, movement type, key of the character in physics | `spMovementController`, `pActorMover`, middle high, high | Near | 8, 9, 12 |
| `Seat` | Furniture that is used or reserved, marker, entry point, mount | Middle high: fields with `Furniture` and `Mount` | Near | 19 |
| `Graph` | Keys of the behavior graph and its parts, queued actions, cached variables, current idle, fading | Middle high and high | Near | 15, 16 |
| `Worn` | What is equipped in which slot, queue for it, weight, armor rating | `EquippedItems`, `pListItemstoEquipUnequip`, `spBiped` | All, models only near | 19 |
| `Drawn` | Weapon state, gun state, ammunition, sounds and fire position, casters and shouts | `ActorState`, `EquippedWeaponData`, `pMagicCastersA`, high | Near | 18, 21 |
| `Wounds` | Force of death, stagger, timers, last hit, limbs that are gone | Middle high and high | Near | 22 |
| `Knowledge` | For each other actor: reaction, level of detection, last places, listeners | `KnowledgeArray` in high, `ActorKnowledge`, `DetectionState` | High | 14 |
| `Gaze` | Six targets of the head with their rank, eyes, expression | `HeadTrackingTargets` in high, `pFaceAnimationData` | High | 7 |
| `Talk` | Greetings in a queue, whom one spoke to, sounds, timers, topic | About a quarter of high, `fVoiceTimer` in `Actor` | High | 30 |
| `Offenses` | Trespassing, bribed, intimidated, angry at the player, crime to react to, vendor faction | Flags and fields of `Actor`, high | All | 29 |
| `Fighter` | Group, state of the target, blackboard, weapons, threads of the tree, controllers for aim, look, area and target | `CombatController` and what it points to | In combat | 33 to 41 |

Not by `ActorKey`:

- **Fields of `Engine`, as there is one player:** controls, cameras, crime gold by faction, quest targets, lines that were said, experience, power armor, V.A.T.S. About 200 fields of `PlayerCharacter` go to slices 55 to 61.
- **`SlotMap<GroupKey, Group>`** for groups of fighters: members and targets belong to the group, and a fighter holds its key.
- **Lists of who is near** (`ProcessLists`) are `Vec<ActorKey>`, in an order that is kept: it decides who is updated first and who gets a random number first.

Rules for it:

1. **One slice writes a type, others read it.** What another slice wants changed is a method there, or a request. So the flags need no shared struct, and a stage can borrow several maps at once.
2. **Flags go to the type whose topic they are.** The original has 64 of them in two words of `Actor` and 87 `bool` in middle high and high. A flag that only says "this was asked for, do it next frame" becomes a request.
3. **Near only:** when somebody goes away, `levels` removes their entries from these maps, in one function that names all of them. That is what deleting `HighProcessData` does.
4. **Nodes and models are not in here.** The original keeps about 30 pointers into the scene (head, torso, weapon bone, one for each part of the body). `f4-scene` finds them by the actor's key.
5. **Times:** the original has plain numbers that count down, `AITimer` (a start and a target time) and `AITimeStamp` (one time). Keep which one it is until somebody has checked what each does while the game is paused or hours are skipped. The last two become small types in `f4-core` or `f4-world`. Several slices need them, so add them first.
6. **Saves:** the types above are not the order in a save. `AIProcess::SaveGame` alone has 9,951 bytes of code. Each slice writes its own fields, and slice 62 puts them in the order of the file.

The layout is from the program database. Which fields are saved, and which nobody reads, was not looked up field by field: each slice has to do that for its own.


## 4. Rules for the ledger

Every rule looks at the machine code, not at the decompiled text, together with the real name from the program database. A name alone never closes a row. Functions are compared across the executable: two have the same code if all instructions, registers, numbers and data are the same, and if what they call has the same code again, as deep as it goes.

| Rule | Status | Rows | Covers |
|---|---|---:|---|
| copy | `merged` | 7,111 | From the same line of the original source (or, without a line, the same member of the same template) as another open function, and the same code. Allowed to differ: tables of virtual functions, static data with the same name, and a call to the method with the same name of another class. That class's method keeps its own row |
| layout | `merged` | 2,587 | As above, but only for `CombatMathUtilities`, `CombatPathT` and `CombatNavmeshSearchT`. Places of fields and sizes for the allocator may differ too, as one of the types inside is larger |
| delete | `generated` | 3,495 | "Deleting destructors": call destructors and free memory, nothing else |
| destroy | `generated` | 231 | Destructors that only call others, free memory, count down references, and set zeros in the object itself |
| exit | `generated` | 1,079 | What is handed to `atexit`, with the same conditions. Globals may be written, as the program ends |
| start | `generated` | 389 | Start-up code that only makes an empty list, a lock or a name, or calls a class's registration, which keeps its row |
| create | `generated` | 477 | `BSTDerivedCreator::Create`: allocate, then call a constructor or write zeros |
| container | `generated` | 761 | Members of arrays, hash tables, arenas and smart pointers that add, remove, copy, grow or clear. Without functions given by the caller, without any number that is not zero, and calling nothing but the like |

A row that is `merged` names one that is still `todo`. Whoever ports that one ports all its copies. No copy names a row that is closed in another way.

**What stays `todo` although it looks the same:**

- Destructors that do something: those of paths call `CombatPath::Fail` (147 before copies were merged), others take controllers away, stop sounds, leave lists, or write into another object.
- Everything that stores or loads a number that is not zero: it may be a default that is written nowhere else.
- Functions that give or register the name of a class (see the beginning).
- Walks with a function of the caller (`ForEach`), 448 rows: the function is often inlined, and is the work.
- Start-up code of behavior trees and of keys of the blackboard: they name the tree or key.

### How the rules were checked

For each rule 50 random rows were drawn and read: all calls and every write to memory, and for copies each difference to the other function. Then the rule was repaired where needed, and another 50 were drawn from what the final rule covers. **In the final samples, all 400 rows were right.** What the earlier ones found:

| Rule | Found | Repaired by |
|---|---|---|
| destroy | 1 of 50: the destructor of `DialoguePackage` also takes the package out of two fields of the player | Zeros count only in the object itself, and data of the thread never. One more row of the sample, which was right, stays open by that |
| container | 1 of 50 in the second sample: adding a `BSPathingStart` also gives it the largest number as its cost | No number that is not zero. The third sample had none, but one row read a zero from static data, where other rows read the defaults of timers: these stay open too. Hence a fourth |
| start | None, but it left out start-up code that is in no table of the linker | Found by its place in the executable. Hence a third sample |
| copy | None. The other rules took rows from it after the second sample | A third sample from the final rows |

**Limits.** The check of "the same line" relies on the lines in the decompilation. `delete`, `destroy` and `create` say nothing about the constructors and destructors that they call: those have rows of their own. Names that `start` closes (`"blockStop"`, `"CombatShooting"`) are constants to write where they are used, as for earlier rules about headers.


### Samples

Addresses without the leading `0x`. For each rule the first sample, and the one drawn after the rule was final.

**copy**, 7,111 rows

- first: 1408df8a0 1408e7750 140918b50 140964420 14097f6b0 140987140 140990310 14099d490 1409b15f0 1409b2120 1409e4ab0 140dcde80 140de01e0 140e1de10 140e8af70 140ed2fe0 140eeaff0 140ef1b60 140ef4df0 140f3a150 140f3b9c0 140f751a0 140f8b130 140f8c5f0 140fdaca0 140ffe780 141007660 14101e780 141053730 1410687f0 14107e7b0 14107f130 14107f880 1410832c0 14109fe30 1410a2540 141113970 141134440 141134fa0 14115b600 141180a00 1411a0130 1411b9b00 1411d0870 141202690 141219060 14121c830 14122b7a0 141239550 142a57350
- final: 14086b970 1408821a0 14088c6a0 1408bf620 1408e6b60 14091d0e0 140973fc0 14099aad0 14099d7d0 1409a2ca0 1409a3430 1409b3de0 1409d6250 140d213a0 140ecf980 140f72e00 140f8b210 140f8b370 140fb1280 140ff62c0 14105dad0 14105e510 1410665f0 141066bf0 141077c50 14107eb50 14107f280 14107f740 141083130 14108adf0 14109fbe0 141100f80 141128ef0 14112e150 14112e6f0 14112fa30 14114b530 14116c670 141174570 14117ed50 1411951a0 1411aa7d0 1411ae4c0 1411d6fb0 1411d8cf0 141202510 141221480 14122c080 142a70fc0 142a723a0

**layout**, 2,587 rows

- first: 14086e6b0 1408756f0 1408b9630 1408bee50 14091fc00 140930670 1409319e0 140938ac0 14093a030 14093b5f0 1409928f0 140992b90 1409952f0 14099bd70 1409aae50 141019540 141021e50 141022090 14109e310 141105bb0 141111ce0 1411150b0 141133dc0 141139870 14117a250 14117f5d0 141182990 1411ab740 1411ad970 1411b2f10 1411b5020 1411d30b0 141211730 141219500 14121a140 14121d060 14121d100 14121d7b0 141220990 141227fc0 141229860 14122ae40 14122d360 14122e790 141237090 141239090 141239230 141239fe0 14123a0e0 14123b0e0
- final: 140878450 1408bf020 140932df0 14093b770 140987d40 140988630 14099a250 1409ab800 1409ac0b0 1409ad1f0 1409ae4e0 1409afc00 14101f8e0 14109c980 1410a0830 1410efbe0 141103bc0 14110fa50 141113a10 141113d80 141116de0 141139e80 1411472e0 141148cb0 141181190 141181620 1411ab690 1411b27d0 1411b3230 1411b9430 1411b9450 14120a690 14120ab80 14120afb0 141211420 14121cf40 14121d840 141220990 141226dd0 141227230 141228e40 1412290b0 141229350 14122e8f0 1412309e0 141233ca0 141238f80 1412391a0 141239610 14123a240

**delete**, 3,495 rows

- first: 1406abe20 1406b9fa0 1406ba630 1406bc4f0 1406c79d0 1406e0680 140701930 1408673e0 14088be20 1408b4770 1409bd960 140ede7c0 140f2e1f0 140f7e7b0 140f7f7a0 140f826d0 140f83080 140f84ac0 140f86780 140f86dc0 140fa2c78 14106ed50 14106f570 14106f750 1410712d0 1410742f0 141075070 141075370 141075e20 14109bb30 14109bcb0 1410e9a00 1410f5c40 1410ffee0 141126350 141126730 141177000 141177e40 141177f40 1411a6540 1411cc270 1411cc860 1411cc900 1411cd6c0 141212750 1412136a0 141215850 141216e80 141217150 1412171a0
- final: 140011300 140011450 1406ba6d0 140701bd0 140708cc0 140865390 140868550 140896a40 140de75f0 140e91bb0 140f3eb60 140f7caf0 140f7d5e0 140f7e120 140f7e210 140f825e0 140f83350 140f83b70 140f843e0 140f85740 140f85790 140f85ec0 140f87040 141019d10 14101ad50 14101b1e0 1410526c0 14106e9e0 14106ef30 14106f8e0 1410714b0 1410716e0 141071cd0 141071f00 141076100 1410ac820 1410c9d60 1410e9420 141126dc0 14116b090 1411a55d4 1411a55ec 1411a5604 1411a62c0 1411a6f30 1411a70b0 1411a7530 1411ccee0 1411cd940 141216660

**destroy**, 231 rows

- first: 140002cb0 14001fcf0 1406a8770 1406b05b0 1406fc410 140705ef0 140714250 1407293e0 140836580 14088b390 140de33c0 140de4580 140e69ca0 140e8bad0 140e8bb40 140e952d0 140e95360 140ed9b60 140eda3a0 140eda620 140edbac0 140f2d160 140f36c30 140f36cb0 140f36d30 140f52aa0 140f53e90 140f56950 140f61200 140f638f0 140f63de0 140f63ee0 140fa9cb0 141001390 14100ac40 141018fc0 141019720 14104a5c0 14104a6b0 14106ba70 14106bf20 14110e9e0 141125750 141145270 14116e6e0 1411a51a0 1411eab30 1411f2810 1411f28e0 141211b30
- final: 14000d540 1400202d0 1406b05b0 1406c8460 1406f1830 140720130 1407223b0 140728ef0 140836580 14083ef00 14083f2f0 14083f8b0 1408613a0 1408638f0 140863bd0 1408b3940 140de3510 140de3840 140de3de0 140e69d80 140e952d0 140e95360 140ed9550 140ed9b60 140f1c6c0 140f2d160 140f2d1c0 140f63730 140f8fc90 140fdd2b0 141001390 1410192b0 141019720 14104a060 14104a5c0 14106bf20 1410886f0 1410c9550 1410d5ea0 141124ef0 1411257f0 141125a90 141157a10 14116a8c0 14116e6e0 1411a46e0 1411e1190 1411ea9f0 1411eabd0 1412460b0

**exit**, 1,079 rows

- first: 142b515d0 142b51920 142b52350 142bb8510 142bb8920 142bb8aa0 142bb8ac0 142bb8ba0 142bb8e30 142bb8ee0 142bb8f00 142bb8f90 142bb8fa0 142bb9300 142bb9880 142bb9cd0 142bbaca0 142bbc060 142bbc610 142bc3ad0 142bc4e30 142bc4fb0 142bc5200 142bc5a70 142bdd7b0 142bddda0 142bdfb80 142be2290 142be2830 142be7530 142be76f0 142be7710 142be7770 142be7800 142be7ae0 142be7c60 142be7d00 142be8890 142bea690 142bea7b0 142beb020 142bebc60 142bebf00 142bec360 142bec600 142becb60 142becc70 142becdf0 142bed590 142bedb30
- final: 142b51960 142b519d0 142b51a10 142b51cc0 142b52420 142bb8530 142bb85b0 142bb8780 142bb87a0 142bb8900 142bb89d0 142bb8b20 142bb9060 142bbc1f0 142bc3ae0 142bc4e30 142bc5060 142bc5180 142bc5200 142bdd7b0 142bdd7d0 142be0c10 142be5180 142be54d0 142be58b0 142be59c0 142be7440 142be74f0 142be7910 142be7a80 142be7b00 142be7cf0 142be81f0 142be8bb0 142be9e80 142bea7b0 142beaac0 142beb6c0 142bebd80 142bebe20 142bec300 142bec5d0 142bec840 142bec8f0 142bed030 142bed1e0 142beda50 142beda80 142beda90 142bedda0

**start**, 389 rows

- first: 1429a0230 1429a02f0 1429a0370 142a56f30 142a56f50 142a570b0 142a57470 142a574b0 142a574d0 142a57530 142a575d0 142a57830 142a712e0 142a725b0 142a73730 142a739e0 142a74380 142a74a20 142aa4fa0 142aa6dc0 142aa9190 142aa9470 142aad370 142aad3b0 142aad410 142aaf8f0 142aafe60 142ab0270 142ab5e20 142ab7510 142ab7530 142ab7550 142ab7ab0 142ab7ad0 142ab80a0 142ab80c0 142ab8120 142ab9260 142ab93c0 142ab9400 142aba230 142aba2f0 142abaf80 142abb1c0 142abb1e0 142abeb40 142abfd60 142ac0a90 142ac1240 142ac1440
- final: 14299ffe0 1429a0290 1429a0b40 142a55560 142a56830 142a56ed0 142a56f30 142a56f50 142a57270 142a575d0 142a57790 142a57870 142a59ff0 142a5a010 142a61460 142a63120 142a6e530 142a734b0 142a73a50 142a73b70 142a74a20 142aa6aa0 142aa7560 142aa76b0 142aa7ba0 142aa7c00 142aa7cd0 142aa80c0 142aa9e10 142aad280 142aad2a0 142aad410 142aae800 142ab0390 142ab4c80 142ab5380 142ab7ad0 142ab8080 142ab9210 142ab9360 142ab9520 142aba290 142abbcf0 142abeb40 142abf060 142ac02e0 142ac1140 142ac14c0 142ac1540 142ac3850

**create**, 477 rows

- first: 1406b0b90 1406bd750 1406bdbb0 1406be0b0 1406be260 1406c9250 1406cd170 1406e3aa0 1406e9de0 140f876d0 140f88210 140f886f0 140f88e10 140f88ff0 140f89b30 140f89fb0 140f8a2b0 140f8a310 140f8a370 140f8a3d0 140f8aaf0 14101d270 14107a420 14107ae70 14107b0a0 14107b500 14107b550 14107bb50 1410a5d60 14112c1a0 1411481c0 141148350 1411abb90 14121db20 14121db70 14121dcb0 14121dd20 14121dd90 14121de70 14121e0f0 14121e880 14121ea10 14121eab0 14121ebe0 14121ed00 14121ee90 14121eee0 14121f190 14121f280 14121f750
- final: 140022920 1406ad730 1406bd690 1406bda60 1406bdca0 1406bdda0 1406e3b40 14070eae0 14086d080 14086d300 140f39460 140f87bb0 140f87d30 140f882d0 140f88330 140f88690 140f88db0 140f88e70 140f895f0 140f89950 140f89ad0 140f89b30 140f89cb0 140f8a190 140f8a550 140f8a910 140ff8db0 14101d080 14107a2e0 14107a830 14107a880 14107a920 14107abf0 14107ac90 14107ad80 14107ae20 14107af10 14107b870 14109d6d0 141111250 1411112a0 14112c330 14117a790 14117a920 1411ab910 1411f4980 14121de70 14121e000 14121e700 14121eab0

**container**, 761 rows

- first: 140029990 14002a840 1406b0c10 14086c590 1408a4200 1409d7500 140df2080 140df21a0 140e0e420 140e26ee0 140e6bb10 140e6c020 140e6c4b0 140e6da70 140e8e3e0 140e8e6e0 140e94f40 140ec9d40 140ee13f0 140ee24a0 140ee24e0 140ee2580 140ef2070 140ef3430 140ef3df0 140ef51b0 140f1a6f0 140f25e30 140f2e8a0 140f2ee50 140f5e550 140f98630 140f9fa40 140fdedb0 141003280 141003760 14103aeb0 14103b590 14103b5e0 14104b6a0 14108ac60 1410911c0 141098380 1410c2f30 141159830 14116b8b0 1411e1980 1411e1f30 1411e8ea0 1411fd7c0
- final: 14000a3b0 140026280 14069ac60 1406a8e10 1406d13a0 140713a60 140836dd0 14085cb40 14086c640 140889560 14088cde0 1408a9010 1408b6fa0 1409dcab0 140dfbea0 140e0e3c0 140e340b0 140e34290 140e6c020 140e8d210 140e8e530 140ee2440 140ee2450 140ee2510 140ee25b0 140ef3310 140ef3490 140ef3850 140f1a600 140f1be20 140f41210 140f48c70 140f5f140 140f8f6a0 140f8f720 140fed470 140fed570 1410079c0 141033830 141033a00 141034510 14103ad60 14104ae60 14104b6f0 14104cd60 1410891b0 141089ef0 1410c2e20 1411e2340 1411e82f0

### For `DECISIONS.md`

> **Bulk rules for the AI (16,130 rows).** Instances of one template from the same source line are `merged` if their machine code is the same, apart from tables of virtual functions, static data and methods of the type that they are made for. Destructors that only free memory, start-up code that only makes empty things, factories and plain members of containers are `generated`. All of it was found in the machine code, with the names from the program database, and not by name alone.

They should fit other folders as well: the same code would close many rows in `bspathfinding`, `shared-tesforms` and `game-interface`. That was not tried.

## Records

- **Marked** with `cargo xtask mark -`, from a list with 937 lines: one line `generated` with 6,432 addresses, and `merged <address> <copies>...` for 936 functions. The ledger has the result, row by row.
- **Rows for `CHANGES.md`**: none, as nothing was ported.
- **Files used**: `exe pdb`. The tools `refs.py`, `funcs.json` and `pdbtype.py` of the private repository, and LLVM's `llvm-pdbutil` and `llvm-undname` for real names.

## Not tested, and open

- No function of the executable was called. Which functions stand alone follows from their code.
- The numbers "real" and "left" follow from rules, not from reading. About 1,000 rows were read for the 20 samples, and few others.
- Calls through tables of virtual functions are missing from "calls" and "is called by". Behaviors, procedures and packages are mostly called that way.
- The sizes of slices are estimates. Nobody has finished one of this kind yet, so start with 1 and 2 and correct the others by what these took.

Questions for whoever plans:

1. **Which older package types can still run?** `AIProcess::UpdateHigh` calls 39 of them. If the game never makes a package of a type and no plugin can have one, its functions could be `dropped`. That needs every place that creates a package (`PutCreatedPackage` and the `Initiate…Package` functions of `Actor`).
   It could save much of slice 32, whose functions are the longest here.
2. **Where do equipment and crime belong?** This map puts them into `f4-gameplay`, but fighters and packages read both. If that makes too many requests, their types can move down into `f4-ai`, and only the actions stay above.
3. **Do other tasks need these rows?** `2-path-builder` and N1a own `bspathfinding`, which slices 8, 9, 12 and 41 call most.

## Slices that should follow

First an empty `f4-ai` with its modules and the two types for time. Then slices 1 to 7, which need nothing from others: **1 (shapes)**, **2 (values)** and **4 (rules of packages)** are the best ones to begin with, as the first has the strongest proof and the others are what most slices wait for.


## Appendix: rows of the large classes

`Actor`, `AIProcess`, `AIProcess_High`, `AIProcess_MiddleHigh`, `PlayerCharacter`, `PlayerCharacter_Combat` and `ProcessLists` belong to several slices, sorted by what a function is about. Each row left open, without the leading `0x140`:

- **1 combat-shapes** (1): eedb50
- **2 values** (67): d6fef0 d74610 d74630 d746a0 d79e90 d7a100 d7a1c0 d7a290 d7a310 d7a520 d7a580 d7a670 d888a0 d89690 d9ee50 da37c0 da37f0 da3820 da6180 da6200 da6310 da6400 da6510 da6600 da6640 da6660 da6680 da66b0 da66d0 da67e0 da6850 db6120 db6d20 db9040 db90f0 dba8b0 dba950 dcd0d0 dd2100 de9220 dea8f0 deb820 dec030 e2bf50 e47ba0 e47bc0 e73950 e79760 e797c0 e79900 e799b0 e799f0 e79a30 e79a80 e85250 e8b710 eb02c0 eb7ce0 eb7ec0 ec0ac0 ec0ba0 ec0c00 ec57e0 ec71a0 f0dc80 70eba0; whole addresses: 14105cdd0
- **7 faces** (114): d97fe0 d9c3f0 da21d0 da2270 da2320 da7660 dadf50 dae080 dafad0 dafb20 dafb70 dafbc0 dafbe0 dafc50 dafcc0 dafdc0 dafed0 db05a0 db62f0 db88e0 db8900 db9360 db93b0 db94f0 dc2180 dc2420 dc3a30 dc3af0 dc49c0 dc81e0 e35eb0 e35ef0 e3a420 e3a450 e3c550 e3c5b0 e3c5d0 e3c5f0 e3c660 e3c6b0 e3c710 e43eb0 e43ed0 e451f0 e45250 e452b0 e453e0 e45440 e454a0 e45500 e45570 e45650 e456f0 e45750 e457c0 e45b70 e45cc0 e45d00 e45d60 e45db0 e45df0 e45ee0 e461d0 e461f0 e46270 e462f0 e46320 e46340 e47bf0 e494a0 e49510 e613c0 e613f0 e61420 e615a0 e61600 e61740 e627d0 e62880 e62960 e62b60 e62e30 e62ec0 e62f90 e63060 e631c0 e641b0 e660b0 e69a70 e6aaf0 e6c590 e6ce20 e6d030 e6fb60 e703c0 e78520 e78540 e78560 e785d0 e785f0 e78a10 e78a30 e78bf0 e78c30 e78c70 e78cc0 e78d60 e78da0 eb5c30 eb8a80 eb8aa0 eb8ac0 f11ff0; whole addresses: 142aa8210
- **9 movement-control** (1): df1c90
- **10 life** (174): d6da30 d6da60 d703b0 d70af0 d71850 d71890 d718d0 d719a0 d719e0 d71ad0 d71d40 d71d80 d71e60 d71fa0 d71fd0 d72600 d72700 d73f50 d74000 d74d60 d74ed0 d75180 d75280 d78330 d78420 d78770 d787a0 d78d50 d79120 d79250 d79eb0 d7a370 d7b020 d80290 d81ce0 d86f30 d878e0 d87950 d87a00 d87ca0 d89d40 d89f50 d8a0d0 d8a130 d8cd20 d94090 d98580 d989c0 d98c60 d9c410 da2610 da4320 da4330 da76c0 da8700 da8870 db0f70 db27b0 db6020 db6060 db60a0 db80d0 dc6010 dc7850 dc7950 dc79c0 dc7b80 dc7e70 dcd490 dd2510 dd8ee0 ddb910 de4240 de44f0 de5e60 deae00 deb8a0 df3170 df3f60 e2a1b0 e2a1d0 e2a1e0 e2a330 e2a340 e2a350 e2a360 e2bac0 e2bad0 e2bae0 e36910 e374c0 e37560 e3b2b0 e3b2d0 e3c000 e3cf90 e47c70 e47ca0 e47d10 e47d30 e60280 e76820 e76840 e77ba0 e77d60 e77d90 e78140 e78160 e78180 e78890 e788b0 e78970 e78b00 e78dd0 e78e40 e79360 e79380 e793a0 e793c0 e793e0 e79400 e79440 e79460 e79480 e794a0 e794c0 e79520 e79550 e79570 e79590 e795b0 e79610 e79630 e79650 e79680 e79b20 e79b40 e79b90 e79ca0 e79d00 e79d20 e7bea0 e7c040 e7cf10 e85350 e89d40 e8b800 e99d10 e99d50 e99ed0 e9a180 e9a370 e9c0c0 ea1ed0 ea2000 ea3c50 ea6b70 ea6b90 eb7de0 ebaee0 ebd5d0 ed34e0 ed38a0 ed39b0 ee3e20 ef4320 ef5480 ef5c50 f058c0 f06200 f06210 f06310 f06330 f0dfa0
- **11 movement-actor** (302): d6e9a0 d6ed80 d702a0 d704e0 d70540 d705e0 d70650 d707c0 d70800 d71530 d71940 d71a00 d71a20 d71a60 d71b00 d71b30 d71c30 d72050 d720c0 d72190 d72200 d72290 d72380 d72510 d72540 d72930 d729f0 d73770 d73a00 d73a20 d73ab0 d73d80 d746c0 d74cb0 d759b0 d759f0 d75da0 d76000 d76e30 d77690 d77810 d78200 d7a5d0 d7c740 d7c920 d7cc70 d7ceb0 d7d550 d7d980 d864d0 d86590 d865d0 d86610 d86620 d86660 d866a0 d86820 d86930 d86a10 d86b20 d86c30 d86c70 d86da0 d86e40 d86eb0 d86f00 d86fd0 d87060 d872f0 d87570 d875a0 d875d0 d896e0 d89730 d898a0 d89a70 d89ba0 d89c60 d89cd0 d8cd80 d94650 d961b0 d96270 d96340 d97ad0 d97b30 d98230 d98240 d982c0 d984a0 d984c0 d98520 d98de0 d9a170 d9a9f0 d9b2c0 d9b9b0 d9c1c0 da2650 da75a0 da75d0 da7720 da8ad0 da8ba0 dae940 daea10 daf470 daf5f0 db01c0 db0240 db02a0 db0a90 db0b80 db0c40 db0d00 db0da0 db7d90 db7dd0 db7eb0 db8000 db8440 db8460 db84a0 db85b0 db86a0 db8730 db8820 db8860 db8880 db88a0 db88c0 db8e20 db8e40 db9270 db9840 db9930 dba280 dbcb30 dbcfc0 dbd1f0 dbd260 dbd2f0 dc2bc0 dc2c40 dc3060 dc30c0 dc30e0 dc3110 dc3160 dc31d0 dc32c0 dc33b0 dc33d0 dc3410 dc3450 dc3590 dc36a0 dc36b0 dc36f0 dc3730 dc3850 dc3890 dc38c0 dc3910 dc3b10 dc3cd0 dc3ef0 dc5780 dc5e80 dc6a50 dc6c20 dc8150 dc82d0 dc8410 dc94a0 dc95b0 dca9d0 dcac70 dcae40 dcaea0 dcaff0 dcb0a0 dcb110 dcb190 dcb200 dcb530 dcb5f0 dcb690 dcb760 dcb850 dccf70 dcd370 dceff0 dd4b90 dd4c70 dd4d70 dd8c50 dd8fb0 de1b00 de4df0 de4e40 deb7b0 dec080 dec130 dec1b0 df04e0 df36e0 e34d00 e34e60 e34fd0 e35130 e3a470 e3a490 e3bae0 e3c500 e3cc50 e3cc70 e44af0 e45ec0 e47550 e47570 e47960 e47980 e479e0 e48350 e48380 e485a0 e49310 e49390 e6a160 e6a930 e72980 e729b0 e72d50 e72d70 e73400 e73970 e73990 e739f0 e73a10 e73a30 e73a50 e73a70 e73a90 e73ab0 e73ad0 e73af0 e73b10 e73b30 e73b50 e73b70 e73b90 e73bb0 e73bf0 e8da20 e9c0b0 e9e910 e9f440 ea2320 ea2340 ea3cd0 ea3d10 ea3d90 ea6af0 eb3220 eb3240 eb32b0 eb32c0 ebb820 ebc6a0 ebe600 ec0a90 ec4d50 ec5230 ec5440 ec5710 ec5d30 ece3f0 ef9f00 efc210 f05030 f06090 f07110 f09430 f09e60 f0d000 f0f5b0 f10af0 f13c40 f13c80 f14d50 f199f0 f19b30 f1ac90 f1aed0 0243e0; whole addresses: 142aa4ec0 142aa5010 142aa5a70 142aa8250 142aadb20 142bdf8b0
- **12 pathing-actor** (130): d71a40 d71b50 d71c70 d71d10 d72760 d73430 d73bf0 d77bb0 d77c50 d77fd0 d7f140 d7f1f0 d86500 d86550 d895e0 d99110 dac560 dac6c0 dac770 dac8e0 dacb70 dacd80 dacfa0 dad120 dad130 dad140 dad2a0 dad340 dad3c0 dadbf0 dadc00 dadd30 dadd70 dadd80 dadfb0 dae240 dae310 dae3f0 dae490 dae5e0 dae680 dae740 dae8e0 dae910 daeda0 daeec0 daef10 daef70 daf050 daf160 daf290 daf390 daf770 daf7a0 daf7c0 daf7e0 daf800 daf820 daf840 daf860 daf880 daf8c0 daf9c0 db02b0 db03e0 db0410 db0490 db0f40 db0fc0 db1240 db14b0 db1730 db1a00 db1d90 db1db0 db1f10 db1f70 db2280 db22b0 db22d0 db2370 db2460 db2480 db8230 db8790 db92f0 dc24e0 dc2570 dc3070 dc3530 dc3770 dc3990 dc3cb0 dc49b0 dc5130 dc5320 dc5620 dc84f0 dc85a0 dccb90 dccc50 dcce40 de1700 de1f80 def220 e2d190 e48660 e48940 e48a50 e48c30 e48d90 e48dd0 e48df0 e48e10 e48e90 e48eb0 e49230 e492d0 e492f0 ebb7a0 ec1e70 f04810 f04900 f09ad0 f0d120 f10b50 f18090 f193e0 f1abe0; whole addresses: 142aad360
- **13 levels** (186): d6f440 d73c00 d73d30 d73dd0 d740d0 d74700 d74840 d75b80 d7a6c0 d7c730 d7ca90 d7cb40 d7dac0 d88870 d8c020 d8c470 d8c710 d96440 d964b0 d9c290 da21b0 dadae0 db67f0 db8920 dc6740 dc6ff0 dd9750 dda160 dda3f0 dea8d0 deb6b0 e0c680 e28120 e28240 e290b0 e29120 e291d0 e29200 e29210 e29220 e2cd40 e2d800 e2e200 e32260 e326e0 e32760 e32970 e32a90 e332f0 e34b00 e4bab0 e4ddd0 e605f0 e65b20 e65c40 e65d80 e67240 e672e0 e6c320 e6e3d0 e6e400 e77520 e7a670 e7d130 e7dbd0 e87890 e88da0 e88f10 e89580 e89940 e89df0 e8b320 ea0240 ebd2f0 ecdaa0 eeda20 f02dd0 f02e70 f03160 f03790 f03850 f03950 f03a20 f03c70 f041e0 f04650 f049a0 f04a80 f04af0 f04b50 f04dc0 f05220 f05520 f06120 f069f0 f07000 f070d0 f070f0 f07150 f07230 f08030 f08160 f08750 f093c0 f093d0 f097d0 f09940 f0bd00 f0c0d0 f0c260 f0c4b0 f0c580 f0d920 f0d940 f0d960 f0db00 f0db90 f0dd80 f0de40 f0df50 f0e060 f0e180 f0e380 f0e5d0 f0eb90 f0ec80 f0edf0 f0f4c0 f0f740 f0fc20 f0fdb0 f107f0 f108a0 f10960 f10a20 f10a50 f10c20 f11100 f11390 f114a0 f11650 f118b0 f12080 f123b0 f12530 f12550 f12ee0 f13180 f135f0 f147e0 f148f0 f14a00 f14be0 f15030 f155f0 f158e0 f16020 f161a0 f16230 f162c0 f16360 f16450 f16820 f16910 f16e30 f17050 f172f0 f175b0 f178e0 f18400 f19130 f195d0 f196a0 f197e0 f1a880 f1abb0 f1b0e0 f1b160 f1bed0 f51a80 fbcf20; whole addresses: 141156890 142aad120 142aad1f0 142bdfa00 142be44c0
- **14 detection** (85): d74d70 d966c0 d98f10 da7490 da87d0 daa2c0 daa2e0 daa310 daa340 daa3a0 daa460 daa4c0 daa520 daa580 daa6b0 daa730 daa8d0 daaa10 daaad0 daab90 daabe0 dab110 dab180 dab330 dab4a0 dab4d0 dab560 dab700 dab730 dab8b0 dab9c0 dab9f0 dabac0 dabb50 dac090 dac2e0 db4e50 dba000 dcb920 dcc830 de2200 e35ff0 e36080 e360b0 e378d0 e378f0 e37ea0 e37ec0 e38000 e38070 e3ce00 e3ce50 e3d0e0 e3d120 e45770 e457a0 e460c0 e460e0 e46370 e46390 e465d0 e46930 e46a30 e4ba40 e4ba60 e61e40 e64270 e64e70 e65060 e66180 e67b40 e6c510 e6c520 e6c530 e76a60 e76f00 e87020 ea54f0 ea55b0 ea7490 eb2ea0 eb3110 eba5f0 f0efd0 f0f190
- **15 animation-channels** (4): e71d60 e890a0 e891c0 e89470
- **16 actor-graph** (380): d6e290 d6e4c0 d6e580 d6e610 d6e6a0 d6e720 d6f1c0 d6f7c0 d6fa70 d6fd00 d6fd40 d70870 d71b70 d71da0 d74990 d74b70 d74e00 d7d780 d7d7d0 d7d8a0 d7d940 d7dba0 d7dd80 d7ddf0 d7dfe0 d7e820 d7e890 d7f2e0 d7f520 d87ef0 d87fe0 d89e60 d89f00 d8a1f0 d8d9b0 d8e220 d8e250 d8e270 d911d0 d93bf0 d96070 d96fc0 d96ff0 d9c5e0 d9c8e0 d9d0d0 da2170 da2190 da6df0 daff70 db14e0 db2770 db4840 db6b50 db6ba0 db79c0 db79f0 db7a10 db7b70 db86e0 db87e0 db8da0 db8de0 db8ed0 db91f0 dbb280 dbb400 dbb4e0 dbb570 dbb910 dbb9d0 dbc770 dbc790 dbc900 dbc990 dbc9a0 dbd110 dbd290 dbd490 dbd4a0 dbd6c0 dbd6f0 dbd700 dbd750 dbe170 dbe530 dbe7b0 dc31b0 dc3bf0 dc4080 dc40a0 dc4200 dc4210 dc4220 dc4280 dc42e0 dc4340 dc43a0 dc4400 dc4460 dc44b0 dc44d0 dc44f0 dc4520 dc47e0 dc47f0 dc4870 dc48b0 dc4940 dc4f30 dcd720 dce550 dcea50 dd0640 dd0810 dd11f0 dd1830 dd19e0 dd1bb0 dd21e0 dd2280 dd2680 dd2890 dd2f50 dd2fe0 dd3030 dd3630 dd3960 dd3c80 dd3e00 dd3ea0 dd4290 dd4380 dd4a20 dd4e60 dd5cc0 dd6500 dd6690 dd6be0 dd7ce0 dd8b30 dd8d90 dd8e40 dd8f50 dd9ee0 ddaaa0 ddab00 ddb3a0 ddb480 dddb00 dddbd0 dddca0 dddd70 ddde30 dddf00 dddfc0 dde0a0 dde180 dde260 dde340 dde420 dde4f0 dde5d0 dde6a0 dde780 ddfbd0 de0040 de2540 de4000 de6a20 de6b70 de9690 de9f40 dea090 dea580 deecf0 deed30 deed80 deefb0 def0a0 def140 df2960 df2980 df29f0 df2a20 df5d00 e28d10 e2a390 e352d0 e35510 e358c0 e35d50 e35d80 e35da0 e35dd0 e37930 e38100 e38270 e384c0 e386a0 e38b20 e38ba0 e38ca0 e38cf0 e39300 e39320 e39350 e39370 e3b380 e3b3c0 e3bc40 e3c480 e3c4a0 e3c9c0 e3cb10 e3cb40 e3cb60 e44ad0 e44b20 e44b80 e44bf0 e44c50 e44cd0 e450f0 e45120 e45170 e451b0 e451d0 e46030 e46050 e474d0 e47530 e47ab0 e47ad0 e47af0 e47b10 e47b30 e47b70 e48310 e48330 e483a0 e483f0 e48450 e48490 e484d0 e484f0 e48510 e486e0 e488b0 e488d0 e48e50 e4a000 e60860 e636c0 e63780 e63820 e63990 e63a00 e63ba0 e63c00 e63d10 e66010 e67880 e679c0 e681e0 e68470 e68820 e6e190 e70fe0 e71040 e710a0 e71130 e71390 e71490 e71580 e71700 e717f0 e71820 e71920 e71aa0 e71c50 e71fe0 e724a0 e729d0 e729f0 e739b0 e739d0 e74920 e74940 e74960 e74980 e749a0 e76980 e76a20 e77f20 e77f60 e77f80 e77fa0 e77fd0 e77ff0 e78010 e78030 e78100 e78120 e783c0 e78580 e78eb0 e78f50 e78fb0 e79180 e79ed0 e7b970 e7c9a0 e839e0 e83fb0 e84f30 e86160 e861d0 e87450 e87a90 e88790 e8ad50 e8b0b0 e8b180 e8b240 e9f5b0 e9fe90 e9fed0 e9ff10 e9ff30 ea0650 ea0cc0 ea5ab0 ea5cc0 ea61b0 ea65a0 ea6650 ebb890 ebc080 ebc130 ebc170 ebc3f0 ebc550 ebc580 ebc5d0 ebf760 ebf810 ebfe70 ebffa0 ec0030 ec01a0 ec02e0 ec0380 ec04f0 ec0500 ec0530 ec0590 ec06d0 ecec50 ed4fc0 ed5070 ed5140 ed5240 ef9f30 f03ba0 f03c50 f05460 f06020 f07130 f0cc10 f0d1d0 f10ef0 f11090 f12c20 f12f70 f13b80 f15210 f17960 f19450; whole addresses: 142bdfe50
- **17 animation-events** (3): ddd7f0 dea210 df5bf0
- **18 weapon-in-hand** (204): 8435c0 843920 d6dc70 d6ddb0 d6df70 d6e0c0 d6e160 d6e1a0 d6e250 d741e0 d74260 d744b0 d778b0 d779b0 d7ec20 d8ea40 d8ea70 d8eb40 db47e0 db4ea0 db5f60 db5fd0 dbb0d0 dbe9a0 dc3010 dc6520 dc8ed0 dce0e0 dce250 dce660 dce7e0 dcee40 dcf4a0 dd3100 dd47f0 dd4880 dd4b60 dd6c90 dd6d70 dd6e50 dd6f10 dd7000 dd7100 dd7280 dd7450 dd7530 dd7620 dd7710 dd7880 dd7a10 dd7b00 dd7c00 dd7d30 dd7e20 dd7fb0 dd8200 dd82f0 dd97d0 e094c0 e09800 e0a970 e0b430 e0b880 e0ba90 e187c0 e1fd50 e25570 e37910 e38d40 e38ec0 e38f40 e3c400 e3c420 e3c4c0 e3c4e0 e3c750 e3c8f0 e3c910 e3c930 e3c990 e3cc00 e46d90 e46ea0 e46ec0 e46f80 e47050 e47140 e48700 e48920 e49400 e49790 e63520 e63620 e63e80 e64090 e65a30 e65f50 e676f0 e6ea10 e6eaf0 e6ec90 e6edf0 e6ee50 e6f100 e6f170 e6f2c0 e6f3c0 e6f5d0 e6f680 e6f8b0 e6f900 e6f960 e6fa10 e6fa70 e70530 e70580 e705d0 e70850 e70ef0 e70f50 e70fb0 e71230 e71250 e725c0 e72820 e728f0 e72a50 e76860 e768b0 e76f40 e76f60 e781a0 e782a0 e78340 e78370 e79190 e791e0 e79240 e792b0 e796e0 e7a7d0 e7a830 e7a870 e7a8a0 e7a8e0 e7cdf0 e86280 e862f0 e87120 e872e0 e87780 e87990 e88120 e88510 e8a2f0 e8a3a0 e8a4a0 e8a590 e8a690 e8a790 e8a9d0 e8aad0 e8d8b0 e9bde0 ea0d30 eb5c00 eba8c0 ebb050 ebf3f0 ec1110 ec13a0 ec7090 ecf550 ecf7d0 ecfc20 efb9d0 efc560 efcc20 efcd10 efce90 eff8c0 f0d420 f0d5b0 f0d770 f12570 f125d0 f47210 f71da0 013840 6a2ac0 6e3240 6fe670 705010 712f00; whole addresses: 14105cc10 1410bd990 1410bdbb0 1411c4e20 1411c8020 1411c81c0 141240f30 141241030 142aa8bf0 142aa8c10
- **19 equipment** (185): 9e2290 d6d9d0 d6da00 d6dbb0 d6dbe0 d709c0 d70ab0 d78810 d7e860 d7eb20 d80050 d871f0 d87240 d88810 d88820 d89a10 d8a290 d8a680 d8a6d0 d8dd60 d8e180 d8e290 d8e370 d8e400 d8e540 d8e5c0 d8e7d0 d8e930 d8eb70 d8edd0 d8ee10 d8f620 d8fbb0 d8fc20 d8fd20 d90010 d90410 d964f0 d97050 d97160 d977b0 d97900 da4360 da4430 da4540 da45c0 da9780 dadd90 dba020 dba9e0 dbea80 dbf900 dc0310 dc0530 dc0ea0 dc1280 dc12d0 dc1460 dc15f0 dc3f20 dc4c10 dc5c10 dc5f30 dc5fd0 dc60e0 dc6180 dc6770 dc7120 dc7180 dc71e0 dc7230 dc72b0 dc7390 dc74e0 dc77b0 dc7c10 dcd5c0 dcda00 dceb90 dd1cc0 dd1fc0 dd22f0 dd2380 dd2c20 dd4410 dd4510 dd47b0 dd59f0 dd6410 dd6830 dd6960 dd6b00 dd83e0 dd9930 dde860 de1c10 de5c60 de5eb0 de5f50 de6400 de64e0 de67e0 deb730 def1c0 df0400 df4000 df4010 e091c0 e0a9f0 e0ab30 e0ac90 e0add0 e0aef0 e0b050 e2bf70 e2c100 e2c220 e2c3e0 e2c630 e2c880 e2ca00 e327f0 e35270 e38dc0 e38f20 e38fd0 e38ff0 e39010 e39030 e39050 e44500 e47430 e47450 e47490 e5a7d0 e60370 e700a0 e708a0 e70a60 e70ba0 e70bc0 e70d50 e70e40 e70f80 e77e70 e79aa0 e79ae0 e7ace0 e7ad00 e7ce80 e83600 e85020 e85b00 e99940 e99ac0 e9a4c0 e9bf30 e9c060 e9c080 e9eca0 e9f180 e9f220 ea0c00 ea0c40 ea0c80 ea0ca0 ea0e00 ea0e40 ea0fd0 ea6bb0 ea74d0 ead9f0 eb3180 eb7f70 eb8e80 eb8f40 ec8770 ede270 f0e7c0 f111f0 f160e0 f71c30 6c0f00 713bf0; whole addresses: 14105cb60
- **20 furniture** (130): d728a0 d72a90 d72ae0 d72c90 d79360 d79580 d79810 d79b00 d79b80 d79c60 d79c90 d79d30 d79d70 d80b30 d82700 d87600 d87810 d96a70 da8850 db4ed0 db4f00 db4f20 db4f80 db4ff0 db50f0 db5250 db5b90 db5cc0 db5e40 db5ec0 db61a0 db6210 db6270 dc0050 dc1320 dc25b0 dc2980 dc2ac0 dc6430 dcd3c0 dd33e0 de4120 de60a0 deb100 defdb0 df3360 df36d0 df3fe0 e2b7f0 e31cd0 e38380 e38740 e38850 e38a80 e38aa0 e39170 e39250 e39280 e49f10 e5b050 e5d4b0 e5d640 e5fc50 e601b0 e6fb80 e6fbc0 e6fd50 e72ea0 e72ed0 e73370 e73480 e74710 e749c0 e752d0 e752f0 e75310 e75330 e75350 e75370 e753a0 e753d0 e755e0 e75600 e75620 e75640 e75670 e75690 e756b0 e756e0 e75730 e75750 e75770 e75790 e757d0 e75800 e75840 e75ff0 e76090 e760f0 e76110 e767f0 e768d0 e768f0 e77e90 e79dc0 e79df0 e7aa10 e7ac10 e7ca70 e7d050 e83750 e85680 e86640 e86810 e87570 e89c30 e996f0 ea17a0 ea1810 eb1e40 ebaa70 ed0f00 eed5e0 eed5f0 eed6d0 eed9c0 ef5550 f05150 024370; whole addresses: 142aa4fd0
- **22 hurt** (123): d6fdc0 d6fe20 d70010 d71540 d716f0 d73b40 d73b80 d73bd0 d787c0 d787f0 d7a080 d7d580 d80dc0 d89d90 d89db0 d89dd0 d8a160 d8c870 d8dd00 d98d90 d98da0 d9cab0 d9cc00 d9cd20 d9ce10 d9d510 d9da90 d9e3b0 d9e520 d9e6b0 d9e8f0 d9ea70 d9ec00 d9ed50 da2350 da4880 da4a00 da5e20 da6090 da68e0 da69c0 da6a40 da6c90 da7b00 da8330 db0710 db07b0 db49c0 db4cf0 db9ce0 dc9740 dc9790 dc9b40 dca5c0 dca8b0 dca950 dccfe0 dd5ee0 dd92a0 dd9b00 ddb1c0 de1eb0 de2bc0 de4380 de4e90 de65a0 e2bf20 e35e70 e35e90 e3ba60 e3ba80 e3baa0 e3bac0 e44810 e44890 e448b0 e448d0 e44900 e45f10 e45f40 e45f60 e45f90 e45fb0 e45ff0 e46010 e47900 e47920 e47940 e48540 e48600 e48620 e4ba80 e5bbe0 e72de0 e72e30 e73bd0 e73c10 e73f40 e73f80 e743e0 e74780 e784b0 e78500 e78610 e78710 e795d0 e795f0 e79d60 e79d90 e83a60 e85150 e85180 e86550 e86740 e86f60 e86fb0 eb0b60 eed3c0 f12590 f12690 f12780 f128f0 f16570
- **24 choose-package** (196): d6e850 d73df0 d753c0 d75460 d75470 d75490 d754c0 d75590 d755f0 d75610 d7f650 d7f6f0 d7f750 d7f780 d7f7f0 d7f840 d7f980 d7ff20 d7ffa0 d806e0 d80c20 d81060 d81290 d812f0 d81530 d81990 d81ad0 d81f50 d82300 d82540 d88a40 d88a50 d89200 d892e0 d8a370 d8a3b0 d8a610 d8af00 d8bb70 d8bd20 d8ca80 d904b0 d96c70 d981e0 d98200 d9a110 d9c270 da6e10 da74b0 da7530 da8e60 da9640 daa180 daa230 db5740 db8940 db8a90 db8c40 dba630 de5b00 deb060 df54f0 df5520 e28200 e282a0 e28af0 e28f80 e29280 e296f0 e29b00 e29cb0 e29e60 e2a1f0 e2a210 e2a230 e2a250 e2a2a0 e2a2e0 e2a310 e2a570 e2a5f0 e2a670 e2a690 e2a6a0 e2a6b0 e2a710 e2a740 e2a770 e2a800 e2a970 e2adb0 e2add0 e2adf0 e2ae10 e2b010 e2b400 e2b870 e2b8e0 e2ba80 e2baa0 e2cc80 e2cd70 e2ce60 e2d170 e2d220 e2d2a0 e2d300 e2d660 e2f1c0 e310d0 e31650 e31a80 e32470 e32560 e32ee0 e33960 e33a70 e360d0 e39070 e39090 e39fd0 e3af60 e3b010 e3b030 e3b050 e3b070 e3b0b0 e3b0d0 e3b0f0 e3b150 e3b170 e3b410 e3b720 e3bf50 e3bf70 e3bfc0 e3bfe0 e3d0a0 e3d0c0 e3d140 e438f0 e43a10 e43b10 e46070 e4a020 e4b420 e50090 e54780 e58840 e59ac0 e5aea0 e5fa00 e671a0 e6fb00 e6fb20 e6fb40 e6fe70 e701e0 e70310 e72b90 e72bb0 e72bd0 e72c50 e72cb0 e72cd0 e72cf0 e72d10 e72d30 e738c0 e738e0 e73910 e79e10 e79ea0 e7a900 e7ad20 e7b990 e7c120 e7e8b0 e80650 e81f30 e82b70 e83950 e84950 e863f0 e86510 eb1a20 eb1dc0 f05580 f05d90 f06100 f06c10 f06e10 f0a200 f10d10 f137e0 f153f0
- **27 procedures-use** (1): d8a950
- **29 crime** (211): d6da90 d6dac0 d6daf0 d6db20 d6df10 d6df30 d6df50 d702b0 d71de0 d72590 d73610 d73660 d736b0 d73710 d73e10 d73e30 d73f20 d75700 d7e5f0 d7e7a0 d7ec50 d7ec80 d7ecc0 d7ecf0 d7ed10 d7eda0 d7ee00 d7ef90 d80360 d81840 d828a0 d828f0 d83530 d83c20 d84330 d84a60 d84fe0 d85010 d85080 d87870 d8bd80 d8bdc0 d8bee0 d90bd0 d91210 d949c0 d95bd0 d95e40 d96030 d96510 d96f20 d972a0 da2800 da2b30 da2c40 da2d50 da2e80 da2fb0 da3040 da3190 da35a0 da36e0 da3740 da3860 da39b0 da3a30 da3ac0 da3d60 da3dd0 da4150 da4260 da42e0 da4600 da46c0 da4780 da73d0 da7450 da7470 dac410 db6790 db7aa0 db9060 dc3e90 dc61c0 dc6290 dc6360 dcd290 dcd7d0 dd9570 dd9880 dda220 de5e90 deb8d0 deece0 df2a70 e2cc60 e2cc70 e302e0 e3b8d0 e3b8f0 e3c440 e3c460 e43f30 e43f50 e43f70 e447d0 e447f0 e44930 e47a70 e47a90 e4a620 e4b750 e57da0 e60240 e61140 e64360 e64460 e64600 e646c0 e64810 e64940 e649b0 e64b40 e64c50 e64d70 e65170 e66bc0 e66f90 e6ab70 e6ad20 e701a0 e701c0 e760b0 e760d0 e815b0 e876b0 e99c40 e99c60 ea6b30 ea6b50 eb1cd0 eb1d00 eb1d30 eb1d50 eb2070 eb2e10 eb3c80 eb3d10 eb3e00 eb3fd0 eb4060 eb4250 eb4350 eb4410 eb44f0 eb45e0 eb46c0 eb4780 eb4830 eb48f0 eb4a10 eb4a60 eb4b80 eb4bd0 eb4d40 eb4f80 eb5240 eb5440 eb5550 eb5740 eb5900 eb72d0 eb7400 eb7540 eb7620 eb7a80 eb7b40 eb7bf0 eb7c50 eb89a0 eb8a10 eb8a30 eb8f80 ed42a0 ed4470 ed4630 ede090 f07bb0 f08340 f094e0 f095a0 f09680 f0a2d0 f0a3e0 f0a9b0 f0abb0 f0abf0 f0af10 f0afb0 f0b080 f0b0d0 f0b210 f0b260 f0b2a0 f0b670 f0d2d0 f0f090 f0f410; whole addresses: 142aa9c50 142aabc30 142bdf960
- **30 conversation** (187): d6e790 d70ba0 d71160 d711e0 d714d0 d72f00 d72f20 d73d50 d7a4e0 d7e0e0 d7e5d0 d816d0 d888c0 d889d0 d91410 d92090 d928f0 d92c60 d93b00 d93cd0 d94180 d946a0 d94950 d97220 d9a020 da7430 da8e80 da8ed0 da9400 da9580 da95e0 da9650 da9880 da9970 da99e0 da9ab0 da9af0 db0e90 db0f00 dbb370 dbcb20 dc66b0 ddd590 deb7c0 df0260 df0290 df32b0 df35f0 df3c00 e2aaa0 e2b7b0 e2b7d0 e34ad0 e352b0 e35df0 e35e10 e35e30 e35e50 e35f60 e35f80 e35fb0 e35fd0 e368f0 e37830 e380b0 e380d0 e390b0 e390d0 e390f0 e39110 e39130 e39150 e398c0 e398e0 e39910 e39950 e39980 e399a0 e39b30 e39bb0 e39c40 e39cd0 e39d10 e39e10 e39f20 e39fa0 e3a0f0 e3a170 e3a4d0 e3a690 e3a750 e3a7b0 e3a7d0 e3a9c0 e3aaf0 e3ab10 e3ab30 e3ab70 e3aba0 e3b250 e3b270 e3b290 e3b300 e3b320 e3b340 e3b360 e3c120 e3c160 e3c1c0 e3c200 e3c250 e3c270 e3c2b0 e3c770 e3caf0 e3ce70 e3ce90 e3ceb0 e3ced0 e3cef0 e3cf50 e3d180 e3d1a0 e43ef0 e43f10 e45380 e455d0 e46100 e46e60 e46e80 e46f60 e47c50 e485c0 e485e0 e48680 e486c0 e48900 e49430 e495d0 e49fc0 e49fe0 e4ac30 e51c30 e5a200 e5c830 e611a0 e61b60 e626f0 e63150 e63220 e634a0 e67e10 e690c0 e69ab0 e6b080 e6c740 e6c7d0 e6d270 e83100 e833e0 e9a510 ea6970 ea6990 ea6a00 eb2e80 eb3c60 eb8c50 eba3c0 ec07b0 ee2860 ee3bd0 f064f0 f066d0 f06760 f06780 f067b0 f068b0 f069a0 f069c0 f0e650 f0e660 f11a30 f13f20 f1a1a0 f1b4c0 f1b910; whole addresses: 142aa8260
- **31 old-packages** (2): e6d710 f187e0
- **32 old-procedures** (129): d71320 d72820 d77bf0 d7cc10 d7f8b0 d85160 d85230 d852d0 d85b20 d85d90 d85e50 d85f40 d8de20 d95240 d956f0 d95a50 d97480 d97520 d97c90 d97f00 d9ee60 da6e40 da6eb0 da6f10 da7080 da7170 da7680 db0950 db7be0 dd6770 e27f60 e28030 e29160 e29f90 e2a270 e2a290 e2a2f0 e2a300 e2a380 e2a510 e2a9e0 e2aa10 e2aa30 e2ad80 e2afd0 e2aff0 e2b830 e2b850 e2ee10 e2f020 e2fa20 e2fb20 e2fb40 e30010 e30080 e30650 e307b0 e30a70 e310b0 e34ac0 e37850 e37870 e39650 e39da0 e3a1e0 e3a380 e3a3a0 e3abd0 e3cc90 e3ccc0 e3cd00 e43f90 e47d80 e4ea40 e503b0 e51fc0 e52110 e54a30 e55020 e55980 e57110 e58310 e590c0 e59b50 e5aa80 e5b540 e5b800 e5ca40 e5d180 e5d6f0 e5dcd0 e5e190 e5e6f0 e5ebc0 e5ef50 e60330 e61930 e6abf0 e72a10 e72a30 e7c950 e7e530 e7ec20 e7f1b0 e7f820 e80940 e80ba0 e81200 e817d0 e81880 e82780 e82bc0 e8eda0 ea2040 ea2270 eb1840 eb18d0 ec5bd0 ec6260 ec6380 ec64f0 ec65c0 ec6690 eca550 ee3be0 f04000 f0a0e0 f0b820 f0b9b0
- **33 combat-base** (2): de3450 eca990
- **45 combat-actor** (58): d73ea0 d7e080 d905c0 d90600 d906e0 d90cc0 d91080 d979b0 dab940 daecd0 db2430 db6de0 db6ec0 db7010 db71e0 db7380 db7530 db75d0 db7670 db76c0 db7880 dbd0e0 dc2850 deb710 deb890 e0c7a0 e0c880 e29f70 e29f80 e2a4d0 e2a4f0 e2a540 e2b950 e2f1a0 e3b430 e46aa0 e47320 e47340 e473f0 e80120 ea3fe0 eb8e40 eb8e60 ec1ad0 ee2ff0 ee3ce0 ef54b0 ef5c60 ef5c70 ef5d20 ef9f10 ef9f20 efbc40 efbcc0 efbe80 efd190 f012f0 f0e900
- **52 projectiles** (1): debcb0
- **55 player-controls** (93): de9150 de9e40 e96ca0 e96cd0 e96d00 e9be00 eacde0 eacf30 ead060 ead140 ead610 eada40 eadab0 eadcb0 eadcd0 eae070 eaea50 eaf6b0 eaff80 eb0260 eb0c20 eb1560 eb1d80 eb1da0 eb1f00 eb3340 eb3370 eb3390 eb3400 eb3540 eb3680 eb3790 eb37b0 eb3980 eb5b10 eb5ce0 eb5da0 eb5fc0 eb6050 eb63a0 eb6490 eb6810 eb7140 eb71f0 eb8ff0 eb9000 eb9ff0 eba170 eba430 eba4e0 eba720 ebdd20 ebf4a0 ec07c0 ec0c60 ec1700 ec1a70 ec1af0 ec1b40 ec1d50 ec1e10 ec1e50 ec3960 ec67e0 ec6ff0 ed0a20 ef2e90 efb120 efbc20 efbed0 efbff0 efc000 efc080 efd1b0 efd420 efe5b0 efe680 eff6c0 eff740 eff910 eff970 eff9d0 effa60 effa80 effb60 effca0 effd30 effe20 f00090 f00560 f00900 f00bd0 f014f0
- **56 player-camera** (24): e96e60 e9e4d0 e9e7a0 e9fd60 ea2360 ea2710 ea28c0 ea2a20 ea3060 ea38b0 ea3990 ea3ac0 ea3ae0 ea6590 eb2010 eb2030 eb91e0 eba350 ec1d30 ec3b40 ee3160 ee3230 ee3cb0 ef54c0
- **58 player-places** (100): e95d70 e95da0 e96dc0 e96df0 e96e20 e99520 e99540 e99650 e996d0 e99870 e99d90 e9a720 e9a990 e9ac60 e9c100 e9c1d0 e9c1e0 e9c730 e9ca70 e9d2c0 e9d430 e9d530 e9ec40 ea0740 ea0b10 ea1240 ea1400 ea71a0 ea7220 ea7250 ea72f0 ea73d0 ea7410 eacef0 eb03d0 eb0450 eb0a20 eb1c10 eb1cb0 eb76e0 eb7830 eb78b0 eb8df0 eb9030 eba890 ebada0 ebc6c0 ebd140 ebdf00 ebe2a0 ec2880 ec3aa0 ec4e50 ec5010 ec50d0 ec5140 ec5570 ec58c0 ec5aa0 ec6040 ec6e40 ec9100 ec9210 ec9460 ecad30 ecd6b0 ecdba0 ecdd40 ecddd0 ecdf80 ece0b0 ece1e0 ece500 ece840 ece900 eced80 ecee30 ecf600 ecff90 ed0030 ed02a0 ed0340 ed04e0 ed0580 ed0ec0 edcac0 ede200 edec90 eded10 ee1fa0 ee2350 ee2760 ee2990 ee3d70 ee3d80 ee4640 ef4f40 ef5590 ef5b40 efab60
- **59 player-story** (243): e95ad0 e95b00 e95b30 e95b60 e95b90 e95c50 e95c80 e95cb0 e95ce0 e95d10 e95d40 e95e90 e95ec0 e95ef0 e95fb0 e95fe0 e96010 e96040 e96070 e960a0 e960d0 e96100 e96160 e96190 e961c0 e961f0 e96250 e96280 e962b0 e962e0 e96310 e96340 e96370 e964c0 e964f0 e96520 e96550 e96580 e965e0 e96610 e96670 e966a0 e966d0 e96700 e96730 e96760 e96790 e967c0 e967f0 e96820 e96850 e968b0 e968e0 e96940 e96970 e96af0 e96b20 e96b50 e96b80 e96bb0 e96be0 e96c10 e96c40 e96c70 e96ec0 e96ef0 e97310 e97340 e97370 e97440 e986d0 e99470 e9ea70 e9eb70 ea0630 ea0ce0 ea1890 ea18a0 ea18b0 ea1910 ea19d0 ea1a70 ea1b30 ea1b80 ea1ca0 ea1d60 ea3b90 ea3ba0 ea3bf0 ea3c00 ea4040 ea41a0 ea4240 ea4a70 ea4b10 ea4cf0 ea4d70 ea4e80 ea53f0 eabf20 ead9c0 eb03a0 eb06b0 eb06e0 eb07c0 eb07f0 eb0810 eb0920 eb0ab0 eb0eb0 eb0f60 eb1070 eb1280 eb12e0 eb19a0 eb19c0 eb3850 eb38a0 eb38c0 eb3900 eb3920 eb3dd0 eb7920 eb7f80 eb8090 eb81b0 eb82a0 eb8600 eb86d0 eb8b40 eb8ba0 eb8c00 eb8c20 eb9380 eb93f0 eb9410 eb98b0 eb99b0 eb99d0 eb9a30 eb9b50 eb9cd0 eb9d90 eb9e20 eb9f10 eb9fc0 eba2c0 eba310 eba340 ebabb0 ebaca0 ebad30 ebae90 ebaea0 ec1450 ec1f40 ec2130 ec2180 ec21d0 ec2200 ec2230 ec2430 ec2520 ec2600 ec26a0 ec2740 ec27e0 ec2920 ec29c0 ec2a60 ec2b00 ec2ba0 ec2c40 ec2ce0 ec2d80 ec2e20 ec2ec0 ec2f60 ec3000 ec30a0 ec3140 ec31e0 ec3280 ec3320 ec33c0 ec3460 ec3500 ec35a0 ec3640 ec3780 ec3820 ec38c0 ec3a00 ec3c10 ec3d70 ec4310 ec4430 ec4930 ec4a10 ec69e0 ec6b00 ec6ba0 ec70e0 ec7280 ec72e0 ec7590 ec76a0 ec7850 ec7930 ec79f0 ec7ab0 ec7b50 ec7bc0 ec7d10 ec7e60 ec8640 eca730 ecae00 ece640 ecea50 ecefb0 ecf480 ecfe50 ed03f0 ed0610 ed0730 ed1230 ed3c20 ed3fc0 ed4130 ed47c0 ed7de0 edbea0 edc520 edc680 eddfa0 ee1c30 eed3d0 ef2c50; whole addresses: 142aa9d80 142aab9d0 142be0370 142be37a0
- **61 vats** (1): f18ae0
- **62 saves** (64): d74ce0 d9efb0 d9f8b0 da0350 da0660 da19f0 dc4820 dc9040 dc90e0 dc9170 dc91d0 dc9270 dd4f80 de6550 de6ad0 de6af0 e2bb90 e2bcb0 e38540 e3d1c0 e3f8b0 e42180 e424b0 e42980 e437b0 e61800 e619c0 e62370 e62550 e62660 e6e250 e6e810 e6e8c0 e6f6e0 e6f770 e79f30 e7a360 e85380 e85440 e855a0 e85c20 e85fe0 e8c610 e96f70 e971f0 ea75b0 ea9650 eab920 eabaa0 eabfe0 eb0800 ebb0d0 ec6780 ed0180 ef5750 ef5860 efa050 f0f750 f0f8a0 f0fa90 f0faa0 f10200 f10470 f13e00
