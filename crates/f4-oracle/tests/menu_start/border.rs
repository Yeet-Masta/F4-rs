//! Where both menus end in these tests: a made-up game that answers the same to both, and a log of what they did.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    sync::OnceLock,
};

use f4_core::settings::Source;
use f4_platform::settings::current::Value as Setting;

use f4_ui::{Calls, Movie, Value};

use super::{player::Running, world::text_at};

/// A save of the made-up game.
#[derive(Clone, Debug, PartialEq)]
pub struct Save {
    pub file: String,
    pub character: u32,
    /// 0 for a usual one, 1 for a quicksave, 2 for one when the game was left.
    pub kind: u8,
    pub is_modded: bool,
    pub place: &'static str,
    pub play_time: &'static str,
    pub name: &'static str,
    pub level: u32,
    pub experience: [f32; 2],
    /// 0 if there is none, 1 if it is broken, 2 if it is too old.
    pub problem: u8,
}

/// The rest of the game, as both menus see it.
#[derive(Clone, Debug)]
pub struct World {
    pub saves: Vec<Save>,
    /// Who is played, or 0.
    pub played: u32,
    pub can_save: bool,
    pub can_load: bool,
    pub has_mods: bool,
    pub has_data: bool,
    /// Whether the menu has the entry for mods. What is behind it is another menu's.
    pub shows_mods: bool,
    /// Where ours finds the mods, with the folders `game` and `player` in it.
    pub mods: PathBuf,
    pub difficulty: u32,
    pub has_left_survival: bool,
    /// Whether the game has the survival that came later, if that is not up to its setting.
    pub has_true_survival: Option<bool>,
    pub uses_gamepad: bool,
    pub volume: f32,
    /// Number, name, how loud and how loud usually.
    pub volumes: Vec<(u32, &'static str, f32, u16)>,
    pub add_ons: [[bool; 2]; 7],
    pub has_begun: bool,
    /// Whether the program ends or starts again soon.
    pub is_leaving: bool,
    pub is_video_running: bool,
    pub is_music_playing: bool,
}

impl Default for World {
    fn default() -> Self {
        Self {
            saves: Vec::new(),
            played: 0,
            can_save: true,
            can_load: true,
            has_mods: false,
            has_data: true,
            shows_mods: false,
            mods: PathBuf::new(),
            difficulty: 2,
            has_left_survival: false,
            has_true_survival: None,
            uses_gamepad: false,
            volume: 0.5,
            volumes: vec![(0x1000, "Effects", 0.25, 65535), (0x1001, "Music", 1.0, 30000)],
            add_ons: [
                [true, true],
                [false, false],
                [true, true],
                [true, true],
                [false, false],
                [true, true],
                [false; 2],
            ],
            has_begun: false,
            is_leaving: false,
            is_video_running: false,
            is_music_playing: false,
        }
    }
}

impl World {
    /// The names of everybody who has saves, in the order of the saves.
    pub fn characters(&self) -> Vec<(u32, &'static str)> {
        let mut found: Vec<(u32, &'static str)> = Vec::new();
        for save in &self.saves {
            if found.iter().all(|(number, _)| *number != save.character) {
                found.push((save.character, save.name));
            }
        }
        found
    }

    /// The saves of a character, or of all for 0, the newest first.
    pub fn saves_of(&self, character: u32) -> Vec<Save> {
        self.saves.iter().filter(|save| character == 0 || save.character == character).cloned().collect()
    }
}

/// Topics of help.
pub const TOPICS: [[&str; 2]; 3] =
    [["Combat", "Shoot at it."], ["V.A.T.S.", "Press [Q].\nThen shoot."], ["Crafting", "Use a workbench."]];

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static WORLD: RefCell<World> = RefCell::new(World::default());
    /// What the clock of Windows says, in thousandths of a second.
    pub static NOW: Cell<u64> = const { Cell::new(0) };
}

/// Writes something down.
pub fn say(what: impl Into<String>) {
    LOG.with_borrow_mut(|log| log.push(what.into()));
}

/// Takes what was written down.
pub fn heard() -> Vec<String> {
    LOG.take()
}

pub fn world<R>(read: impl FnOnce(&World) -> R) -> R {
    WORLD.with_borrow(read)
}

pub fn change_world(change: impl FnOnce(&mut World)) {
    WORLD.with_borrow_mut(change);
}

/// Something that a player does with a mouse, or a movie with a function of the game.
#[derive(Clone, Debug)]
pub enum Hand {
    /// Chooses the line of a list that has this number for what it does.
    Entry { list: &'static str, index: u32 },
    /// Chooses a line of a list. Lines behind the last one begin again at the first.
    Line { list: &'static str, line: u32 },
    /// Calls a function of the game.
    Call(&'static str, Vec<Value>),
}

impl Hand {
    /// Does it in a movie, which others answer.
    pub fn act(&self, movie: &mut Running, game: &mut dyn Calls) {
        const MENU: &str = "root1.Menu_mc";
        let find = |movie: &mut Running, path: &str| movie.variable(&format!("{MENU}.{path}")).object().cloned();
        match self {
            Self::Entry { list, .. } | Self::Line { list, .. } => {
                let Some(list) = find(movie, list) else { return };
                let entries = movie.member(&list, "entryList").object().cloned();
                let entries = entries.map(|entries| movie.elements(&entries)).unwrap_or_default();
                let chosen = match self {
                    Self::Entry { index, .. } => entries.iter().position(|entry| {
                        entry.object().is_some_and(|entry| movie.member(entry, "index").unsigned() == *index)
                    }),
                    Self::Line { line, .. } => (*line as usize).checked_rem(entries.len()),
                    Self::Call(..) => None,
                };
                if let Some(chosen) = chosen {
                    movie.answering(game, |movie| movie.set_member(&list, "selectedIndex", (chosen as u32).into()));
                }
            }
            Self::Call(function, arguments) => {
                let code = find(movie, "BGSCodeObj").expect("the movie has the functions of the game");
                movie.invoke(&code, function, arguments, game);
            }
        }
    }
}

/// The settings of the game, by kind and name, with where their values are.
fn settings() -> &'static HashMap<String, usize> {
    /// Where all settings are, and the tables with which each begins.
    const VARIABLES: std::ops::Range<usize> = 0x1_436c_b000..0x1_4673_7000;
    const KINDS: [usize; 3] = [0x1_42c4_a918, 0x1_42c4_a930, 0x1_42c5_56f0];
    static FOUND: OnceLock<HashMap<String, usize>> = OnceLock::new();

    FOUND.get_or_init(|| {
        let mut found = HashMap::new();
        for address in VARIABLES.step_by(8) {
            // SAFETY: the variables of the game can be read, and a setting has its table, its value and its name.
            unsafe {
                if KINDS.contains(&*(address as *const usize)) {
                    let name = text_at(*((address + 16) as *const *const _));
                    found.entry(name).or_insert(address + 8);
                }
            }
        }
        found
    })
}

/// A setting as the game has it now.
pub fn setting(name: &str) -> Setting {
    let address = settings()[name];
    // SAFETY: the value of a setting, whose first letter says what it is.
    unsafe {
        match name.as_bytes()[0] {
            b'b' => Setting::Bool(*(address as *const u8) != 0),
            b'i' => Setting::Integer(*(address as *const i32)),
            b'u' => Setting::Unsigned(*(address as *const u32)),
            b'f' => Setting::Float(*(address as *const f32)),
            _ => panic!("{name} is a text"),
        }
    }
}

/// Changes a setting of the game.
pub fn set_setting(name: &str, value: &Setting) {
    let address = settings()[name];
    // SAFETY: as in `setting`.
    unsafe {
        match value {
            Setting::Bool(value) => *(address as *mut bool) = *value,
            Setting::Integer(value) => *(address as *mut i32) = *value,
            Setting::Unsigned(value) => *(address as *mut u32) = *value,
            Setting::Float(value) => *(address as *mut f32) = *value,
            other => panic!("{name} is {other:?}"),
        }
    }
}

/// The settings that the pages are about, and some that change what the menus do. They are the preferences first.
pub const PREFERENCES: [&str; 37] = [
    "bInvertYValues:Controls",
    "fGamepadHeadingSensitivity:Controls",
    "fMouseHeadingSensitivity:Controls",
    "bGamePadRumble:Controls",
    "bGamepadEnable:General",
    "bSaveOnRest",
    "bSaveOnWait",
    "bSaveOnTravel",
    "bSaveOnPause",
    "fAutosaveEveryXMins:SaveGame",
    "bPipboyCompanionEnabled:General",
    "fLODFadeOutMultActors:LOD",
    "fLODFadeOutMultItems:LOD",
    "fLODFadeOutMultObjects:LOD",
    "fMeshLODFadeScalar:Display",
    "fGrassStartFadeDistance:Grass",
    "bCrosshairEnabled",
    "bDialogueCameraEnable:Interface",
    "bDialogueSubtitles:Interface",
    "bGeneralSubtitles:Interface",
    "bShowFloatingQuestMarkers:GamePlay",
    "uHUDActiveEffectWidget:Interface",
    "fHUDOpacity",
    "iHUDColorR:Interface",
    "iHUDColorG:Interface",
    "iHUDColorB:Interface",
    "fPipboyEffectColorR:Pipboy",
    "fPipboyEffectColorG:Pipboy",
    "fPipboyEffectColorB:Pipboy",
    "fModMenuEffectColorR:VATS",
    "fModMenuEffectColorG:VATS",
    "fModMenuEffectColorB:VATS",
    "fModMenuEffectHighlightColorR:VATS",
    "fModMenuEffectHighlightColorG:VATS",
    "fModMenuEffectHighlightColorB:VATS",
    "fGrassMinStartFadeDistance:Grass",
    "fGrassMaxStartFadeDistance:Grass",
];
pub const OTHERS: [&str; 4] = [
    "bStroud:Gameplay",
    "bSaveGameOnQuitToMainMenu:General",
    "fMouseHeadingSensitivityMax:Controls",
    "fActorLODMax:LOD",
];

/// All of them, with where they come from.
pub fn all_settings() -> impl Iterator<Item = (Source, &'static str)> {
    let preferences = PREFERENCES.into_iter().map(|name| (Source::Preferences, name));
    preferences.chain(OTHERS.into_iter().map(|name| (Source::Ini, name)))
}
