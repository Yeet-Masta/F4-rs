# 2-ref-events: what happens in the world, and who is told

**New dependency:** `f4-world` uses `bitflags`, which HANDOFF.md section 4 names.

**Needs `2-map-forms`**, which was not in `main` yet and is merged into this branch.

## Result

`f4_world::events` has the 83 kinds of events that the original sends about things, people, quests and the player, with what each tells; a queue for them; and lists of who listens.

| File | What |
|---|---|
| `events.rs` | `Events`, the queue: `send` and `deliver`. `Reply` is what a listener does while it is told |
| `events/event.rs` | `Event` and `EventKind`. The comment of each kind says when the original sends it |
| `events/listeners.rs` | `Listeners`: who listens to what, in which order, and who comes and goes |
| `events/hit.rs` | `Hit`, with what listeners ask about one |
| `events/follow_up.rs` | `FollowUp`: what goes on once the script of an event is ready, and its bytes in saves |

The map counted 82 kinds by their functions for joining. There are 84 sources. One of them, `TESMagicWardHitEvent`, has neither senders nor listeners and is left out. `TriggerOccupied` is the 83rd: it is sent, but nobody can be found who joins.

## The order, as the original has it

- It tells everybody **at once**, in the middle of whatever sends the event. What a listener sends is told before the next listener gets the first event.
- Who joins while an event of this kind is told waits until the next one. Who leaves is skipped at once, but leaves the list only at the end.
- **If somebody leaves, the last one takes their place.** So the order is not always that of joining.
- A listener can stop an event. None of the 106 functions of the original that take one of these events does.

Order of joining when the game starts: decals, the radio, the controls, scripts, the story manager, the player, workshops, and then what `Main_PostInitTES` joins. The HUD, V.A.T.S., power armor, menus and procedures of packages come and go later.

**Scripts leave while a game is saved or loaded** (`GameVM::StartSaveLoad`, `EndSaveLoad`) and join again afterwards, at the end. So after the first save, whoever was last is in the place of scripts, and scripts come last. What is sent meanwhile never reaches them, such as `Loaded` for everything that a save puts into the world. Three parts of them stay: what waits for quests (`QuestCallbackMgr`), `ScriptsWanted` and `PersonReplaced`.

## Who sends what, and who listens

Names are those of the original. Found in the machine code: every call and jump to the functions, not by searching the C++. Listeners stand in the order in which they join at the start; those in *italics* come later, in no fixed order.

| Kind | Sent by | Told |
|---|---|---|
| `Activated` | `TESObjectREFR::ActivateRef`, `ActorSound::UpdateSoundCallBack`, `AIProcess::SetSitSleepState`, `PlayerCharacter::SayCommand` | scripts |
| `OpenedOrClosed` | `TESObjectREFR::BGSOpenCloseForm_HandleActivate`, `BGSOpenCloseForm::HandleAnimEnd` | scripts, workshops, doors as obstacles on paths |
| `LockChanged` | `TESObjectREFR::AddLockChange`, `TESObjectREFR::RemoveLock` | scripts |
| `Grabbed` | `PlayerCharacter::CreateMouseSpring`, `PlayerCharacter::DestroyMouseSprings` | scripts |
| `DestructionChanged` | `BGSDestructibleObjectForm::DamageObject`, `BGSDestructibleObjectForm::ClearDestruction` | scripts, workshops |
| `TriggerEntered` | `ActiveTriggers::BodyInTrigger` | scripts, *power armor* |
| `TriggerOccupied` | `ActiveTriggers::BodyInTrigger` | nobody |
| `TriggerLeft` | `ActiveTriggers::BodyLeftTrigger`, a method of `TESTrapListener`, a closure in `ActiveTriggers` | scripts, *power armor* |
| `TrapTouched` | `TrapTargetEntry::DataSetupFinished`, `TESTrapListener::contactPointRemovedCallback` | scripts |
| `Moved` | `lambda_ecfda5c3` of `TESObjectCELL`, `ObjectReference::SplineTranslateTo`, `ObjectReference::SplineTranslateToRefNode`, `ObjectReference::StopTranslation`, `ObjectReference::TranslateTo` | scripts |
| `ItemsMoved` | `TESObjectREFR::SendContainerChangedEvent` | scripts, *the quick view of containers*, *the menu of V.A.T.S.* |
| `Equipped` | `Actor::EquipObject`, `Actor::RemoveActorWornItem`, `Actor::SetSelectedPower`, `Actor::DoSetSelectedSpell` | scripts |
| `Sold` | `TESObjectREFR::RemoveItem`, `AIProcess::ProcessBuyObject_High`, `ProcessBuyObject_MiddleHigh` | scripts |
| `ItemNumberChanged` | `TESObjectREFR::RemoveItem`, `TESObjectREFR_UniqueIDUpdate`, `TESObjectREFR::AddInventoryItem` | scripts |
| `BookRead` | `TESObjectREFR::AddInventoryItem`, `BookMenu::OpenBookMenu` | scripts |
| `HolotapePlayed` | `TerminalMenu::SetMode` | scripts |
| `HolotapeSpoke` | `HolotapeMenu::Call`, `TerminalMenu::ProcessMessage` | scripts |
| `TerminalItemRun` | `TerminalMenu::OnMenuItemPress` | scripts |
| `Hit` | `CombatBehaviorFlipDynamicObject::Update`, `Actor::ObjectHit`, `Actor::AddTarget`, `Explosion::ProcessTargets`, `Projectile::CheckTriggerBox`, `Projectile::SpawnCollisionEffects`, `Actor::DoHitMe` | scripts, the player, *where hits come from, in the HUD*, *V.A.T.S.*, *power armor* |
| `CombatChanged` | `Actor::NotifyCombatStateChanged` | scripts |
| `Died` | `Actor::DoDeathStuff`, `Actor::KillImpl` | scripts, *V.A.T.S.* |
| `DeathDeferred` | `Actor::KillImpl` | scripts |
| `BleedoutBegan` | `Actor::SetLifeState` | scripts |
| `ConsciousnessChanged` | `Actor::SetUnconscious` | scripts |
| `LimbCrippled` | `DamageExternalLimb`, closures in `PowerArmor`, `Actor_ConditionModifiedCallback::ConditionModifiedCallback` | scripts |
| `Irradiated` | `ValueModifierEffect::ModifyActorValue` | scripts |
| `EffectReceived` | `MagicTarget::AddTarget` | scripts |
| `EffectChanged` | `ActiveEffect::UpdateEffect` | scripts |
| `SpellCast` | `ActorMagicCaster::SpellCast` | scripts, *the procedure that casts spells* |
| `FurnitureUsed` | `AIProcess::SetSitSleepState` | the controls, scripts, *the procedure that uses things* |
| `FurnitureLeft` | `TESObjectREFR::ActivateRef`, `AIProcess::SetSitSleepState` | scripts |
| `SneakingBegan` | `Actor::SetSneaking` | scripts |
| `EscortWaitBegan` | `BGSProcedureEscort::ProcessHigh` | scripts |
| `EscortWaitEnded` | `BGSProcedureEscort::ProcessHigh`, `BGSProcedureEscortExecState::CleanUp` | scripts |
| `LocationChanged` | `TESObjectREFR_MoveRefToNewSpace::MoveRefToNewSpace`, `TESWorldSpace::AddToSky`, `TESWorldSpace_RemoveFromSky`, `Actor::WarpTo`, `PlayerCharacter::SetParentCell` | scripts |
| `PackageChanged` | `AIProcess::StartNewPackage`, `AIProcess_ChangePackage`, `AIProcess::PackageDone` | scripts |
| `IdleWanted` | `PickNewIdleHandler::executeHandler` | *the procedure that plays idles*, *the procedure for idle markers* |
| `RaceChanged` | `Actor::MagicUtilities_SendSwitchRaceComplete` | scripts |
| `PickpocketFailed` | `PlayerCharacter::AttemptPickpocket` | scripts |
| `PerkEntryRun` | the entry of a perk (`Run` 0x140562b90), `ActivateChoiceListener::OnButtonRelease` | scripts |
| `PlayerFell` | `Actor_TakeRagdollFallDamage`, `Actor::ProcessEvent` | scripts |
| `PlayerFired` | `AttackBlockHandler::DoRightAttack` | scripts |
| `PlayerSwam` | `Actor::Update`, `AnimationEventHandlers::GetUpStartImpl` | scripts |
| `PlayerEnteredVertibird` | `PassengerInteraction::BeginInteractionImpl` | scripts |
| `PlayerUsedWorkbench` | `TESFurniture::Activate` | scripts |
| `PlayerModifiedItem` | `ExamineMenu::BuildConfirmed` | scripts |
| `PlayerBuiltRobot` | `RobotModMenu::BaseBotBuildConfirmed` | scripts |
| `PlayerModifiedRobot` | `RobotModMenu::BuildConfirmed` | scripts |
| `PlayerHealedFollower` | `PlayerCharacter::StartCommandHealTarget` | scripts |
| `SleepBegan` | `PlayerCharacter_Sleep` | scripts, paths, movement |
| `SleepEnded` | `PlayerCharacter::WakeUp` | scripts, paths, movement |
| `WaitBegan` | `PlayerCharacter_Wait` | scripts, paths, movement |
| `WaitEnded` | `PlayerCharacter::WakeUp` | scripts, paths, movement |
| `StatisticChanged` | `MiscStatManager_ModVal`, `MiscStatManager_Increment`, `MiscStatManager::SendStatUpdateEvent` | scripts, *the Pip-Boy* |
| `CommandsBegan` | `PlayerCharacter_SetActorDoingPlayerCommand` | scripts, *what the HUD says about things* |
| `CommandsEnded` | `PlayerCharacter_SetActorDoingPlayerCommand` | scripts, *what the HUD says about things* |
| `CommandGiven` | `ActorSound::UpdateSoundCallBack`, `PlayerCharacter::SayCommand` | scripts |
| `CommandCompleted` | `AIProcess::PackageDone` | scripts |
| `CompanionDismissed` | nothing | scripts |
| `SettlerSent` | `Workshop_CaravanMenu::Call` | scripts |
| `DialogueTargeted` | `TESObjectREFR::SetCurrentScene`, `Actor::SetCurrentScene` | scripts |
| `SpeechChallengeAvailable` | `BGSSceneActionPlayerDialogue::SendHasSpeechChallenge` | scripts |
| `LineSpoken` | `TESTopicInfo::RunResult` | scripts |
| `SceneChanged` | `BGSScene::StartOrEndScene`, `BGSScene::SetSceneActive`, `BGSScene::ForceSceneStart` | scripts |
| `ScenePhaseChanged` | `BGSScenePhase::RunEndScript`, `BGSScenePhase::StartPhase` | scripts |
| `SceneActionEnded` | `BGSSceneActionTimer::EndAction` | scripts |
| `QuestInitialized` | `BGSStoryTeller::UpdateRunningQuests`, a closure in `BGSStoryTeller` | scripts |
| `QuestChanged` | `TESQuest::ShutDown`, `BGSStoryTeller::FindQuestsForEvents`, `BGSStoryTeller::UpdateRunningQuests`, a closure in `BGSStoryTeller` | scripts |
| `QuestStageSet` | `TESQuestStageItem::Resolve` | scripts |
| `QuestStageDone` | `TESQuestStageItem::Resolve`, `StageItemFinishedCallback_operator_call` | scripts, the story manager |
| `StoryEventHandled` | `BGSStoryTeller::FindQuestsForEvents` | scripts, *random dialogue* |
| `ScriptsWanted` | `TES::FinishLoadGame`, a closure in `TES`, `TESObjectREFR::InitScripts` | scripts |
| `Loaded` | `TES::FinishLoadGame`, `Workshop::MakeReferenceStatic`, `TESObjectCELL::AttachToWorldRefHelper`, `TESObjectCELL_DetachRefHelper`, `TESObjectREFR::Set3DVerySimple`, `TESObjectREFR_MoveRefToNewSpace::MoveRefToNewSpace`, `Actor::TryChangeSkyCellActorsProcessLevel` | scripts |
| `Attached` | `TESObjectCELL::AttachToWorldRefHelper`, `TESObjectCELL_DetachRefHelper` | scripts |
| `CellLoaded` | `TES::FinishLoadGame`, `TESObjectCELL_UpdateAllRefsLoaded` | scripts |
| `CellReadyForDecals` | `TESObjectCELL_UpdateAllRefsLoaded` | decals |
| `LocationLoaded` | `BGSLocation::FinishLoadingLocation` | scripts |
| `LocationCleared` | `BGSLocation::SetLocationCleared` | scripts, *the map* |
| `Reset` | `TESObjectCELL::HandleExpiredReferences` | scripts |
| `Deleted` | `TESObjectREFR_dtor`, `DeferredDeleter_Add_BSPointerHandle` | scripts |
| `PersonReplaced` | `Actor_RecalcLeveledActor` | scripts |
| `TemplatesResolved` | `TESNPC::CopyFromTemplateForms` | scripts |
| `GameLoaded` | `BGSSaveLoadManager::EndLoadGame` | the radio, scripts, *sounds that are loaded at first* |

Five more things worth knowing:

- `CompanionDismissed`: no code sends it, so scripts never get `OnCompanionDismiss` from the program itself.
- `LimbCrippled` from `Actor_ConditionModifiedCallback` is sent with `is_partial` for one of its two cases; power armor never sets it.
- `TrapTouched`: the original gives zeros for the place and the velocity when it begins, and never fills them in when it ends. So nothing is kept for the end.
- `LineSpoken` could carry something to do afterwards, as scenes do, but both callers give nothing. It has no such field here.
- `PlayerFell` has the damage, although scripts call it a distance.

Not here, as they have sources of their own in the original: events of workshops (`Workshop::ItemPlacedEvent` and so on), the radio, the inventory, actor values, menus, and the events with which the story manager starts quests (`quests/event.rs` in `2-quests`).

## How to use it

1. `Engine` gets two fields, `events: Events` and `listeners: Listeners<...>`, with an enum of the parts of the game that listen. F4SE's plugins need a variant with a number. Neither is added here, as `engine.rs` belongs to others.
2. Senders call `engine.events.send(...)`.
3. `Game::run` calls `deliver` at the end of every stage that sends events. Closer to the original is after each system inside of a stage. It has to be empty before saving and loading.
4. Whoever listens and calls something that sends to the queue of the engine moves that over with `Reply::send_all`. Otherwise it is told later than in the original.
5. Scripts turn an `Event` into a `Happening` of `2-script-events`, statistics into an `Event` of `2-statistics`. Those have names of their own for a few fields, and need facts that events do not have, such as keywords.
6. Scripts keep the `FollowUp` of an event with the function that they run for it, and give it back when that is over. Whoever owns the scene, quest or terminal then does what it says. For a quest that is to send `QuestStageDone`.

## How it was compared (C1)

`crates/f4-oracle/tests/world_events.rs`, 3 tests, 2 s in debug. The game's own functions make the events from their arguments, keep the lists, and call listeners that are made here.

| Test | What |
|---|---|
| `each_kind_says_the_same` | 200 random events of each of the 83 kinds. Somebody who left is not told |
| `listeners_are_told_in_the_same_order` | 10,000 series of up to 30 steps with 1 to 3 kinds and 5 listeners. While they are told, they send other events, let somebody join or leave, and keep events |
| `saves_have_the_same_follow_ups` | 10,000 times the bytes that the game writes, and what both read from them: also cut off, in another case, with a zero in the name, or with an unknown name |

Stand-ins: the weapon for bare hands, the list of materials, and the list of form numbers in a save. Hits in a fight are in the game's own `HitData`, and are asked with the game's own functions.

**Planted errors:** 13, all caught. One of them, a zero in the name of a follow-up, was missed at first; the test now tries that.

## Not tested

- **What a field means.** The test shows that each part of an event arrives where the original keeps it. That the second flag of `LimbCrippled` means "partial", for example, comes from the names in the C++ and from who sends and reads it. If a field had the wrong name, the test would not notice.
- When the game sends the events: that was read, not run. The order in which listeners join at the start was read as well.
- Flags of a hit beside the five that listeners look at, the command of V.A.T.S. that a hit belongs to, and the modified weapon. V.A.T.S. and power armor need the last two: whoever ports them adds them to `Strike`.
- A projectile that the weapon itself overrides. `Hit::in_fight` is given the one that flew.
- Events from several threads. The original locks each list; here there is one queue.

## Decisions, with reasons

- **A queue, and not a call in the middle of something else.** Senders need not lend everything to everybody, which the original's way asks for. What one can notice is when somebody is told, not in which order.
- **`deliver` tells in depth**: what follows from an event comes before the next listener of it, because that is the original's order, and scripts see it.
- **Things go by `FormId` and not by key.** The original holds on to the reference until all are told. Here it may be gone by then, and a key would find nothing, as for `Loaded` or `Deleted`. Scripts, quests and saves want the number anyway.
- **`Listeners` takes any type**, so that this crate knows nothing of those above it.
- **Kinds are as in the original**, one for each source, because the order of listeners and who waits belongs to one. So `Died` also says that somebody begins to die.
- **Text is `Arc<str>`** and not `Name`, as `2-statistics` found that a `Name` takes the spelling that was used first.

## Rows for CHANGES.md

| What | The original | Here | Who could notice | Test |
|---|---|---|---|---|
| Listeners that answer each other without an end | The program ends when its stack is full | After 127 events that follow from each other, the next one waits for the next time | Nobody, but for a mod that would crash the original | `an_endless_answer_waits_for_the_next_time` |
| When listeners are told | At once | When the queue is delivered, in the same order | Nobody, if it is delivered often enough | `listeners_are_told_in_the_same_order` |

## Rows of the ledger

263 of the 270 open rows of `TESObjectREFR_Events.cpp`, all with `cargo xtask mark -`:

| Status | Rows | What |
|---|---:|---|
| `ported` | 82 | `RegisterFor...`, now `Listeners::join` |
| `ported` | 82 | `UnregisterFor...`, now `Listeners::leave` |
| `ported` | 84 | `Send...`, now `Events::send` |
| `ported` | 9 | What listeners ask about a hit; follow-ups in saves |
| `dropped` | 2 | Adding and removing names of follow-ups: they are fixed |
| `generated` | 4 | An empty source, an empty array, and a search in one |

The other 7 are `BSStorage`, which the map gives to slice 50.

Left for others, but shown by the same tests, as the copies for these events run in them: `BSTEventSource::RegisterSink` 0x140025040, `UnregisterSink` 0x140026ac0 and `Notify` 0x1409e4380, which hundreds of rows are `merged` into. The map of the interface gives them to `hud-frame`. Loading and saving of each follow-up (`SceneResultsCallBack::Save` and so on) is compared here too, but the rows belong to scenes, quests and terminals.

## Slices that should follow

- **Put it into the engine**: the two fields, the enum of listeners, and where `Game::run` delivers.
- `2-script-events`: from `Event` to `Happening`, and keeping `FollowUp` with a running function.
- `2-ref-actions`, `2-cells`, `2-inventory`, `2-quests`, `2-dialogue`, `2-settlements`: send what the table says.
