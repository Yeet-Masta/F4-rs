//! Commands of which nothing is left but a sentence, or not even that, and those that have no meaning here.

/// What a command says each time, in the words of the original.
const SENTENCES: [(&str, &str); 17] = [
    ("FreezeRenderAccumulation", "Deprecated, use TFC 2 instead"),
    ("OutputMemContexts", NO_CONTEXTS),
    ("ResetMemContexts", NO_CONTEXTS),
    ("OutputArchiveProfile", "Archive profiling is not enabled"),
    ("SetTriLinearThreshold", "This function not supported"),
    ("SetMaxAniso", "Depth of field is not currently configurable."),
    ("SetGraphicMemoryHysteresis", NO_XBOX),
    ("AllocateGraphicMemory", NO_XBOX),
    ("ToggleMTR", "Multi-threaded Rendering is OFF"),
    ("ToggleMTRDeferredLights", "Multi-threaded Deferred Lights Rendering is OFF"),
    ("SetNumMTRJobs", "Multi-threaded Rendering is disabled."),
    ("SetESRAMSetup", NO_ESRAM),
    ("ToggleESRAM", NO_ESRAM),
    ("PrecomputedLOSGeneration", INVALID),
    ("PrecomputedLOSDebug", INVALID),
    ("GenerateCoverEdges", INVALID),
    ("GenerateCoverDebug", INVALID),
];

const NO_CONTEXTS: &str = "OutputMemContexts is no longer supported.  Use Sherlock or OutputMemStats for context info.";
const NO_XBOX: &str = "\tCommand for Durango platform";
const NO_ESRAM: &str = "This command is only available when ESRAM is activated.";
const INVALID: &str = "Invalid command";

/// Commands that read their arguments and do nothing with them in the released game. `FireAssert` can also end the
/// original with an error there, on purpose.
const SILENT: [&str; 7] = [
    "FireAssert",
    "SetForceWetness",
    "LoadFlashMovie",
    "ShowLowMaxHeights",
    "ShowHighMaxHeights",
    "ShowMods",
    "ToggleTestLight",
];

/// Commands about something that the original has and this program has not, with what that is.
const WITHOUT_MEANING: [(&str, &[&str]); 7] = [
    ("the memory of the original", &["OutputMemStats", "RunCompaction", "WasteMemory", "ForceOutOfMemory"]),
    (
        "the threads of the original",
        &["SetTaskThreadSleep", "SetTaskThreadUpdateSleep", "ToggleMTA", "CallStackTraceDepth"],
    ),
    (
        "how the original uses the graphics card",
        &[
            "SetThreadsNumMeshCombiner",
            "ToggleContextRollOptim",
            "ToggleVBlankOptim",
            "SetPresentThreshold",
            "ToggleHDRCS",
            "ToggleZPrepass",
        ],
    ),
    ("what the original keeps of files that it has read", &["FileStreamerStats"]),
    ("dark corners by Nvidia, which are not in this program", &["UpdateHBAOSettings"]),
    ("Bethesda.net, which this program does not use", &["BNetLogin", "BNetLoginSSO"]),
    ("whether one is logged in to Bethesda.net, and nobody is", &["IsLoggedIn"]),
];

/// The line that is all that a command does, if it is such a command.
pub fn line(command: &str) -> Option<String> {
    let sentence = SENTENCES.iter().find(|(name, _)| *name == command);
    sentence.map(|(_, sentence)| (*sentence).to_owned()).or_else(|| {
        let (what, _) = WITHOUT_MEANING.iter().find(|(_, commands)| commands.contains(&command))?;
        Some(format!("{command} is about {what}."))
    })
}

/// Whether a command does nothing, and says nothing.
pub fn does_nothing(command: &str) -> bool {
    SILENT.contains(&command)
}
