# 2-unreachable: functions that nothing reaches, in all ledgers

Nothing was ported, and there is no new dependency. **3,911 open rows are closed as `dropped`**, 0.9 MB of machine code. 72,657 rows are `todo` after that.

- **It is not 16,000, as the brief expected.** The maps of Havok, forms, menus, scripts and the engine closed most of the 20,361 themselves in the meantime. 4,218 were left.
- **307 of these stay open**, as branches of other tasks change them already: `2-mixer` 102, `2-path-builder` 40, `2-ai-tree` 39, `2-train4` 39, `2-script-events` 38, `2-ai-values` 15, `2-heads` 14, and 20 in eight others. Those who own them decide.
- **The rule of `2-map-rest` was too sharp.** It missed two kinds of callers, see below. Of the rows closed earlier with its reasons, 34 of Scaleform and two of the C library are certainly alive, and 134 others may be. They are not `todo`, so they were left alone: see "Rows that were closed too early".

## The rule

A function is `dropped` if nothing leads to it from the entry, the tables that run before `WinMain`, code that belongs to no function, or a distance from the start of the image in read-only data. The nodes are all functions and all data with a name. What leads from one to another:

- an operand of an instruction, or an address in data;
- **new: a place counted from the start of the image**, `[register + register*8 + 0x36e1d20]`. Compilers read tables that way, and `reach.py` did not see it;
- **new: the 154,974 functions and blocks that the executable has and the ledger does not.** `2-map-forms` and `2-map-havok` found them too, `reach.py` did not know them;
- **new: what an exception runs** (destructors, `catch`) belongs to the function that describes it, and is reached only with it;
- four bytes that could end a call, a jump or an address, wherever they are in code.

Whatever is unclear keeps a function alive. So some dead ones are still `todo`: an aligned number in read-only data that is by chance the distance of a function counts as a reference.

Two reasons are in the ledger: "nothing in the executable refers to it" (2,152 rows) and "nothing that the game calls leads to it" (1,759, which only dead code or tables of dead classes use).

| Kind | Rows |
|---|---:|
| Ordinary functions, methods and instances of templates | 1,877 |
| Lambdas, and functions made for one lambda | 956 |
| Members of containers and pointers | 725 |
| Constructors | 215 |
| Destructors | 113 |
| Start-up and shut-down code: copies for static members of templates, of which the linker put only one into the table | 25 |

By ledger: `game-ai` 799, `shared-tesforms` 466, `game-interface` 435, `gamebryo-corelibs` 419, `bsmain` 246, `game-script` 238, `bsshader` 200, `bsgraphics` 199, `jsoncpp` 144, `bsscript` 136, `bsanimation` 125, `shared-misc` 117, `shared-ai` 72, `shared-facegen` 65, `shared-formcomponents` 64, `bsmenu` 51, `shared-animation` 44, `facegen` 40, `bshavok` 16, `shared-havok` 10, `Havok-common` 9, `Havok-physics` 6, `game-dialogue` 2, `Havok-cloth` 2, `shared-nvflex` 2, `Havok-behavior` 1, `Havok-animation` 1, `Scaleform` 1, `Havok-geometry` 1.

## Proof

**Every row, not only a sample.** `unreached.py proof` searches each byte of the file for anything that could mean one of the 3,911 addresses: the address itself, its distance from the start of the image, and its distance from that place. It knows nothing of instructions while it searches, and looks afterwards at what is there.

| Found in something that is reached | Places | What they are |
|---|---:|---|
| The address itself | 0 | The 211 that exist are in tables that nothing uses |
| Bytes in code, but not what the instruction means | 1,221 | Numbers, parts of two instructions, other targets |
| An operand of that value | 11 | Offsets of fields: 0x2fc0 in `MovieImpl`, 0x5a80 in `PathManagerImpl` |
| In data | 39 | None lies at a multiple of four: shaders of Scaleform, and the middle of other addresses |
| Between functions | 14 | The middle of jumps one after the other, and of a jump into a DLL |

The 64 of the last three lines were all read.

**200 random rows** were read with everything that could lead to them (`unreached.py sample 1 200`). None is reached. 61 have no place in the file at all. The others have calls and jumps from code that is itself dead, tables of classes that nothing makes, or bytes that mean something else.

**Planted errors:** 300 random open rows that are reached were put through the same search. The first version found 275. All 25 that it missed were start-up code, as the table that runs before `WinMain` has no name and was taken for a part of what lies before it. Now a table ends where no address follows, and **300 of 300 are found**. The 3,911 rows were then checked again: none changed.

**What the rule cannot see**

- An address that is computed while the program runs, other than through a table. None was found, and none was searched for in all of the code.
- Whether code that can be reached ever runs. Much of it does not.
- F4SE and its plugins, see the next section.
- Data without a name counts as part of what lies before it. For tables of addresses this was checked as above.
- Nothing was run: all of this was read in the file, version 1.10.163.

Addresses of the sample, without the leading `0x`: 140013840 14002c680 14003a940 14004f480 14014c830 14014ee70 1401657b0 140193150 140197070 1401a0770 1401a8b40 1401c99d0 140218fd0 1402a6e00 1402f0930 14033f900 140370180 1403b3590 1403b98c0 1403cfa30 1404190b0 14041c1e0 140499bc0 1404e3610 1405fa010 14061caf0 14066c110 1406719d0 1406a71f0 1406c7320 14080bcb0 14080d150 1408447b0 14085a8a0 140886d90 140897a70 1408b26f0 1409b7320 1409d2bf0 1409d5f00 1409d8e40 1409db430 1409f0ee0 140a872d0 140abc630 140adf0e0 140b22c80 140b2d0d0 140b7a1a0 140bcef50 140be5a60 140c29dd0 140dc8150 140dd8c50 140ddab00 140ddb3a0 140e0a970 140e17bf0 140e660b0 140e6b080 140e86510 140e90a80 140ec50d0 140ec67e0 140ec9460 140ede270 140f029d0 140f02dd0 140f05580 140f40730 140f410e0 140f99770 140f9d7b0 140fa5980 140fda060 140ffb1c0 141020fb0 1410355f0 141035e40 141048ea0 14108b8d0 14110a890 14110d4d0 14118a540 1411caeb0 14120a430 14120ce50 14125f680 141266e20 141277a60 14129f310 1412a4740 1412b7070 1412c35d0 1412c63c0 1412ccf40 1412d20f0 1412e57a0 1412ecde0 1412f7410 1412f7ce0 141316c80 141329930 1413571c0 1413a4d00 1413b9770 141421e10 141423df0 14142a580 14144c6e0 14146fb10 1414711c0 141485a80 141488e30 1414897c0 141492300 141492a20 14149e550 14149ff60 1414a27b0 1414a3dd0 141647fd0 141648e80 1416f7080 141b3edc0 141bc5230 141bd20f0 141bda230 141bdc340 141be0530 141be8ab0 141bef770 141bf5830 141bf7e20 141bfa050 141c062f0 141c13520 141c1cee0 141c21a00 141c3cb20 141c74880 141c805c0 141c853a0 141c8ea70 141c9aab0 141caf0d0 141cb64f0 141cc1620 141cc6860 141ceb3e0 141cebfc0 141cecb40 141ceda80 141ceeed0 141cfa9d0 141cfdef0 141d00fd0 141d08850 141d1ad40 141d38bd0 141d3d2c0 141d3d5b0 141d498e0 141d54650 141d5b280 141d63b90 141db3d90 141f8caa0 142045780 142111a90 142115050 142117180 1426e60a0 1426eaab0 1426f3ec0 1426f41e0 142724780 142768450 14278fec0 142790380 1427b5940 1427d7170 14280aa70 1428395f0 142858050 142859260 14288b910 1428a1d50 1428b0b80 1428c5b00 142930d00 142932a70 142932f40 142935ae0 142935b10 1429734d0 142a76ab0 142bc2790 142bd9410 142bf9ea0

## What plugins of F4SE could call

**The headers could only be known in part.** They are not here, and nothing was downloaded. But 703 files of the decompilation say which names they took from F4SE 0.6.23 or CommonLibF4. That gives 162 functions by address. **None of them is among the rows closed here**, so none had to stay open.

A plugin that wants one of the others has to find it by its address, which is likely only where the game offers no other way. By that, from most to least likely:

1. Questions and small changes to people, references, cells and forms. The game has them inlined, so a plugin that wants the same answer may call the copy.
2. Looks of people: `TESNPC`, `TESRace`, `BSFaceGenUtils`.
3. Scripts: looking up types, functions and flags in `BSScript::ObjectTypeInfo`, and binding objects.
4. Nodes, geometry, shaders and textures.
5. Menus, and cameras.

Unlikely: containers, lambdas, constructors and destructors. Plugins bring their own templates, and make objects through factories or start-up functions that are alive. The same goes for jsoncpp, DirectXTex, FaceGen and Gamebryo's collision.

These 675 rows are the candidates, listed below. The survey of M11.0 has to compare what plugins call with all `dropped` rows, and not only with these.

**People, 92 rows**

- `Actor`: ComputeMovementType 140dbd1f0, DisplaySubTitleCallback 140da9ab0, GetActorLevel 140dea8f0, GetActualAimLooking 140db75d0, GetAlertSearch 140d73e30, GetAnimationMoveDelta 140d7f2e0, GetBanking 140d984c0, GetCurrentNodeIndex 140db0490, GetDogNose 140d8a680, GetRiderHandle 140e0f200, GetShowHealthBar 140d9c290, GetSoul 140e154d0, GetSoundCallbackSuccess 140deb7b0, GetSpeedBaseFromMoveMode 140dc3ef0, GetUpdateTimeSinceLastUpdate 140dc1320, InitiatePickPocketWarning 140d95e40, IsCloseToGround 140d9c1c0, IsEscorterBehind 140d97520, IsWaitingForAvoidance 140daf840, PathFindImmediate 140d895e0, ProcessMovementControllerMessages 140d7cc10, QStartSceneInfoRun 140df0290, SetDoNotRunSayToCallBack 140df32b0, SoundFileCallBack 140da99e0
- `AIProcess`: AddAvoidPathingArea 140e3a1e0, CleanUpAfterProcessUseWeapon 140e60370, ClearDefaultAndWeaponAnimationSubGraphs 140e71250, ClearMuzzleFlash 140e782a0, ForEachActorKnowledge 14053f1f0, ForEachActorKnowledge 140dd47f0, ForEachActorKnowledge 140dd4880, GetBleedoutAttacker 140e79520, GetBleedoutTimer 140e79480, GetCurrentDestinationRadius 140e29e60, GetDetectAlert 140e378d0, GetNextGreeting 140e3cef0, IsWandering 140e29160, ProcessUseFurniture_MiddleHigh 140e83750, QTorchEvalTimer 140e76860, SetAutomaticFireAtLeastOnce 140e3c750, SetBleedoutTimer 140e794a0
- `PlayerCharacter`: CanSaveOnPause 140eb8df0, CopyToInventoryActor 140e9bf30, GetDialogueViewingOffsetAngle 140ea28c0, GetTotalDistanceToTarget 140ea54f0, GetWaterCell 140e9a720, HideShield 140e99940, LoadSharedPlayerDataOnActor 140eacde0, ModPickPocketWarning 140eb1d00, PlayImpactBasedHitShader 140eb0b60, RemoveSayOnceTopicInfo 140eb8090, SetDialogueCameraConsiderResume 140ef54c0, SetPlayerStartSpells 140eb02c0
- `ProcessLists`: DistanceListCompareFn 140f0eb90, GetMovementState 140f10af0, InitPackageLocations 140f05580, MoveFollowersOnToPlayer 140f0a0e0, QPlayerActionsCommentTimer 140eeda20, RemoveActorInCombatFollowerFleeTargetLists 140f0b820, StopAllActorsInDialog 140f0e660
- `TESRace`: AddDefaultHeadPart 140602c50, GetOwnerMorphGroupForPreset 140604da0, ImportBodyMorphBoneModifiers 140604f90, RemoveDefaultHeadPart 1406030a0, SetDefaultHeadPart 140602eb0, SetFaceDetailsTextureSet 140606780, StripFacegenTextures 1406038c0
- `TESContainer`: AddDuplicateObject 14014ed70, AddObject 14014e9d0, AddToHead 14014f430, GetFilteredObjects 14014f340, RemoveContainerObject 14014ee70
- `TESNPC`: GetFaceCustomizationTextureFileName 1405b57f0, GetFacialHairColor 1405b5140, LoadSharedPlayerData 1405bd020, RemoveHeadType 1405b9e50, ScaleSkinBone 1405b26d0
- `ActorMover`: IsRequestComplete 140f20a70, IsRequestCompleteResend 140f20ba0, RequestRotateActor 140f20350, RequestRotateActor 140f20650
- `TESActorBaseData`: GetFactionReaction 140149910, HasCircularTemplateHierarchy 140149410, IsActorBaseInTemplateHierarchy 1401495d0, QBaseTemplateForm 140148880
- `TESFaction`: AddRankDataAtIndex 1405a6430, GetRankName 1405a5370, RemoveRankData 1405a6300, SetRankInsignia 1405a5470
- `ActorValue`: QREFLECT_DAMAGE 140fc2f10, QSHOUT_RECOVERY_MULT 140f8bf70
- `BGSBodyPartData`: AddBodyPart 14055f6d0

**References, cells and inventories, 92 rows**

- `TESObjectREFR`: CanBeActivateParent 1403f53d0, CanCollectObject 140401320, CheckActivateParentLoop 1404812d0, CullChildMarkers 140410980, DamageObject 1403ef2d0, ForEachEquippedItem 140e188b0, ForEachEquippedItem 140e18950, ForEachInventoryItem 1404204e0, ForEachInventoryItem 140b2c2c0, ForEachInventoryItem 140dd92a0, GetBestArmor 1403ff2d0, GetCurrentCharge 14047e410, GetDistant3DDataFromFile 14040e9e0, GetLightingObjectType 1403f3420, GetTimeLeft 14047ebc0, HavokActivateCallback 1403f5bf0, IsHavokStillActive 1403f5b20, IsRefInExterior 1403f5360, SetAcousticParent 140481210, SetCurrentCharge 14047e460, SetPlayerRefr 140ef5590, SetRadioIgnoreDistance 14047cbc0, SetRadioMaxWeakSignalDistance 14047ceb0, SetRadioMinWeakSignalDistance 14047cd30, SetRank 14047f260, SetSpawnContainer 140480b90, SetTimeLeft 14047ec50, SortsBeforeRef 1403ed8e0, UpdateMultiBoundPrimitive 14040a4c0, UpdateMultiboundShapeTransformsRecursive 140410fc0
- `TESObjectCELL`: AdjustCoordForNorthRotation 1403c0ef0, BuildCollectedObjectsForRefs 1403b6cb0, CalcCollectedObjectKeyForRef 1403b7b30, ClearPersistentRef3D 1403c0dd0, CullNonMarkerNodeMarkers 1403bfdd0, FindParentMultiBoundNode 1403e2d30, ForEachReference 1404996a0, ForEachReference 140841c60, GetCombinedRefSet 1403b6300, GetDestructibleObjectList 1403b8990, GetWaterRefList 1403e2690, IsCombinedObjectRef 1403b3590, LoadRenderFailureData 1403bf7f0, ProcessAddonNodesForRefs 1403c5840, RegisterAllWaterRefs 1403b8440, RemoveDuplicateReferences 1403e3500, SaveGameTest 1403b8800, SetRegionList 1403b4c90, UnregisterAllWaterRefs 1403b8510, UpdateTrees 1403b98c0
- `TESObjectLAND`: AddTexturePercent 14039e3c0, FillLands8 14039d150, FreeLowUseTextures 14039ed80, GetFirstFreeIndex 14039d960, GetTextureIndex 14039d910, GetTexturePercent 14039dcd0, IsLandMarkedHiRes 1403a6d30, RunGeometryEnum 1403a5fd0, RunGeometryEnumBlock 1403a70e0, VertexInRect 1403a5e10
- `BSVisit`: TraverseScenegraphAVObjects 141bceb20, TraverseScenegraphGeometries 142823a80, TraverseScenegraphGeometries 142823d90, TraverseScenegraphGeometries 142841f30, TraverseScenegraphNodes 1402e3060, TraverseScenegraphNodes 1427d4a40
- `BGSInventoryItem`: ForEachStack 1401a9830, ForEachStack 1401a9890, ForEachStack 140a98c50, HasExtra 1401a6dc0
- `TESDataHandler`: ForEachFormOfType 1402e9220, ForEachFormOfType 140398060, ForEachFormOfType 1404993f0, ForEachFormOfType 14053f760
- `InventoryUserUIUtils`: GetTotalDamageTypesInfo 140aef920, GetTotalResistTypesInfo 140aefb70, PopulatePaperDollInfo 140af00d0
- `InventoryUserUIUtils::TheBestFunctor`: StoreBest 140af1350, UpdateItems 140af12c0, operator() 140af1170
- `Workshop`: EnumerateLoadedWorkshops 1401f56c0, ExportPowerGrid 1401f3180, SetIsWorkshopItem 1401f5770
- `BGSInventoryList`: ForEach 14041c830, ForEach 140e89c30
- `TES`: ForEachLoadedCell 1401df1e0, ForEachLoadedCell 140841bd0
- `TESWorldSpace`: CalcCurrentVisitableDims 140496df0, ForEachCell 140498fe0
- `BGSInventoryItem::GetEquippedStackFunctor`: operator() 1401aa0b0
- `BGSInventoryItem::Stack`: InitLoadGame 1401a5bb0
- `InventoryUserUIInterfaceEntry`: DropItem 140aecc40

**Forms: weapons, armor, books, quests, modifications, 127 rows**

- `TESCombatStyle`: DisplayDebugText 14030f3e0, QAccuracyMult 14030ea80, QAdjustRangeMult 14030eaf0, QAttackIncapacitatedMult 14030e9e0, QAttackWhenIncapacitatedMult 14030e9f0, QAvoidThreatChance 14030e950, QBashAttackMult 14030ea40, QBashMult 14030ea20, QBashPowerAttackMult 14030ea50, QBashRecoiledMult 14030ea30, QBlockWhenIncapacitatedMult 14030ea60, QCircleMult 14030ea90, QCoverSearchDistanceMult 14030eb30, QCrouchMult 14030eb00, QDefensiveMult 14030e930, QDodgeThreatChance 14030e960, QEvadeThreatChance 14030e970, QFallbackMult 14030eaa0, QFlankDistanceMult 14030eab0, QFlankVarianceMult 14030eac0, QGroupOffensiveMult 14030e940, QMagicScoreMult 14030e9a0, QMeleeScoreMult 14030e980, QOffensiveMult 14030e920, QPowerAttackBlockingMult 14030ea10, QPowerAttackIncapacitatedMult 14030ea00, QRangeMult 14030eb20, QRangedScoreMult 14030e990, QShoutScoreMult 14030e9b0, QSpecialAttackMult 14030ea70, QStaffScoreMult 14030e9d0, QStalkTimeMult 14030ead0, QStrafeMult 14030eae0, QUnarmedScoreMult 14030e9c0, QWaitMult 14030eb10
- `BGSMod::Property`: CompareEQ 1402f08e0, CompareEQ 1402f0980, CompareGE 1402f0950, CompareGE 1402f09d0, CompareGT 1402f0940, CompareGT 1402f09c0, CompareLE 1402f0930, CompareLE 1402f09b0, CompareLT 1402f0920, CompareLT 1402f09a0, CompareNE 1402f0900, CompareNE 1402f0990, CompareStringEQ 1402f0a00, CompareStringNE 1402f0a10, CompareWithin 1402f0960, CompareWithin 1402f09e0
- `BGSMod::Filter::Compiler`: Push 14004f400, Push 14004f420, Push 14004f480, Push 14004f4e0, Push 14004f590, Run 14004f6f0, ScanAndType 1400501b0
- `TESObjectBOOK`: SetActorValueToAdvance 140336940, SetAddsPerk 140338780, SetAdvancesActorValue 1403387d0, SetPerkToAdd 140336a80, SetTeaches 1403369e0, SetTeachesSpell 140338910
- `TESObjectWEAP`: GetCriticalEffect 140e0d6f0, GetFastEquipSound 140f8bdd0, GetFiringRumbleDuration 140359800, GetIsMinorCrime 140e0d730, GetReach 140deb730, SetIronSightFOV 14034c910
- `BGSDestructibleObjectForm`: FindBlastNodes 14013bb60, FindDamageStageNodes 14013bf40, FindDebrisNodes 14013bd90, RemoveStage 14013a1a0, SortStages 140139f90
- `BGSCameraPath`: ContainsChild 1404a0a10, DetachFromParent 1404a0ae0, InsertChildAtIndex 1404a0750, InsertShotAfter 1404a0ba0
- `BGSScene`: AddActorAlias 14058aa30, AllowFaceTarget 14058d630, CompleteActionforRef 14058d820, SetSceneActorFlagValue 14058c870
- `TESBoundObject`: ApplyMods 140324540, CalcBoundingBox 140324960, CalcBoundingBoxRecursive 140324b10, SetBoundMinMax 140324630
- `TESTopic`: AddTopicToSortedList 140619c80, CompareTopics 140619db0, InsertTopicInfosAt 14061c240, SortTopics 140619e70
- `BGSMod::Filter::Reader`: HasData 14004f1e0, PopPropertyI 14004f380, PopString 14004f3c0
- `BGSStaticCollection`: AddRefToDataMap 1402fd4c0, CreateClone 1402fdd10, RemoveObjectFromDataMap 1402fd7c0
- `TESForm`: FreeFormBuffer 140154db0, InitItemTT 1400548c0, MakeUniqueEditorID 140152770
- `TESIdleForm`: ContainsChild 1405a9780, DetachFromParent 1405a9820, InsertChildAtIndex 1405a9540
- `TESIdleManager`: FindActionForRootIdle 1405aa5e0, GetLooseIdleArray 1405aaee0, IsRootIdle 1405aa550
- `TESQuest`: AddBranch 1405dfbe0, CollectInstanceData 1405e0740, CompleteREFSceneAction 1405d6d10
- `TESReactionForm`: GetHighestReaction 1401657b0, GetLowestReaction 140165710, RemoveReactionItem 140165fd0
- `BGSMod::Filter::Tester`: PopProperty 14004f340, Run 14004fc60
- `BGSMod::Attachment::Mod::Data`: GetSaveSize 1402f1830
- `BGSMod::Container`: CollectAttachments 14004a7d0
- `BGSMod::Container::Data`: GetSaveSize 14004a490
- `BGSMod::Property::BridgeI`: Compare 1402f0ad0
- `BGSMod::Template::Item::Data`: CloneNameKeywords 1400504d0
- `BGSScene::AllowFaceTargetFunctor`: operator() 140590e30
- `BGSScene::SetSoundForRadioActionFunctor`: operator() 140591120
- `BGSSceneActionDialogue`: KillSDM 1405988d0
- `BGSTypedFormValuePair`: RemoveForm 140155280
- `TESObjectARMA`: ImportBoneScaleModifiers 14032f3b0
- `TESObjectARMO`: BuildDefaultModelList 140332c00
- `TESObjectDOOR`: BreakTeleportLink 14033f6d0
- `TESQuest::ForEachTopicFunctor`: operator() 1405efde0

**Scripts, 106 rows**

- `BSScript::TypeTraits`: CreateVarFromValue 141319d30, CreateVarFromValue 14133de50, CreateVarFromValue 14143b050, CreateVarFromValue 14144c6e0, ExtractFromVariable 14143b6d0, GetFromStackFrame 1412c8950, GetFromStackFrame 1413a0050, GetFromStackFrame 1413a00a0, GetFromStackFrame 1413a0540, QTypeInfo 140550120, QTypeInfo 1412c6340, QTypeInfo 1412c63c0, QTypeInfo 1413a3f10, QTypeInfo 1413a3f90, QTypeInfo 1413a4010, QTypeInfo 1413a4090, QTypeInfo 1413a4110, QTypeInfo 1413a4190, QTypeInfo 1413a4210, QTypeInfo 1413a4290, QTypeInfo 1413a4310, QTypeInfo 1413a4390, QTypeInfo 1413a4410, QTypeInfo 1413a4490, QTypeInfo 1413a4510, QTypeInfo 1413a4590, QTypeInfo 1413a4610, QTypeInfo 1413a4690, QTypeInfo 1413a9530, QTypeInfo 1414447f0, QTypeInfo 141444870, QTypeInfo 1414448f0, TypeMatches 1413a4a00, TypeMatches 1413a4d00, TypeMatches 1413a95b0, TypeMatches 1413e6b50, TypeMatches 141444ec0, TypeMatches 141444f20, TypeMatches 141444f80, TypeMatches 141444fe0, TypeMatches 141445040, TypeMatches 1414450a0, TypeMatches 141445100
- `BSScript::ObjectBindPolicy`: FillBoundInfoBuffer 1426e3e90, FindBoundObject 1426e43a0, GetBoundInfoSaveSize 1426e4a30, GetBoundInfoSize 1426e3d10, HasBoundInfo 1426e29d0, UnbindObject 1426e3ca0, WriteBoundInfo 1426e4e10, WritePropertyValue 1426e5b90, WriteSingleValue 1426e60a0, WriteString 1426e48a0
- `BSScript::ObjectTypeInfo`: FindUnlinkedFunction 1426f7970, GetUserFlagValue 1426f3240, GetVariableInitialValue 1426f37e0, GetVariableUserFlags 1426f3450, HasStateFunction 1426f3ec0, HasStaticFunction 1426f3b30, StateFunctionHasUserFlag 1426f41e0, StaticFunctionHasUserFlag 1426f3d70
- `GameScript`: BindCObject 1412c6aa0, BindCObject 1412c6c00, CreateVarFromValue 1412c65e0, CreateVarFromValue 1412c6850, LogFormError 1413592b0
- `GameScript::`anonymous namespace'`: FixupFilename 141344ab0, InitializeFactories 1412d4af0, OutputEventRegistrationToLog 1412ee380
- `Script`: CheckParentQuest 1404e3610, ClearAllProfilerTimers 1404e5120, CopyResultScript 1404e1b60
- `BSScript::ErrorLogger`: PostError 142725b00, Reset 14270a780
- `BSScript::Internal::AttachedScript`: QLoadedFromDisk 142768450, operator= 14275d4f0
- `BSScript::Internal::`anonymous namespace'::WriteObjectTableFunctor`: QSuccess 142768660, operator() 14275f150
- `BSScript::ObjBindPolicyInternal::CalculatePropertySizeFunctor`: CalculatePropertySize 1426e62d0, CalculateSingleValueSize 1426e6420
- `BSScript::ObjBindPolicyInternal::FindBoundObjectOnParentFunctor`: QFound 1426eaab0, operator() 1426e99a0
- `BSScript::Struct`: ClearCircularRefsToSelf 14271c670, Reset 14271c4b0
- `BSScript`: FormatError 14270b000
- `BSScript::BoundScript`: ForEachProperty 1426e7510
- `BSScript::Internal::VDescTable`: GetLocal 1427094e0
- `BSScript::Internal::VirtualMachine`: CleanUpScriptList 142742800
- `BSScript::Internal::`anonymous namespace'::BuildReloadListFunctor`: operator() 14275e1b0
- `BSScript::Internal::`anonymous namespace'::WriteObjectsFunctor`: operator() 14275f220
- `BSScript::ObjBindPolicyInternal::ClearBoundInfoFunctor`: operator() 1426e97e0
- `BSScript::Object`: DestructVariables 1426ed620
- `BSScript::SelfTraits`: IsValid 141447890
- `BSScript::UnlinkedTypes::Function`: SetLocalCount 142793bc0
- `BSScript::UnlinkedTypes::InstructionStream`: AddToStringTable 14278bfd0
- `BSScript::`anonymous namespace'::MemberArrayBuilderFunctor`: operator() 1426fa6b0
- `GameScript::Internal::AnimationCallbacks`: QEmpty 1412d2d20
- `GameScript::Internal::HitRegistrationList`: AddRegistration 1412ee540
- `GameScript::Internal::LatentAnimationCallback`: Send 1412c8bb0
- `GameScript::Internal::LatentPathingCallback`: ResumeLatent 14133fb80
- `GameScript::SoundMgrInternal::SaveSoundCallbacksFunctor`: operator() 1413571c0
- `GameScript::`anonymous namespace'::HitFilterSet`: SaveEmpty 1412ed1f0
- `GameScript::`anonymous namespace'::MagicEffectApplyFilterSet`: SaveEmpty 1412ede80
- `GameScript::`anonymous namespace'::SavePathingCallbackFunctor`: operator() 141341380
- `GameScript::`anonymous namespace'::ScriptTimerRelayFunctor`: operator() 14146ef50
- `ScriptLocals`: CopyActionList 1404e0ce0

**Menus, 31 rows**

- `BSScaleformManager`: IsNameValidANSI 142111a90, IsNameValidUTF8 142111b60, LoadMovieDef 142111190
- `PipboyManager`: GetItemAnimOnClose 140f8bdf0, QPipboyExamineMode 140b97d20
- `TweenMenuCameraState`: SetCameraPosition 141255fc0, ZoomInAndCloseCamera 1412560f0
- `UI3DSceneManager`: SetCameraFrustumForPipboy 1412b7070, SetVatsEffectCamera 1412b7170
- `nsQuestMenuUtils::GetQuestTargetInfoFunctor`: HasFoundFormId 140c3a3c0, operator() 140c39a60
- `BSGFxDisplayObject`: SetTextHTML 14210d730
- `BSGFxShaderFXTarget`: GetFlashObjectShadedBackgroundSettings 1420f2040
- `ExamineMenu`: CreatePropertyModList 140b1bda0
- `HUDActionPointData`: AddSegment 140be5a60
- `HUDModes`: Init 140a4eff0
- `HUDRollover`: ShowRolloverNoun 140ab1e80
- `Interface3D::Renderer`: GetHasOffscreen3D 140ae5e20
- `LooksMenu`: AddControl 140b41440
- `MenuControls`: RegisterHandler 1412a7fa0
- `MenuCursor`: RefreshCursorPos 142113c40
- `MenuLight`: AttachLightsToNode 1412b7610
- `MessageMenuManager`: DisableCurrentWarningContext 1412adbb0
- `StartMenuBase`: StopRemapMode 140bbf7d0
- `TitleSequenceMenuUtils`: ShowTitleSequenceMenu 1412b4f60
- `TutorialMenu`: LoadGame 1412b56f0
- `UI`: QUseLargeCacheRenderMode 142042320
- `UIMessageDataFactory`: CreateT 1412bb090
- `WorkbenchMenuBase::ModChoiceData`: operator= 140bebca0
- `WorkshopMenu`: PlaceAndAttachItem 140bf5480
- `nsContainerMenu::BatteryCollector`: operator() 141269190

**Cameras, 7 rows**

- `PlayerCamera`: GetBody 14124ca20, PushStateQuick 14124e8d0, StartIronSightsMode 14124b030, StartTweenMenuMode 14124b5e0
- `WorldCameraMode`: DoImmediateTransition 140840c60, SwitchWorldToLOD 1408412d0, Update 1408410f0

**The scene, its meshes and the renderer, 220 rows**

- `NiControllerSequence`: AddInterpolator 141c14b70, AddNameControllerPair 141c14780, ChangeBlendInterpolator 141c169a0, ClearTargets 141c155e0, ConvertOldNameControllerPair 141c17790, ConvertOldSequence 141c13520, CopySequenceMembers 141c16ab0, CreateAllSequencesFromFile 141c133b0, CreateAllSequencesFromFile 141c13420, CreateSequenceFromFile 141c131c0, CreateSequenceFromFile 141c132b0, GetKeyTimeAt 141c14430, GetKeyTimeAt 141c14590, GetObjectNameAt 141c14670, PopulatePoseSequence 141c15ba0, ReallocateArrays 141c17f40, RemoveInterpolator 141c138f0, SetPriority 141c16cd0, SortByBlendInterpolator 141c17040, StartBlend 141c15860, StartBlend 141c15900, StartMorph 141c15a50
- `NiControllerManager`: AddAllSequencesFromFile 141c0d120, AddSequenceFromFile 141c0cce0, AddSequenceFromFile 141c0cf00, BlendFromPose 141c0e9a0, BlendFromPose 141c0eb00, BlendFromPose 141c0ec70, BlendFromPose 141c0ed00, BlendFromSequence 141c0dda0, BlendFromSequence 141c0dfc0, BlendFromSequence 141c10c50, ClearCumulativeAnimations 141c0e6e0, CreateTempBlendSequence 141c0f9e0, GetAccumulatedTransform 141c0e7c0, Morph 141c0e390, RemoveAllSequences 141c0d9a0, RemoveSequence 141c0d690, RemoveTempBlendSequences 141c0f790, SetAccumulatedTransform 141c0e8b0, SetSumWeight 141c0f030, StopMorph 141c0e530
- `NiString`: AllocateAndCopyHandle 142975070, Concatenate 1429735b0, ContainsNoCase 142972aa0, CopyOnWriteAndResize 1429754d0, DecRefCount 142975130, FromBool 142974410, GetSubstring 1429727f0, Left 142972d40, Length 142972530, Mid 142972c20, Replace 142972f90, Resize 1429752d0, Right 142972e60, ToPoint3 142973980, ToRGB 142973c40, ToRGBA 142973fd0, TrimLeft 1429733d0, TrimRight 1429734d0, operator= 142974930, operator= 142974a10
- `BSGraphics::Renderer`: CopyRenderTargetToRenderTargetCopy 141d15b70, CopyTexturesOffline 141d101a0, Create3DTextureFrom2D 141d35760, CreateContext 141d14ae0, CreateTextureFromFile 141d0f050, GetTextureDataSize 141d0f680, GetTextureDimensions 141d0f5a0, GetTextureTotalSize 141d0f7e0, IncRef 141d0d890, IsShaderConstantUsed 1428c9000, KillWindow 141d0a9e0, RemoveTextureArraySlice 141d100d0, SetDegradesEnabled 141d363e0, SetTextureRenderTarget 141d350f0, SetTextureRenderTarget 141d35160, SetVertexBuffer 141d35700
- `BSGraphics`: CreateComputeShaderFromCache 141d1ab10, CreateConstantTable 141d1ad40, CreateDefaultTexture 141d23310, CreateDomainShaderFromCache 141d1a5b0, CreateHullShaderFromCache 141d1a050, CreatePixelShaderFromCache 141d1b160, CreateShaderCache 141d19910, CreateShaderCache 141d19f60, CreateShaderCache 141d1a4c0, CreateShaderCache 141d1aa10, CreateShaderCache 141d1afc0, CreateVertexShaderFromCache 141d19af0
- `BSFaceGenUtils`: CoordsEqual 1406880f0, DoBoneNamesMatch 14068f480, DuplicateFaceTintData 140689380, GenerateMipmapLevels 140689440, GetFaceGenAnimationData 140687ea0, GetFaceGenMorphData 140687d10, GetFaceGenMorphDataHair 140687e10, InitFaceGenCoord 140687fe0, RemoveHairHighlight 14068dee0, RemoveSkinInstances 140689710, VerifyFileOkay 14068aed0
- `NiGeometryData`: AppendTextureSet 141baf2c0, ChoosePivot 141bb0040, CreateColors 141baf120, CreateTextures 141baf220, CreateVertices 141baedc0, HasNormals 141bb0720, IndexQSort 141bafde0, StoreNormalBinormalTangent 141baef20, VertexCompare 141baf750
- `BSGraphics::Utility`: AttachCustomizationRemapExtraData 141d2b380, CombineIntoTriShapes 141d2c430, ConvertBSDynamicTriShapeToBSTriShape 141d28660, ConvertBSDynamicTriShapeToBSTriShape 141d2d580, GetSSFMetadataFilename 141d2a020, LoadSSFMetadata 141d2a0f0, PackVertexData_ProcessAttribute 141d2d280, UndoCombinations 141d2c2d0
- `BSGeometryConstructor`: AddCircle 141ce2d00, AddCylinder 141ce2050, AddLine 141ce3620, AddShape 141ce2ee0, AddSphere 141ce1fb0, AddTriangle 141ce31e0, TransformVertices 141ce3ed0
- `BSLight`: AddObject 14285b4c0, AddObjectCullVis 14285b560, GetLuminanceToBound 14285c300, ParseObjectAddRadius 14285d690, ParseObjectAddRadiusRec 14285d4f0, ParseObjectRemove 14285d8f0, QShapeScale 14285f320
- `BSMultiIndexTriShape`: AddAdditionalTriList 1428be110, CopyMembers 1428bde10, CreateClone 1428bdd40, IsMultiIndexTriShape 1428be2e0, QAdditionalShaderProperty 14282fa50, RemoveAdditionalTriList 1428be180, SetAdditionalShaderProperty 1428be2f0
- `BSShaderData`: AddAlphaProperty 1427bdcc0, AddShaderProperty 1427bd9e0, GetShaderProperty 1427bdea0, SaveBinary 1427c0720, SetupWaterShaderFlags 1427be450
- `BSFaceGenDB::FG`: Demand 14066c110, ExistsIn 14066c400, GetCached 14066c460, Request 14066c8d0
- `BSGeometrySegmentData`: CalculateTotalNumPrimitives 141b9dae0, GetSegmentIDFromTriIndex 141b9d9a0, GetSubSegmentIndicesForBone 141b9cd80, IsValid 141b9cba0
- `BSGraphics::ResourceCache`: Init 141d1fd30, Init 141d1fdb0, Init 141d1fe30, Init 141d1ff30
- `NiAVObject`: GetTransIsIdentity 1401c9830, GetWorldBoundChange 141ba4aa0, QNoAnimSyncY 14170e490, UpdateObjectControllers 141b9a580
- `BSGraphics::RenderTargetManager`: AcquireTarget 141d33550, DestroyTarget 141d332e0, MustBeKept 141d33150
- `BSLODMultiIndexTriShape`: CreateClone 1428dd170, GetRenderableTris 1428dd400, OnVisible 1428dd480
- `BSShaderManager`: FinishInstancing 1427d72a0, Reinitialize 1427d5c60, StartMapForInstancing 1427d7170
- `BSShaderUtil`: CombineObjectsTint 142821d20, GetD3DFromNi 1428205d0, GetEditorAlphaTestRef 14281cd00
- `BSUtilities`: ApplyTransformToVerticesAndNormals 141c95150, GetInverseWorldMatrix 141c94bc0, SetAlwaysDraw 141c938f0
- `NiFile`: DefaultCreateDirectoryFunc 141b3edc0, DefaultDirectoryExistsFunc 141b3ede0, GetActualFilePosition 141b3ec60
- `NiGeometry`: CreateWorldNormals 141bc85e0, CreateWorldVertices 141bc8530, FixNormals 141bc7ac0
- `NiSkinData`: ComputeBoneBounds 141bcd670, RemoveUnusedVertices 141bcd1f0, SortAndMergeBoneData 141bcd3d0
- `NiStream`: RemoveObject 141bb93c0, SetFilePath 141bba680, SetSelectiveUpdateFlagsTTTFRecursive 141bbb8d0
- `BSFaceGenManager`: ApplyHairMorph 140678fa0, UpdateCustomizationTexturesForNPC 14067a630
- `BSGeometry`: CalculateVertexAttributeStreamExt 140261a40, QProperty 141c1b8d0
- `BSMeshLODTriShape`: CopyMembers 1428bcf10, GetRenderable 1428bd200
- `BSShaderAccumulator`: ClearRenderPasses 14282e7a0, QBatchRenderer 1401ed410
- `BSShaderProperty`: GetDebugRenderPasses 1427bbd90, SetMotionBlurRecurse 1427bc700
- `BSShaderPropertyLightData`: AreLightsSorted 1428b97b0, GetNumberofLights 1428b9b90
- `NiControllerSequence::InterpArrayItem`: ClearValues 141c19f70, operator= 141c193f0
- `BSDynamicTriShape`: UpdateDynamicLandTextureWeights 141bc3ca0
- `BSFaceGenAnimationData`: Tag 140668690
- `BSFaceGenModelMap`: GetAt 140680260
- `BSFaceGenMorphDataHair`: ApplyMorph 140684130
- `BSFaceGenMorphDataHead`: GetDiffMorphNames 140683ec0
- `BSFaceGenNiNode`: ApplyMorphToChildren 140685e30
- `BSFaceGenUtils::CopyToBackBufferFunctor`: operator() 1406936b0
- `BSFaceGenUtils::UpdateHairColorFunctor`: operator() 140693c30
- `BSGeometryListCullingProcess`: CullCollectedGeometry 142977fb0
- `BSGeometrySegmentFlagData`: GetAllSegmentsAreEnabled 141b9a840
- `BSGraphics::ResourceCacheAllocator`: Allocate 141d1e930
- `BSLODTriShape`: GetStartIndex 141bd8b40
- `NiControllerSequence::IDTag`: IsTreadController 141c1a200
- `NiNode`: SameTopology 141b99b10
- `NiSkinData::BoneData`: SortAndMerge 141bccfe0
- `NiSkinData::BoneVertData`: Compare 141bccea0
- `NiSkinInstance`: GetSkinPartition 141bcf200
- `NiSkinPartition`: ReplacePartitions 141bcbb20
- `NiSkinPartition::BoneSet`: CompareBones 141bcc080

## Rows that were closed too early

Found here, not changed, as they are not `todo`. They have the reasons "nothing in the executable refers to it" or "nothing that the game calls leads to it".

- **Certainly alive, 34 of Scaleform**: readers of external and partial images, which the table of tags reaches. That matters only if Scaleform is ported. 142127050 142131e00 142131e10 1421320f0 142132ca0 142132e80 142132e90 1421353d0 142135d60 142136bc0 142136fa0 142200c20 142201d40 142201ea0 142201ee0 142202d70 142203070 142203700 142203810 1422038c0 142308f30 14233e5d0 14233e650 14233e6c0 14233e740 1423a1a40 1423a1c80 1423a1d30 142400940 142400a60 142401400 142401750 142c01720 142c01740. All are held by a real operand or a table.
- **Certainly alive, two of `crt`**: 142937c20 and 142937c58, what catches an exception that nobody else does.
- **Perhaps alive**: 92 rows that only code without a function or a number in read-only data leads to. 49 are of Umbra, 15 of `game-misc`. 50 of the 92 are destructors.
- **Perhaps alive**: 42 more. Some are destructors that an exception would call, 10 of them in jsoncpp. Others, such as the 13 from 140001350 to 1400225e0, only look alive, because a small offset is by chance the distance of a function.
- 260 rows of `2-map-havok` are reached here too. That is no mistake: its rule leaves out more on purpose, such as functions that only describe a class.

`unreached.py why <address>` shows the way to each.

## Records

- **Marked** with `cargo xtask mark -`, two lines: `dropped` with each of the two reasons. The rows are in the ledger.
- **Rows for `CHANGES.md`**: none.
- **Files used**: `exe pdb`.
- **Tool**: `tools/reading/map/unreached.py`, on the branch `claude/2-unreachable` of the private repository. It takes the place of `reach.py` for this question; the README there says so.

### For `DECISIONS.md`

> **Nothing leads to them: 3,911 more rows in all ledgers are `dropped`.** Who calls a function is asked of all code in the executable, also of what the ledger does not have, and a table may be read by its distance from the start of the image. `unreached.py` of the private repository does both, and its proof searches every byte of the file. A plugin of F4SE may still call such a function: M11.0 compares its list with the `dropped` rows.

## Not tested, and open

- Clippy and the tests were not run here, as no Rust changed against `claude/2-train3`. CI runs them.
- The 307 rows that other branches have.
- 133 open rows are reached only through functions that are `dropped` already (43 in `gamebryo-corelibs`, 28 in `game-ai`, 21 in `bsshader`). They are not closed: each needs a look at why its caller was dropped.

## Slices that should follow

None of its own. Run `unreached.py` again when wave 2 is merged: each `dropped` caller can free more rows.
