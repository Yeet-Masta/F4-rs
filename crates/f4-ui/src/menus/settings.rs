//! The pages with settings in the menu that stops the game and in the main menu.
//!
//! The movie has the lists with their texts. It asks for what is chosen now ([`Page::show`]), and says what the player
//! chose ([`Entry::changes`]). Changes are for everybody at once: whoever works with one of these settings watches it in
//! [`CurrentSettings`]. Only the difficulty, and whether there is a gamepad, wait until the player leaves the pages.

use std::sync::Arc;

use f4_core::{formulas::difficulty::Difficulty, settings::settings};
use f4_forms::FormId;
use f4_platform::settings::current::{CurrentSettings, Value as Setting};

use crate::{
    hud::{
        colors::{Look, Palette},
        effects,
    },
    movie::{Movie, Object, Value},
    objects,
};

settings! {
    /// What the player can choose, besides colors and what the HUD shows.
    pub struct Chosen {
        /// Whether the mouse or the stick looks up when it goes down.
        inverts_y: bool = Preferences("bInvertYValues:Controls", false),
        /// How fast the view turns with a gamepad.
        gamepad_speed: f32 = Preferences("fGamepadHeadingSensitivity:Controls", 0.66672),
        /// How fast the view turns with the mouse.
        mouse_speed: f32 = Preferences("fMouseHeadingSensitivity:Controls", 0.03),
        /// Whether the gamepad shakes.
        rumbles: bool = Preferences("bGamePadRumble:Controls", true),
        /// Whether a gamepad is used.
        uses_gamepad: bool = Preferences("bGamepadEnable:General", true),
        /// Whether the game is saved when the player has slept.
        saves_on_rest: bool = Preferences("bSaveOnRest", true),
        /// Whether it is saved when the player has waited.
        saves_on_wait: bool = Preferences("bSaveOnWait", true),
        /// Whether it is saved when the player travels.
        saves_on_travel: bool = Preferences("bSaveOnTravel", true),
        /// Whether it is saved now and then when the Pip-Boy opens.
        saves_on_pause: bool = Preferences("bSaveOnPause", true),
        /// How many minutes lie between two such saves.
        save_interval: f32 = Preferences("fAutosaveEveryXMins:SaveGame", 10.0),
        /// Whether the Pip-Boy can be on a phone.
        has_companion: bool = Preferences("bPipboyCompanionEnabled:General", false),
        /// From how far away one sees people.
        actor_fade: f32 = Preferences("fLODFadeOutMultActors:LOD", 6.0),
        /// From how far away one sees items.
        item_fade: f32 = Preferences("fLODFadeOutMultItems:LOD", 2.5),
        /// From how far away one sees objects.
        object_fade: f32 = Preferences("fLODFadeOutMultObjects:LOD", 4.5),
        /// From how far away one sees the details of objects.
        detail_fade: f32 = Preferences("fMeshLODFadeScalar:Display", 1.0),
        /// From how far away one sees grass.
        grass_fade: f32 = Preferences("fGrassStartFadeDistance:Grass", 3500.0),
        /// Whether there is a crosshair.
        has_crosshair: bool = Preferences("bCrosshairEnabled", true),
        /// Whether the camera shows who talks.
        has_dialogue_camera: bool = Preferences("bDialogueCameraEnable:Interface", true),
        /// Whether one reads what is said in dialogues.
        dialogue_subtitles: bool = Preferences("bDialogueSubtitles:Interface", false),
        /// Whether one reads what others say.
        general_subtitles: bool = Preferences("bGeneralSubtitles:Interface", false),
        /// Whether the targets of quests are marked in the world.
        has_quest_markers: bool = Preferences("bShowFloatingQuestMarkers:GamePlay", true),
        /// Red of the Pip-Boy, from 0 to 1.
        pipboy_red: f32 = Preferences("fPipboyEffectColorR:Pipboy", 0.08),
        /// Its green.
        pipboy_green: f32 = Preferences("fPipboyEffectColorG:Pipboy", 1.0),
        /// Its blue.
        pipboy_blue: f32 = Preferences("fPipboyEffectColorB:Pipboy", 0.09),
    }

    /// The colors at workbenches, which follow those of the HUD, from 0 to 1.
    pub struct WorkbenchColors {
        /// Red of what is there.
        red: f32 = Preferences("fModMenuEffectColorR:VATS", 0.49),
        /// Its green.
        green: f32 = Preferences("fModMenuEffectColorG:VATS", 0.99),
        /// Its blue.
        blue: f32 = Preferences("fModMenuEffectColorB:VATS", 0.42),
        /// Red of what the player has chosen.
        chosen_red: f32 = Preferences("fModMenuEffectHighlightColorR:VATS", 0.0706),
        /// Its green.
        chosen_green: f32 = Preferences("fModMenuEffectHighlightColorG:VATS", 1.0),
        /// Its blue.
        chosen_blue: f32 = Preferences("fModMenuEffectHighlightColorB:VATS", 0.0824),
    }

    /// Between which values the player can choose, and what is usual.
    pub struct Limits {
        /// The slowest gamepad.
        gamepad_min: f32 = Ini("fGamepadHeadingSensitivityMin:Controls", 0.4445),
        /// The fastest gamepad.
        gamepad_max: f32 = Ini("fGamepadHeadingSensitivityMax:Controls", 1.5556),
        /// The usual speed of a gamepad.
        gamepad_usual: f32 = Ini("fGamepadHeadingSensitivityDefault:Controls", 0.66672),
        /// The slowest mouse.
        mouse_min: f32 = Ini("fMouseHeadingSensitivityMin:Controls", 0.01),
        /// The fastest mouse.
        mouse_max: f32 = Ini("fMouseHeadingSensitivityMax:Controls", 0.06),
        /// The usual speed of the mouse.
        mouse_usual: f32 = Ini("fMouseHeadingSensitivityDefault:Controls", 0.03),
        /// The lowest value for people.
        actor_min: f32 = Ini("fActorLODMin:LOD", 5.0),
        /// The highest value for people.
        actor_max: f32 = Ini("fActorLODMax:LOD", 15.0),
        /// The lowest value for items.
        item_min: f32 = Ini("fItemLODMin:LOD", 1.5),
        /// The highest value for items.
        item_max: f32 = Ini("fItemLODMax:LOD", 10.0),
        /// The lowest value for objects.
        object_min: f32 = Ini("fObjectLODMin:LOD", 5.0),
        /// The highest value for objects.
        object_max: f32 = Ini("fObjectLODMax:LOD", 30.0),
        /// The lowest value for details, which the choice for objects sets too.
        detail_min: f32 = Ini("fMeshLODFadeScalarMin:LOD", 1.0),
        /// The highest value for details.
        detail_max: f32 = Ini("fMeshLODFadeScalarMax:LOD", 3.0),
        /// The shortest distance of grass.
        grass_min: f32 = Preferences("fGrassMinStartFadeDistance:Grass", 1000.0),
        /// The longest distance of grass.
        grass_max: f32 = Preferences("fGrassMaxStartFadeDistance:Grass", 7000.0),
        /// Whether there is the newer kind of survival.
        has_true_survival: bool = Ini("bStroud:Gameplay", true),
    }
}

/// What the pages need from the rest of the game.
pub trait Host {
    /// All settings as they are now.
    fn settings(&mut self) -> &mut CurrentSettings;

    /// Writes them into their files, with [`CurrentSettings::save`].
    fn save_settings(&mut self);

    /// Whether the player uses a gamepad now.
    fn uses_gamepad(&self) -> bool;

    /// How difficult the game is now.
    fn difficulty(&self) -> Difficulty;

    /// Makes it as difficult as the player chose, and tells everybody.
    fn set_difficulty(&mut self, difficulty: Difficulty);

    /// How loud everything is, as the place of a slider from 0 to 1. `f4_audio::loudness` turns one into the other.
    fn volume(&self) -> f32;

    /// How loud the kinds of sounds are that the page shows, in the order of their records. There are none before the
    /// plugins are loaded.
    fn volumes(&self) -> Vec<Volume>;

    /// The player moved a slider. Without a category, it is the one for everything.
    fn set_volume(&mut self, category: Option<FormId>, slider: f32);
}

/// How loud sounds of one kind are.
#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    /// The kind, a sound category. Only those that should appear on the menu are shown.
    pub category: FormId,
    /// Its name.
    pub name: Arc<str>,
    /// Where the slider is, from 0 to 1.
    pub slider: f32,
    /// Where it is usually.
    pub usual: f32,
}

/// A list of settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// How the game is played.
    Gameplay,
    /// What one sees.
    Display,
    /// What one hears.
    Audio,
}

/// Something that can be chosen. Each has the number that the movie gets and gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Entry {
    Difficulty,
    InvertY,
    LookSpeed,
    Rumble,
    Gamepad,
    SaveOnRest,
    SaveOnWait,
    SaveOnTravel,
    SaveInPipboy,
    Companion,
    ActorFade,
    ItemFade,
    ObjectFade,
    GrassFade,
    Crosshair,
    DialogueCamera,
    DialogueSubtitles,
    GeneralSubtitles,
    QuestMarkers,
    ActiveEffects,
    HudOpacity,
    HudRed,
    HudGreen,
    HudBlue,
    PipboyRed,
    PipboyGreen,
    PipboyBlue,
    Volume,
}

impl Entry {
    /// The entries of the first two pages in the order in which the movie has their texts, and then the volume.
    const ALL: [Self; 28] = [
        Self::Difficulty,
        Self::InvertY,
        Self::LookSpeed,
        Self::Rumble,
        Self::Gamepad,
        Self::SaveOnRest,
        Self::SaveOnWait,
        Self::SaveOnTravel,
        Self::SaveInPipboy,
        Self::Companion,
        Self::ActorFade,
        Self::ItemFade,
        Self::ObjectFade,
        Self::GrassFade,
        Self::Crosshair,
        Self::DialogueCamera,
        Self::DialogueSubtitles,
        Self::GeneralSubtitles,
        Self::QuestMarkers,
        Self::ActiveEffects,
        Self::HudOpacity,
        Self::HudRed,
        Self::HudGreen,
        Self::HudBlue,
        Self::PipboyRed,
        Self::PipboyGreen,
        Self::PipboyBlue,
        Self::Volume,
    ];

    /// The entry with this number. Higher ones are the numbers of sound categories.
    fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(number as usize).copied()
    }

    /// What the movie has to do when it changes, besides telling the game.
    fn side_effect(self) -> Option<&'static str> {
        match self {
            Self::Difficulty => Some("difficultyUpdate"),
            Self::HudRed | Self::HudGreen | Self::HudBlue => Some("hudColorUpdate"),
            Self::PipboyRed | Self::PipboyGreen | Self::PipboyBlue => Some("pipboyColorUpdate"),
            _ => None,
        }
    }
}

/// The minutes between two saves in the Pip-Boy that can be chosen. After them comes that there are none.
const INTERVALS: [f32; 6] = [5.0, 10.0, 15.0, 30.0, 45.0, 60.0];

/// All settings that the pages are about.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    /// What the player can choose.
    pub chosen: Chosen,
    /// Between which values.
    pub limits: Limits,
    /// The colors of the HUD.
    pub palette: Palette,
    /// How transparent the HUD is.
    pub look: Look,
    /// Which effects the HUD shows.
    pub effects: effects::Choice,
    /// Whether the player uses a gamepad, which has a speed of its own.
    pub uses_gamepad: bool,
}

/// What a page shows about an entry.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    /// The place of a slider, the number of what is chosen, or 1 for yes. Nothing if it is none of what the page offers.
    value: Option<f64>,
    /// What it is usually.
    usual: f64,
}

impl State {
    fn read(host: &mut impl Host) -> Self {
        let uses_gamepad = host.uses_gamepad();
        let settings = host.settings();
        // The colors at workbenches are not shown, but have to be known to be changed.
        settings.group::<WorkbenchColors>();
        Self {
            chosen: settings.group(),
            limits: settings.group(),
            palette: settings.group(),
            look: settings.group(),
            effects: settings.group(),
            uses_gamepad,
        }
    }

    fn look_speed(&self) -> LookSpeed {
        let Self { chosen, limits, .. } = self;
        if self.uses_gamepad {
            LookSpeed {
                setting: "fGamepadHeadingSensitivity:Controls",
                now: chosen.gamepad_speed,
                usual: limits.gamepad_usual,
                range: [limits.gamepad_min, limits.gamepad_max],
            }
        } else {
            LookSpeed {
                setting: "fMouseHeadingSensitivity:Controls",
                now: chosen.mouse_speed,
                usual: limits.mouse_usual,
                range: [limits.mouse_min, limits.mouse_max],
            }
        }
    }

    /// What a page shows about something, if it shows that at all.
    fn shown(&self, entry: Entry, difficulty: Difficulty) -> Option<Shown> {
        let Self { chosen, limits, palette, .. } = self;
        let is = |value: bool, usual: bool| Shown { value: Some(f64::from(u8::from(value))), usual: f64::from(usual) };
        let share = |value: f32, usual: f64| Shown { value: Some(value.into()), usual };
        let within = |value, range, usual| share(slider_of(value, range), usual);
        let byte = |value: i32, usual: f64| share(value as f32 * (1.0 / 255.0), usual);
        // In survival, only sleep saves the game, and that always.
        let can_save = difficulty != Difficulty::TrueSurvival;
        Some(match entry {
            Entry::Difficulty => Shown { value: Some(f64::from(difficulty as u8)), usual: 2.0 },
            Entry::InvertY => is(chosen.inverts_y, false),
            Entry::LookSpeed => {
                let speed = self.look_speed();
                within(speed.now, speed.range, slider_of(speed.usual, speed.range).into())
            }
            Entry::Rumble => is(chosen.rumbles, true),
            Entry::Gamepad => is(chosen.uses_gamepad, true),
            Entry::SaveOnRest if can_save => is(chosen.saves_on_rest, true),
            Entry::SaveOnWait if can_save => is(chosen.saves_on_wait, true),
            Entry::SaveOnTravel if can_save => is(chosen.saves_on_travel, true),
            Entry::SaveInPipboy if can_save => {
                let interval = INTERVALS.iter().position(|minutes| *minutes == chosen.save_interval);
                let value = if chosen.saves_on_pause { interval } else { Some(INTERVALS.len()) };
                Shown { value: value.map(|value| value as f64), usual: 1.0 }
            }
            Entry::SaveOnRest | Entry::SaveOnWait | Entry::SaveOnTravel | Entry::SaveInPipboy | Entry::Volume => {
                return None;
            }
            Entry::Companion => is(chosen.has_companion, false),
            Entry::ActorFade => within(chosen.actor_fade, [limits.actor_min, limits.actor_max], 0.3077),
            Entry::ItemFade => within(chosen.item_fade, [limits.item_min, limits.item_max], 0.2857),
            Entry::ObjectFade => within(chosen.object_fade, [limits.object_min, limits.object_max], 0.3571),
            Entry::GrassFade => within(chosen.grass_fade, [limits.grass_min, limits.grass_max], 0.53),
            Entry::Crosshair => is(chosen.has_crosshair, true),
            Entry::DialogueCamera => is(chosen.has_dialogue_camera, true),
            Entry::DialogueSubtitles => is(chosen.dialogue_subtitles, false),
            Entry::GeneralSubtitles => is(chosen.general_subtitles, false),
            Entry::QuestMarkers => is(chosen.has_quest_markers, true),
            Entry::ActiveEffects => Shown { value: Some(self.effects.get().into()), usual: 2.0 },
            Entry::HudOpacity => share(self.look.opacity, 1.0),
            Entry::HudRed => byte(palette.chosen_red, 18.0 / 255.0),
            Entry::HudGreen => byte(palette.chosen_green, 1.0),
            Entry::HudBlue => byte(palette.chosen_blue, 21.0 / 255.0),
            Entry::PipboyRed => share(chosen.pipboy_red, 0.08_f32.into()),
            Entry::PipboyGreen => share(chosen.pipboy_green, 1.0),
            Entry::PipboyBlue => share(chosen.pipboy_blue, 0.09_f32.into()),
        })
    }
}

/// How fast the view turns with what the player uses now.
struct LookSpeed {
    setting: &'static str,
    now: f32,
    usual: f32,
    range: [f32; 2],
}

/// Where a slider is for a value, from 0 to 1. What is no number is 0.
fn slider_of(value: f32, [lowest, highest]: [f32; 2]) -> f32 {
    let share = (value - lowest) / (highest - lowest);
    if share > 0.0 { share.min(1.0) } else { 0.0 }
}

/// The value for the place of a slider.
fn value_at(slider: f64, [lowest, highest]: [f32; 2]) -> f32 {
    (highest - lowest) * slider as f32 + lowest
}

impl Entry {
    /// The settings that are different now that the player chose something: the place of a slider, the number of what was
    /// chosen, or 1 for yes.
    ///
    /// The difficulty, the gamepad and the volume are not among them, as [`SettingsPages::change`] takes care of them.
    pub fn changes(self, chosen: f64, state: &State) -> Vec<(&'static str, Setting)> {
        let limits = &state.limits;
        let is_on = |setting| vec![(setting, Setting::Bool(chosen == 1.0))];
        let fade = |setting, range| (setting, Setting::Float(value_at(chosen, range)));
        // No color can be quite dark, as one would not see the menu any more.
        let color = chosen.clamp(0.005, 1.0);
        let hud = |byte, [near, near_chosen]: [&'static str; 2]| {
            let share = Setting::Float(color as f32);
            vec![(byte, Setting::Integer((color * 255.0) as i32)), (near, share.clone()), (near_chosen, share)]
        };
        let pipboy = |setting| vec![(setting, Setting::Float(color as f32))];
        match self {
            Self::Difficulty | Self::Gamepad | Self::Volume => Vec::new(),
            Self::InvertY => is_on("bInvertYValues:Controls"),
            Self::LookSpeed => {
                let speed = state.look_speed();
                vec![fade(speed.setting, speed.range)]
            }
            Self::Rumble => is_on("bGamePadRumble:Controls"),
            Self::SaveOnRest => is_on("bSaveOnRest"),
            Self::SaveOnWait => is_on("bSaveOnWait"),
            Self::SaveOnTravel => is_on("bSaveOnTravel"),
            Self::SaveInPipboy => {
                let interval = INTERVALS.iter().enumerate().find(|(number, _)| *number as f64 == chosen);
                let interval = interval.map(|(_, minutes)| ("fAutosaveEveryXMins:SaveGame", Setting::Float(*minutes)));
                let is_on = ("bSaveOnPause", Setting::Bool(chosen < INTERVALS.len() as f64));
                interval.into_iter().chain([is_on]).collect()
            }
            Self::Companion => is_on("bPipboyCompanionEnabled:General"),
            Self::ActorFade => vec![fade("fLODFadeOutMultActors:LOD", [limits.actor_min, limits.actor_max])],
            Self::ItemFade => vec![fade("fLODFadeOutMultItems:LOD", [limits.item_min, limits.item_max])],
            Self::ObjectFade => vec![
                fade("fLODFadeOutMultObjects:LOD", [limits.object_min, limits.object_max]),
                fade("fMeshLODFadeScalar:Display", [limits.detail_min, limits.detail_max]),
            ],
            Self::GrassFade => vec![fade("fGrassStartFadeDistance:Grass", [limits.grass_min, limits.grass_max])],
            Self::Crosshair => is_on("bCrosshairEnabled"),
            Self::DialogueCamera => is_on("bDialogueCameraEnable:Interface"),
            Self::DialogueSubtitles => is_on("bDialogueSubtitles:Interface"),
            Self::GeneralSubtitles => is_on("bGeneralSubtitles:Interface"),
            Self::QuestMarkers => is_on("bShowFloatingQuestMarkers:GamePlay"),
            Self::ActiveEffects => {
                let mut effects = state.effects;
                effects.set(chosen as u32);
                vec![("uHUDActiveEffectWidget:Interface", Setting::Unsigned(effects.get()))]
            }
            Self::HudOpacity => vec![("fHUDOpacity", Setting::Float(chosen as f32))],
            Self::HudRed => {
                hud("iHUDColorR:Interface", ["fModMenuEffectColorR:VATS", "fModMenuEffectHighlightColorR:VATS"])
            }
            Self::HudGreen => {
                hud("iHUDColorG:Interface", ["fModMenuEffectColorG:VATS", "fModMenuEffectHighlightColorG:VATS"])
            }
            Self::HudBlue => {
                hud("iHUDColorB:Interface", ["fModMenuEffectColorB:VATS", "fModMenuEffectHighlightColorB:VATS"])
            }
            Self::PipboyRed => pipboy("fPipboyEffectColorR:Pipboy"),
            Self::PipboyGreen => pipboy("fPipboyEffectColorG:Pipboy"),
            Self::PipboyBlue => pipboy("fPipboyEffectColorB:Pipboy"),
        }
    }
}

/// The pages, with what was chosen and waits until the player leaves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingsPages {
    difficulty: Option<Difficulty>,
    gamepad: Option<bool>,
}

impl SettingsPages {
    /// The difficulty that is chosen, whether the game has it already or not.
    pub fn difficulty(&mut self, host: &impl Host) -> Difficulty {
        *self.difficulty.get_or_insert_with(|| host.difficulty())
    }

    /// Takes the difficulty that the player chose, or that was shown to them.
    pub(super) fn take_difficulty(&mut self) -> Option<Difficulty> {
        self.difficulty.take()
    }

    /// Fills the list of a page, which the movie made with its texts.
    pub fn show(&mut self, page: Page, list: &Object, host: &mut impl Host, movie: &mut dyn Movie) {
        let entries = match page {
            Page::Gameplay => &Entry::ALL[..10],
            Page::Display => &Entry::ALL[10..27],
            Page::Audio => return show_volumes(list, host, movie),
        };
        let state = State::read(host);
        let difficulty = if page == Page::Gameplay { self.difficulty(host) } else { host.difficulty() };
        for (index, entry) in entries.iter().enumerate() {
            let Value::Object(line) = movie.member(list, &index.to_string()) else { continue };
            // The movie throws out lines without a number.
            let Some(shown) = state.shown(*entry, difficulty) else { continue };
            movie.set_member(&line, "ID", (*entry as u32).into());
            if let Some(value) = shown.value {
                movie.set_member(&line, "value", value.into());
            }
            movie.set_member(&line, "defaultVal", shown.usual.into());
            if *entry == Entry::Difficulty {
                let has_true_survival = state.limits.has_true_survival;
                let guide =
                    if has_true_survival { "$SettingDifficultyGuideText_HC" } else { "$SettingDifficultyGuideText" };
                movie.set_member(&line, "guideText", guide.into());
            }
            if let Some(name) = entry.side_effect() {
                movie.set_member(&line, name, true.into());
            }
        }
    }

    /// The player chose something.
    pub fn change(&mut self, number: u32, chosen: f64, host: &mut impl Host) {
        match Entry::from_number(number) {
            None => host.set_volume(Some(FormId(number)), chosen as f32),
            Some(Entry::Volume) => host.set_volume(None, chosen as f32),
            Some(Entry::Difficulty) => {
                let has_true_survival = host.settings().group::<Limits>().has_true_survival;
                self.difficulty = Some(difficulty_of(chosen as i32, has_true_survival));
            }
            Some(Entry::Gamepad) => self.gamepad = Some(chosen == 1.0),
            Some(entry) => {
                let state = State::read(host);
                for (setting, value) in entry.changes(chosen, &state) {
                    set(host, setting, value);
                }
            }
        }
    }

    /// Lets the gamepad be used or not, as was chosen. This waits until the player leaves the pages, as they could not go on
    /// with a gamepad that is off.
    pub(super) fn settle_gamepad(&mut self, host: &mut impl Host) {
        if let Some(is_used) = self.gamepad.take() {
            set(host, "bGamepadEnable:General", Setting::Bool(is_used));
        }
    }
}

/// Changes a setting of one of the groups here.
fn set(host: &mut impl Host, setting: &'static str, value: Setting) {
    let result = host.settings().set(setting, value);
    debug_assert!(result.is_ok(), "{result:?}");
}

/// The difficulty with a number in the list. Everything from 5 on is survival.
fn difficulty_of(number: i32, has_true_survival: bool) -> Difficulty {
    match number {
        ..=0 => Difficulty::VeryEasy,
        1 => Difficulty::Easy,
        2 => Difficulty::Normal,
        3 => Difficulty::Hard,
        4 => Difficulty::VeryHard,
        _ if has_true_survival => Difficulty::TrueSurvival,
        _ => Difficulty::Survival,
    }
}

/// Fills the line for everything, and adds one for each kind of sound.
fn show_volumes(list: &Object, host: &impl Host, movie: &mut dyn Movie) {
    if let Value::Object(line) = movie.member(list, "0") {
        movie.set_member(&line, "ID", (Entry::Volume as u32).into());
        movie.set_member(&line, "value", host.volume().into());
        movie.set_member(&line, "defaultVal", 1.0.into());
    }
    for volume in host.volumes() {
        let line = movie.create_object(None);
        if let Value::Object(line) = &line {
            movie.set_member(line, "text", volume.name.into());
            movie.set_member(line, "ID", volume.category.0.into());
            movie.set_member(line, "value", volume.slider.into());
            movie.set_member(line, "defaultVal", volume.usual.into());
        }
        objects::push(movie, list, line);
    }
}
