//! The menus of the game: which movie each one opens, and how.

/// How a movie fits the screen, `Movie::ScaleModeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Scale {
    /// As large as it was made.
    None = 0,
    /// As large as fits, with all of it seen.
    ShowAll = 1,
    /// Stretched to the screen.
    ExactFit = 2,
    /// As large as the screen, with a part of it cut off.
    NoBorder = 3,
}

/// A menu of the game.
#[derive(Clone, Copy, Debug)]
pub struct Menu {
    /// Its name.
    pub name: &'static str,
    /// The path of its movie in the archives.
    pub movie: &'static str,
    /// The path in the movie of the object that the game talks to.
    pub object: Option<&'static str>,
    /// How it fits the screen.
    pub scale: Scale,
    /// The game's function that names what the movie can call, if the menu has one.
    pub(super) functions: Option<usize>,
}

const fn menu(
    name: &'static str,
    movie: &'static str,
    object: &'static str,
    scale: Scale,
    functions: Option<usize>,
) -> Menu {
    Menu { name, movie, object: Some(object), scale, functions }
}

const MENU: &str = "root1.Menu_mc";
const FILTERED: &str = "root1.FilterHolder_mc.Menu_mc";
const ROOT: &str = "root1";
const CONTAINER_FUNCTIONS: Option<usize> = Some(0x1_40b0_a880);
const WORKBENCH_FUNCTIONS: Option<usize> = Some(0x1_40b1_9360);
const HOLOTAPE_FUNCTIONS: Option<usize> = Some(0x1_40b8_2720);

/// All menus that open a movie which is in the archives, as their constructors say it.
///
/// The menus for cooking, robots and power armor open the same movie in the same way as the one for weapons. Holotapes
/// can have any movie, so that there is one for each game that somebody can play on the Pip-Boy.
pub const MENUS: [Menu; 48] = [
    menu("BarterMenu", r"Interface\BarterMenu.swf", FILTERED, Scale::NoBorder, CONTAINER_FUNCTIONS),
    menu("BookMenu", r"Interface\Book.swf", ROOT, Scale::ExactFit, Some(0x1_4125_8550)),
    menu("ButtonBarMenu", r"Interface\ButtonBarMenu.swf", ROOT, Scale::ExactFit, None),
    menu("Console", r"Interface\Console.swf", "root1.AnimHolder_mc.Menu_mc", Scale::None, Some(0x1_4125_b370)),
    menu("ContainerMenu", r"Interface\ContainerMenu.swf", FILTERED, Scale::NoBorder, CONTAINER_FUNCTIONS),
    menu(
        "CreationClubMenu",
        r"Interface\Main_CreationClub.swf",
        "root1.CreationClub_mc",
        Scale::ShowAll,
        Some(0x1_40b4_6630),
    ),
    menu("CreditsMenu", r"Interface\CreditsMenu.swf", MENU, Scale::ShowAll, Some(0x1_4126_a460)),
    menu("CursorMenu", r"Interface\CursorMenu.swf", "root1.Cursor_mc", Scale::ShowAll, None),
    menu("DialogueMenu", r"Interface\DialogueMenu.swf", MENU, Scale::ShowAll, Some(0x1_4126_ba80)),
    menu("ExamineConfirmMenu", r"Interface\ExamineConfirmMenu.swf", MENU, Scale::NoBorder, Some(0x1_40b1_4f90)),
    menu("ExamineMenu", r"Interface\ExamineMenu.swf", "root1.BaseInstance", Scale::ExactFit, WORKBENCH_FUNCTIONS),
    menu("FaderMenu", r"Interface\FaderMenu.swf", MENU, Scale::ExactFit, Some(0x1_4126_d9b0)),
    menu("FaderMenu (16:10)", r"Interface\FaderMenu16x10.swf", MENU, Scale::ExactFit, Some(0x1_4126_d9b0)),
    menu("FavoritesMenu", r"Interface\FavoritesMenu.swf", MENU, Scale::ShowAll, Some(0x1_4127_1db0)),
    menu("HUDMenu", r"Interface\HUDMenu.swf", ROOT, Scale::ExactFit, Some(0x1_4127_92f0)),
    menu("HolotapeMenu (Automatron)", r"Programs\Automatron\Automatron.swf", ROOT, Scale::ShowAll, HOLOTAPE_FUNCTIONS),
    menu("HolotapeMenu (AtomicCommand)", r"Programs\AtomicCommand.swf", ROOT, Scale::ShowAll, HOLOTAPE_FUNCTIONS),
    menu("HolotapeMenu (Grognak)", r"Programs\Grognak.swf", ROOT, Scale::ShowAll, HOLOTAPE_FUNCTIONS),
    menu("HolotapeMenu (PipFall)", r"Programs\PipFall.swf", ROOT, Scale::ShowAll, HOLOTAPE_FUNCTIONS),
    menu("HolotapeMenu (RedMenace)", r"Programs\RedMenace.swf", ROOT, Scale::ShowAll, HOLOTAPE_FUNCTIONS),
    menu("HolotapeMenu (ZetaInvaders)", r"Programs\ZetaInvaders.swf", ROOT, Scale::ShowAll, HOLOTAPE_FUNCTIONS),
    menu("LevelUpMenu", r"Interface\LevelUpMenu.swf", MENU, Scale::ShowAll, Some(0x1_40b3_8800)),
    menu("LoadingMenu", r"Interface\LoadingMenu.swf", FILTERED, Scale::ShowAll, Some(0x1_4129_7ae0)),
    menu("LockpickingMenu", r"Interface\LockpickingMenu.swf", "root1.LockpickingMenu_mc", Scale::NoBorder, None),
    menu("LooksMenu", r"Interface\LooksMenu.swf", "root1.LooksMenu_mc", Scale::ExactFit, Some(0x1_40b3_ef70)),
    menu("MainMenu", r"Interface\MainMenu.swf", MENU, Scale::ShowAll, Some(0x1_412a_06c0)),
    menu("MessageBoxMenu", r"Interface\MessageBoxMenu.swf", MENU, Scale::NoBorder, Some(0x1_412a_de40)),
    menu("MultiActivateMenu", r"Interface\MultiActivateMenu.swf", MENU, Scale::ShowAll, Some(0x1_40b7_ba10)),
    menu("PauseMenu", r"Interface\MainMenu.swf", MENU, Scale::ShowAll, Some(0x1_40b7_f630)),
    menu("PipboyMenu", r"Interface\PipboyMenu.swf", MENU, Scale::ShowAll, Some(0x1_40b9_3d30)),
    menu("PipboyOpeningSequenceMenu", r"Interface\pipboybootsequence.swf", ROOT, Scale::None, Some(0x1_40b3_35f0)),
    menu("PlayBinkMenu", r"Interface\PlayBinkMenu.swf", MENU, Scale::ShowAll, None),
    menu("PowerArmorHUDMenu", r"Interface\PowerArmorHUDMenu.swf", ROOT, Scale::ExactFit, None),
    menu("PromptMenu", r"Interface\PromptMenu.swf", ROOT, Scale::ExactFit, Some(0x1_40ba_91d0)),
    Menu { object: None, ..menu("SafeZoneMenu", r"Interface\Exported\SafeZone.gfx", "", Scale::ShowAll, None) },
    menu("ScopeMenu", r"Interface\ScopeMenu.swf", "_root.ScopeMenuInstance", Scale::NoBorder, None),
    menu("SitWaitMenu", r"Interface\SitWaitMenu.swf", ROOT, Scale::ExactFit, Some(0x1_412b_0080)),
    menu("SleepWaitMenu", r"Interface\SleepWaitMenu.swf", MENU, Scale::ShowAll, Some(0x1_412b_1470)),
    menu("SPECIALMenu", r"Interface\SPECIALMenu.swf", MENU, Scale::NoBorder, Some(0x1_40bb_8dc0)),
    menu("StreamingInstallMenu", r"Interface\StreamingInstallMenu.swf", FILTERED, Scale::NoBorder, Some(0x1_40bc_5e90)),
    menu("TerminalMenu", r"Interface\TerminalMenu.swf", "root1.TerminalBase_mc", Scale::ExactFit, Some(0x1_40bc_7340)),
    menu(
        "TerminalMenuButtons",
        r"Interface\TerminalButtons.swf",
        "root1.TerminalMenuButtons_mc",
        Scale::ShowAll,
        Some(0x1_40bc_b190),
    ),
    menu("TutorialMenu", r"Interface\Exported\TutorialMenu.gfx", "Menu_mc", Scale::ShowAll, None),
    menu("VATSMenu", r"Interface\VATSMenu.swf", "root1.MenuInstance", Scale::ExactFit, Some(0x1_40bd_5d20)),
    menu("VertibirdMenu", r"Interface\VertibirdMenu.swf", ROOT, Scale::ExactFit, Some(0x1_40be_9740)),
    menu(
        "VignetteMenu",
        r"Interface\VignetteMenu.swf",
        "root1.VignetteClipInstance",
        Scale::ExactFit,
        Some(0x1_40be_9de0),
    ),
    menu("WorkshopMenu", r"Interface\Workshop.swf", "root1.WorkshopBase_mc", Scale::ExactFit, None),
    menu("Workshop_CaravanMenu", r"Interface\Workshop_CaravanMenu.swf", ROOT, Scale::ExactFit, Some(0x1_40c0_0f20)),
];
