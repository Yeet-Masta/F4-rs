//! What loading and saving do, and in which order.
//!
//! The order is that of the original. Later steps count on what earlier ones did, and mods on what scripts see. Each
//! step belongs to the part of the game that it names, as a [`Stage`](crate::Stage) of a frame does.

use f4_save::Group;

/// A step of loading a save.
///
/// Before the first one, the file has been read as a whole, and the player has agreed to go on without what is
/// missing. So up to then the game that ran goes on if the save cannot be loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LoadStep {
    /// The HUD goes away.
    HideHud,
    /// The Pip-Boy forgets what it shows.
    ForgetPipBoy,
    /// What waits for the main thread is done, so that nothing of it happens in the loaded game.
    FinishWork,
    /// Scripts stop where they are.
    StopScripts,
    /// Files that are still on their way are not waited for.
    CancelFiles,
    /// All sounds fade out within a second.
    StopSounds,
    /// Waves on the water are gone.
    CalmWater,
    /// Traps forget whom they hurt.
    ForgetTraps,
    /// Menus close. The loading screen takes their place if somebody asked for the load while playing.
    CloseMenus,
    /// V.A.T.S. ends, and time passes at its usual pace.
    LeaveVats,
    /// Paths that are searched are finished or canceled, and what stands in the way on navigation meshes is forgotten.
    StopPaths,
    /// Actors that were only kept because something needed them are let go.
    ReleaseActors,
    /// Scripts and controls get ready to be replaced.
    BeginLoading,
    /// The numbers by which the save names forms and worlds are read, and the history.
    ReadNumbers,
    /// Every [part](f4_save::Part) goes back to how a new game begins, also those that the save says nothing about.
    RevertParts,
    /// Parts are loaded, each group at its time.
    LoadParts(Group),
    /// Every form that is changed now, or is changed in the save, goes back to its record.
    RevertForms,
    /// Forms take over their changes.
    LoadForms,
    /// What needs several things at once is put right: first parts, then forms.
    Connect,
    /// The player is ready: what they hold and how they stand fits what was loaded.
    PreparePlayer,
    /// The HUD comes back.
    ShowHud,
    /// Quests go on.
    ResumeQuests,
    /// The cells around the player get their models, grass, pictures and what is far away.
    PrepareCells,
    /// Locations of these cells, and those that they are in, are told that they are loaded.
    EnterLocations,
    /// The land far away follows the place of the player.
    PrepareLand,
    /// Files that the picture needs are waited for.
    FinishFiles,
    /// The loading screen goes away.
    HideLoadingScreen,
    /// Who is close to the player is looked up.
    FindActorsNearby,
    /// Physics makes one step of 1/30 s, so that everything lies where it should. Before that, triggers forget who is
    /// in them, and so notice it again.
    SettlePhysics,
    /// Paths can be searched again, with the obstacles of the loaded cells.
    ResumePaths,
    /// Those who fought go on.
    ResumeCombat,
    /// What was put off to be deleted is deleted.
    DeleteLeftovers,
    /// Actors that were flying and have landed can be bumped into.
    LandFlyers,
    /// Quests begin that run from the start of the game, as mods may have added some.
    StartQuests,
    /// Scripts and controls go on.
    ResumeScripts,
    /// References that the game made, and that nobody needs any more, are deleted, see [`Made`](super::Made).
    DeleteUnused,
    /// Scripts hear that a save was loaded, with the event `OnPlayerLoadGame`.
    TellScripts,
    /// Cells that stood between two others while the game changed between them are dropped.
    DropPassedCells,
    /// The Pip-Boy is as if it was never opened.
    ResetPipBoy,
    /// Limbs that had come off are off again.
    CutLimbs,
    /// Everybody else hears that a save was loaded, menus among them.
    Tell,
}

impl LoadStep {
    /// All steps in their order.
    pub const ORDER: [Self; 43] = [
        Self::HideHud,
        Self::ForgetPipBoy,
        Self::FinishWork,
        Self::StopScripts,
        Self::CancelFiles,
        Self::StopSounds,
        Self::CalmWater,
        Self::ForgetTraps,
        Self::CloseMenus,
        Self::LeaveVats,
        Self::StopPaths,
        Self::ReleaseActors,
        Self::BeginLoading,
        Self::ReadNumbers,
        Self::RevertParts,
        Self::LoadParts(Group::First),
        Self::RevertForms,
        Self::LoadParts(Group::Second),
        Self::LoadForms,
        Self::Connect,
        Self::LoadParts(Group::Third),
        Self::PreparePlayer,
        Self::ShowHud,
        Self::ResumeQuests,
        Self::PrepareCells,
        Self::EnterLocations,
        Self::PrepareLand,
        Self::FinishFiles,
        Self::HideLoadingScreen,
        Self::FindActorsNearby,
        Self::SettlePhysics,
        Self::ResumePaths,
        Self::ResumeCombat,
        Self::DeleteLeftovers,
        Self::LandFlyers,
        Self::StartQuests,
        Self::ResumeScripts,
        Self::DeleteUnused,
        Self::TellScripts,
        Self::DropPassedCells,
        Self::ResetPipBoy,
        Self::CutLimbs,
        Self::Tell,
    ];
}

/// A step of saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SaveStep {
    /// The player is fully visible, also if they were just fading.
    ShowPlayer,
    /// Cells that wait to be put into the world or taken out of it are.
    FinishCells,
    /// No path is searched.
    PausePaths,
    /// No file is read.
    PauseFiles,
    /// Scripts stop where they are.
    StopScripts,
    /// Actors that were only kept because something needed them are let go.
    ReleaseActors,
    /// What waits for the main thread is done.
    FinishWork,
    /// Scripts and controls get ready to be written.
    BeginSaving,
    /// The list of what is in a container that the player looks at goes away.
    CloseQuickContainer,
    /// What is too old to be remembered is forgotten, such as changes of cells that begin anew.
    ForgetExpired,
    /// The header is written, with the picture.
    WriteHeader,
    /// Parts are written, each group at its time.
    SaveParts(Group),
    /// Changes of forms are written.
    SaveForms,
    /// The numbers by which the save names forms and worlds are written, and the history.
    WriteNumbers,
    /// Files and paths go on.
    ResumeWork,
    /// Scripts and controls go on.
    ResumeScripts,
}

impl SaveStep {
    /// All steps in their order.
    pub const ORDER: [Self; 18] = [
        Self::ShowPlayer,
        Self::FinishCells,
        Self::PausePaths,
        Self::PauseFiles,
        Self::StopScripts,
        Self::ReleaseActors,
        Self::FinishWork,
        Self::BeginSaving,
        Self::CloseQuickContainer,
        Self::ForgetExpired,
        Self::WriteHeader,
        Self::SaveParts(Group::First),
        Self::SaveParts(Group::Second),
        Self::SaveForms,
        Self::SaveParts(Group::Third),
        Self::WriteNumbers,
        Self::ResumeWork,
        Self::ResumeScripts,
    ];
}
