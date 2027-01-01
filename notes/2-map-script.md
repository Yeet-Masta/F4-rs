# 2-map-script: a map of scripts and the game, before anybody ports the rest

Nothing was ported, and there is no new dependency. `game-script` had 7,254 open rows and `bsscript` 2,231. This note says what they are, which functions scripts call and how often, what is there already, cuts the rest into 22 slices, and has the rules by which 4,464 rows were closed.

| | `game-script` | `bsscript` | Both |
|---|---:|---:|---:|
| Open before | 7,254 | 2,231 | 9,485 |
| `merged`: copies of another instance of the same template | 1,187 | 173 | 1,360 |
| `generated`: destructors, start-up code, callbacks, containers | 2,560 | 544 | 3,104 |
| Closed at the same time by `1-drops2` (434) and `2-stacks` (160) | 0 | 594 | 594 |
| Open then | 3,507 | 920 | 4,427 |

**The 4,427 that are left are about 2,400 different functions with work to do**, and a good part of these is thin.

What matters most for the plan:

- **Scripts can call 876 functions of the game, and the owner's 10,271 scripts call 590 of them**, at 64,502 places. 27 functions are called by more than 250 scripts each. Section 2 lists all of them with their numbers.
- **All of ObjectReference and Actor are 394 functions, but only the thin layer.** What they do is in `shared-tesforms`, `shared-extradata` and `game-ai`. So most of their slices can only be finished after the world and the AI, and each may take in functions one by one.
- **The layer that hands over values is 2,319 rows, and one piece of code for us**: `f4_script::native`. Two things are missing in it (section 3).
- **Saves have names and numbers of this folder**: 30 kinds of work that is put off, numbers of callbacks, types of handles, and even the steps of functions that were running. None of these rows was closed.

## 1. Groups

## 1. Groups

Columns: **open** rows before this task; **marked** by it; **elsewhere** were marked by `1-drops2` or `2-stacks` at the same time, and are left alone here; **small** have at most 24 bytes of code; **real** are different functions with work to do, where copies of one template count once and containers, destructors and start-up code not at all. Open = marked + elsewhere + what is **left**.

| Group | Slices | Open | Marked | Elsewhere | Left | of it small | Real | Calls most | Is called most by |
|---|---|---:|---:|---:|---:|---:|---:|---|---|
| Hand over values | 1 | 2,319 | 1,587 | 5 | 727 | 20 | 172 | `bsscript`, save-values, linked-rest, `shared-tesforms`, objects | `game-script`, ref-places, actor-who, simple-forms, game |
| The machine | 2, 5, 6 | 1,321 | 526 | 144 | 651 | 93 | 372 | profile, `bsscript`, `shared-extradata`, `crt`, `shared-tesforms` | bridge, `bsscript`, `game-script`, events, events-time |
| Scripts on things | 3, 7 | 769 | 286 | 0 | 483 | 53 | 296 | profile, save-values, `shared-tesforms`, `bsscript`, events-time | `game-script`, bridge, `bsscript`, ref-state, events |
| Events | 4, 9, 10, 11, 12 | 2,710 | 1,622 | 8 | 1,080 | 28 | 720 | save-values, `shared-tesforms`, profile, `bsscript`, game-machine | `game-script`, game-machine, `bsscript`, ref-machines, ref-places |
| Logs | 8 | 255 | 110 | 3 | 142 | 22 | 92 | `bsmain`, save-values, `shared-extradata`, `bsscript`, events-time | `bsscript`, `game-script`, linked-rest, events-time, save-machine |
| Functions for things | 13, 14, 17, 21 | 670 | 148 | 0 | 522 | 121 | 315 | `shared-tesforms`, `shared-extradata`, bridge, profile, fragments | `game-script`, simple-forms, objects, save-values |
| Functions for people | 19, 18 | 259 | 37 | 0 | 222 | 81 | 134 | `game-ai`, profile, bridge, `shared-tesforms`, fragments | ref-places, ref-items, simple-forms, world-magic, quests |
| Functions for the rest | 15, 16, 20, 22 | 746 | 147 | 0 | 599 | 295 | 292 | profile, bridge, `shared-tesforms`, fragments, `shared-ai` | `game-script`, game-machine, ref-state, ref-machines, events-time |
| Bethesda.net | none | 436 | 1 | 434 | 1 | 0 | 1 |  | `bnet`, `bsscript`, `CryptLibrary`, `bsplatform` |
| **All** | 1 to 22 | 9,485 | 4,464 | 594 | 4,427 | 713 | 2,394 | | |

Calls are direct ones in the machine code. Functions that scripts can call, and handlers of events, are reached through tables, so "is called by" says little for them: there, scripts are the callers. Names in code marks are ledgers, others are slices.

What each is for:

- **Hand over values.** How a value of a script becomes one of Rust and back, for each of some 400 signatures.
- **The machine.** What S1a and S1b left: odds and ends of loading scripts, and saving all that runs.
- **Scripts on things.** Which scripts a thing has, how their properties are filled, and when scripts run within a frame.
- **Events.** How scripts learn that something happened.
- **Logs.** What scripts write down, and the class Debug.
- **Functions for things.** The 215 functions of ObjectReference.
- **Functions for people.** The 179 functions of Actor.
- **Functions for the rest.** The other 50 classes.
- **Bethesda.net.** A library of its own that was filed in the wrong folder. `1-drops2` drops it. Nothing to do here.

### How rows were sorted

A row belongs to the slice of its original file, or of the file that uses it if its line is in a header. Seven files were cut by subject: the functions of ObjectReference, Actor, Game and ScriptObject by what each does, and their helpers go with whoever calls them, also through tables of virtual functions, or else with the next function in the file. In `BSScriptInternalVirtualMachine`, `BGSGameVM` and `BGSGameScriptUtils` it is by name. Whatever is made for a signature or a type of value is in slice 1, whatever file it is in.

All rows are in exactly one slice. Nobody read each of them: expect some in the wrong one, and let the first slice that needs a function take it. The appendix lists the rows of the seven files.


## 2. What scripts call

From the executable: which functions it registers, for which class, and which of them scripts go on with at once (`is_immediate` of ours). From the scripts: who calls them. A call counts for the class that has the function, found by the type of the variable and then up its parents. These are all scripts of the game and its six add-ons, read with `f4_formats::script`. Calls of functions through `CallFunction` and by fragments of other mods are not in it.

- **Called**: how many of the functions at least one script calls. **At once**: for how many the script does not wait for the next update. **Scripts**: how many call any of them.
- The order of this table, with "State of the game", is what the slices of part C follow.
- **15 functions are declared by scripts but do not exist in the executable**: `Actor.CanMoveVertical`, `CanStrafe`, `ClearForcedMovement`, `ForceMovementDirection`, `ForceMovementDirectionRamp`, `ForceMovementRotationSpeed`, `ForceMovementRotationSpeedRamp`, `ForceMovementSpeed`, `ForceMovementSpeedRamp`, `ForceTargetAngle`, `ForceTargetDirection`, `ForceTargetSpeed`, and `Debug.DBSendPlayerPosition`, `SetFootIK`, `TetherToHorse` (the last of ObjectReference). Calling them says "Unbound native function", and has to go on doing that.

| Class | Functions | Called | At once | Scripts | Calls | Most called, by number of scripts | State of the game | Slice |
|---|---:|---:|---:|---:|---:|---|---|---|
| ObjectReference | 215 | 186 | 23 | 3,083 | 19,737 | Disable 631, Enable 573, AddItem 500, GetLinkedRef 466, MoveTo 442 | References with place, cell, extra data and items; physics, animation, settlements | 13, 14, 17, 21 |
| TopicInfo | 2 | 1 |  | 2,147 | 2,480 | GetOwningQuest 2147 | Quest of a line; what was said | 16 |
| Game | 104 | 58 | 17 | 1,787 | 4,967 | GetPlayer 1565, StartDialogueCameraOrCenterOnTarget 68, StopDialogueCamera 63, AddAchievement 56, RewardPlayerXP 34 | Player, settings, menus, cameras, statistics | 20 |
| Actor | 179 | 124 |  | 1,594 | 6,408 | EvaluatePackage 437, IsDead 249, ShowBarterMenu 204, GetDialogueTarget 137, RemoveFromFaction 132 | All of the AI: values, packages, fights, equipment, factions | 18, 19 |
| Quest | 26 | 24 |  | 1,250 | 9,311 | Stop 865, SetObjectiveDisplayed 572, SetObjectiveCompleted 463, CompleteAllObjectives 277, IsRunning 231 | Quests with stages, objectives and aliases | 15 |
| Scene | 7 | 7 |  | 1,167 | 3,173 | Start 703, GetOwningQuest 402, Stop 258, IsPlaying 81, ForceStart 8 | Scenes | 15 |
| GlobalVariable | 2 | 2 | 2 | 1,159 | 3,227 | SetValue 974, GetValue 431 | Globals that can change | 16 |
| ScriptObject | 57 | 47 | 57 | 893 | 3,214 | StartTimer 301, RegisterForRemoteEvent 252, RegisterForCustomEvent 167, StartTimerGameTime 126, RegisterForHitEvent 116 | The machine and registrations for events; time | 4, 9, 10, 11 |
| Utility | 30 | 7 | 2 | 805 | 2,337 | Wait 601, RandomInt 201, RandomFloat 131, GetCurrentGameTime 40, GetCurrentRealTime 12 | Time, random numbers, settings | 16 |
| ReferenceAlias | 5 | 5 | 3 | 648 | 3,141 | GetReference 483, ForceRefTo 181, Clear 99, ApplyToRef 4, RemoveFromRef 3 | Aliases of running quests | 15 |
| RefCollectionAlias | 6 | 6 | 6 | 294 | 1,453 | GetCount 237, GetAt 148, AddRef 100, RemoveRef 80, RemoveAll 34 | Aliases of running quests | 15 |
| Message | 5 | 4 |  | 281 | 709 | Show 272, ShowAsHelpMessage 14, ClearHelpMessages 2, UnshowAsHelpMessage 2 | Messages, requests to menus | 15 |
| Sound | 4 | 4 |  | 266 | 692 | Play 254, StopInstance 51, SetInstanceVolume 25, PlayAndWait 12 | Requests to sound | 22 |
| Alias | 3 | 1 | 3 | 155 | 322 | GetOwningQuest 155 | Running quests | 15 |
| LocationAlias | 3 | 3 | 3 | 147 | 239 | GetLocation 136, ForceLocationTo 11, Clear 7 | Aliases of running quests | 15 |
| Faction | 23 | 7 |  | 130 | 445 | SetEnemy 94, SetAlly 40, SetPlayerEnemy 39, GetFactionReaction 1, IsFactionInCrimeGroup 1 | Factions, crime gold | 15 |
| Location | 16 | 13 | 2 | 111 | 173 | SetKeywordData 47, SetCleared 22, IsChild 20, IsLoaded 10, Reset 9 | Locations with their keywords and references | 15 |
| VisualEffect | 2 | 2 |  | 111 | 157 | Stop 100, Play 34 | Effects on things | 22 |
| ActorBase | 16 | 11 | 1 | 108 | 326 | SetEssential 54, SetProtected 43, GetSex 15, GetDeadCount 10, SetInvulnerable 6 | People's records that can change | 15 |
| MusicType | 2 | 2 |  | 93 | 137 | Add 91, Remove 12 | Requests to music | 22 |
| Keyword | 2 | 2 |  | 82 | 90 | SendStoryEvent 60, SendStoryEventAndWait 23 | Story manager | 16 |
| InputEnableLayer | 35 | 15 |  | 82 | 286 | Create 76, DisablePlayerControls 52, EnablePlayerControls 25, Delete 20, EnableFastTravel 19 | Layers of controls | 20 |
| Form | 7 | 2 | 4 | 78 | 157 | HasKeyword 75, GetGoldValue 4 | Keywords of forms | 16 |
| Spell | 3 | 2 | 2 | 72 | 102 | Cast 70, RemoteCast 2 | Casting | 22 |
| ActiveMagicEffect | 6 | 4 | 2 | 54 | 138 | GetTargetActor 44, Dispel 9, GetCasterActor 2, GetBaseObject 1 | Effects that run | 22 |
| FormList | 7 | 7 |  | 52 | 488 | GetAt 25, GetSize 23, AddForm 19, Find 11, HasForm 11 | Lists with what scripts added | 16 |
| Math | 13 | 9 | 13 | 52 | 158 | Floor 23, abs 20, cos 12, sin 12, Ceiling 5 | Nothing | 16 |
| EffectShader | 2 | 2 |  | 42 | 103 | Play 41, Stop 21 | Effects on things | 22 |
| ImageSpaceModifier | 5 | 5 |  | 37 | 97 | Apply 26, Remove 12, ApplyCrossFade 9, PopTo 7, RemoveCrossFade 6 | Image spaces that run | 22 |
| Package | 2 | 1 |  | 34 | 39 | GetOwningQuest 34 | Nothing | 16 |
| Weapon | 2 | 2 |  | 28 | 37 | Fire 25, GetAmmo 3 | Firing | 16 |
| Weather | 10 | 6 |  | 27 | 45 | SetActive 11, ForceActive 9, ReleaseOverride 9, EnableAmbientParticles 2, GetClassification 1 | Sky | 22 |
| Cell | 13 | 7 |  | 25 | 42 | Reset 8, IsAttached 7, SetFactionOwner 4, EnableFastTravel 3, IsLoaded 3 | Cells: loaded, owner, fog | 22 |
| SoundCategorySnapshot | 2 | 2 |  | 8 | 15 | Remove 8, Push 6 | Requests to sound | 22 |
| Debug | 29 | 4 | 17 | 8 | 21 | Trace 4, TraceUser 4, OpenUserLog 3, MessageBox 1 | Logs, menus, tests | 8 |
| LeveledItem | 2 | 1 |  | 6 | 21 | AddForm 6 | Lists with what scripts added | 16 |
| EncounterZone | 3 | 1 |  | 5 | 6 | Reset 5 | Zones, who is in them | 16 |
| Terminal | 1 | 1 |  | 5 | 5 | ShowOnPipboy 5 | Requests to menus | 16 |
| InstanceNamingRules | 1 | 1 |  | 2 | 2 | MergeWith 2 | Names of weapons | 16 |
| Furniture | 1 | 1 |  | 1 | 1 | GetAssociatedForm 1 | Nothing | 16 |
| MiscObject | 1 | 1 |  | 1 | 1 | GetObjectComponentCount 1 | Nothing | 16 |
| Potion | 1 | 0 |  | 0 | 0 | none | Nothing | 22 |
| ShaderParticleGeometry | 2 | 0 |  | 0 | 0 | none | Weather's particles | 22 |
| SoundCategory | 6 | 0 |  | 0 | 0 | none | Requests to sound | 22 |
| MagicEffect | 1 | 0 |  | 0 | 0 | none | Nothing | 22 |
| Enchantment | 1 | 0 |  | 0 | 0 | none | Nothing | 22 |
| Ingredient | 4 | 0 |  | 0 | 0 | none | What the player has learned | 22 |
| Scroll | 1 | 0 | 1 | 0 | 0 | none | Casting | 22 |
| LeveledActor | 2 | 0 |  | 0 | 0 | none | Lists with what scripts added | 16 |
| LeveledSpell | 2 | 0 |  | 0 | 0 | none | Lists with what scripts added | 16 |
| Activator | 1 | 0 | 1 | 0 | 0 | none | Nothing | 16 |
| Topic | 1 | 0 |  | 0 | 0 | none | Dialogue | 16 |

**Events.** How many scripts have a function for each, where one may be the empty declaration in the script of the class itself. Most used: `OnActivate` 481, `OnLoad` 418, `OnTriggerEnter` 294, `OnTimer` 290, `OnUnload` 191, `OnInit` 182, `OnEffectStart` 165, `OnHit` 124, `OnDeath` 118, `OnAnimationEvent` 111, `OnDying` 93, `OnTriggerLeave` 90, `OnTimerGameTime` 79, `OnEffectFinish` 75, `OnQuestInit` 67, `OnCellAttach` 63, `OnAliasInit` 62, `OnCellLoad` 58, `OnCombatStateChanged` 52, `OnReset` 51, `OnLocationChange` 47, `OnCellDetach` 46, `OnContainerChanged` 43, `OnDestructionStageChanged` 42, `OnItemAdded` 36, `OnCripple` 32, `OnPowerOn` 30, `OnPowerOff` 27, `OnDistanceLessThan` 26. The executable names 155. Of the 37 of the story manager, only four have more than one.

### All functions, by class

With the number of scripts that call each.

- **ObjectReference**: Disable 631, Enable 573, AddItem 500, GetLinkedRef 466, MoveTo 442, SetValue 409, RemoveItem 319, AddToMap 290, PlayAnimation 278, Activate 232, Is3DLoaded 224, PlaceAtMe 193, GetValue 192, BlockActivation 191, Delete 180, SetOpen 172, DisableNoWait 160, EnableNoWait 148, GetCurrentLocation 132, GetDistance 132, GetItemCount 121, IsDisabled 103, SetDestroyed 92, GetLinkedRefChain 81, PlayAnimationAndWait 80, GetBaseObject 70, Lock 70, AddKeyword 61, HasKeyword 61, SayCustom 54, SetAnimationVariableFloat 52, CountLinkedRefChain 51, SetLinkedRef 51, RemoveKeyword 50, DamageObject 43, GetNthLinkedRef 41, SetLockLevel 40, WaitFor3DLoad 40, MoveToMyEditorLocation 38, GetParentCell 37, GetPositionZ 37, Reset 36, GetOpenState 35, SetAngle 35, DamageValue 34, IgnoreFriendlyHits 33, PlaceAtNode 33, GetAngleZ 32, GetPositionX 31, IsPowered 31, AddTextReplacementData 29, GetBaseValue 29, IsDestroyed 29, GetPositionY 28, GetTriggerObjectCount 28, IsMapMarkerVisible 28, PlaceActorAtMe 28, RestoreValue 24, GetValuePercentage 23, ApplyHavokImpulse 22, GetAngleY 21, IsLocked 21, GetAngleX 20, CreateDetectionEvent 18, HasDirectLOS 18, HasLocRefType 18, SetFactionOwner 18, SetLocRefType 18, ClearDestruction 17, SetNoFavorAllowed 17, SetPosition 16, AttachMod 15, GetActorRefOwner 14, MoveToNode 14, RemoveAllItems 14, GetHeadingAngle 13, PlayImpactEffect 13, SetActorOwner 13, SetMotionType 13, DisableLinkChain 12, ModValue 12, SetScale 12, FindAllReferencesWithKeyword 11, GetWorldSpace 11, SetActivateTextOverride 11, CanProduceForWorkshop 10, GetWorkshopResourceObjects 10, MoveToNearestNavmeshLocation 10, SetActorRefOwner 10, SetRadioOn 10, GetFactionOwner 9, GetLinkedRefChildren 9, EnableLinkChain 8, TranslateTo 8, GetActorOwner 7, GetScale 7, IsFurnitureInUse 7, MakeRadioReceiver 7, PreloadTargetArea 7, PushActorAway 7, WaitForWorkshopResourceRecalc 7, GetAnimationVariableFloat 6, GetEncounterZone 6, Repair 6, SetAnimationVariableInt 6, StartWorkshop 6, GetComponentCount 5, GetLockLevel 5, IsRadioOn 5, ProcessTrapHit 5, StopTranslation 5, StoreInWorkshop 5, GetActorsLinkedToMe 4, GetContainer 4, GetCurrentDestructionStage 4, GetEditorLocation 4, GetVoiceType 4, HasActorRefOwner 4, IsActivationBlocked 4, OpenWorkshopSettlementMenuEx 4, PlayGamebryoAnimation 4, SetActorCause 4, SetAnimationVariableBool 4, SetHarvested 4, SplineTranslateTo 4, DropFirstObject 3, DropObject 3, GetRefsLinkedToMe 3, GetResourceDamage 3, GetTransmitterDistance 3, IsCreated 3, ResetKeyword 3, ApplyConveyorBelt 2, AttachTo 2, ClearFromOldLocations 2, CountActorsLinkedToMe 2, EnableFastTravel 2, FindAllReferencesOfType 2, GetCurrentScene 2, GetInventoryValue 2, HasEffectKeyword 2, HasKeywordInFormList 2, HasNode 2, InterruptCast 2, IsDeleted 2, IsOwnedBy 2, IsWithinBuildableArea 2, MakeTransmitterRepeater 2, RaidTargetsAvailable 2, RecalculateResources 2, RemoveComponents 2, Say 2, SetDirectAtTarget 2, SetPersistLoc 2, SetPlayerHasTaken 2, WaitForAnimationEvent 2, AddDependentAnimatedObjectReference 1, ApplyFanMotor 1, AttachModToInventoryItem 1, CalculateEncounterLevel 1, CanFastTravelToMarker 1, ConveyorBeltOn 1, FanMotorOn 1, ForceAddRagdollToWorld 1, GetKey 1, GetLength 1, GetMass 1, GetRadioFrequency 1, GetSafePosition 1, GetWidth 1, GetWorkshopOwnedObjects 1, GetWorkshopResourceDamage 1, HasSharedPowerGrid 1, IsInDialogueWithPlayer 1, IsQuestItem 1, IsTeleportAreaLoaded 1, OpenWorkshopSettlementMenu 1, PauseAudio 1, RemoveDependentAnimatedObjectReference 1, RemoveItemByComponent 1, RemoveMod 1, RemoveModFromInventoryItem 1, ResumeAudio 1, SendStealAlarm 1, SetRadioFrequency 1, SplineTranslateToRefNode 1. Never: CountRefsLinkedToMe, Drop, ForceRemoveRagdollFromWorld, GetAnimationVariableBool, GetAnimationVariableInt, GetHeight, GetItemHealthPercent, GetLocRefTypes, GetRadioVolume, GetTeleportCell, GetTransitionCell, IsActivateChild, IsConveyorBeltOn, IsFanMotorOn, IsFurnitureMarkerInUse, IsIgnoringFriendlyHits, IsLockBroken, IsRefInTransitionCell, KnockAreaEffect, PlaySyncedAnimationAndWaitSS, PlaySyncedAnimationSS, PlayTerrainEffect, PreloadExteriorCell, RemoveAllMods, RemoveAllModsFromInventoryItem, ReverseConveyorBelt, SetAttractionActive, SetConveyorBeltVelocity, SetRadioVolume
- **TopicInfo**: GetOwningQuest 2147. Never: HasBeenSaid
- **Game**: GetPlayer 1565, StartDialogueCameraOrCenterOnTarget 68, StopDialogueCamera 63, AddAchievement 56, RewardPlayerXP 34, FadeOutGame 32, ShakeCamera 30, GetAggressionAV 28, ShakeController 26, IncrementStat 24, GetFormFromFile 22, ForceFirstPerson 13, ShowPerkVaultBoyOnHUD 13, GetConfidenceAV 12, GetHealthAV 11, ShowSPECIALMenu 9, ShowRaceMenu 8, GetPlayerFollowers 7, IsPluginInstalled 6, RequestAutosave 6, GetPlayerRadioFrequency 5, IsPlayerListening 5, IsPlayerRadioOn 5, ShowPipboyPlugin 4, TurnPlayerRadioOn 4, ForceDisableSSRGodraysDirLight 3, RequestSave 3, SetCharGenHUDMode 3, UsingGamepad 3, EnablePipboyHDRMask 2, FastTravel 2, FindClosestReferenceOfType 2, ForceThirdPerson 2, GetGameSettingFloat 2, GetGameSettingInt 2, PlayBink 2, SetInChargen 2, SetInsideMemoryHUDMode 2, FindClosestActor 1, FindClosestReferenceOfAnyTypeInList 1, FindRandomActor 1, FindRandomReferenceOfAnyTypeInList 1, FindRandomReferenceOfType 1, GetDifficulty 1, GetForm 1, GetLuckAV 1, GetRealHoursPassed 1, GetSuspiciousAV 1, IsFastTravelEnabled 1, IsPlayerInRadioRange 1, IsVATSPlaybackActive 1, PlayEventCamera 1, PrecacheCharGen 1, PrecacheCharGenClear 1, SetCameraTarget 1, SetPlayerAIDriven 1, ShowAllMapMarkers 1, ShowFatigueWarningOnHUD 1. Never: AddPerkPoints, AdvanceSkill, ClearPrison, ClearTempEffects, Error, GetAgilityAV, GetCharismaAV, GetEnduranceAV, GetGameSettingString, GetIntelligenceAV, GetPerceptionAV, GetPlayerGrabbedRef, GetPlayersLastRiddenHorse, GetStrengthAV, GetXPForLevel, HideTitleSequenceMenu, IncrementSkill, InitializeMarkerDistances, IsActivateControlsEnabled, IsCamSwitchControlsEnabled, IsFastTravelControlsEnabled, IsFavoritesControlsEnabled, IsFightingControlsEnabled, IsJournalControlsEnabled, IsJumpingControlsEnabled, IsLookingControlsEnabled, IsMenuControlsEnabled, IsMovementControlsEnabled, IsSneakingControlsEnabled, IsVATSControlsEnabled, PassTime, QueryStat, QuitToMainMenu, RequestModel, ServeTime, SetPlayerOnElevator, SetPlayerRadioFrequency, SetPlayerReportCrime, SetSittingRotation, ShowFirstPersonGeometry, ShowPipboyBootSequence, ShowTitleSequenceMenu, ShowTrainingMenu, StartTitleSequence, TriggerScreenBlood, Warning
- **Actor**: EvaluatePackage 437, IsDead 249, ShowBarterMenu 204, GetDialogueTarget 137, RemoveFromFaction 132, Kill 127, IsInFaction 124, PlayIdle 102, StartCombat 98, SetUnconscious 77, AddSpell 57, EquipItem 55, AddPerk 54, StopCombat 53, IsInCombat 52, SwitchToPowerArmor 50, SetGhost 47, ChangeAnimFlavor 46, HasDetectionLOS 44, ChangeAnimArchetype 42, SetRestrained 40, RemoveSpell 31, Dismember 29, RemovePerk 29, SetProtected 28, GetLevel 27, SetOutfit 27, ChangeAnimFaceArchetype 25, GetSitState 25, IsUnconscious 25, SetEssential 25, StopCombatAlarm 23, HasPerk 22, PlayIdleWithTarget 22, MoveToPackageLocation 21, SetCrimeFaction 20, UnequipItem 20, GetFactionReaction 19, GetRace 19, HasMagicEffect 19, GetCombatState 17, SetAlpha 16, GetEquippedWeapon 15, IsEssential 14, PlaySubGraphAnimation 14, RemoveFromAllFactions 14, OpenInventory 13, SnapIntoInteraction 13, SetFactionRank 12, SetPlayerTeammate 12, EnableAI 10, SetCombatStyle 10, SetNoBleedoutRecovery 10, IsWeaponDrawn 9, KillSilent 9, SetCanDoCommand 9, AllowPCDialogue 8, GetCurrentPackage 8, GetSleepState 8, IsBleedingOut 8, IsInScene 8, PlayIdleAction 8, SetSubGraphFloatVariable 8, AttachAshPile 7, SetHasChargenSkeleton 7, StartCannibal 7, Dismount 6, GetCombatTarget 6, IsOnMount 6, IsSneaking 6, SetCriticalStage 6, WornHasKeyword 6, AllowBleedoutDialogue 5, ClearLookAt 5, DoCombatSpellApply 5, DrawWeapon 5, ResetHealthAndLimbs 5, SendAssaultAlarm 5, SetDoingFavor 5, SetLookAt 5, DispelSpell 4, GetKiller 4, GetLeveledActorBase 4, HasSpell 4, IsBeingRiddenBy 4, IsHostileToActor 4, MarkItemAsFavorite 4, GetCrimeFaction 3, GetFlyingState 3, IsAIEnabled 3, IsEquipped 3, IsGhost 3, IsTalking 3, SetRace 3, StartVampireFeed 3, DogDropItems 2, GetAllCombatTargets 2, GetEquippedItemType 2, GetFactionRank 2, IsChild 2, IsDetectedBy 2, IsDoingFavor 2, Resurrect 2, SetAllowFlying 2, SetCommandState 2, SetHeadTracking 2, SetNotShowOnStealthMeter 2, StartSneaking 2, AttemptAnimationSetSwitch 1, GetEquippedSpell 1, GetHighestRelationshipRank 1, GetRelationshipRank 1, HasMagicEffectWithKeyword 1, IsDismembered 1, IsFlying 1, IsInIronSights 1, IsSprinting 1, SetAvoidPlayer 1, SetForcedLandingMarker 1, SetOverrideVoiceType 1, SetRelationshipRank 1, StartFrenzyAttack 1, UnequipAll 1, WouldBeStealing 1. Never: CanFlyHere, ChangeHeadPart, ClearArrested, ClearExpressionOverride, ClearExtraArrows, DispelAllSpells, DogPlaceInMouth, EndDeferredKill, EquipSpell, GetBribeAmount, GetEquippedShield, GetForcedLandingMarker, GetGoldAmount, GetLightLevel, GetLowestRelationshipRank, GetNoBleedoutRecovery, GetPlayerControls, HasAssociation, HasFamilyRelationship, HasParentRelationship, IsAlarmed, IsAlerted, IsAllowedToFly, IsArrested, IsArrestingTarget, IsBeingRidden, IsBribed, IsCommandedActor, IsGuard, IsInKillMove, IsIntimidated, IsOverEncumbered, IsPlayerTeammate, IsPlayersLastRiddenHorse, IsRunning, IsSeatOccupied, IsTrespassing, ModFactionRank, PathToReference, SendTrespassAlarm, SetAlert, SetAttackActorOnSight, SetBribed, SetEyeTexture, SetIntimidated, SetPlayerControls, SetPlayerResistingArrest, SetVehicle, StartDeferredKill, TrapSoul, UnequipItemSlot, UnequipSpell, UnlockOwnedDoorsInCell, WillIntimidateSucceed, WouldRefuseCommand
- **Quest**: Stop 865, SetObjectiveDisplayed 572, SetObjectiveCompleted 463, CompleteAllObjectives 277, IsRunning 231, FailAllObjectives 203, Start 162, IsObjectiveDisplayed 158, IsObjectiveCompleted 102, SetObjectiveFailed 70, SetActive 35, CompleteQuest 30, UpdateCurrentInstanceGlobal 28, IsStageDone 13, IsCompleted 12, Reset 5, GetCurrentStageID 4, ResetSpeechChallenges 4, HasObjective 2, IsStopped 2, IsStopping 2, IsActive 1, IsStarting 1, SetCurrentStageID 1. Never: GetAlias, IsObjectiveFailed
- **Scene**: Start 703, GetOwningQuest 402, Stop 258, IsPlaying 81, ForceStart 8, Pause 8, IsActionComplete 2
- **GlobalVariable**: SetValue 974, GetValue 431
- **ScriptObject**: StartTimer 301, RegisterForRemoteEvent 252, RegisterForCustomEvent 167, StartTimerGameTime 126, RegisterForHitEvent 116, CancelTimer 113, RegisterForAnimationEvent 105, UnregisterForRemoteEvent 89, CancelTimerGameTime 67, UnregisterForAnimationEvent 57, SendCustomEvent 52, UnregisterForAllHitEvents 44, AddInventoryEventFilter 42, RegisterForDistanceLessThanEvent 26, UnregisterForAllEvents 23, UnregisterForCustomEvent 20, UnregisterForHitEvent 16, RegisterForDistanceGreaterThanEvent 13, UnregisterForDistanceEvents 13, RegisterForMenuOpenCloseEvent 9, UnregisterForAllRemoteEvents 9, UnregisterForMenuOpenCloseEvent 7, RegisterForMagicEffectApplyEvent 6, RemoveAllInventoryEventFilters 6, RemoveInventoryEventFilter 6, RegisterForPlayerSleep 5, RegisterForPlayerWait 5, RegisterForTrackedStatsEvent 5, IsBoundGameObjectAvailable 4, RegisterForDetectionLOSGain 4, RegisterForTutorialEvent 4, UnregisterForPlayerWait 4, RegisterForPlayerTeleport 3, UnregisterForLOS 3, UnregisterForPlayerSleep 3, RegisterForDetectionLOSLost 2, RegisterForLooksMenuEvent 2, RegisterForRadiationDamageEvent 2, UnregisterForTrackedStatsEvent 2, UnregisterForTutorialEvent 2, CallFunctionNoWait 1, RegisterForDirectLOSGain 1, RegisterForDirectLOSLost 1, UnregisterForLooksMenuEvent 1, UnregisterForMagicEffectApplyEvent 1, UnregisterForPlayerTeleport 1, UnregisterForRadiationDamageEvent 1. Never: CallFunction, CastAs, GetPropertyValue, SetPropertyValue, SetPropertyValueNoWait, UnregisterForAllCustomEvents, UnregisterForAllMagicEffectApplyEvents, UnregisterForAllMenuOpenCloseEvents, UnregisterForAllRadiationDamageEvents, UnregisterForAllTrackedStatsEvents
- **Utility**: Wait 601, RandomInt 201, RandomFloat 131, GetCurrentGameTime 40, GetCurrentRealTime 12, WaitMenuMode 10, IsInMenuMode 8. Never: CallGlobalFunction, CallGlobalFunctionNoWait, CaptureFrameRate, EndFrameRateCapture, EnterTestData, GameTimeToString, GetAverageFrameRate, GetBudgetCount, GetBudgetLimit, GetBudgetName, GetCurrentBudget, GetCurrentMemory, GetCurrentStackID, GetMaxFrameRate, GetMinFrameRate, OverBudget, PostStartUpTimes, SetINIBool, SetINIFloat, SetINIInt, SetINIString, StartFrameRateCapture, WaitGameTime
- **ReferenceAlias**: GetReference 483, ForceRefTo 181, Clear 99, ApplyToRef 4, RemoveFromRef 3
- **RefCollectionAlias**: GetCount 237, GetAt 148, AddRef 100, RemoveRef 80, RemoveAll 34, Find 20
- **Message**: Show 272, ShowAsHelpMessage 14, ClearHelpMessages 2, UnshowAsHelpMessage 2. Never: ResetHelpMessage
- **Sound**: Play 254, StopInstance 51, SetInstanceVolume 25, PlayAndWait 12
- **Alias**: GetOwningQuest 155. Never: StartObjectProfiling, StopObjectProfiling
- **LocationAlias**: GetLocation 136, ForceLocationTo 11, Clear 7
- **Faction**: SetEnemy 94, SetAlly 40, SetPlayerEnemy 39, GetFactionReaction 1, IsFactionInCrimeGroup 1, IsPlayerEnemy 1, SendAssaultAlarm 1. Never: CanPayCrimeGold, GetCrimeGold, GetCrimeGoldNonViolent, GetCrimeGoldViolent, GetInfamy, GetInfamyNonViolent, GetInfamyViolent, GetStolenItemValueCrime, GetStolenItemValueNoCrime, IsPlayerExpelled, ModCrimeGold, PlayerPayCrimeGold, SendPlayerToJail, SetCrimeGold, SetCrimeGoldViolent, SetPlayerExpelled
- **Location**: SetKeywordData 47, SetCleared 22, IsChild 20, IsLoaded 10, Reset 9, IsCleared 7, GetKeywordData 4, AddLinkedLocation 2, GetAllLinkedLocations 2, HasEverBeenCleared 2, RemoveLinkedLocation 2, GetRefTypeAliveCount 1, HasCommonParent 1. Never: GetRefTypeDeadCount, HasRefType, IsLinkedLocation
- **VisualEffect**: Stop 100, Play 34
- **ActorBase**: SetEssential 54, SetProtected 43, GetSex 15, GetDeadCount 10, SetInvulnerable 6, GetUniqueActor 5, IsUnique 5, IsProtected 4, GetLevelExact 1, GetRace 1, SetOutfit 1. Never: GetClass, GetGiftFilter, GetLevel, IsEssential, IsInvulnerable
- **MusicType**: Add 91, Remove 12
- **Keyword**: SendStoryEvent 60, SendStoryEventAndWait 23
- **InputEnableLayer**: Create 76, DisablePlayerControls 52, EnablePlayerControls 25, Delete 20, EnableFastTravel 19, EnableFighting 4, EnableMovement 4, EnableVATS 4, EnableSprinting 3, Reset 2, EnableCamSwitch 1, EnableLooking 1, EnableRunning 1, EnableSneaking 1, EnableZKey 1. Never: EnableActivate, EnableFavorites, EnableJournal, EnableJumping, EnableMenu, IsActivateEnabled, IsCamSwitchEnabled, IsFastTravelEnabled, IsFavoritesEnabled, IsFightingEnabled, IsJournalEnabled, IsJumpingEnabled, IsLookingEnabled, IsMenuEnabled, IsMovementEnabled, IsRunningEnabled, IsSneakingEnabled, IsSprintingEnabled, IsVATSEnabled, IsZKeyEnabled
- **Form**: HasKeyword 75, GetGoldValue 4. Never: GetFormID, HasKeywordInFormList, PlayerKnows, StartObjectProfiling, StopObjectProfiling
- **Spell**: Cast 70, RemoteCast 2. Never: IsHostile
- **ActiveMagicEffect**: GetTargetActor 44, Dispel 9, GetCasterActor 2, GetBaseObject 1. Never: StartObjectProfiling, StopObjectProfiling
- **FormList**: GetAt 25, GetSize 23, AddForm 19, Find 11, HasForm 11, RemoveAddedForm 9, Revert 3
- **Math**: Floor 23, abs 20, cos 12, sin 12, Ceiling 5, sqrt 4, atan 1, pow 1, tan 1. Never: DegreesToRadians, RadiansToDegrees, acos, asin
- **EffectShader**: Play 41, Stop 21
- **ImageSpaceModifier**: Apply 26, Remove 12, ApplyCrossFade 9, PopTo 7, RemoveCrossFade 6
- **Package**: GetOwningQuest 34. Never: GetTemplate
- **Weapon**: Fire 25, GetAmmo 3
- **Weather**: SetActive 11, ForceActive 9, ReleaseOverride 9, EnableAmbientParticles 2, GetClassification 1, GetCurrentWeather 1. Never: FindWeather, GetCurrentWeatherTransition, GetOutgoingWeather, GetSkyMode
- **Cell**: Reset 8, IsAttached 7, SetFactionOwner 4, EnableFastTravel 3, IsLoaded 3, IsInterior 1, SetActorOwner 1. Never: GetActorOwner, GetFactionOwner, SetFogColor, SetFogPlanes, SetFogPower, SetPublic
- **SoundCategorySnapshot**: Remove 8, Push 6
- **Debug**: Trace 4, TraceUser 4, OpenUserLog 3, MessageBox 1. Never: CenterOnCell, CenterOnCellAndWait, CloseUserLog, DumpAliasData, DumpEventRegistrations, EnableAI, EnableCollisions, EnableDetection, EnableMenus, GetConfigName, GetPlatformName, GetVersionNumber, Notification, PlayerMoveToAndWait, QuitGame, SetGodMode, ShowRefPosition, StartScriptProfiling, StartStackProfiling, StartStackRootProfiling, StopScriptProfiling, StopStackProfiling, StopStackRootProfiling, TraceFunction, TraceStack
- **LeveledItem**: AddForm 6. Never: Revert
- **EncounterZone**: Reset 5. Never: CountActors, GetActors
- **Terminal**: ShowOnPipboy 5
- **InstanceNamingRules**: MergeWith 2
- **Furniture**: GetAssociatedForm 1
- **MiscObject**: GetObjectComponentCount 1
- **Potion**: none. Never: IsHostile
- **ShaderParticleGeometry**: none. Never: Apply, Remove
- **SoundCategory**: none. Never: Mute, Pause, SetFrequency, SetVolume, UnMute, UnPause
- **MagicEffect**: none. Never: GetAssociatedSkill
- **Enchantment**: none. Never: IsHostile
- **Ingredient**: none. Never: IsHostile, LearnAllEffects, LearnEffect, LearnNextEffect
- **Scroll**: none. Never: Cast
- **LeveledActor**: none. Never: AddForm, Revert
- **LeveledSpell**: none. Never: AddForm, Revert
- **Activator**: none. Never: IsRadio
- **Topic**: none. Never: Add

## 3. What is there already

None of these rows was marked. Whoever takes the slice should add what the last column says, and then mark them.

| Original | Ours | Slice | What is missing for `ported` |
|---|---|---|---|
| `NativeFunction…<…>` (constructors, `MarshallAndDispatch`, `CallStub`) and `NF_util::NativeFunctionBase` | `f4_script::native::NativeFunction::into_native`, `NativeMethod::into_native`, `Native::call` | bridge | A test that calls the game's own `MarshallAndDispatch`, for each type of argument. See below for two differences |
| `TypeTraits<…>::QTypeInfo`, `ExtractFromVariable`, `GetFromStackFrame`, `ArrayWrapper`, `CreateVarFromValue…` | `f4_script::value::Argument::from_value`, `Answer::into_value`, `machine::convert` | bridge | The same |
| Warnings and errors of `CompiledScriptLoader` and `LinkerProcessor` | `f4_script::class::problem::LinkProblem` and `f4_script::class::link` | linked-rest | `classes_are_refused_for_the_same_reasons` names 35. About 30 more have texts that no test of ours names, among them those about groups of properties, order of members, and version |
| `ObjectTypeInfo::GetVariable`, `GetVariableInitialValue`, `HasProperty`, `HasStaticFunction`, `HasStateFunction`, `StructTypeInfo::GetVariable` and the like | `f4_script::class::Classes::variable`, `property`, `global`, `method`, `structure` | linked-rest | Used by all tests of `script_machine`. One should compare the answers directly, also for names that are missing |
| `UnlinkedTypes::InstructionStream::BuildLinkedStreamAndClearSelf`, `UnpackStream` and its functors | `f4_script::class::code::steps` | linked-rest | Nothing beyond `every_script_links`; to be looked at, as the steps are not packed here |
| `ObjectTypeInfo::CopyFromLinkedData`, `LinkedType`, the loops over properties, states and functions | `f4_script::class::link::Linker` (`convert…`, `check…`) | linked-rest | Limits on the number of variables and functions are left out on purpose (`CHANGES.md`) |
| `VirtualMachine::CreateObject`, `GetVariableValue`, `BindObject`, `FindBoundObject`, `CastToString` | `f4_script::machine::Machine::create`, `variable`, `bind`, `objects_on`, `machine::text` | objects | `bind` does not ask whether the thing is of the right kind, and nobody is told |
| `VirtualMachine::DispatchMethodCall`, `DispatchStaticCall` | `f4_script::machine::Machine::run` (`2-stacks`) | events | Calls that cannot begin, with their texts |
| `ErrorLogger::PostError<…>`, `IVirtualMachine::PostErrorToLogger<…>` | `Call::complain`, `Machine::take_log`, `Report::text` | profile | The line that stands before each message |
| Kinds of handles in `HandlePolicy` | `f4_script::handle::Handle::bits`, `from_bits` | objects | `numbers_are_those_of_saves` has them from the source. A save of the owner or the game's function would prove them |
| `BoundScript`, `FragmentSystem::Set…Fragment` | `f4_forms::script::Scripts`, `Fragments` | objects, fragments | `scripts_mean_the_same` compares what the game hands to these functions, but replaces them. What they then do with it, merging above all, is open |
| `st_Math_…`, `st_Utility_RandomInt`, `RandomFloat` | `f32` of `std`, `f4_core::random::Random::integer_between`, `between` | simple-forms | Registering them. The order of the limits has to be checked |

**Two differences in the layer between scripts and the game**, seen in the machine code:

1. **A function that takes a whole number without a sign gets 0 for a negative one.** In all 25 instances where the code of the argument stands in `MarshallAndDispatch` itself. `Argument` has only `i32`. At least 62 functions want this, such as `AddItem`, `PlaceAtMe` and `StartTimer`. A type of its own (`Count`, say) would do it, as scripts see an ordinary whole number.
2. **A thing of the wrong kind, or one that is gone, arrives as `None`.** `ExtractFromVariable` asks `HandlePolicy` whether the handle is of that kind and whether it is still there. `Argument for Option<Object<K>>` hands on any handle. For scripts it is the same if each function looks the thing up, but one that only asks "is there something" gives another answer. A method whose own object is gone is not called at all.

Besides these, functions of ObjectReference can be called on an item in an inventory (`RefrOrInventoryObj`), and some take such an item (`FormOrInventoryObj`). `Handle::Item` is there, a type for the argument is not.

## 4. What nobody needs

Nothing here was marked, as each is reached through a table of virtual functions or from something that is not ported yet. The slice in brackets should do it.

| What | Why | Slice |
|---|---|---|
| `VirtualMachine::ReloadType`, `CalculateFullReloadList`, `BuildReloadListFunctor`, `BuildChildReferenceFunctor`, `GameVM::ReloadScripts` | New versions of scripts while the game runs, for the console command `ReloadPapyrusScript`. A tool of whoever writes scripts. Can go if the owner does not want the command | objects, game-machine |
| `ObjectBindPolicy::GetBoundInfoSize`, `FillBoundInfoBuffer`, `GetBoundInfoSaveSize`, `WriteBoundInfo`, `WritePropertyValue`, `WriteSingleValue`, `WriteString`, `CalculatePropertySizeFunctor`, `GameScript::…::WriteExtraInfo` | The editor writes scripts into plugins with them. In the game only the table refers to them, and they call each other | objects |
| `GetUserFlags`, `GetDocString`, `HasUserFlag`, `GetUserFlagValue`, `…HasUserFlag`, `MergePropertyGroups`, `ConvertPropertyGroupData`, `PropertyGroupInfo` | Flags, comments and groups for the editor. But console commands print them (`PrintPapyrusObject`), and flags decide what is conditional: keep that one | linked-rest |
| `Utility`: `StartFrameRateCapture`, `EndFrameRateCapture`, `GetAverageFrameRate`, `GetMinFrameRate`, `GetMaxFrameRate`, `GetCurrentMemory`, `GetBudgetCount`, `GetCurrentBudget`, `GetBudgetLimit`, `GetBudgetName`, `OverBudget`, `EnterTestData`, `PostStartUpTimes`, `CaptureFrameRate` | Only for Bethesda's own tests. Each says in the log that it is not supported here, and returns. Port that one line, as a mod can call them | simple-forms |
| `Profiler` and the functions of `Debug` that start it | Times of scripts in a file. 45 rows. Nobody needs them to play; a function that is missing would put an error into the log | profile |
| `GameVM::Freeze`, `FreezeAndWait`, `IsFrozen`, `IsCompletelyFrozen`, `AllStacksFrozen`, `UpdateTasklets` | Stop other threads before a save. Here none runs between two calls of the machine (`2-stacks`) | save-machine, game-machine |
| `SavePatcher::PatchStackFrame` | Does nothing (3 bytes) | game-machine |
| `AutoPropGetFunction`, `AutoPropSetFunction`, `NativeFunctionStub`, `ScriptFunction`: getters | One interface for four kinds of functions. Here `Function` is one type with its fields | linked-rest |
| `StackIndexMap`, `VDescTable`, `BSBitWriter` | Packing of types and variables into memory | linked-rest |
| `GameScript::Store`, `CompiledScriptLoader::Clone`, `SetScriptStore`, `LinkerProcessor::Clone`, `SetLoader` | Opening files on several threads. `Surroundings::script` takes their place, above the archives | game-machine, linked-rest |
| Queues and locks of `BSTCommonLLMessageQueue`, `BSTLocklessQueue`, `BSTFreeList` | `std` | whichever uses them |
| `cipher_is_valid`, 0x1426e2110 | Filed here, but it belongs to Bethesda.net's library and encryption. `1-drops2` closes the 434 rows before it and not this one. Can be `dropped` once `bnet`, `bsplatform` and `CryptLibrary` are | none |

## 5. Slices in order

"KB" is machine code of the functions with work to do. "Functions for scripts" counts the ones that at least one script of the owner calls. A `2-…` under "Needs first" is a task with a brief, other names are slices of this note or of `notes/2-ai-map.md`.

**Three tasks began while this map was drawn**, and cover seven slices: `2-script-events` has 3 and 4, `2-script-saves` has 5 and 6, and `2-script-timers` has 9, 10 and 11. The names of files below are those of their briefs. Their rows are still listed here. What this map marked in them is only what the compiler made; none of the rows that they had changed by then is touched.

**What can run at the same time:**

- At once: **1, 2 and 16** share no file but `lib.rs`. 1 and 16 both want the new type for numbers without sign: let 1 add it, and 16 begin with classes that do not need it. 5 can begin as soon as `2-stacks` is merged.
- After 1: **3, 7** and **13**, side by side. 8 after 7. 6 after 3 and 5.
- After 3: **4**. Then **9, 10, 11, 12**, all four side by side, as each has files of its own and registers with the same few functions of 4.
- **13 to 22** share only the list that registers all classes. Each can be started when its needs are there, and left half done: one function of a class does not need the others. For those that need an unfinished part of the game, leave the function out and the row `todo`; then scripts get "Unbound native function" and go on.

Numbers that are in saves, for slices 7, 13, 14, 17, 21 and 22: the kinds of work that is put off. They were read from `GetFunctorType` in the executable.

| | |
|---|---|
| 0 to 9 | move to, move to own place in the editor, damage object, enable, disable, delete, set position, set angle, set kind of motion, delete without waiting |
| 10 to 19 | move to the package's place, set scale, drop object, ash pile, (14 is used by nobody), add or remove ragdoll, impulse, reset, send the player to jail, add item |
| 20 to 30 | resurrect, cast, cast a scroll, remove item, wait for the model, play a video, move to the nearest navmesh, clear destruction, wait for resources of a settlement, remove component, drop reference |

### A. The machine, in `f4-script` and `f4-save`

| # | Slice | Real | Left | KB | Functions for scripts | Scripts | Files of ours | Needs first |
|---:|---|---:|---:|---:|---:|---:|---|---|
| 1 | **What a call hands over** (`bridge`) | 172 | 727 | 52 |  |  | `f4-script: native.rs`, `value.rs` | 2-stacks |
| 2 | **Rest of loading and linking** (`linked-rest`) | 166 | 281 | 57 |  |  | `f4-script: class/` | nothing; best first |
| 3 | **Scripts come to things** (`objects`) | 193 | 322 | 73 |  |  | `f4-script: machine/binding.rs`; `f4-gameplay: scripts/binding.rs` | bridge, 2-extra-data |
| 4 | **Events** (`events`) | 166 | 224 | 58 | 9 of 15 | 437 | `f4-script: machine/events.rs`; `f4-gameplay: scripts/basic.rs` | objects |
| 5 | **Values of scripts in a save** (`save-values`) | 126 | 196 | 50 |  |  | `f4-save: scripts.rs`, `scripts/` | 2-stacks |
| 6 | **The whole machine in a save** (`save-machine`) | 80 | 174 | 51 |  |  | `f4-save: scripts.rs`; `f4-script: machine/saved.rs` | save-values, objects |

**1. What a call hands over.** Numbers, text, things, arrays and structs out of a script's variables and back. Most of it exists as `native_functions!`; the rows are its instances, one set for each signature. Missing: whole numbers that are not negative, the check that a thing is of the right kind and still there, and items in an inventory (see section 3).
- Proof: C1: `MarshallAndDispatch` of one function for each type of argument and result, with a stack that the game's own machine made, and a function of the test as callback. `script_machine/original.rs` has all that it needs.
- 0 functions stand alone.
- Longest: `NativeFunction11<>::MarshallAndDispatch` 888 bytes, `NativeFunction11<>::MarshallAndDispatch` 865 bytes, `NativeFunction9<>::MarshallAndDispatch` 768 bytes.
- Original files, with rows left: bgstesobjectrefrbindings 203, bgsactorbindings 160, bgsgamebindings 69, bgsscriptobjectbindings 44, bgsdebugbindings 17, bsscriptnativefunction 17, bgsutilitybindings 14, bgsbgslocationbindings 13, bgsbgsmessagebindings 11, bgsbgskeywordbindings 8.

**2. Rest of loading and linking.** What S1a left of its files: warnings of the loader and the linker, groups of properties, structs, numbers that stand for types, signatures of functions. Most is either there already or not needed (sections 3 and 4), so this is mostly reading and marking.
- Proof: C1: as `classes_are_refused_for_the_same_reasons`, with the 30 or so texts that no test names yet.
- 45 functions stand alone, such as `ObjectTypeInfo::GetVariableHash` 0x1426f42d0, `ObjectTypeInfo::ForEachPropertyGroup<>` 0x1426f8b60, `PropertyTypeInfo::PropertyTypeInfo` 0x1426f9fc0, `UnlinkedTypes::FunctionDebugInfo::FunctionDebugInfo` 0x142729f70, `UnlinkedTypes::BuildInstructionOffsetMapFunctor::operator` 0x14278f530.
- Longest: `ObjectTypeInfo::CopyFromLinkedData` 6,359 bytes, `ObjectTypeInfo::BindNativeFunction` 2,596 bytes, `CompiledScriptLoader::VerifyFunctionSignatures` 2,075 bytes.
- Original files, with rows left: bsscriptunlinkedtypes 59, bsscriptcompiledscriptloader 56, bsscriptobjecttypeinfo 46, bsscriptlinkerprocessor 39, bsscriptpropertytypeinfo 32, bsscriptstructtypeinfo 18, bsscriptinternalscriptfunction 14, bsscripttypeinfo 7, bsscriptinternalvdesctable 7, bsscriptivirtualmachine 2.

**3. Scripts come to things.** Which scripts a thing has, from its form, the form that it is based on and the save; their properties, filled and converted; `OnInit`; scripts of items in inventories; taking scripts away. And what a handle is: the kind, the form, and the number of an alias, effect or item in it.
- Proof: C1: `ObjectBindPolicy::GetBoundInfoImpl` merges scripts of plugins without a world. B: all 20,175 records of the owner with scripts. Properties that name references need stand-ins for `HandlePolicy`.
- 43 functions stand alone, such as `HandlePolicy::HandleSaveLoadRemap` 0x1412e4180, `ObjectBindPolicy::ClearAllBoundInfoImpl` 0x14131cff0, `BoundScript::SimpleValue::SimpleValue` 0x1426fd2f0, `BoundScript::SimpleValue::ConstructStruct` 0x1426fe470, `BoundScript::RemoveProperty` 0x1426ff170.
- Longest: `ConvertPropertyFunctor::ConvertSimpleValueToVar` 3,152 bytes, `VirtualMachine::InitObjectProperties` 2,861 bytes, `ObjectBindPolicy::GetBoundInfoImpl` 2,605 bytes.
- Original files, with rows left: bgsgamescriptobjectbindpolicy 70, bsscriptinternalvirtualmachine 65, bsscriptobjectbindpolicy 62, bgsgamescripthandlepolicy 60, bsscriptboundscript 57, bgsgamescriptinventoryobj 8.

**4. Events.** Sending an event to one object, all of a thing, or whoever registered for it (`RegisterForRemoteEvent`); events that scripts make up; calls by name; and the handler for 76 events that need no registration, from `OnActivate` to `OnWorkshopObjectRepaired`. Each event of it is one line in a table: name, whom it goes to, values.
- Proof: C1: `VirtualMachine::SendEvent` with objects of made-up classes: who is called in which order. `BasicEventHandler::ProcessEvent` with a made-up event of each kind needs a stand-in for the thing only.
- 17 functions stand alone, such as `BroadcastEventManager::DropAllRunningData` 0x1412e8980, `BroadcastEventManager::Unregister` 0x1412e8e60, `CustomEventHandler::UnregisterForCustomEvent` 0x141313570, `CustomEventRelay::RemoveRelay` 0x141313dd0, `VirtualMachine::RemoveEventRelay` 0x142735af0.
- Longest: `CustomEventRelay::Load` 1,901 bytes, `EventRelay::Load` 1,884 bytes, `VirtualMachine::SendEvent` 1,810 bytes.
- Original files, with rows left: bgsgamescriptbasiceventhandler 86, bgsgamescriptcustomeventhandler 59, bsscriptinternaleventrelay 23, bgsscriptobjectbindings 21, bsscriptinternalvirtualmachine 14, bgsgamescriptbroadcasteventmgr 12, bgsgamescriptargumenthelpers 9.

**5. Values of scripts in a save.** Tables of texts and types, variables, arrays, structs, objects, stacks with their frames. What happens if a script has changed since the save: a variable that is gone, one of another type, a function that differs.
- Proof: B: the owner's four saves, without unread bytes and written back alike. C1: each `Load…` on the same bytes, then the objects are compared.
- 19 functions stand alone, such as `ReadableStringTable::Clear` 0x14270e0b0, `ReadableStringTable::GetScrapPageArena` 0x14270e570, `WritableStringTable::AddToStringTable` 0x14270e710, `WritableStringTable::GetStringTable` 0x14270ea90, `ReadableTypeTable::GetSaveTypeInfo` 0x14270f340.
- Longest: `StackFrame::LoadFrame` 4,331 bytes, `Object::LoadObject` 2,234 bytes, `Variable::ReadVariable` 2,178 bytes.
- Original files, with rows left: bsscriptutilities 89, bsscriptobject 24, bsscriptvariable 22, bsscriptstack 22, bsscriptinternalcodetasklet 14, bsscriptarray 10, bsscriptstruct 8, bsscriptbytecode 4, bsscriptinternalifunccallquery 3.

**6. The whole machine in a save.** Order of all parts, queues, waits, stacks that stand still, event registrations; what is mended or dropped while loading; clearing everything.
- Proof: B and C1 as above: `VirtualMachine::SaveGame` after `LoadGame` of the owner's saves, by both machines.
- 10 functions stand alone, such as `VirtualMachine::SetLinkedCallback` 0x142731750, `VirtualMachine::IsCompletelyFrozen` 0x142732090, `VirtualMachine::UnregisterForLogEvent` 0x1427375f0, `VirtualMachine::UnregisterForStatsEvent` 0x1427376a0, `VirtualMachine::CleanupSave` 0x14273b250.
- Longest: `VirtualMachine::LoadObjectTable` 6,866 bytes, `VirtualMachine::DropAllRunningData` 3,640 bytes, `VirtualMachine::LoadGame` 3,531 bytes.
- Original files, with rows left: bsscriptinternalvirtualmachine 174.

### B. The game's side: when scripts run and what they hear

| # | Slice | Real | Left | KB | Functions for scripts | Scripts | Files of ours | Needs first |
|---:|---|---:|---:|---:|---:|---:|---|---|
| 7 | **The game's side of the machine** (`game-machine`) | 103 | 161 | 29 |  |  | `f4-gameplay: scripts.rs`, `scripts/later.rs` | bridge, 2-stacks |
| 8 | **What scripts write into logs** (`profile`) | 92 | 142 | 34 | 4 of 29 | 8 | `f4-script: report.rs`; `f4-gameplay: scripts/debug.rs` | game-machine |
| 9 | **Events of time and place** (`events-time`) | 179 | 265 | 48 | 20 of 21 | 446 | `f4-script: timers.rs`, `registrations.rs` | events |
| 10 | **Events of fights and items** (`events-fight`) | 138 | 220 | 39 | 10 of 12 | 159 | `f4-script: registrations/hit.rs`, `registrations/inventory.rs` | events, 2-magic |
| 11 | **Waiting for something** (`callbacks`) | 149 | 215 | 58 | 8 of 9 | 119 | `f4-script: registrations/` for who waits; `f4-gameplay: scripts/callback.rs` for what ends | events, 2-behavior-graph |
| 12 | **Pieces of scripts in quests and scenes** (`fragments`) | 88 | 156 | 38 |  |  | `f4-gameplay: scripts/fragment.rs`, `scripts/story.rs` | events, 2-quests |

**7. The game's side of the machine.** Time for scripts while menus are open, calls that the game makes into scripts, freezing for a save, and work that is put off until drawing is done: 30 kinds of it, such as "move there" or "add that item", with numbers that are in saves (section 5). For us these are requests in `Engine`.
- Proof: C1 for the numbers and bytes of each kind; the order of the queue with kinds that only count.
- 15 functions stand alone, such as `GameVM::IsVMFrozen` 0x141371dc0, `GameVM::ProcessEvent` 0x141373570, `GameVM::GetCurrentVMMenuModeTime` 0x141374ed0, `BSMemStorageAllocated<>::BSMemStorageAllocated<>` 0x14137c3f0.
- Longest: `GameVM::GameVM` 2,718 bytes, `GameVM::LoadGameImpl` 1,550 bytes, `GameVM::ReloadScripts` 1,345 bytes.
- Original files, with rows left: bgsgamevm 137, bgsgamescriptstore 16, bgsgamescriptdelayfunctor 7, bgsgamescriptsavepatcher 1.

**8. What scripts write into logs.** Logs of scripts and of users, the class Debug, traces of stacks, measuring scripts.
- Proof: C1: `ErrorLogger` and `FormatError` give the same lines. Files by comparing text.
- 4 functions stand alone, such as `Profiler::IsGlobalProfiling` 0x141342760, `Profiler::RegisterStackRootForProfile` 0x141342cf0, `Profiler::UnregisterStackRootForProfile` 0x141342e30, `GameVM::Freeze` 0x141373230.
- Longest: `BindDebugToScript` 5,472 bytes, `FormatError` 977 bytes, `GameVM::DumpPersistenceInformationToLog` 930 bytes.
- Original files, with rows left: bgsgamescriptprofiler 45, bgsdebugbindings 44, bgsgamevm 21, bsscripterrorlogger 18, bsscriptinternalvirtualmachine 11, bgsgamescriptlogger 3.

**9. Events of time and place.** Timers in real and in game time, distances between two things, who sees whom, sleep, waiting, teleporting, statistics that reach a number. With their part of a save.
- Proof: C1: `TimerEventHandler` can be made alone, and takes time as a number: the same timers end in the same order. Distances with stand-ins for two places.
- 25 functions stand alone, such as `LOSEventHandler::UnregisterForLOSEvents` 0x1413309d0, `LOSEventHandler::HandleChanged` 0x141330c50, `TimerEventHandler::CancelTimer` 0x14146de50, `TimerEventHandler::CancelAllGameTimeTimers` 0x14146e360, `TrackedStatsEventHandler::DropAllRunningData` 0x141474a30.
- Longest: `TimerEventHandler::SaveGame` 1,188 bytes, `TimerEventHandler::LoadGame` 960 bytes, `TimerEventHandler::LoadTimer` 853 bytes.
- Original files, with rows left: bgsgamescripttimereventhandler 66, bgsgamescriptloseventhandler 52, bgsgamescripttrackedstatseventhandler 41, bgsgamescriptdistanceeventhandler 36, bgsscriptobjectbindings 23, bgsgamescriptsleepeventhandler 16, bgsgamescriptwaiteventhandler 15, bgsgamescriptteleporteventhandler 12, bgsgamescriptutils 4.

**10. Events of fights and items.** Hits, magic effects and radiation with their filters, items that come and go with theirs, equipping, holotapes.
- Proof: C1: filters are functions of a few forms: register the same ones in both, and send the same hits.
- 31 functions stand alone, such as `CombatEventHandler::DropAllRunningData` 0x1412ea6e0, `CombatEventHandler::ForceReleaseObject` 0x1412ebea0, `MagicEffectApplyFilterSet::AddFilter` 0x1412eda80, `GetFromMapCallAndClear<>` 0x1412f8790, `GetFromMapCallAndClear<>` 0x1412f9370.
- Longest: `InventoryEventHandler::ProcessEvent` 1,851 bytes, `InventoryEventHandler::ProcessEvent` 1,235 bytes, `InventoryEventHandler::ProcessEvent` 1,150 bytes.
- Original files, with rows left: bgsgamescriptcombateventhandler 164, bgsgamescriptinventoryeventhandler 44, bgsscriptobjectbindings 12.

**11. Waiting for something.** Events of animations, menus and the tutorial; scripts that wait until a sound, a walk, a quest or an animation has ended.
- Proof: C1: register, send, and count calls. The end of a sound or a walk comes from a stand-in.
- 13 functions stand alone, such as `CallbackList::AddLatent` 0x1412d1940, `MenuEventHandler::DropAllRunningData` 0x141336910, `MenuEventHandler::UnregisterForMenuOpenCloseEvent` 0x141337010, `MenuEventHandler::RegisterForLooksMenuEvent` 0x1413371c0, `MenuEventHandler::UnregisterForLooksMenuEvent` 0x141337270.
- Longest: `BindScriptObjectToScript` 9,823 bytes, `QuestCallbackMgr::LoadGame` 1,997 bytes, `CallbackList::Load` 1,401 bytes.
- Original files, with rows left: bgsgamescriptanimcallbackmgr 75, bgsgamescriptmenueventhandler 55, bgsgamescriptquestcallbackmgr 46, bgsgamescriptpathingcallbackmgr 16, bgsgamescriptsoundcallbackmgr 13, bgsscriptobjectbindings 10.

**12. Pieces of scripts in quests and scenes.** Which function belongs to a stage, a scene's phase, a line, a package, a perk or a terminal, and calling it; 37 events of the story manager with their values.
- Proof: B: `f4_forms::script::Fragments` has them already, compared with the game. C1: `TranslateAndDispatchStoryEvent` for each of the 37.
- 17 functions stand alone, such as `FragmentSystem::SetTopicInfoBeginFragment` 0x1412d5280, `FragmentSystem::SetPackageBeginFragment` 0x1412d6fd0, `FragmentSystem::SetPackageChangeFragment` 0x1412d72b0, `FragmentSystem::GetFragmentBoundInfo` 0x1412d84d0, `FragmentSystem::GetOrCreateTopicInfoFragments` 0x1412d89e0.
- Longest: `TranslateAndDispatchStoryEvent` 8,415 bytes, `FragmentSystem::SetQuestFragment` 985 bytes, `FragmentEventHandler::ProcessEvent` 942 bytes.
- Original files, with rows left: bgsgamescriptutils 65, bgsgamescriptfragmentsystem 52, bgsgamescriptfragmenteventhandler 39.

### C. Functions that scripts call, by how many scripts need them

| # | Slice | Real | Left | KB | Functions for scripts | Scripts | Files of ours | Needs first |
|---:|---|---:|---:|---:|---:|---:|---|---|
| 13 | **A thing and what it says** (`ref-state`) | 71 | 175 | 15 | 45 of 52 | 1,424 | `f4-gameplay: scripts/reference.rs`, `scripts/reference/links.rs`, `scripts/reference/values.rs` | bridge, objects, 2-extra-data |
| 14 | **A thing and where it is** (`ref-places`) | 91 | 134 | 51 | 55 of 60 | 1,917 | `f4-gameplay: scripts/reference/place.rs`, `scripts/reference/make.rs` | game-machine, 2-cells, 2-places |
| 15 | **Quests, aliases, locations, factions** (`quests`) | 75 | 144 | 29 | 81 of 110 | 2,885 | `f4-gameplay: scripts/quest.rs`, `alias.rs`, `location.rs`, `faction.rs`, `actor_base.rs` | fragments, 2-quests, 2-ai-crime |
| 16 | **Small classes** (`simple-forms`) | 88 | 177 | 27 | 39 of 82 | 3,937 | `f4-gameplay: scripts/` one file for each | bridge |
| 17 | **A thing and its items** (`ref-items`) | 71 | 100 | 21 | 29 of 33 | 773 | `f4-gameplay: scripts/reference/items.rs`, `scripts/reference/owner.rs` | game-machine, 2-extra-data, 2-weapons-made |
| 18 | **What somebody does** (`actor-doing`) | 78 | 115 | 14 | 75 of 100 | 1,203 | `f4-gameplay: scripts/actor/mind.rs`, `scripts/actor/worn.rs`, `scripts/actor/look.rs` | 2-ai-map: choose-package, equipment, weapon-in-hand, faces |
| 19 | **Who somebody is** (`actor-who`) | 56 | 107 | 28 | 49 of 79 | 744 | `f4-gameplay: scripts/actor.rs`, `scripts/actor/life.rs`, `scripts/actor/relations.rs` | 2-ai-values, 2-ai-crime, 2-ai-map: life |
| 20 | **Player, screen and controls** (`game`) | 74 | 161 | 29 | 73 of 139 | 1,810 | `f4-gameplay: scripts/game.rs`, `scripts/controls.rs`; some in `f4-ui` | 2-input, 2-statistics, 2-progress, 2-camera |
| 21 | **A thing that moves, sounds or belongs to a workshop** (`ref-machines`) | 82 | 113 | 21 | 57 of 70 | 615 | `f4-gameplay: scripts/reference/motion.rs`, `scripts/reference/radio.rs`, `scripts/reference/workshop.rs` | ref-places, 2-settlements, 2-animations, 2-mixer, Havok bodies |
| 22 | **World, sound and magic** (`world-magic`) | 55 | 117 | 18 | 36 of 65 | 615 | `f4-gameplay: scripts/cell.rs`, `weather.rs`, `sound.rs`, `spell.rs`, `effect.rs`, … | 2-magic, 2-mixer, 2-cells |

**13. A thing and what it says.** Activate, open, lock, values, keywords, links to other things, searching around. The functions that scripts call most.
- Proof: C1: most read or write one piece of extra data of a made-up reference, with the game's own `ExtraDataList`.
- 10 functions stand alone, such as `mem_ObjectReference_CountActorsLinkedToMe` 0x141404100, `mem_ObjectReference_CountRefsLinkedToMe` 0x1414041b0, `BGSInventoryList::ForEach<>` 0x14141c760.
- Longest: `mem_ObjectReference_FindAllReferencesOfType` 807 bytes, `mem_ObjectReference_FindAllReferencesWithKeyword` 791 bytes, `mem_ObjectReference_DamageValue` 764 bytes.
- Original files, with rows left: bgstesobjectrefrbindings 175.

**14. A thing and where it is.** Enable, disable, delete, move, place at, turn, scale, glide along a curve, loaded or not, cells and locations. 21.5 of the 52 KB only register the 215 functions of ObjectReference.
- Proof: C1 for positions, angles and distances, and for what is queued. The rest: D, with a list of calls and where things end up.
- 0 functions stand alone.
- Longest: `BindTESObjectREFRToScript` 21,510 bytes, `PlaceAtMeHelper` 2,224 bytes, `latentMem_ObjectReference_MoveToNode` 1,331 bytes.
- Original files, with rows left: bgstesobjectrefrbindings 134.

**15. Quests, aliases, locations, factions.** Classes Quest, Scene, Message, Faction, Location, ActorBase, and all kinds of Alias. Thin: nearly all call one function of the form.
- Proof: C1: quests of the owner's plugins can be loaded; start, objectives and stages with the same calls.
- 0 functions stand alone.
- Longest: `BindTESQuestToScript` 4,330 bytes, `BindTESFactionToScript` 3,634 bytes, `BindTESNPCToScript` 2,817 bytes.
- Original files, with rows left: bgstesfactionbindings 35, bgstesquestbindings 29, bgsbgslocationbindings 18, bgstesnpcbindings 18, bgsbgsscenebindings 9, bgsbgsmessagebindings 8, bgsbgsrefaliasbindings 8, bgsbgsrefcollectionaliasbindings 8, bgsbgslocaliasbindings 6, bgsbgsbasealiasbindings 5.

**16. Small classes.** Math, Utility, GlobalVariable, Form, FormList, leveled lists, Keyword, TopicInfo, Package, Terminal, EncounterZone and others. Good to begin with, as most need only forms and a few values that can change.
- Proof: C1: each function with plain values; `Math` bit for bit but for the C library.
- 2 functions stand alone.
- Longest: `BindUtilityToScript` 5,272 bytes, `BindMathToScript` 2,828 bytes, `BindTESFormToScript` 1,193 bytes.
- Original files, with rows left: bgsutilitybindings 32, bgsmathbindings 14, bgstesformbindings 11, bgslistformbindings 9, bgsbgsencounterzonebindings 8, bgsbgsinstancenamingrulesbindings 5, bgsbgskeywordbindings 5, bgsbgsterminalbindings 5, bgsallgamebindings 5, bgstespackagebindings 5.

**17. A thing and its items.** Add, remove, drop, count, components, modifications, who owns what.
- Proof: C1: containers of the owner's plugins without a world: the same list after the same calls.
- 5 functions stand alone, such as `TESContainer::ForEachContainerObject<>` 0x14141d0e0, `TESContainer::ForEachContainerObject<>` 0x14141d440, `TESContainer::ForEachContainerObject<>` 0x14141d560.
- Longest: `RemoveNonRefItem` 2,126 bytes, `AddItemFunctor::operator` 899 bytes, `DropRefIfNecessary` 800 bytes.
- Original files, with rows left: bgstesobjectrefrbindings 100.

**18. What somebody does.** Packages, fights, seats, equipment, spells, idles, faces.
- Proof: Functions of one call each: compare which function of the actor is called with what (C1, `Game::replace`). What it does belongs to the AI.
- 2 functions stand alone, such as `TESContainer::ForEachContainerObject<>` 0x141393b40.
- Longest: `mem_Actor_UnequipItem` 774 bytes, `mem_Actor_MarkItemAsFavorite` 729 bytes, `mem_Actor_StartCombat` 517 bytes.
- Original files, with rows left: bgsactorbindings 115.

**19. Who somebody is.** Level, race, factions, relationships, perks, essential, dead, teammate, arrested. 17.7 of the 28 KB only register the 179 functions of Actor.
- Proof: As above. Ranks and relationships with the owner's people.
- 2 functions stand alone, such as `BGSEquipSlot::ForEachBaseSlot<>` 0x141393a70.
- Longest: `BindActorToScript` 17,705 bytes, `AttachAshPileFunctor::operator` 1,636 bytes, `mem_Actor_AttachAshPile` 804 bytes.
- Original files, with rows left: bgsactorbindings 107.

**20. Player, screen and controls.** Classes Game and InputEnableLayer: the player, finding things, settings, menus to open, cameras, and layers that forbid controls. 19 of the 29 KB only register.
- Proof: C1: layers are bits that several owners set, a small machine of their own (`bsdevices`). Finding things: the same random numbers.
- 1 functions stand alone, such as `PlayBinkFunctor::PlayBinkFunctor` 0x1413c9690.
- Longest: `BindGameToScript` 13,468 bytes, `BindBSInputEnableLayerToScript` 5,520 bytes, `Game_GetPlayerFollowers` 628 bytes.
- Original files, with rows left: bgsgamebindings 122, bgsinputenablelayerbindings 39.

**21. A thing that moves, sounds or belongs to a workshop.** Animations and their variables, impulses, ragdolls, destruction, traps, radio, `Say`, conveyor belts, power and settlements.
- Proof: C1 for bytes of what is queued and for values. Otherwise D.
- 0 functions stand alone.
- Longest: `latentMem_ObjectReference_PlaySyncedAnimationAndWaitSS` 897 bytes, `SayTopic` 841 bytes, `latentMem_ObjectReference_ApplyHavokImpulse` 665 bytes.
- Original files, with rows left: bgstesobjectrefrbindings 113.

**22. World, sound and magic.** Classes Cell, Weather, Sound, SoundCategory, MusicType, EffectShader, VisualEffect, ImageSpaceModifier, Spell, Scroll, Ingredient, ActiveMagicEffect and the like.
- Proof: One call each, as `actor-doing`.
- 2 functions stand alone, such as `mem_Cell_SetFogColor` 0x1413f7c80, `mem_Cell_SetFogPlanes` 0x1413f7d20.
- Longest: `BindTESObjectCELLToScript` 1,996 bytes, `BindTESWeatherToScript` 1,610 bytes, `BindBGSSoundCategoryToScript` 1,010 bytes.
- Original files, with rows left: bgstesobjectcellbindings 15, bgsspellitembindings 14, bgstesweatherbindings 12, bgsscrollitembindings 11, bgsactiveeffectbindings 8, bgsbgssoundcategorybindings 8, bgstesimagespacemodifierbindings 7, bgsbgssounddescriptorformbindings 7, bgsingredientitembindings 6, bgsbgssoundcategorysnapshotbindings 4.


## 6. Rules for the ledger

The rules of `notes/2-ai-map.md` served as the model, but their scripts were not kept, so these were written anew and are stricter in places. They look at the machine code of each function, together with the real name from the program database. A name alone never closes a row.

| Rule | Status | Rows | Covers |
|---|---|---:|---|
| copy | `merged` | 563 | From the same line of the original source, or without a line the same member of the same template, and the same code: all instructions, registers, numbers and data, and what they call has the same code again, as deep as it goes |
| types | `merged` | 797 | As above, but it may call the same member of the same template made for other types, and use another table of virtual functions. That member has a row of its own. Mostly `MarshallAndDispatch` and `CallStub` |
| delete | `generated` | 906 | "Deleting destructors": call destructors, count down references and free memory, nothing else |
| destroy | `generated` | 62 | Destructors that only call others, count down references, free memory, and set zeros in the object itself |
| exit | `generated` | 264 | What is handed to `atexit`, with the same conditions. It may also take a factory of slice 7 off its list, as the program ends |
| start | `generated` | 247 | Start-up code that only makes an empty list, a lock or a name |
| constant | `generated` | 21 | Copies of start-up code from headers that an earlier rule of `DECISIONS.md` closed in other files: same code, same name but for the file |
| callback | `generated` | 604 | What `std::function` needs around a function of ours: copy, move, delete, and a jump to it. That function has a row |
| message | `generated` | 131 | `GetErrorMsg` that keeps the text of an error, if another function writes it. That function has a row, and for 35 it is `ported` |
| container | `generated` | 433 | Members of arrays, hash tables, arenas and smart pointers that add, remove, look up, copy, grow or clear. Without functions given by the caller, without writing a number that is not zero, and calling nothing but the like |
| nothing | `generated` | 412 | `NativeFunction…::HasStub` ("is there a function?", four instructions, all the same), and the function of hash tables that does nothing |
| create | `generated` | 24 | Factories of slice 7: allocate, and write zeros |

A `merged` row names one that is still `todo`. Whoever ports that one ports all its copies. `tools/checking/merged.py` compared all 1,360 pairs on its own: each has the same instructions.

**What stays `todo` although it looks the same:**

- Constructors of `NativeFunction…` that differ in the types of values or the number of a kind of form (229), and the `GetFunctorType` of 30 kinds of work that is put off, with the start-up code and destructors of their factories where these register a number.
- Members that walk through a container with a function of the caller (`ForEach`, `ConditionalRemove`, `KillTable`): it is often inlined, and is the work.
- Destructors and clearing that take objects out of a list, release scripts or write into other objects.
- The names of events that `start` closed are constants to write where they are used. What is sent with them is in the handlers, which are all open.

### How the rules were checked

For each rule 50 random rows were drawn and read, all calls and every write to memory, and for copies each difference to the other function; then another 50 after the rule was final. `create` and `constant` have fewer rows, and all were read. **No wrong row was found in any sample.** What changed between the two:

| Rule | Change | Then |
|---|---|---|
| container | It left out tables that count references of script objects or work out the number of a key, as those calls were not on the list. 88 more rows | New second sample |
| copy, types | `container` and `message` took rows from them | New second sample of both |
| message | Added last | Both samples from the final rows |

**Limits.** "The same line" relies on the lines in the decompilation. A destructor says nothing about those it calls, which have rows of their own. Unnamed functions are only closed by `exit`, `start`, `constant` and `copy`.

### Samples

Addresses without the leading `0x`. For each rule the first sample, and the one drawn after the rule was final. For `delete`, `destroy`, `exit`, `start`, `callback` and `nothing` the rule was the same for both.

**copy**, 563 rows

- first: 1412c74f0 1412d3dd0 1412e0010 1412e0db0 1412e11a0 1412e1440 141303b50 14132e470 141333070 1413398d0 141345920 141348280 141352a30 141385390 1413918e0 1413947a0 141394c20 14139b910 14139cf20 14139e1b0 14139e420 14139e5c0 1413abc70 1413b2280 1413bc170 1413bf6f0 1413c6270 1413cf240 1413e2330 1413e9490 141418e70 1414191b0 1414374d0 141450240 141456100 141461850 141461d00 141476390 14147a390 1426ead00 14270cbe0 1427176b0 142725820 1427260a0 1427266d0 14272f230 142767ab0 142769570 14276ae70 142797630
- final: 1412dd0d0 1412df8a0 1412e11a0 1412e1440 1412e7e40 1412f1a00 141304820 141305890 14133b160 141353330 141354710 1413547e0 1413658d0 141365a30 141366990 141394050 14139d3c0 14139eb80 1413a51c0 1413a6e20 1413b2280 1413b22b0 1413b61a0 1413c73a0 1413e8020 1413f5770 141417380 141418cd0 1414459c0 141445b80 141446dd0 141448450 141448d80 1414501b0 141461330 141461a90 1414762f0 14147c8b0 142717330 142717400 142717950 142717b60 142725640 1427279b0 14272f0e0 142768a70 14276afc0 14276b990 1427905a0 142798bf0

**types**, 797 rows

- first: 1412d9500 1412daa00 1412e1620 1412e1860 1412e1a10 1412e8730 14130d210 14133b490 1413490e0 141352f40 14136c5f0 1413a35d0 1413a7fb0 1413aa420 1413ad890 1413ada70 1413adc00 1413b2a00 1413b4620 1413cdc70 1413d4c90 1413ebb70 1413ec980 1413ed4b0 1413f2000 1413f3e50 1413f6850 1413f7090 1413f7210 1413fa670 141422510 141423ab0 141432b80 141434e60 141436a90 141439090 14143d050 14143e340 141440a00 141440c40 14144c710 14144cd30 14144f5f0 141472310 1426eb960 142755640 142755740 142756d60 142765050 142796e30
- final: 1412e1980 1412f2050 1412f9e80 1413060a0 14133a400 14133eac0 141395ab0 1413a0dc0 1413a10f0 1413a1500 1413a1790 1413a1970 1413a1a10 1413a1e10 1413aa480 1413ae5e0 1413b0560 1413b4120 1413b7030 1413ce130 1413d29f0 1413d41c0 1413e8a10 1413e8cd0 1413e98b0 1413eca40 1413ed510 1413ef860 1413f2830 1413f3eb0 1413f6c90 1413f8e20 1413f90a0 1413fb350 141425930 1414271a0 1414272c0 141432930 141434530 141436e10 141439570 14143d0b0 14143e8f0 14143e990 141440910 14144c980 14144cc90 14144e800 142714ed0 14272f810

**delete**, 906 rows

- first: 1412c8610 1412d1360 141300a50 141300e10 141300f60 141301020 14130fea0 14132e100 141335050 14133dac0 141357280 141385a60 141399c60 141399ea0 14139a140 14139ab60 14139af80 1413b4060 1413ca7f0 1413ca8b0 1413d2790 1413e13b0 1413e17c0 1413e8740 1413ec4d0 1413ec650 1413f30f0 1413f96d0 14142d530 14142eb80 14142f0c0 14142f540 14142fb40 1414303e0 141430a40 141431b20 141431c20 14144e3a0 1414554c0 141468370 141468500 141469040 141469090 141469130 141469220 141478ab0 141480e00 14272b510 14272ba50 1427983a0
- final: 141300d30 141300ef0 1413011c0 14130fc70 14132ddd0 14132dfb0 14136b8d0 14136bab0 14137faa0 14137fd70 14137fdc0 141399ae0 14139a200 14139a3e0 14139a9e0 14139b040 1413b0370 1413b40c0 1413b6a00 1413ca0d0 1413ca1f0 1413ca4f0 1413ca850 1413d4320 1413e1410 1413e1710 1413ec470 1413f0ea0 14142e1c0 14142e460 14142eac0 14142f1e0 14142f7e0 141430020 141430980 1414309e0 1414315b0 141448820 14144bdb0 141468410 141468820 1426e9ba0 1426fcdf0 14272b510 14272bb30 14272bd60 14275fdd0 1427616f0 142792600 1427acea0

**destroy**, 62 rows

- first: 1412cfc70 1412d0220 1412d48a0 1412dc010 1412dc7f0 1412dc8d0 14131baf0 141323910 14132db50 141334a40 141346810 14134f6d0 14134f750 14134fb90 141353a70 14137df50 14137dff0 14137e050 141399330 141399880 141472520 141478700 14147e0b0 1426e2140 1426e2160 1426fa190 1426fa200 1426fcf30 1426fcf50 1426fcf70 1426fcfb0 1426fcfd0 1426fcff0 1427089f0 14270a220 14270c150 14270dc70 14270fa30 14272aa60 14272ac20 14272ada0 14272ae30 14275abe0 14275b0c0 14275baa0 14275c900 14275cca0 142791980 142791dd0 142794390
- final: 1412cfc70 1412d0220 1412d45e0 1412d48a0 1412dc010 1412dc1a0 1412dc8d0 14131baf0 141323910 14132db50 141334a40 141346810 14134f6d0 14134fb90 141353a70 14137df50 14137dfb0 14137e050 14137e270 141399330 141399880 14142ca10 141472520 141478700 14147e0b0 1426edab0 1426fa190 1426fa200 1426fcdc0 1426fcf50 1426fcf70 1426fcfb0 1426fcfd0 1427089f0 14270a220 14270c150 14270dc70 14270fa30 14272aa60 14272ada0 14272ae30 14275abe0 14275b0c0 14275baa0 14275c900 14275cc00 14275cca0 142791dd0 142794390 1427ac9f0

**exit**, 264 rows

- first: 142bf6e30 142bf71e0 142bf72e0 142bf72f0 142bf7300 142bf7710 142bf77c0 142bf7920 142bf7d10 142bf7d20 142bf7d40 142bf7d50 142bf7d60 142bf7de0 142bf8520 142bfaa20 142bfaa80 142bfac10 142bfac40 142bfacd0 142bfb510 142bfb530 142bfb5d0 142bfb5f0 142bfb630 142bfb680 142bfb6b0 142bfb6e0 142bfb780 142bfb7c0 142bfb870 142bfb900 142bfb930 142bfb990 142bfb9a0 142bfbda0 142c06010 142c061c0 142c06b70 142c06de0 142c07520 142c075a0 142c075c0 142c07640 142c076c0 142c07750 142c077c0 142c077f0 142c079e0 142c07e30
- final: 142bf72f0 142bf7300 142bf7320 142bf75c0 142bf77e0 142bf7a30 142bf7c20 142bf7c40 142bf7c50 142bf7c60 142bf7c70 142bf7c80 142bf7d50 142bf7d60 142bf7de0 142bf8520 142bf9480 142bf9c50 142bfa950 142bfa9b0 142bfaa20 142bfaab0 142bfac40 142bfacd0 142bfb520 142bfb580 142bfb610 142bfb630 142bfb670 142bfb6c0 142bfb700 142bfb750 142bfb7e0 142bfb840 142bfb8f0 142bfb990 142bfb9a0 142c06b70 142c06e60 142c06f60 142c06fb0 142c074e0 142c07570 142c075a0 142c075c0 142c076a0 142c076e0 142c07740 142c07830 142c079a0

**start**, 247 rows

- first: 142ad23c0 142ad2800 142ad2ca0 142ad2eb0 142ad2ee0 142ad3680 142ad3800 142ad3b20 142ad4080 142ad4200 142ad4d70 142ad4dd0 142ad4e00 142ad4e60 142ad4fb0 142ad5040 142adb610 142addc70 142addcd0 142adde80 142addee0 142addfa0 142addfd0 142ade0c0 142ade180 142ade1e0 142ade390 142ade420 142ade570 142ade690 142ade750 142adf300 142b46760 142b468b0 142b46ae0 142b46b50 142b46e30 142b46e70 142b46ea0 142b46ff0 142b470d0 142b47de0 142b47e40 142b47fc0 142b48110 142b482c0 142b483e0 142b48410 142b48af0 142b48b20
- final: 142ad2eb0 142ad2ee0 142ad2f40 142ad3030 142ad3770 142ad37d0 142ad4b00 142ad4b60 142ad4b90 142ad4bf0 142ad4da0 142ad4e90 142ad4ec0 142ad4f80 142ad5040 142ad5b10 142adb610 142adbe40 142addb80 142addbb0 142addc10 142addc70 142addd00 142adde80 142addee0 142addf70 142ade090 142ade240 142ade2a0 142ade360 142ade450 142ade510 142ade600 142ade750 142adeda0 142b45a10 142b465b0 142b46b50 142b46c90 142b47050 142b470d0 142b47c00 142b47e40 142b47ff0 142b48020 142b48080 142b48260 142b48350 142b48af0 142b48ed0

**callback**, 604 rows

- first: 1412d4320 1413064f0 141306970 141306a70 141306ad0 141306bf0 141310e70 1413114d0 141311620 141311720 141311df0 141311e20 14132f060 14133f820 141355640 14136cd70 14136d1d0 14136d3a0 14136d560 14136d910 14136d9d0 14136da90 14136e240 14136e2f0 14136e7b0 14136e820 14136e890 14136f1b0 14136f870 14136f940 1414454a0 1414455a0 141445ab0 141456e20 141457080 1414699d0 141469c50 141469fd0 14146a150 14146a510 14146a5e0 14146a920 14146aa10 14146ac90 14146b010 14146b390 14147f380 141481160 141481270 142709960
- final: 141306a50 141306a90 141306ed0 141310bd0 141311430 1413114a0 14132f170 14132f8f0 141335f30 1413360a0 141336230 14133f420 14133f590 14133f5f0 14133f6f0 14136cf50 14136d9d0 14136dbb0 14136e0f0 14136e1b0 14136e310 14136eb90 14136f250 14136f5e0 141383fd0 1413842c0 1413842d0 141384350 1413843e0 1413e5640 141445520 141445be0 141445cd0 141456d20 141457090 1414698d0 141469f70 141469fd0 14146a530 14146a570 14146ad90 14146b110 14146b190 14146b2b0 14146b360 14146b370 14147a090 14147f4c0 1426eea10 142709eb0

**message**, 131 rows

- first: 1412d27f0 1412ea180 141302af0 14131a2c0 141325760 1413257e0 141335810 141381d70 141381df0 141381e70 141381ef0 141381f70 1413e3330 141473860 141473b30 14270c9b0 14270ca30 142716c50 142716d80 14272cc40 14272cf80 14272d100 14272d200 14272d280 14272d650 14272d800 142765690 142765710 142765bc0 142765cc0 1427668e0 1427851d0 1427856f0 142786210 142786af0 142786c20 1427870c0 1427930b0 142793490 142798700 1427a9050 1427a91d0 1427a9450 1427a9550 1427a97d0 1427a9850 1427a9950 1427a99d0 1427a9a50 1427a9c50
- final: 14131a2c0 14131a4e0 14132e730 141335890 14136c0d0 14136c150 14136c1d0 14136c250 141381df0 141381ef0 141381f70 141382140 1413e3330 1414737e0 141473860 1414739b0 141479460 14147eb90 14270c9b0 142716a50 142716c50 142716d80 14272cc40 14272d080 14272d460 14272d650 14272d800 142765690 142765860 142765b40 142765cc0 1427665d0 1427667b0 142784cb0 142784e90 1427851d0 142785c40 142786210 142786680 142793030 142793490 142798700 1427a9050 1427a91d0 1427a94d0 1427a9650 1427a99d0 1427a9a50 1427a9ad0 1427a9b50

**container**, 433 rows

- first: 1412ce290 1412d04f0 1412d2230 1412d2500 1412d2940 1412d29a0 1412def60 141302e80 1413033a0 1413033b0 141305020 14131a640 14133e2d0 141346960 141347230 1413476c0 1413478c0 141347df0 1413480f0 141348100 141352120 141352550 14135ff20 1413601f0 141362c40 141381080 141471d00 141473460 141474590 1426ea320 1426ea6f0 1426f7e90 1426faaa0 142701790 142709440 14270d040 1427159f0 1427170a0 1427175d0 14272c4d0 14272db90 14272ded0 14272dee0 14275d010 142763810 1427670f0 142767c40 14276a320 142791aa0 142791b40
- final: 1412d1fc0 1412d21f0 1412d2670 1412d34c0 1412deea0 1412defc0 1412ffd00 1413033b0 1413033e0 141303540 141304630 141304f60 1413051a0 141324ce0 141325ff0 14132d880 14132ecc0 14133e9e0 141347b80 141348100 1413488c0 141352560 141357090 14135f4e0 14135fdc0 141360450 1413630b0 141363790 141381290 141381480 141382ce0 141478f00 1414794f0 141479610 141479c30 1426e91c0 1426ea6f0 1426faaa0 14270c910 1427166f0 14272a320 14272da20 14272db40 14272de90 142761bf0 142763070 142767c40 1427684a0 14276a150 142793680

**nothing**, 412 rows

- first: 1412c89b0 141385eb0 1413a0650 1413a0670 1413a0680 1413a0690 1413a07a0 1413a08a0 1413a08e0 1413a0960 1413a09e0 1413b4600 1413b6f70 1413b6fa0 1413b8300 1413b8e30 1413bddf0 1413cc510 1413cc570 1413cc710 1413d4a40 1413e3660 1413e3670 1413e36b0 1413ed410 1413ed460 1413efce0 1413efd20 1413f0950 1413f3e30 1413f6fa0 1413fa310 14143c0b0 14143c120 14143c180 14143c200 14143c2b0 14143c340 14143c490 14143c4a0 14143c5c0 14143c610 14143c6e0 14143c700 14144c7d0 14144c7e0 14144e660 14144e670 141456180 1414561f0
- final: 1413a0660 1413a0680 1413a06c0 1413a0760 1413a0850 1413a0880 1413a09f0 1413aa3f0 1413ae0d0 1413ae0f0 1413ae110 1413ae130 1413ae160 1413b5620 1413b8e30 1413bde00 1413bf360 1413cc580 1413cc6c0 1413cc720 1413cfaa0 1413e35c0 1413e35e0 1413e3620 1413e3660 1413e36d0 1413e9b60 1413ed410 1413ed450 1413efd10 1413efd20 1413f33f0 1413fa350 1413fa380 1413fa390 14143c040 14143c090 14143c0a0 14143c130 14143c1b0 14143c260 14143c330 14143c430 14143c530 14143c560 14143c590 14143c6f0 14143c750 1414561c0 141456200

**create**, 24 rows

- all: 14139ee30 14139eed0 14139ef70 1413cbf50 1413e68c0 1413e8bc0 1413ed320 14143a0c0 14143a170 14143a210 14143a2b0 14143a350 14143a490 14143a530 14143a680 14143a720 14143a7e0 14143a880 14143a920 14143a9c0 14143aa60 14143ab00 14143aba0 14143ad00

**constant**, 21 rows

- all: 142bf6f30 142bf7130 142bf7470 142bf7b30 142bf87a0 142bf8ae0 142bf8f20 142bf91d0 142bf9380 142bf9600 142bf97c0 142bf9950 142bf9bb0 142bf9dc0 142bfa340 142bfa6f0 142bfad50 142bfaea0 142bfb1f0 142bfb430 142bfba60


### For `DECISIONS.md`

> **Bulk rules for scripts (4,464 rows).** Instances of one template are `merged` if their machine code is the same, apart from tables of virtual functions and members of the same template for other types. Destructors that only free memory, start-up code that only makes empty things and names, what `std::function` and cached error texts need, factories and plain members of containers are `generated`. All of it was found in the machine code, with the names from the program database. Numbers that saves have stay open.

## Records

- **Marked** with `cargo xtask mark -`, from a list with 291 lines: one line `generated` with 3,104 addresses, and `merged <address> <copies>` for 290 functions. The ledger has the result, row by row.
- **Left alone**: rows that `1-drops2` and `2-stacks` change on their branches, so that nothing is marked twice.
- **Rows for `CHANGES.md`**: none, as nothing was ported.
- **Files used**: `exe pdb`, and for the scripts `base` and `dlc`.
- **Tools** for the other maps, in `tools/reading/` of the private repository, branch `claude/2-map-script`: `mapdb.py` (one index of all functions with real names, lines and ledger rows), `mapcode.py` (machine code of all 269,826 functions made comparable, in 4 seconds), `mapclass.py` (which have the same code, as deep as calls go), `maprules.py` (these rules, for any ledger), `mapsample.py` (random rows in short, to be read) and `mapview.py` (machine code with names).

## Not tested, and open

- No function of the executable was called. That one "stands alone" means that its code, as deep as it goes, makes no call through a table and touches no data that can change, apart from memory and names. Few functions for scripts do; most need stand-ins.
- The numbers "real" and "left" follow from rules, not from reading. About 1,000 rows were read for the samples, and few others.
- "State of the game" in section 2 is from what the functions call, and from their names.
- "What is there already" compares names, texts and some code. No test was run for it.
- Loose scripts of the owner and mods are not in the numbers of section 2, as they are not in the cloud.
- The sizes of slices are estimates.

Questions for whoever plans:

1. **Is reloading scripts while the game runs wanted**, for people who write mods? If not, some 20 rows of slices 3 and 7 can be `dropped`.
2. **Is measuring scripts wanted?** If not, slice 8 is half as large, and the functions of `Debug` only have to answer.
3. **Which console commands remain?** Some functions here are only kept alive by them (`PrintPapyrusObject`, `DumpPapyrusPersistenceInfo`). `2-map-rest` or `2-map-interface` should know.

## Slices that should follow

Beside the three that run: **1 (bridge)** and **2 (linked-rest)**, with **16 (small classes)** to show how a class looks in `f4-gameplay`. Then **7 (game-machine)** and **13 (ref-state)**.

## Appendix: rows of the files that were cut

Without the leading `0x140000000`, so `12e8980` is 0x1412e8980. Only what is still open.

**bgstesobjectrefrbindings**

- **1 bridge** (203): 14177e0 1417a10 1417e70 14180a0 14182d0 1418500 1419010 14190e0 1419280 1419350 1419420 14194f0 1419710 1419e10 141fc60 141fdf0 141ff50 14200b0 1421750 1422350 1422770 14227f0 1422870 1422a30 1422b10 1422bf0 1422cd0 1422db0 1422e90 1423020 1423320 1423620 1423810 1423d50 1423df0 1423f90 1424030 1424130 1424230 14243b0 1424650 14249f0 1424d30 1425270 1425380 14255c0 14256e0 1425800 1425ac0 1425be0 1425d70 1425fe0 14262b0 14263d0 1426500 14265b0 1426710 1426870 1426c40 1426d60 1426ef0 1427080 1427370 1427430 14274f0 1427610 1427730 14278c0 1427a80 1427b50 1427ca0 1427d70 1427ec0 14280e0 1428230 14283f0 1428540 14286a0 1428870 1428a40 1428b30 1428e50 1428ff0 1429180 1429300 1429480 1429610 1429730 1429850 1429a20 1429b60 1429cf0 1429f40 142a030 142a210 142a3f0 142a4e0 142a580 1432c40 1432d10 1433240 1433390 14334f0 1433630 14336d0 1433770 14338c0 1433a10 1433ab0 1433c00 1433ca0 1433df0 1433ee0 1433f90 1434030 14341b0 1434250 1434710 1434900 1434af0 1435060 14351a0 14352e0 1435840 1435950 1435ab0 1435c20 1435f30 14360e0 1436280 1436760 1436ef0 1437020 14371b0 1437980 1437d00 14380c0 14382a0 1438380 1438460 1438530 14386d0 14388a0 1438980 1438ab0 1438dd0 1439160 14392e0 14393b0 1439640 1439990 1439a90 1439b80 1439d20 143b050 143b190 143b250 143b310 143b3d0 143b490 143b550 143b610 143b6d0 143b780 143bc00 143d1d0 143d7b0 143f670 143fd10 1440070 1441000 1441270 1441540 14416c0 14419a0 1441bf0 1441d10 1441e90 1442130 14422d0 1442430 1442590 1442730 1442940 1442af0 1442cf0 1442f40 1443180 14433b0 1443600 14438c0 1443f70 1444030 14447f0 1444870 14448f0 1444ec0 1444f20 1444f80 1444fe0 1445040 14450a0 1445100
- **13 ref-state** (175): 13fbad0 13fdf10 1402950 1402d40 1402f40 1403110 1403e00 1404100 14041b0 1404240 1404620 1405770 1405b00 1406190 14062c0 1406360 1406490 1406780 1406840 1406cf0 1406f40 14070b0 14070f0 1407250 1407280 14072f0 1407880 1407970 1408290 1408480 14085f0 1408740 1408990 1408ad0 1408bc0 1408be0 1408ca0 1408d80 1408dd0 1408e40 1408e70 14094d0 1409690 140d630 140dce0 140dea0 140dee0 140e4f0 140ed10 140f200 140f280 140f760 140fdb0 1416260 14162d0 1416310 1416320 1416340 14163a0 1416440 14188a0 1418930 1418b30 14195e0 141a060 141b0c0 141b620 141c2a0 141c3c0 141c760 141ca60 141ceb0 141d200 141d4d0 141d5f0 141d8c0 141d9d0 141e210 141f7b0 14202f0 14203e0 1420760 1420800 1420880 1420d10 1421de0 1421e10 142bc30 142cd30 142cda0 142ce20 142ce80 142d610 142d680 142d6f0 142d760 142d7d0 142d840 142d8b0 142d920 142d990 142da00 142da70 142dae0 142db50 142dbc0 142dc30 142dca0 142dd10 142dd80 142ddf0 142de60 142ded0 142df40 142dfb0 143a020 143a3f0 143a5d0 143ac50 143adb0 143ae50 143b840 143b8f0 143bd40 143bd50 143bd60 143bd70 143bd80 143bd90 143bda0 143bdb0 143bdc0 143bdd0 143bde0 143bdf0 143be00 143be10 143be20 143be30 143be40 143be50 143be60 143be70 143be80 143be90 143bea0 143bfa0 143c910 14451f0 1445960 14459e0 1445a70 14464c0 2adbe70 2adbea0 2adbf00 2adbf30 2adbf60 2adbf90 2adbfc0 2adbff0 2adc050 2adc080 2adc0b0 2adc0e0 2adc110 2adc140 2adc170 2adc1a0 2adc1d0 2adc230 2adc290 2adc380 2adc3b0 2bfa7f0
- **14 ref-places** (134): 13fe0a0 13fe7e0 13fec20 13fede0 13fee80 13fef90 13ff200 13ff570 13ff7a0 13ff820 13ff830 13ff920 13ffd30 13ffdd0 13ffef0 1400070 1400270 1400310 14003f0 1400590 1400630 1400710 1400860 1400880 1400900 14009d0 1400b40 1400c70 1400d40 1400eb0 1401e70 14021f0 1402240 14022e0 14023e0 1402480 14031d0 1403c20 1403d70 1403ea0 1403f20 1404090 1404960 1404b00 1404d40 1404d70 1404ed0 1405300 1405500 1405530 14055e0 1405740 1406510 1406530 1406550 14068f0 1406a60 1406bb0 1406ca0 1407300 1407310 1407320 14075f0 1407f30 1407fb0 1408110 14088c0 1408b90 1408ea0 1409050 1409120 14097a0 1409a60 1409c50 1409e40 140a820 140b0e0 140b360 140b720 140c6e0 140c7c0 140dbb0 140e8e0 140edc0 140ee70 140ef10 140f810 140fa40 140ff30 14101d0 1410580 14107a0 1410b40 1410e20 1410e40 1416250 1416280 14162a0 14162f0 1416300 1416330 1416360 1416370 1416390 141cfe0 142ab30 142ace0 142b490 142d3f0 143bf10 143bf20 143bf50 143bf70 143bf80 143bf90 143bfd0 143bfe0 143c000 143c010 143c020 143c8a0 143c8b0 143c8e0 143c900 143c940 143c960 143c970 143ca40 1444dd0 1445180 14451a0 14451c0 14451d0 2adc2c0
- **17 ref-items** (100): 13fb700 13fb7a0 13fb7e0 13fb990 13fbbe0 13fbfc0 13fc1e0 13fc330 13fc6c0 13fc830 13fc950 13fcb30 13fd460 13fd730 13fd8b0 13fd9f0 13fdd10 13fde20 13fe100 13fe430 13fe600 13fe700 1400fe0 1401220 1401330 1402b40 1403730 14038b0 1403a70 1403b10 1403bf0 1404f00 1405020 1405240 14052d0 1406050 1406110 14069a0 1406c00 1406c30 1406c60 1406c70 1408160 1408f10 1408f40 140ce90 140cf00 140d1f0 140d410 140d830 140d900 140d990 140d9c0 140db60 140e410 140e5b0 140e750 140f010 140f1a0 140f8a0 14162b0 14162c0 1416460 1416480 14164f0 1416560 1416790 14199c0 1419a80 1419ba0 1419c60 1419d80 141c650 141c900 141cbb0 141d0e0 141d170 141d290 141d320 141d3b0 141d440 141d560 141daf0 141f270 141f340 141f410 141f5a0 141fa50 143bed0 143bf30 143bf40 143bfb0 143bfc0 143c860 143c8c0 143c8d0 143c920 143c930 1445940 1445a20
- **21 ref-machines** (113): 13ffa90 13ffbe0 13ffc90 1401420 1401640 14016e0 1401790 1401a00 1401be0 1401d10 1402530 1402620 14026c0 1402770 14028b0 14028d0 1402a10 1403320 14035c0 1403610 1403630 1403640 14036a0 14036c0 14036d0 14036f0 1403f90 1403fa0 1404440 1404520 1405e70 1405f60 1406570 1406620 14066d0 14068e0 1407330 14073d0 1407470 1407580 1407a50 1407af0 1407cc0 1407dd0 1408030 14081d0 1408a30 1408b00 1408f30 1408fb0 14093e0 14094b0 1409580 140a380 140a4f0 140a6b0 140b960 140bb10 140bd60 140bf30 140c030 140c1b0 140c540 140ca00 140cba0 140cde0 140d0d0 140db90 140dfb0 140e300 140e360 140e530 140eb30 140ebd0 140ec70 140ed50 140f330 140f430 140f510 140fc70 140fcf0 140fd50 14104e0 14106f0 1410a30 1410c90 1416380 14163b0 14163e0 1416400 1416420 141bc40 141bcd0 141e070 141e140 1420210 142cf10 142cfa0 142d160 143bee0 143bef0 143bf00 143bf60 143bff0 143c030 143c870 143c880 143c890 143c8f0 143c950 143c980 14451e0 2adc260

**bgsactorbindings**

- **1 bridge** (160): 1391b60 1391fc0 1392650 1392880 1392ab0 1392ce0 13930a0 1393240 13934b0 1393580 1393650 1393720 1394f80 13954e0 13955c0 13956a0 1395780 1395860 1395940 1395b30 1395c50 1395d50 1395f50 1396050 1396160 1396270 1396310 13963b0 13964b0 13965b0 13966b0 13967b0 13968b0 13969b0 1396ab0 1396bb0 1396cb0 1396db0 1396e50 1396ef0 1396ff0 13970f0 13971f0 13972f0 13973f0 13974f0 13975f0 13976f0 13977f0 1397890 1397a20 1397ad0 1397b80 1397c30 1397d50 1397e70 1397f90 13980b0 13981d0 13982f0 1398410 1398530 13985e0 1398770 1398900 1398a20 1398bb0 1398cd0 1398e20 1398f60 1399030 139b610 139b6d0 139b790 139bb50 139bcb0 139bd50 139bdf0 139be90 139bf30 139bfd0 139c070 139c110 139c1b0 139c370 139c550 139c650 139c770 139c850 139c950 139cb30 139cc30 139cd30 139dd30 139de10 139df10 139e020 139e0e0 139e280 139e760 139ec50 139ed30 139f150 139f290 139f350 139f410 139f4d0 139f590 139f650 139f710 139f7d0 139f890 139f950 139fa10 139fad0 139fb90 139fc50 139fd10 139fdd0 139fe90 139ff50 13a0050 13a00a0 13a0400 13a0540 13a0fa0 13a1430 13a1bf0 13a23c0 13a2490 13a25a0 13a26c0 13a27d0 13a28b0 13a2b80 13a2f20 13a3020 13a33b0 13a34a0 13a3700 13a3830 13a39d0 13a3f10 13a3f90 13a4010 13a4090 13a4110 13a4190 13a4210 13a4290 13a4310 13a4390 13a4410 13a4490 13a4510 13a4590 13a4610 13a4690 13a4a00 13a4d00
- **18 actor-doing** (115): 13864c0 13865c0 13874a0 1387500 1387560 1387600 13876a0 13877c0 1387be0 1387c10 1387ca0 1387d30 1387e90 1387f10 1387f20 1388140 1388280 1388620 13886f0 13887c0 13887f0 1388920 13889a0 13889b0 1388a10 1388a80 1388af0 1388bc0 1388c10 1388f10 1389110 13892c0 1389300 1389380 1389540 1389840 13898a0 1389c60 1389dd0 1389e50 1389f30 138a0d0 138a100 138a1f0 138a220 138a250 138a650 138a790 138a870 138a9c0 138aa40 138acd0 138acf0 138ad50 138aed0 138b370 138b430 138b600 138b640 138b680 138b690 138b760 138b8a0 138bab0 138bb60 138bd00 138bd60 138bda0 138bdf0 138bfa0 138bfb0 138c2c0 138c440 138c630 138c700 138c720 1390ec0 1390ed0 1390ee0 1390f00 1390f20 1390f60 1390fa0 1390fc0 1390ff0 1391030 1391050 1391070 1391080 1391120 1391170 1391190 13911d0 13911f0 1391200 1391230 1391240 1391270 1391280 13912a0 1391300 1391320 1391380 13913d0 1391450 13914d0 1391580 1391590 1393960 1393b40 1393da0 1393ee0 13a05e0 13a0a30 2ad6030
- **19 actor-who** (107): 1386760 1386dd0 1386e80 1386fa0 13870f0 1387170 1387250 1387360 1387400 1387890 13878b0 1387e30 1387f90 1388d00 1388db0 1388e50 1388e90 1388f70 1388f90 1388fd0 1389010 1389170 13891f0 1389310 1389340 1389360 1389440 1389710 1389760 13899a0 1389b50 1389b80 1389bb0 138a330 138a4e0 138a680 138a6e0 138a8f0 138ac00 138ac30 138aff0 138b060 138b090 138b0c0 138b150 138b310 138b3c0 138b500 138bf80 138c390 138c4e0 138c590 138c920 138c930 138c940 138c960 1390e90 1390f40 1390f50 1390fd0 1391000 1391020 1391060 13910a0 13910b0 13910d0 13910f0 1391100 1391140 1391150 13911b0 1391220 1391250 1391340 1391360 13913a0 13913c0 13913f0 1391410 1391430 1391470 1391490 13914b0 13914f0 1391510 1391530 1391550 1391570 1391780 1391ae0 1391b30 1393000 1393a70 1393c30 13951f0 1399990 1399a00 1399a70 13a05a0 13a05b0 13a05c0 13a05d0 13a05f0 13a0a20 13a0a40 2ad5fa0 2ad6060

**bgsgamebindings**

- **1 bridge** (69): 13c64a0 13c69c0 13c77a0 13c7880 13c7960 13c7ad0 13c7b50 13c7d30 13c7f80 13c8020 13c80c0 13c81c0 13c8260 13c8430 13c84e0 13c8600 13c86b0 13c87d0 13c8960 13c8a10 13c8ae0 13c8c30 13c8d00 13c8e60 13c9000 13c91a0 13c93e0 13c94e0 13ca990 13caa10 13caaa0 13cab30 13cabc0 13cae90 13cb050 13cb100 13cb250 13cb3b0 13cb510 13cb5c0 13cb670 13cb940 13cba20 13cbae0 13cbb90 13cbc80 13cbd40 13cbdd0 13cbeb0 13cc050 13cc110 13cc1d0 13cc290 13cc800 13cc890 13cc920 13cccc0 13cce60 13cd190 13cd2d0 13cd4f0 13cd600 13cd9d0 13cdb20 13cdda0 13cdf60 13ce300 13ce490 13ce660
- **20 game** (122): 13bfd40 13bfdd0 13bff20 13c00e0 13c01f0 13c02b0 13c02f0 13c03a0 13c03e0 13c0490 13c05f0 13c0850 13c09b0 13c0c10 13c0ca0 13c0dc0 13c0e80 13c0ef0 13c10a0 13c1110 13c1170 13c11d0 13c1250 13c1260 13c14e0 13c1550 13c15c0 13c1640 13c1670 13c1750 13c1900 13c1920 13c1940 13c1960 13c1980 13c1a00 13c1a20 13c1a40 13c1a60 13c1a80 13c1aa0 13c1ac0 13c1b10 13c1b50 13c1b70 13c1b90 13c1c80 13c1d50 13c1dc0 13c1de0 13c1e80 13c1ea0 13c1ed0 13c1f80 13c1ff0 13c2010 13c2130 13c2160 13c2180 13c21a0 13c21c0 13c21e0 13c2200 13c2220 13c2240 13c2260 13c2280 13c22a0 13c22c0 13c5770 13c5790 13c57b0 13c57c0 13c57f0 13c5810 13c5830 13c5850 13c5860 13c5870 13c5880 13c5890 13c58a0 13c58b0 13c58d0 13c58e0 13c58f0 13c5910 13c5930 13c5940 13c5980 13c59a0 13c59b0 13c59d0 13c59f0 13c5a00 13c5a20 13c5a30 13c5a40 13c5a50 13c5a60 13c5a70 13c5a80 13c5ab0 13c5ac0 13c5ad0 13c5af0 13c5b10 13c5b30 13c5b50 13c5d20 13c6cc0 13c6e60 13c7120 13c9690 13c9b20 13cc370 13cc4f0 13cc500 13cc730 13ce880 13cece0 2ad8f10

**bgsscriptobjectbindings**

- **1 bridge** (44): 13dde40 13ded10 13def60 13df4d0 13df5f0 13df790 13df920 13dfa40 13dfca0 13dfd60 13dfe90 13dffb0 13e0160 13e0330 13e04c0 13e1820 13e1990 13e1a70 13e1b50 13e1c40 13e1ea0 13e1f80 13e2070 13e2420 13e2520 13e2660 13e2a30 13e2b40 13e2c00 13e2cd0 13e2df0 13e2f00 13e30c0 13e33b0 13e3de0 13e3f10 13e40c0 13e41d0 13e42e0 13e44a0 13e4b90 13e4ca0 13e4df0 13e4f90
- **4 events** (21): 13d6830 13d69d0 13d6c30 13d6df0 13d6f80 13d7030 13d7210 13d8d50 13d9460 13d9590 13d9660 13d9800 13d9b40 13d9bd0 13d9f00 13da160 13dae20 13deaa0 13e3730 13e5520 2ad9870
- **9 events-time** (23): 13d6bf0 13d6cd0 13d6d60 13d74a0 13d7640 13d77e0 13d79c0 13d7ba0 13d7dd0 13d8820 13d8950 13d8a80 13d8fa0 13d98a0 13d99f0 13d9f90 13da2e0 13da6f0 13dab40 13dabd0 13dac60 13daf50 13e31e0
- **10 events-fight** (12): 13d66c0 13d8000 13d8440 13d8bb0 13d9340 13d93d0 13d9c60 13d9d20 13d9e70 13da440 13da870 13dacf0
- **11 callbacks** (10): 13d7080 13d8310 13d8680 13d91b0 13d9de0 13da020 13da660 13da9e0 13dafe0 13db070

**bsscriptinternalvirtualmachine**

- **3 objects** (65): 2732100 27323a0 2732580 2732790 27328b0 2732970 2732a90 2732c90 2732cf0 2732ea0 2733050 2733100 2733220 27333b0 2733410 2733670 27337e0 27338a0 2733b00 2733b30 2733eb0 2734060 2734110 2734530 2735430 2735570 2735650 27376f0 2737720 27378a0 2737a00 2738330 2739230 273fd10 2741940 2741a90 2742800 2742870 2742db0 2743340 274b100 274b7a0 274baa0 274d110 274e6a0 274f010 274f210 2751900 2753340 2756690 2756840 2756c00 27573e0 275a000 275a510 275cb80 275d4f0 275dfa0 275e1b0 2761180 2761f90 2761ff0 2762ab0 2768450 27696e0
- **4 events** (14): 2735830 2735af0 2735cb0 2735d50 27369a0 27369d0 2737590 2737650 274c4a0 274d370 274d420 274e3d0 274f620 274fdb0
- **6 save-machine** (174): 2730670 27307e0 2730940 2731200 2731670 27316d0 2731750 2732090 2736de0 2737540 2737550 2737560 2737570 2737580 27375f0 27376a0 2739d70 273a3f0 273b1d0 273b240 273b250 273b2d0 273b550 273c390 273c3a0 273c3b0 273c490 273c720 273c730 273c740 273c810 273c820 273c830 273c9e0 273cab0 273cac0 273cad0 273cae0 273caf0 273cb00 273cb10 273d090 273e0a0 273fbe0 273fc70 2741bc0 2743070 2743ea0 2744590 27448a0 2746380 27464e0 2746990 2746af0 2747290 2747490 2747e20 2748070 2748420 2748530 2748860 2748970 2748d00 2748e60 2749700 2749820 2749ac0 2749cb0 2749f90 274a0c0 274a340 274a470 274a6c0 274a990 274b470 274bd30 274be20 274c400 274c550 274c600 274ce90 274cf60 274cfd0 274d640 274d910 274dd00 274e100 274e200 274e9a0 274ead0 274ed90 274eef0 274f400 274f460 274fad0 274fbd0 274ff00 274ffe0 27501a0 2750250 2750570 27505f0 2750d10 2750e00 2751130 27511e0 27514e0 2751610 2751b70 2751c10 2751db0 2751e30 2751ed0 2751fa0 2752040 27520c0 27521b0 2752250 27522f0 2752390 2752990 2752d10 2752fb0 2753250 2753740 2753850 2753a90 2753bb0 27562d0 2756a10 2756f00 2757080 2757b10 2758720 2758910 275ac60 275ae30 275e6b0 275e940 275ebd0 275ee90 275f150 275f220 275f340 275f520 2761ed0 2762360 2763000 2763120 27641f0 27642b0 2764850 27655e0 27658e0 2765990 2765f40 2766210 27662e0 2766430 2766650 2766700 2766830 2766960 2766a10 2766ac0 2766b90 2766cc0 2767b00 2768290 2768660 27686e0 2768d30 2769d20 276a460
- **8 profile** (11): 2737530 273cf40 273d1e0 273d430 2751730 27517f0 27519f0 2765790 2765dc0 2765e90 27660c0

**bgsgamevm**

- **7 game-machine** (137): 1370d60 1371810 1371c50 1371d90 1371dc0 1371e30 1371e70 1371f90 1371fb0 1371fd0 13720d0 13723b0 13723e0 13724f0 1372600 1372be0 1372f30 13730b0 1373170 13732a0 1373470 1373570 1373610 13736a0 13736d0 1373700 1373740 13737a0 13737f0 1373930 13739c0 1373a00 1373ab0 1373c50 1373e80 1374170 1374840 1374e60 1374ed0 1374f40 1374fb0 1375060 13752b0 1375610 1375790 1375930 1375ad0 1375c80 1375e10 1376150 1376220 13762f0 13765e0 1376ab0 1376bd0 13773f0 1377560 13775f0 13779c0 1377af0 1377cd0 1377f20 1377ff0 1378220 13782d0 13782f0 1378310 1378330 1378420 13784e0 1378650 1378ad0 1378b80 1378c40 1378d00 1378dc0 13799a0 1379e90 137a050 137a100 137a1a0 137a230 137a2c0 137a420 137a570 137a630 137a750 137aaa0 137ad90 137aec0 137afe0 137c3f0 137d260 137d6e0 137d810 137da40 137da50 137db60 137dc70 137e0b0 137edd0 137ef30 137f070 137f450 137f470 137f570 137f660 137f7b0 137f910 1380680 13806f0 13808a0 1380ba0 1380fd0 1380fe0 1381040 1381950 1381a20 1381a30 1381ab0 1381b40 1381c60 1381c70 1381c90 13821c0 13822b0 13822c0 1383040 1383090 13831f0 1383a10 1383cc0 1383ef0 1383f50 1383fc0 1384220 2ad5470
- **8 profile** (21): 1372150 13726e0 1372940 1372aa0 1373230 13734e0 1373f00 1374150 1374210 13745c0 1374820 1376930 13771f0 13776c0 13785d0 13788b0 13789b0 137dd60 137f800 1382070 1382d10

**bgsgamescriptutils**

- **1 bridge** (5): 135baf0 135ca90 135ccc0 135d750 135d820
- **9 events-time** (4): 135b680 135b6d0 135b850 135c030
- **12 fragments** (65): 1358bd0 1358d40 1358e80 1358f50 1359110 13591a0 1359260 13592b0 1359350 13593e0 1359470 13594c0 1359530 1359590 135b960 135ba10 135bd00 135bf30 135bfb0 135c3b0 135c440 135d050 135d1d0 135d310 135d490 135fc50 1360ff0 1365170 1365280 1365750 1365b90 1367e90 13680e0 1368280 13684d0 1368730 1368930 1368b20 1368d40 1368f20 13690b0 1369270 1369430 1369620 1369810 13699d0 1369b60 1369d20 1369ea0 136a080 136a290 136a4a0 136a690 136a8b0 136aac0 136ace0 136aec0 136bcc0 136bf10 136bfc0 136c2d0 136c620 136c780 136e3c0 136f9d0
