//! What commands are about.

/// What a command is about, and so who carries it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// It answers a question, most of them one that conditions ask too, and changes nothing.
    Answers,
    /// It changes people, and the quests and talk that they are in.
    People,
    /// It changes things, places, weather and time.
    World,
    /// It shows or changes scripts.
    Scripts,
    /// It shows or changes what the game knows, or what the console does.
    State,
    /// It shows, hides or tunes what one sees, hears and feels. Everything that is in no other group is here.
    Display,
    /// It does nothing in the released game.
    Silent,
    /// Nothing is left of it but the name, and it always fails. Conditions may still know it.
    Gone,
}

impl Group {
    /// The group of a command that does something.
    pub(super) fn of(command: &str) -> Self {
        let is_in = |names: &str| names.split_ascii_whitespace().any(|name| name == command);
        let groups = [
            (ANSWERS, Self::Answers),
            (PEOPLE, Self::People),
            (WORLD, Self::World),
            (SCRIPTS, Self::Scripts),
            (STATE, Self::State),
        ];
        groups.into_iter().find(|(names, _)| is_in(names)).map_or(Self::Display, |(_, group)| group)
    }
}

/// Commands that answer something without being a question of conditions.
const ANSWERS: &str = "\
    GetButtonPressed GetLeveledEncounterValue IsActionRef GetCrimeKnown GetFactionReaction GetPCSleepHours \
    GetActionRef GetSelf GetContainer GetForceRun GetForceSneak GetCombatTarget GetPackageTarget GetGameSetting \
    GetParentRef IsAnimPlaying IsActorsAIOff GetLinkedRef GetObjectiveFailed GetObjectiveCompleted \
    GetObjectiveDisplayed GetIsFormType GetPlayerGrabbedRef Sin Cos Tan IsImageSpaceActive GetAliasedRef \
    GetBribeAmount GetINISetting GetActorRefOwner HasActorRefOwner";

/// Commands that change people, and the quests and talk that they are in.
const PEOPLE: &str = "\
    AddItem SetEssential SetValue ModValue StartCombat StopCombat AddSpell RemoveSpell Cast FailAllObjectives Say \
    SayTo StartQuest StopQuest SetStage RemoveItem StartConversation Drop AddTopic SetAlert Look StopLook \
    EvaluatePackage SendAssaultAlarm EnablePlayerControls DisablePlayerControls PickIdle CompleteQuest SetEnemy \
    SetAlly SetFactionRank ModFactionRank KillActor ResurrectActor SetCrimeFaction SetFactionReaction \
    ModFactionReaction RemoveAllItems SetCombatStyle SelectPlayerSpell Wait StopWaiting ScriptEffectElapsedSeconds \
    SetPCSleepHours SetPCFactionMurder SetPCEnemyofFaction SetPCFactionAttack AdvancePCSkill AdvancePCLevel \
    ShowLooksMenu SetGhost EquipItem UnequipItem SetClass SetUnconscious SetRestrained ForceFlee \
    StopCombatAlarmOnActor ShowQuestObjectives ForceValue IncrementPCSkill SetOwnership SetCellOwnership \
    SetActorFullName SetPackDuration PlayMagicShaderVisuals PlayMagicEffectVisuals StopMagicShaderVisuals \
    StopMagicEffectVisuals SetActorAlpha ToggleActorsAI SetLevel KillAllActors DispelAllSpells DuplicateAllItems \
    EssentialDeathReload SetShowQuestItems DuplicateNPCStats SetActorRefraction SetItemValue SendTrespassAlarm \
    PreloadMagicEffect ShowDialogSubtitles SetPlayerResistingArrest SetTalkingActivatorActor AddPerk AddToFaction \
    RemoveFromFaction DamageValue RestoreValue SetObjectiveFailed PushActorAway SetActorsAI ClearOwnership \
    PlayIdle SetRelationshipRank UseWeapon EvaluateSpellConditions SetObjectiveCompleted SetObjectiveDisplayed \
    RemovePerk DisableAllActors CompleteAllObjectives SetPlayerAIDriven SetNPCRadio SetPlayerTeammate \
    OpenActorContainer ClearFactionPlayerEnemyFlag ClearActorsFactionsPlayerEnemyFlag SetCrimeGold ModCrimeGold \
    PlaceLeveledActorAtMe StartRadioConversation CastImmediateOnSelf ResetQuest SetQuestDelay FireWeapon MatchRace \
    SexChange SetVATSTarget ResetInventory GoToJail SetCriticalStage RemoveFromAllFactions ShowQuestStages \
    EquipSpell SendAnimEvent DualCast UpdateQuestInstanceGlobal ClearArrestState SetHorseActor PlayReferenceEffect \
    StopReferenceEffect PlayImpactEffect SendStealAlarm KnockAreaEffect InterruptCast AddFormToLeveledList \
    RevertLeveledList SetNoBleedoutRecovery UpdateLevel UnequipItemSlot MountActor DismountActor KillAllHostile \
    AddFaceAnimNote ShowSubtitle ShowInventory RecvAnimEvent SetAnimGraphVar SetActorRefOwner SetVoiceType \
    ToggleMotionDriven ToggleControlsDriven PerformAction SetInChargen ChangeAnimArchetype ChangeAnimFlavor \
    ChangeStance SwitchSkeleton ToggleGodMode SetNPCWeight ToggleImmortalMode SetRace SetAngryWithPlayer SetOutfit \
    DismemberActor";

/// Commands that change things, places, weather and time.
const WORLD: &str = "\
    Rotate SetPos SetAngle Activate SetAtStart PlayGroup LoopGroup Enable Disable PlaceAtMe PlaySound \
    ShowHelpMessage FastTravel RemoveMusic AddToMap ShowMessage CreateDetectionEvent Lock UnLock \
    StartMisterSandMan StartCannibal AddFlames RemoveFlames MoveToMarker SetSize RemoveMe DropMe WakeUpPC \
    PlaySound3D SetCellPublicFlag ModAmountSoldStolen SetPCExpelled StartScene StopScene SetDestroyed SetForceRun \
    SetForceSneak SetDefaultOpen Spawn SetOpenState ResetReference SetLocationCleared ForceRefIntoAlias \
    EmptyRefAlias SetWeather DoTrap EnableFastTravel SetCellFullName ResetInterior ForceWeather \
    ResetFallDamageTimer ModPCMiscStat SetScale ModScale SetNoRumors Dispel TriggerHitShader Reset3DState \
    ResetHealth SetIgnoreFriendlyHits SetRigidBodyMass ReleaseWeatherOverride SetAllReachable SetAllVisible \
    SetNoAvoidance SetSceneIsComplex Autosave DamageObject ShowBarterMenu AddNote SetGlobalTimeMultiplier \
    PurgeCellBuffers ApplyImageSpaceModifier RemoveImageSpaceModifier SetCellImageSpace ToggleMotionBlur \
    SetImageSpace PipboyRadio SetAudioMultithreading ExitGame EnterTrigger MarkForDelete ShowLockpickMenu \
    SetBroadcastState ClearDestruction MatchFaceGeometry PayCrimeGold SetZoneRespawns ServeTime ShowAllMapMarkers \
    ResetAI SetRumble AddMusic TriggerScreenBlood AttachAshPile ShowLockpickMenuDebug ForceSave Sqrt Log Abs \
    FadeSFX SetMinimalUse SetLastExtDoorActivated CreateEvent AddToContainer ApplyHavokImpulse \
    SetLocationAliasCleared SetKeywordDataForLocation SetKeywordDataForAlias SetCommandState CameraShake \
    SetAllowFlying ForceLocationIntoAlias PlayShaderParticleGeometry StopShaderParticleGeometry \
    ApplyImageSpaceModifierCrossFade RemoveImageSpaceModifierCrossFade AddFormToFormList RevertFormList SavePCFace \
    UnequipAll ModPos ModAngle PlaceThere SetGameSetting SetINISetting CalcLowPathToPoint PlaceLocationMarker \
    ClearLocationMarkers CopySaves AddKeyword CenterOnExterior CenterOnWorld AddDecal LoadGame PlayExplosion \
    SetVel PassTime SetHarvested ScrapAll CommandedActivate CenterOnCell SetWetnessLevel SetRainLevel SaveGame \
    AttachMod RemoveMod LinkLocations SetLinkedRef ResetContainer SpawnDupe StartWorkshop StoreInWorkshop";

/// Commands about the scripts of the newer kind.
const SCRIPTS: &str = "\
    SetPapyrusQuestVar SetPapyrusVar DisplayGraphVariable AttachPapyrusScript DumpPapyrusStacks DumpPapyrusTimers \
    DumpPapyrusLOSEvents DumpPapyrusDistanceEvents DumpPapyrusPersistenceInfo DumpPapyrusEventRegistrations \
    StartPapyrusScriptProfile StopPapyrusScriptProfile StartPapyrusFormProfile StopPapyrusFormProfile \
    StartPapyrusStackRootProfile StopPapyrusStackRootProfile TogglePapyrusGlobalProfiler ReloadScript CallFunction \
    CallQuestFunction CallGlobalFunction ForcePersistent";

/// Commands that show or change what the game knows, and what the console itself does.
const STATE: &str = "\
    ShowGlobalVars ShowQuestVars ShowQuests ShowQuestAliases SetQuestAliases ClearQuestAliases ToggleCombatStats \
    ToggleAI Help PickRefByID PickLastRef PickNextRef PickNextActor PickClosestActor GetSelectedRef IsLastRef \
    VatsTarget ToggleDetection ToggleHighProcess ToggleLowProcess ToggleMiddleLowProcess ToggleMiddleHighProcess \
    ToggleAiSchedules ToggleCellNode ToggleConversations ShowQuestLog ShowFullQuestLog RefreshINI ToggleEmotions \
    PlayerSpellBook ShowQuestTargets DisplayPlayerIDs SetDisplayPlayerID RenderTestCell SaveWorld \
    MoveToQuestTarget PrintNPCDialog ToggleDetectionStats SetTargetRefraction SetTargetRefractionFire \
    ToggleRefractionDebug ShowHeadTrackTarget SaveIniFiles ToggleCombatAI RunCellTest StartAllQuests \
    CompleteAllQuestStages SetTargetDOF DebugCombat ToggleCombatDebug ShowInventoryVars SetGlobalRadialBlur \
    ResetDialogueFlags GetValueInfo SetConsoleOuputFile SetTargetFalloff RunConsoleBatch PathToRef SetFaceTarget \
    SetConsoleScopeQuest GetDistanceFromActorsPath SaveHavokSnapshot ShowClosestLocationForSphere \
    EnableStoryManagerLogging SetFormKnown SetDebugQuest SetQuestAliasLogging FindForm PrintQuestSceneInfo \
    ForceReset PlaceFurnitureTester ForceDetect DumpFormList ResetInputEnableLayer ForceEnablePlayerControls \
    ResetForceEnabledPlayerControls ShowLinkedLocations SetSceneForDebug PauseScene ForceKillSound \
    DisableDistantReferences DumpPowerGrids SendDialogueEvent RefreshGlobalTexture \
    SetForceSpeechChallengeAlwaysSucceed SetForceSpeechChallengeAlwaysFail SetSSRBlendingPower \
    SetSSRVerticalBlurPower SetSSRVerticalAlignmentPower SetSSRVerticalStretchingPower UpdateGodraySettings \
    ExportWorkshopPowerGrid ProcessValidDismemberments WorkshopBudget";
