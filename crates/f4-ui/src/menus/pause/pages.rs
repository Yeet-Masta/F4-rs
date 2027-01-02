//! What the menu that stops the game and the main menu have in common: they open the same movie, `MainMenu`, with the same
//! pages for saves, settings and keys.

use std::{sync::Arc, time::Duration};

use f4_core::{
    name::Name,
    settings::{Source, settings},
};
use f4_platform::{
    input::{
        Input,
        controls::Context,
        event::{Event, Signal},
        gamepad::Side,
    },
    settings::current::Value as Setting,
};
use f4_world::Message;

use super::question::Question;
use crate::{
    controls::remap::{self, Remapping},
    menu::{Reach, Reaction},
    menus::{
        lock::{Bar, BarHost},
        saves::{self, HasSaves, Save, SaveList},
        settings::{self, Page, SettingsPages},
    },
    movie::{Object, Value},
    objects::{
        self, Clip,
        color::{Backdrop, Colored, GameColors, Tint, from_bytes},
    },
};

/// The movie of both menus.
pub const MOVIE: &str = "MainMenu";
/// The path to what the menu is in the movie.
pub const ROOT: &str = "root1.Menu_mc";

/// The functions that the movie can call in both menus.
///
/// Nobody signs in any more, so that those about accounts and the shop do nothing. They are there as movies of mods may call
/// them.
pub const FUNCTIONS: [&str; 52] = [
    "onContinuePress",
    "onNewPress",
    "ContinueGame",
    "StartNewGame",
    "RegisterSaveLoadPanel",
    "PopulateSaveList",
    "PopulateLoadList",
    "InitialPopulateLoadList",
    "FinishSaveGame",
    "ShowContinueSecondPanel",
    "FinishLoadGame",
    "PrepSaveGameScreenshot",
    "onDisabledLoadPress",
    "requestLoadGame",
    "onQuitPress",
    "PlayOKSound",
    "PlayCancelSound",
    "PlayFocusSound",
    "DeleteSave",
    "SetBackgroundVisible",
    "RequestGameplayOptions",
    "RequestDisplayOptions",
    "RequestAudioOptions",
    "RequestInputMappings",
    "ResetControlsToDefaults",
    "StartRemapMode",
    "SaveSettings",
    "onSettingsValueChange",
    "onHUDColorUpdate",
    "onPipboyColorUpdate",
    "GetShowBethesdaNetOption",
    "GetShowCreationClubOption",
    "SetToMenu",
    "PopulateCharacterList",
    "SetCurrentCharacter",
    "IsMainMenuReady",
    "GetHasSavedGames",
    "GetCurrentCharacter",
    "HasMoreThanOneCharacter",
    "onFinishInit",
    "endModMusic",
    "AreModsLoaded",
    "UseMinimalModMenu",
    "EnterCreationClub",
    "onLoginScreenOpen",
    "onLoginScreenClose",
    "startEditText",
    "endEditText",
    "attemptLogin",
    "PopulateEULA",
    "createQuickAccount",
    "AcceptLegalDoc",
];

/// The functions of the page for mods, which [`Host::manage_mods`] answers.
pub const MOD_FUNCTIONS: [&str; 28] = [
    "InitModManager",
    "FollowMod",
    "UnfollowMod",
    "RateMod",
    "DownloadMod",
    "UpdateMod",
    "DeleteMod",
    "DeleteModFromLibrary",
    "onDisabledLibraryPress",
    "onBlacklistLibraryPress",
    "ReportMod",
    "InstallMod",
    "UninstallMod",
    "InstallMod_NonBnet",
    "UninstallMod_NonBnet",
    "searchForMods",
    "onInitEULAAccepted",
    "StartCategoryRefresh",
    "populateDetails",
    "confirmCloseManager",
    "attemptCloseManager",
    "LoadThumbnail",
    "UnregisterImage",
    "onDisplayImage",
    "DeleteAllMods",
    "DisableAllMods",
    "UnlinkFromThirdParty",
    "onLibraryReorderComplete",
];

/// What both menus need from the rest of the game.
pub trait Host: BarHost + settings::Host + saves::Host {
    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// Plays a file, so many hundredths of a decibel quieter than it is. This has to work before the plugins are loaded.
    fn play_file(&mut self, file: &str, quieter: u32);

    /// Asks the player something. The answer has to come back as [`Question::answered`].
    fn ask(&mut self, question: Question);

    /// Adds what keys mean while a menu is open, or takes it away again. This is besides what
    /// [`Behavior::keys`](crate::menu::Behavior::keys) has.
    fn set_keys(&mut self, context: Context, is_added: bool);

    /// Width and height of the screen.
    fn screen(&self) -> [u32; 2];

    /// The game setting `iUpdateESMVersion`, by which plugins say how new they are. The menu shows it behind the version.
    fn update(&self) -> i32;

    /// Whether the plugins are loaded. Before that, nobody knows which kinds of sounds there are, and no game can begin.
    fn has_data(&self) -> bool;

    /// Whether the game runs with plugins that are not its own.
    fn has_mods(&self) -> bool;

    /// The keys.
    fn input(&mut self) -> &mut Input;

    /// What the player did with keys and buttons in this frame.
    fn events(&self) -> Arc<[Event]>;

    /// Writes the keys that the player has changed into `ControlMap_Custom.txt` ([`Controls::custom`]), and tells everybody
    /// who shows names of keys.
    ///
    /// [`Controls::custom`]: f4_platform::input::controls::Controls::custom
    fn save_keys(&mut self);

    /// Loads a save, which the loading screen shows with the level and experience of the player.
    fn load(&mut self, save: &Save);

    /// Whether there is somebody who shows and changes mods. Without that, the menu has no entry for it.
    fn manages_mods(&self) -> bool;

    /// Answers one of [`MOD_FUNCTIONS`].
    fn manage_mods(&mut self, function: &str, arguments: &[Value], menu: &Object) -> Value;
}

settings! {
    /// The settings of both menus that the player does not see.
    struct Hidden {
        /// How much quieter sounds of these menus are than their files, in hundredths of a decibel.
        quieter: u32 = Ini("uMenuPreESMAttenmB:General", 1000),
        /// Whether there is an entry for mods.
        shows_mods: bool = Ini("bEnablePlatform:Bethesda.net", true),
        /// Whether the player walks with the right stick.
        swaps_sticks: bool = Ini("bInvertMovementThumbstick:Controls", false),
    }
}

/// A sound that is a file, as it has to be there before the plugins are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::menus) struct SoundFile {
    /// The setting that has the file.
    pub setting: &'static str,
    /// The file that it usually is.
    pub default: &'static str,
}

impl SoundFile {
    const OK: Self = Self { setting: "sMenuOKSoundFile:General", default: r"Sound\FX\UI\General\UI_General_OK.wav" };
    const CANCEL: Self =
        Self { setting: "sMenuCancelSoundFile:General", default: r"Sound\FX\UI\General\UI_General_Cancel.wav" };
    const FOCUS: Self =
        Self { setting: "sMenuFocusSoundFile:General", default: r"Sound\FX\UI\General\UI_General_Focus.wav" };
}

/// The text of a setting in the files of the player.
pub(in crate::menus) fn text_setting(host: &mut impl Host, name: &'static str, default: &str) -> String {
    match host.settings().declare(Source::Ini, name, Setting::Text(default.to_owned())) {
        Setting::Text(text) => text.clone(),
        _ => default.to_owned(),
    }
}

/// Plays a sound of these menus.
pub(in crate::menus) fn play(host: &mut impl Host, file: &str) {
    let quieter = host.settings().group::<Hidden>().quieter;
    host.play_file(file, quieter);
}

fn play_setting(host: &mut impl Host, sound: SoundFile) {
    let file = text_setting(host, sound.setting, sound.default);
    play(host, &file);
}

/// Something in the movie that the game colors.
struct Part {
    /// Where it is in the menu.
    path: &'static str,
    /// Older movies of mods do not have it. They say their version as `dataVersion`.
    since: u32,
    tint: Tint,
}

const fn part(path: &'static str) -> Part {
    Part { path, since: 0, tint: Tint::Chosen }
}

const fn white(path: &'static str) -> Part {
    Part { path, since: 0, tint: Tint::White }
}

const fn since(since: u32, part: Part) -> Part {
    Part { since, ..part }
}

const PARTS: [Part; 30] = [
    part("MainPanel_mc"),
    part("VersionText_tf"),
    part("BackgroundAndBrackets_mc.LoadPanelBrackets_mc"),
    part("SaveLoadHolder_mc.Panel_mc.List_mc"),
    part("SaveLoadHolder_mc.Panel_mc.PlayerInfo_tf"),
    part("ConfirmPanel_mc.Text_mc.TextPulse_mc.textField"),
    part("SaveLoadHolder_mc.Panel_mc.LevelText_tf"),
    part("SaveLoadHolder_mc.Panel_mc.SaveTime_tf"),
    part("SaveLoadHolder_mc.Panel_mc.LocationText_tf"),
    part("SaveLoadHolder_mc.Panel_mc.LevelMeter_mc"),
    since(7, part("SaveLoadHolder_mc.Panel_mc.ModsLoaded_tf")),
    part("SettingsPanel_mc"),
    since(2, part("DLCPanel_mc")),
    part("OptionsPanel_mc.Fader_mc.List_mc"),
    part("Spinner_mc"),
    part(COLOR_SAMPLE),
    part("SplashScreenText_tf"),
    part("ControlsPanel_mc"),
    part("GamerTag_mc"),
    white("GamerIcon_mc"),
    part("BethesdaLogo_mc"),
    part("CharacterSelectList_mc"),
    part("RemapPrompt_mc"),
    part("OptionsPanel_mc.GuideText_tf"),
    white("BlackLoading_mc"),
    since(4, white("DLCImageSizer_mc")),
    since(4, part("BackgroundAndBrackets_mc.DLCPanelBrackets_mc")),
    since(3, white("ModManager_mc")),
    white("LoginHolder_mc"),
    part("MessageOfTheDay_mc"),
];
/// What has the color of the Pip-Boy while the player changes that.
const COLOR_SAMPLE: &str = "ColorReference_mc";
/// The areas behind the panels. The movie switches them on and off by their numbers in this order.
const BACKGROUNDS: [&str; 4] = [
    "MainPanel_mc.MainPanelBackground_mc",
    LOAD_BACKGROUND,
    "BackgroundAndBracketsHelpTopic_mc.HelpPanelBackground_mc",
    "HelpPanel_mc.background_mc",
];
const LOAD_BACKGROUND: &str = "BackgroundAndBrackets_mc.LoadPanelBackground_mc";

/// What a menu with these pages keeps.
#[derive(Debug, Default)]
pub struct Pages {
    /// The menu in the movie.
    pub root: Option<Object>,
    /// Whether the menu is open. One that is told twice to close has nothing left to do the second time.
    pub is_open: bool,
    /// The bar with buttons.
    pub bar: Bar,
    /// How new the movie is.
    pub version: u32,
    /// The saves.
    pub saves: SaveList,
    /// The settings.
    pub settings: SettingsPages,
    /// All that has a color.
    parts: Vec<Colored>,
    /// Where the sample of a color is among them.
    sample: Option<usize>,
    backgrounds: [Option<Colored>; 4],
    colors: GameColors,
    remapping: Remapping,
    /// The list of actions whose keys can be changed, in the movie.
    actions: Option<Object>,
    /// Whether keys were changed since they were written into their file.
    has_new_keys: bool,
    /// Whether the movie knows that the plugins are loaded.
    knows_data: bool,
    /// For how long the menu is open.
    now: Duration,
}

impl Pages {
    /// What the game colors, and what it puts behind it, for the renderer.
    pub fn colored(&self) -> impl Iterator<Item = &Colored> {
        self.parts.iter().chain(self.backgrounds.iter().flatten()).chain(self.bar.colored())
    }

    /// Adds parts that only one of the menus has.
    pub fn color_more<E: Host>(&mut self, paths: &[&str], reach: &mut Reach<'_, E>) {
        for path in paths {
            self.parts.extend(self.find(path, Some(Tint::Chosen), reach));
        }
    }

    /// Colors what is behind the topics of help, too.
    pub fn color_help_background<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(background) = &mut self.backgrounds[2] {
            background.paint(reach.movie, Tint::Chosen, 1.0, &self.colors);
        }
    }

    fn find<E: Host>(&self, path: &str, tint: Option<Tint>, reach: &mut Reach<'_, E>) -> Option<Colored> {
        let root = Clip::new(reach.movie, self.root.clone()?);
        let clip = root.part(reach.movie, path)?;
        let mut colored = Colored::new(reach.movie, clip, &self.colors);
        if let Some(tint) = tint {
            colored.paint(reach.movie, tint, 1.0, &self.colors);
        }
        Some(colored)
    }

    fn color<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.colors = reach.engine.colors();
        for Part { path, since, tint } in &PARTS {
            if self.version < *since {
                continue;
            }
            let Some(colored) = self.find(path, Some(*tint), reach) else { continue };
            if *path == COLOR_SAMPLE {
                self.sample = Some(self.parts.len());
            }
            self.parts.push(colored);
        }
        self.backgrounds = BACKGROUNDS.map(|path| {
            let mut background = self.find(path, None, reach)?;
            background.shade(Backdrop::Chosen, 1.0, &self.colors);
            // The movie switches them on, but for the one behind the saves, which it first switches off.
            background.set_shaded(path == LOAD_BACKGROUND);
            Some(background)
        });
    }

    fn recolor<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let colors = reach.engine.colors();
        if colors == self.colors {
            return;
        }
        self.colors = colors;
        for colored in self.parts.iter_mut().chain(self.backgrounds.iter_mut().flatten()) {
            colored.recolor(reach.movie, &colors);
        }
        self.bar.recolor(reach);
    }

    fn show_pipboy_color<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let chosen = reach.engine.settings().group::<settings::Chosen>();
        let color = [chosen.pipboy_red, chosen.pipboy_green, chosen.pipboy_blue];
        let color = from_bytes(color.map(|share| (share * 255.0) as u8));
        if let Some(sample) = self.sample.and_then(|index| self.parts.get_mut(index)) {
            sample.paint(reach.movie, Tint::Own(color), 1.0, &self.colors);
        }
    }
}

/// Screens of 16:10 show a little more of the movie at the top and the bottom, which the black area has to hide as well.
fn stretch_black_area<E: Host>(root: &Object, reach: &mut Reach<'_, E>) {
    const TOLERANCE: f32 = 1e-4;
    const HEIGHT: f64 = 802.0;
    const TOP: f64 = -40.0;

    let [width, height] = reach.engine.screen().map(|pixels| pixels as f32);
    if (16.0 / 10.0 - width / height).abs() > TOLERANCE {
        return;
    }
    if let Value::Object(black) = reach.movie.member(root, "BlackLoading_mc") {
        reach.movie.set_member(&black, "height", HEIGHT.into());
        reach.movie.set_member(&black, "y", TOP.into());
    }
}

/// The number that a movie gives, whatever kind of number it is.
fn number(value: &Value) -> f64 {
    match *value {
        Value::Number(number) => number,
        Value::Unsigned(number) => number.into(),
        ref other => other.integer().into(),
    }
}

/// A menu with these pages.
pub(in crate::menus) trait HasPages<E: Host>: HasSaves<E> {
    /// The pages.
    fn pages(&mut self) -> &mut Pages;

    /// Whether the player can choose something now.
    fn is_ready(&self) -> bool;

    /// Makes the game as difficult as the player chose, and does what else belongs to new settings.
    fn take_settings(&mut self, reach: &mut Reach<'_, E>);

    /// Calls a function of the menu in the movie.
    fn tell(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        let Some(root) = self.pages().root.clone() else { return Value::Undefined };
        reach.invoke(self, &root, function, arguments)
    }

    /// Finds and colors everything in the movie, and lets it begin.
    fn open_pages(&mut self, menu: &str, reach: &mut Reach<'_, E>) {
        reach.engine.set_keys(Context::VirtualController, true);
        let saves = SaveList::new(reach.engine);
        let pages = self.pages();
        *pages = Pages { is_open: true, saves, ..Pages::default() };
        let Value::Object(root) = reach.movie.variable(ROOT) else { return };
        pages.root = Some(root.clone());
        pages.version = reach.movie.member(&root, "dataVersion").unsigned();
        stretch_black_area(&root, reach);
        pages.color(reach);
        let bar = Bar::open_in(Tint::Chosen, menu, &root, self, reach);
        self.pages().bar = bar;
        self.tell("InitMenu", &[], reach);
    }

    /// Says what the version of the game is.
    fn show_version(&mut self, reach: &mut Reach<'_, E>) {
        const VERSION: &str = "1.10.163.0";
        let update = reach.engine.update();
        self.tell("SetVersionText", &[VERSION.into(), update.into()], reach);
    }

    /// Lets go of everything, when the menu closes.
    fn close_pages(&mut self, reach: &mut Reach<'_, E>) {
        self.pages().is_open = false;
        self.pages().bar.close(reach);
        reach.engine.show_picture(None);
        reach.engine.set_keys(Context::VirtualController, false);
    }

    /// Does what goes on by itself, right before the movie goes on.
    fn update_pages(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        if !self.pages().knows_data && reach.engine.has_data() {
            self.pages().knows_data = true;
            self.tell("SetAudioAvailable", &[], reach);
        }
        let pages = self.pages();
        pages.now += Duration::try_from_secs_f32(seconds).unwrap_or_default();
        let now = pages.now;
        self.go_on(now, reach);
        self.follow_keys(reach);
        // The right stick moves the text of help.
        for event in reach.engine.events().iter() {
            if let Signal::Stick { side: Side::Right, position, .. } = event.signal {
                self.tell("OnRightStickInput", &position.map(Value::from), reach);
            }
        }
        self.pages().recolor(reach);
    }

    /// Waits for the key that an action gets.
    fn follow_keys(&mut self, reach: &mut Reach<'_, E>) {
        let pages = self.pages();
        if !pages.remapping.is_waiting() {
            return;
        }
        let events = reach.engine.events();
        let Some(is_changed) = pages.remapping.follow(&events, reach.engine.input()) else { return };
        if is_changed && let Some(list) = &pages.actions {
            objects::clear(reach.movie, list);
            remap::show_all(reach.engine.input(), reach.movie, list);
        }
        self.tell("onFinishRemapMode", &[is_changed.into()], reach);
    }

    /// Writes what the player chose into the files.
    fn save_settings(&mut self, reach: &mut Reach<'_, E>) {
        self.pages().settings.settle_gamepad(reach.engine);
        self.take_settings(reach);
        settings::Host::save_settings(reach.engine);
        if std::mem::take(&mut self.pages().has_new_keys) {
            reach.engine.save_keys();
            self.tell("onSettingsSaved", &[], reach);
        }
        self.tell("onSettingsSaved", &[], reach);
    }

    /// Decides whether the movie gets what the player does with the mouse. While it waits for a key or closes, it wants
    /// nothing.
    fn point_at_pages(&mut self, reach: &mut Reach<'_, E>) -> Reaction {
        let Some(root) = &self.pages().root else { return Reaction::Handled };
        let ignores = reach.movie.member(root, "shouldIgnoreInput") == Value::Bool(true);
        if ignores { Reaction::Refused } else { Reaction::Handled }
    }

    /// Answers what the movie calls, if both menus have the same answer.
    fn answer(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("RegisterSaveLoadPanel", [panel, ..]) => self.take_panel(panel, reach),
            ("PrepSaveGameScreenshot", [index, line]) => self.show_details(index, line, reach),
            ("requestLoadGame", [panel, index]) => {
                let index = index.integer();
                if !self.pages().saves.is_intact(index, reach.engine) {
                    reach.engine.ask(Question::Corrupt);
                } else if let Value::Object(panel) = panel {
                    reach.invoke(self, panel, "onOKToLoadConfirm", &[]);
                }
            }
            ("PlayOKSound", _) => play_setting(reach.engine, SoundFile::OK),
            ("PlayCancelSound", _) => play_setting(reach.engine, SoundFile::CANCEL),
            ("PlayFocusSound", _) => play_setting(reach.engine, SoundFile::FOCUS),
            ("DeleteSave", [index]) => self.pages().saves.delete(index.integer(), reach.engine),
            ("SetBackgroundVisible", [panel, is_visible]) => {
                let background = self.pages().backgrounds.get_mut(panel.unsigned() as usize);
                if let Some(background) = background.and_then(Option::as_mut) {
                    background.set_shaded(is_visible.is_true());
                }
            }
            ("RequestGameplayOptions", [Value::Object(list)]) => {
                self.pages().settings.show(Page::Gameplay, list, reach.engine, reach.movie);
            }
            ("RequestDisplayOptions", [Value::Object(list)]) => {
                self.pages().settings.show(Page::Display, list, reach.engine, reach.movie);
            }
            ("RequestAudioOptions", [Value::Object(list)]) => {
                self.pages().settings.show(Page::Audio, list, reach.engine, reach.movie);
            }
            ("onSettingsValueChange", [setting, chosen]) => {
                self.pages().settings.change(setting.unsigned(), number(chosen), reach.engine);
            }
            ("SaveSettings", _) => self.save_settings(reach),
            ("RequestInputMappings", [Value::Object(list)]) => {
                remap::show_all(reach.engine.input(), reach.movie, list);
            }
            ("ResetControlsToDefaults", _) => {
                let swaps_sticks = reach.engine.settings().group::<Hidden>().swaps_sticks;
                remap::reset(&mut reach.engine.input().controls, swaps_sticks);
                self.pages().has_new_keys = true;
            }
            ("StartRemapMode", [Value::Text(action), Value::Object(list)]) => {
                let pages = self.pages();
                pages.remapping.start(Name::new(action));
                pages.actions = Some(list.clone());
                pages.has_new_keys = true;
            }
            ("onHUDColorUpdate", _) => self.pages().recolor(reach),
            ("onPipboyColorUpdate", _) => self.pages().show_pipboy_color(reach),
            ("PopulateCharacterList", [Value::Object(list)]) => {
                SaveList::show_characters(list, reach.engine, reach.movie);
            }
            ("SetCurrentCharacter", [character]) => self.pages().saves.show_character(character, reach.engine),
            ("IsMainMenuReady", _) => return self.is_ready().into(),
            ("GetHasSavedGames", _) => return reach.engine.has_saves().into(),
            ("GetCurrentCharacter", _) => return self.pages().saves.continued().to_value(),
            ("HasMoreThanOneCharacter", _) => return (reach.engine.characters().len() > 1).into(),
            ("AreModsLoaded", _) => return reach.engine.has_mods().into(),
            // The shop is gone.
            ("GetShowCreationClubOption", _) => return false.into(),
            ("GetShowBethesdaNetOption", _) => {
                let is_wanted = reach.engine.settings().group::<Hidden>().shows_mods;
                return (is_wanted && reach.engine.manages_mods()).into();
            }
            _ if MOD_FUNCTIONS.contains(&function) => {
                if let Some(root) = &self.pages().root {
                    return reach.engine.manage_mods(function, arguments, root);
                }
            }
            _ => self.pages().bar.call(function, arguments, reach),
        }
        Value::Undefined
    }
}
