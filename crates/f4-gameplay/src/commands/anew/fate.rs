//! Commands that cannot do anything yet, and those that never will, with the reason for each.

/// Why a command does nothing here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// It waits for a part of the game. The text says for which one.
    Waits(&'static str),
    /// What it is about does not exist here. The text says why.
    HasNoMeaning(&'static str),
}

const ANIMATIONS: &str = "the animations of people in the running game";
const CAMERA: &str = "a camera that commands can move";
const COMBINED: &str = "a switch for joined meshes";
const DECALS: &str = "pictures of how marks are made";
const DETECTION: &str = "who notices whom in the running game";
const FACES: &str = "changes to faces in the running game";
const FADING: &str = "models that fade with the distance";
const GRASS: &str = "a switch for grass";
const HUD: &str = "the HUD in the running game";
const INPUT: &str = "the keys of the running game";
const INVENTORY: &str = "the things that people carry in the running game";
const LOCAL_MAP: &str = "the local map in the running game";
const LOG: &str = "a log of what happens to each thing";
const MENUS: &str = "the menu in the running game";
const MODELS: &str = "the models of things, which the renderer has";
const PLACING: &str = "the command PlaceAtMe";
const QUESTS: &str = "quests in the running game";
const RADIO: &str = "radio stations in the running game";
const RENDERER: &str = "a switch or a number in the renderer";
const SAVES: &str = "saving from the console";
const SCENES: &str = "scenes in the running game";
const SCRIPT_LOG: &str = "the log of scripts in the running game";
const SOUNDS: &str = "sounds that tell what they do";
const VISUAL_DEBUGGER: &str = "files for Havok's own tools";
const WALKERS: &str = "people who follow paths in the running game";

const BETHESDA_NET: &str = "Bethesda.net is left out.";
const ACHIEVEMENTS: &str = "achievements belong to Steam, which is left out.";
const CONSOLES: &str = "it is for the consoles of Microsoft and Sony.";
const EDITOR: &str = "it needs an editor that is connected with the game.";
const MEMORY: &str = "it is about the memory of the original, and Rust looks after ours.";
const NO_SUCH_MENU: &str = "the game has no such menu any more.";
const OLDER_GAMES: &str = "only older games had what it is about.";
const TOOLS_OF_THE_STUDIO: &str = "it is for programs that only the studio had.";
const WEAPON_PARTS: &str = "weapons are drawn from their parts, which are never joined.";

impl Fate {
    /// What becomes of a command with this name. Nothing means that it does something.
    pub fn of(command: &str) -> Option<Self> {
        waits_for(command).map(Self::Waits).or_else(|| has_no_meaning(command).map(Self::HasNoMeaning))
    }
}

/// What a command waits for.
fn waits_for(command: &str) -> Option<&'static str> {
    Some(match command {
        "SkipAnim"
        | "ShowAnim"
        | "ToggleAnimationOverlay"
        | "SetSubgraphToDebug"
        | "ToggleReferencePose"
        | "ToggleLookAtDebug" => ANIMATIONS,
        "ToggleMapCam" => CAMERA,
        "CombineLoadedObjects" | "ShowCombinedObjects" => COMBINED,
        "ToggleDebugDecal" => DECALS,
        "ShowWhoDetectsPlayer" => DETECTION,
        "IgnoreCrime" => "crimes in the running game",
        "HairTint" | "EvalActorTextures" => FACES,
        "TestFadeNodes" | "ShowMeshLOD" => FADING,
        "ToggleGrassUpdate" | "CreateGrassAt" => GRASS,
        "TriggerHUDShudder" | "SetHudGlowConstants" | "ToggleHUDOverlay" | "SetHUDOverlayMode" => HUD,
        "ToggleControlsOverlay" | "ToggleContextOverlay" => INPUT,
        "ExportInventoryItemInfo" | "ToggleWeaponOverlay" | "RecalcInstanceData" => INVENTORY,
        "TestLocalMap" | "OutputLocalMapPictures" | "TestSeenData" => LOCAL_MAP,
        "ToggleEventLog" => LOG,
        "ShowChargenMenu" | "ShowChargenMenuParams" | "TestLoadingMenu" => MENUS,
        "ShowViewerStrings" | "RunMaterialsAnalysis" | "Refresh" => MODELS,
        "SpawnTemplatedObject" => PLACING,
        "AutoDisplayObjectives" | "KillQuestUpdates" | "Quest" | "ReserveLoc" => QUESTS,
        "GetBroadcastState" | "PipBoyRadioOff" | "ForceRadioStationUpdate" => RADIO,
        "SetLightingPasses"
        | "ToggleHandsCulled"
        | "SetImageSpaceGlow"
        | "ShowRenderPasses"
        | "ToggleHDRDebug"
        | "ModWaterShader"
        | "WaterColor"
        | "SetGamma"
        | "ToggleCastShadows"
        | "SetTreeMipmapBias"
        | "ToggleFullScreenMotionBlur"
        | "ToggleMultiboundCheck"
        | "OutputTextureUseMap"
        | "IgnoreRenderPass"
        | "Textures"
        | "Polygons"
        | "Particles"
        | "CaptureNextFrameGPU"
        | "RainOcclusion"
        | "ToggleRainSplash" => RENDERER,
        "CreateSaveData" => SAVES,
        "SetActionComplete" => SCENES,
        "TogglePapyrusLog" => SCRIPT_LOG,
        "DumpSoundMap" | "ToggleAudioOverlay" | "AuditionSoundDescriptor" => SOUNDS,
        "HavokVDBCapture" => VISUAL_DEBUGGER,
        "ToggleActorMover" | "StartAIControlledRobotTest" => WALKERS,
        "ToggleFullHelp" => "the command Help",
        "TestAllCells" => "a journey through all cells",
        "SaveDebugTextPages" => "a place for settings that the original does not have",
        "ToggleWaterCurrentGeometry" => "the shapes of currents in water",
        "Memory" => "the size of the program, which only the system knows",
        _ => return None,
    })
}

/// Why a command will never do anything.
fn has_no_meaning(command: &str) -> Option<&'static str> {
    Some(match command {
        "BNetLogout" | "BNetCreateAccount" | "BNetLinkAccount" | "BNetUnlinkAccount" | "RequestOTP" | "VerifyOTP"
        | "GetLegalDocs" | "AcceptLegalDoc" | "SubscribeUGC" | "UnsubscribeUGC" | "GetSubscribedList" | "FollowUGC"
        | "UnfollowUGC" | "GetFollowedList" | "GetUGCDetails" | "DownloadUGC" => BETHESDA_NET,
        "AddAchievement" | "ClearAchievement" => ACHIEVEMENTS,
        "BeginTrace"
        | "ForceFileCache"
        | "DumpNiUpdates"
        | "TestDegrade"
        | "ToggleSPURenderBatch"
        | "ToggleSPUTransformUpdate"
        | "ToggleSPUCulling"
        | "ForceRSXCrash"
        | "CreateGameData"
        | "SetGpuMemoryPriority"
        | "GetOrbisModInfo" => CONSOLES,
        "PushCamera" | "MoveToEditorCamera" | "MoveToEditorSelection" => EDITOR,
        "SetMemCheckPoint"
        | "GetMemCheckPoint"
        | "IncMemCheckPoint"
        | "OutputAllocations"
        | "AddWatchAddress"
        | "RemoveWatchAddress"
        | "RunMemoryPass"
        | "ToggleHeapTracking"
        | "TogglePoolTracking"
        | "InstallMemoryTracker"
        | "UninstallMemoryTracker"
        | "CheckMemory"
        | "SetStackDepth"
        | "OutputFixedStringTable"
        | "TestHandleManagerWarnAndKillSDM" => MEMORY,
        "ShowClassMenu" | "ShowNameMenu" | "ShowSpellMaking" | "ShowRepairMenu" => NO_SUCH_MENU,
        "TrapUpdate" | "EnableLinkedPathPoints" | "DisableLinkedPathPoints" | "ToggleShadowVolumes" => OLDER_GAMES,
        "MatlockCapture"
        | "SendSherlockDebugText"
        | "CaptureMessages"
        | "CaptureMessage"
        | "PyConsole"
        | "LuaConsole"
        | "TestCode" => TOOLS_OF_THE_STUDIO,
        "ToggleCombinedWeapon"
        | "ToggleMeshCombinerGPU"
        | "ToggleWeaponCombination"
        | "ToggleWeaponCombinationBounds"
        | "CombineObject" => WEAPON_PARTS,
        "StartMasterFileSeekData" | "DumpMasterFileSeekData" => "plugins are read as a whole, without looking around.",
        _ => return None,
    })
}
