//! The main menu, `MainMenu`: the picture with which the program begins, and then how the player goes on.
//!
//! Its pages for saves and settings are those of the menu that stops the game, see [`Pages`]. Who does what the player wants
//! implements [`Host`]. The original also signs in at Bethesda.net here, shows its news and sells things. None of that is
//! left, and the movie is told so.

pub mod titles;

use std::{sync::Arc, time::Duration};

use f4_core::{formulas::difficulty::Difficulty, name::Name, random::Random, settings::settings};
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use super::{
    lock::Bar,
    mods::{HasMods, ModPage},
    pause::{FUNCTIONS, HasPages, MOD_FUNCTIONS, MOVIE, Pages, PagesHost, Question, ROOT, play, text_setting},
    saves::{HasSaves, SaveList},
};
use crate::{
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Input, Movie, Object, Value},
    names::{GameMenu, Named, Word},
    objects,
};

settings! {
    /// How the main menu begins.
    pub struct Beginning {
        /// For how many thousandths of a second the first picture stays at least.
        picture_time: u32 = Ini("uMainMenuDelayBeforeAllowSkip:General", 5000),
        /// Whether a video runs behind the menu.
        has_video: bool = Ini("bEnableMainMenuBink:General", true),
        /// Whether there is music.
        has_music: bool = Ini("bPlayMainMenuMusic:General", true),
        /// How much quieter the music is than its file, in hundredths of a decibel.
        music_quieter: u32 = Ini("uMainMenuMusicAttnmB:General", 300),
        /// For how many thousandths of a second the music fades out.
        music_fade: u32 = Ini("uMainMenuMusicFadeTimeMS:General", 1500),
        /// How likely it is that the program begins with another video than usual.
        other_intro: f32 = Ini("fChancesToPlayAlternateIntro:General", 0.2),
    }
}

/// What the main menu needs from the rest of the game, besides what its pages need.
pub trait Host: PagesHost {
    /// The menu opens, and the picture behind it comes.
    fn open(&mut self);

    /// The menu closes: the picture behind it goes, and so do videos.
    fn close(&mut self);

    /// Whether the player has left the first picture since the program runs. Whoever comes back from a game does not see
    /// it again.
    fn has_begun(&self) -> bool;

    /// Remembers that the player has left the first picture.
    fn begin(&mut self);

    /// Whether the player is about to leave the program or to go to another game without this menu, such as with the console.
    fn is_leaving(&self) -> bool;

    /// Random numbers.
    fn random(&mut self) -> &mut Random;

    /// Plays a video behind the menu, instead of what runs there.
    fn play_video(&mut self, video: Video);

    /// Stops the video that runs behind the menu.
    fn stop_video(&mut self);

    /// Whether a video runs.
    fn is_video_running(&self) -> bool;

    /// Plays music from a file, so many hundredths of a decibel quieter than it is, until it is stopped. Once the plugins are
    /// loaded, it belongs to the kind of sounds that the volume for everything is about.
    fn play_music(&mut self, file: &str, quieter: u32);

    /// Lets that music fade out, within so many thousandths of a second.
    fn stop_music(&mut self, fade: u32);

    /// Whether the music plays.
    fn is_music_playing(&self) -> bool;

    /// Lets sounds come again that the game stopped for the beginning of a new game, within so many thousandths of a second.
    fn resume_sounds(&mut self, fade: u32);

    /// Gets the world ready for a game, once: the sky, what the game always needs, and scripts.
    fn prepare_world(&mut self);

    /// Begins a new game: a quest for the beginning runs (the setting `sCharGenQuest:General`), there is a new character,
    /// who knows whether there are mods, and the HUD opens. Says whether that quest could begin.
    fn begin_game(&mut self) -> bool;

    /// The official add-ons, in the order of `f4_forms::load_order`.
    fn add_ons(&self) -> Vec<AddOn>;

    /// Lets the game start again, as there are other plugins now.
    fn start_again(&mut self);

    /// Ends the program.
    fn quit(&mut self);
}

/// A video behind the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    /// The file in the folder for videos.
    pub file: Arc<str>,
    /// Whether it begins again when it is over.
    pub is_repeated: bool,
}

/// An official add-on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddOn {
    /// The file of its plugin.
    pub plugin: Arc<str>,
    /// Whether that is on the disk.
    pub is_there: bool,
    /// Whether the game has loaded it.
    pub is_loaded: bool,
}

/// What opens the menu. `is_first` is for the start of the program, which begins with a video.
pub fn opening(is_first: bool) -> Message {
    Message { menu: GameMenu::Main.name(), kind: MessageKind::Show, payload: Payload::Bool(is_first) }
}

/// Says to the menu that the game which the player chose was not loaded.
pub fn not_loaded() -> Message {
    let payload = Payload::Named(Word::RefreshMenu.name(), Box::new(Payload::Bool(true)));
    Message { menu: GameMenu::Main.name(), kind: MessageKind::Update, payload }
}

/// Says to the menu that the credits are over.
pub(super) fn credits_are_over() -> Message {
    Message { menu: GameMenu::Main.name(), kind: MessageKind::Update, payload: Payload::Bool(true) }
}

/// The pictures of official add-ons that the movie loads. Whoever shows pictures of the game has to have them, as the movie
/// asks for them as `img://` and this path.
pub fn banners() -> impl Iterator<Item = String> {
    let add_ons = ["", "Grey"].into_iter().flat_map(|kind| (1..=7).map(move |number| (number, kind)));
    add_ons.map(|(number, kind)| format!(r"Textures\Interface\DLCBannerDLC0{number}{kind}.dds"))
}

/// What begins when the plugins are loaded, as nothing can before that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// The save at a place in the list.
    Load(i32),
    NewGame,
    Continue,
}

/// The game's half of `MainMenu`.
#[derive(Debug, Default)]
pub struct MainMenu {
    pages: Pages,
    /// Whether the player can choose something.
    is_ready: bool,
    /// Whether the player has left the first picture.
    has_begun: bool,
    /// Whether the first picture can be left now.
    can_skip: bool,
    /// Whether the video behind the menu has begun.
    shows_video: bool,
    /// Whether `Accept` ended the first picture, so that it does not choose the first entry, too.
    ignores_choice: bool,
    next: Option<Next>,
    /// Whether the player wants to go on with the newest save.
    continues: bool,
    /// Whether a game begins.
    begins: bool,
    /// Whether that is a new one.
    is_new_game: bool,
    /// Whether the credits are open.
    shows_credits: bool,
    /// The music for the page with mods, while it is open.
    other_music: Option<&'static str>,
    /// For how long the menu is open.
    now: Duration,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::HIDES_OTHERS
        | Features::ALLOWS_SAVING
        | Features::BLOCKS_PAUSE_MENU
        | Features::WALKING_IS_DIRECTION
        | Features::HAS_BUTTONS;
    let functions = FUNCTIONS.into_iter().chain(MOD_FUNCTIONS).chain([
        "ShowCreditMenu",
        "ShowChangeUser",
        "ShowPlatformHelp",
        "IsDLCReady",
        "PopulateDLCList",
        "PurchaseDLC",
        "DeleteDLC",
        "ReturnFromDLC",
        "InitLoginObject",
        "CClubBlockedByPermissions",
        "CClubBlockedByBnet",
        "ModsBlockedByBnet",
    ]);
    let mut kind = MenuKind::new(MOVIE, ROOT, Depth::Loading, features, functions, |_| Box::new(MainMenu::default()));
    kind.behavior.keys = Some(Context::Main);
    kind
}

/// What is heard when the player leaves the first picture. The original gave two settings this name, and only this one can
/// be changed.
const BEGIN_SOUND: (&str, &str) = ("sMenuNewGameSoundFile:General", r"Sound\FX\UI\UI_Start_01.wav");
/// What is heard when a new game begins.
const NEW_GAME_SOUND: &str = r"Sound\FX\UI\UI_Start_NewGame_01.wav";
/// The music of the main menu.
const MUSIC: (&str, &str) = ("sMainMenuMusic:General", r"\Data\Music\Special\MUS_MainTheme.xwm");
/// The video with which the program begins.
const INTRO: (&str, &str) = ("sIntroSequence:General", "GameIntro_V3_B.bk2");
/// The others, of which now and then one comes in its place.
const OTHER_INTROS: (&str, &str) = (
    "sStreamInstallVideoPlayList:General",
    "STRENGTH.bk2;PERCEPTION.bk2;ENDURANCE.bk2;CHARISMA.bk2;INTELLIGENCE.bk2;AGILITY.bk2;LUCK.bk2",
);
/// The video behind the menu.
const BACKGROUND: &str = "MainMenuLoop.bk2";
/// The music of the page with mods: one of these at random.
const MOD_MUSIC: [&str; 14] = [
    r"\Data\Music\MUS_Explore_Coast_Day_01.xwm",
    r"\Data\Music\MUS_Explore_Coast_Day_02.xwm",
    r"\Data\Music\MUS_Explore_Coast_Day_03.xwm",
    r"\Data\Music\MUS_Explore_Day_01.xwm",
    r"\Data\Music\MUS_Explore_Day_02.xwm",
    r"\Data\Music\MUS_Explore_Day_03.xwm",
    r"\Data\Music\MUS_Explore_Day_04.xwm",
    r"\Data\Music\MUS_Explore_Foothills_Day_01.xwm",
    r"\Data\Music\MUS_Explore_Foothills_Day_02.xwm",
    r"\Data\Music\MUS_Explore_Night_01.xwm",
    r"\Data\Music\MUS_Explore_Night_02.xwm",
    r"\Data\Music\MUS_Explore_Urban_Day_01.xwm",
    r"\Data\Music\MUS_Explore_Urban_Day_02.xwm",
    r"\Data\Music\MUS_Explore_Urban_Day_03.xwm",
];
/// How much quieter that is than the files, in hundredths of a decibel.
const MOD_MUSIC_QUIETER: u32 = 2000;

fn beginning(host: &mut impl Host) -> Beginning {
    host.settings().group()
}

/// Which video the program begins with. Nothing if the player has taken it out of the settings.
fn intro(host: &mut impl Host) -> Option<Video> {
    let mut file = text_setting(host, INTRO.0, INTRO.1);
    if host.random().unit() < beginning(host).other_intro {
        let others = text_setting(host, OTHER_INTROS.0, OTHER_INTROS.1);
        let others: Vec<_> = others.split(';').filter(|name| !name.is_empty()).collect();
        if !others.is_empty() {
            file = others[host.random().below(others.len() as u32) as usize].to_owned();
        }
    }
    (!file.is_empty()).then(|| Video { file: file.into(), is_repeated: false })
}

impl MainMenu {
    /// What the menu has in common with the one that stops the game.
    pub fn pages(&self) -> &Pages {
        &self.pages
    }

    fn open<E: Host>(&mut self, is_first: bool, reach: &mut Reach<'_, E>) {
        *self = Self { has_begun: reach.engine.has_begun(), can_skip: !is_first, ..Self::default() };
        reach.behavior.features.set(Features::CURSOR_WITHOUT_GAMEPAD, !is_first);
        self.open_pages(GameMenu::Main.text(), reach);
        // The shop is closed for good, and mods need no service.
        self.tell("UpdateBnetStatus", &[false.into(), true.into()], reach);
        if self.has_begun {
            self.show(reach);
        } else if is_first {
            self.tell("SetToSplashScreen", &[], reach);
            if let Some(video) = intro(reach.engine) {
                reach.engine.play_video(video);
            }
        } else {
            self.tell("SetToSplashScreen", &[], reach);
            self.tell("SetAllowSkip", &[self.can_skip.into(), true.into()], reach);
        }
        reach.engine.open();
        self.fill_list(reach);
    }

    /// Says what is in the list of what the player can do.
    fn fill_list<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        // Whether one can quit, buy add-ons, has nothing chosen at first, and can change who plays.
        let has_add_ons = self.pages.version >= 2;
        self.tell("InitList", &[true, has_add_ons, true, false].map(Value::from), reach);
        self.show_version(reach);
        self.tell("SetCreationClubAccess", &[false.into()], reach);
    }

    /// Shows the list of what the player can do.
    fn show<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.is_ready = true;
        self.tell("ReturnToMainState", &[], reach);
    }

    /// Shows that the game is busy.
    fn show_loading<E: Host>(&mut self, is_black: bool, reach: &mut Reach<'_, E>) {
        self.is_ready = false;
        self.tell("SetToLoading", &[is_black.into()], reach);
    }

    /// Leaves the first picture, whatever key that was.
    fn begin<E: Host>(&mut self, key: Name, reach: &mut Reach<'_, E>) {
        if !self.can_skip {
            return;
        }
        if !self.shows_video {
            // This only ends the video with which the program begins.
            reach.engine.stop_video();
            return;
        }
        let sound = text_setting(reach.engine, BEGIN_SOUND.0, BEGIN_SOUND.1);
        play(reach.engine, &sound);
        self.tell("SetAllowSkip", &[self.can_skip.into(), false.into()], reach);
        self.show_loading(false, reach);
        reach.behavior.features.insert(Features::CURSOR_WITHOUT_GAMEPAD);
        // The mouse comes now.
        let menu = GameMenu::Main.name();
        reach.engine.send(Message { menu, kind: MessageKind::InputDeviceChanged, payload: Payload::None });
        self.ignores_choice = key == Name::new("Accept");
        self.has_begun = true;
        reach.engine.begin();
        self.enter(reach);
    }

    /// Lets the player in. The original signs in first, and shows the list whatever comes of it.
    fn enter<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.is_ready = true;
        self.tell("OnLoginSuccess", &[], reach);
    }

    /// Asks whether a new game shall begin. The question depends on the difficulty and on mods.
    fn ask_for_new_game<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if self.pages.version < 1 {
            self.tell("ConfirmNewGame", &[], reach);
            return;
        }
        let difficulty = self.pages.settings.difficulty(reach.engine);
        let is_survival = difficulty == Difficulty::TrueSurvival;
        let question = match (is_survival, reach.engine.has_mods()) {
            (false, false) => "$ConfirmNew",
            (false, true) => "$ConfirmNew_Mods",
            (true, false) => "$ConfirmNew_HC",
            (true, true) => "$ConfirmNew_HC_Mods",
        };
        self.tell("ConfirmNewGame", &[question.into()], reach);
    }

    /// Begins what the player chose, now that the plugins are loaded.
    fn go<E: Host>(&mut self, next: Next, reach: &mut Reach<'_, E>) {
        match next {
            Next::Load(index) => {
                self.begins = true;
                reach.engine.prepare_world();
                if let Some(save) = self.pages.saves.find(index) {
                    reach.engine.load(save);
                }
                self.show(reach);
            }
            Next::NewGame => {
                reach.engine.prepare_world();
                self.is_new_game = reach.engine.begin_game();
                self.begins = self.is_new_game;
            }
            Next::Continue => self.go_on_with_newest(reach),
        }
    }

    fn go_on_with_newest<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.continues = true;
        let newest = self.pages.saves.newest(reach.engine).cloned();
        match newest {
            Some(save) if self.pages.saves.is_intact(0, reach.engine) => {
                reach.engine.load(&save);
                self.begins = true;
                reach.engine.prepare_world();
                return;
            }
            Some(_) => reach.engine.ask(Question::Corrupt),
            None => {}
        }
        reach.engine.send(not_loaded());
        self.pages.saves.forget();
    }

    /// Shows the list again, as no game was loaded.
    fn back_out<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.tell("BackOutFromLoadGame", &[], reach);
        self.begins = false;
        self.is_new_game = false;
        self.is_ready = true;
        if std::mem::take(&mut self.continues) {
            self.pages.saves.forget();
            self.show_loading(false, reach);
            self.pages.saves.read_again(reach.engine);
            self.tell("InitMenu", &[], reach);
            self.fill_list(reach);
            self.enter(reach);
        }
    }

    /// Lets the music change that plays, or none.
    fn change_music<E: Host>(&mut self, other: Option<&'static str>, reach: &mut Reach<'_, E>) {
        let fade = beginning(reach.engine).music_fade;
        reach.engine.stop_music(fade);
        self.other_music = other;
    }

    /// Lets the videos and the music go on.
    fn entertain<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let settings = beginning(reach.engine);
        if settings.has_video && !self.shows_video && !reach.engine.is_video_running() {
            reach.engine.play_video(Video { file: BACKGROUND.into(), is_repeated: true });
            self.shows_video = true;
            if !self.has_begun {
                self.tell("SetAllowSkip", &[true.into(), true.into()], reach);
            }
        }
        if self.shows_video && settings.has_music && !reach.engine.is_music_playing() {
            match self.other_music {
                Some(file) => reach.engine.play_music(file, MOD_MUSIC_QUIETER),
                None => {
                    let file = text_setting(reach.engine, MUSIC.0, MUSIC.1);
                    reach.engine.play_music(&file, settings.music_quieter);
                }
            }
        }
    }

    /// Fills the list of add-ons, or only the line with this number.
    fn show_add_ons<E: Host>(list: &Object, line: i32, reach: &mut Reach<'_, E>) {
        let add_ons = reach.engine.add_ons();
        let movie = &mut *reach.movie;
        let describe = |add_on: &AddOn, entry: &Object, movie: &mut dyn Movie| {
            movie.set_member(entry, "installed", add_on.is_there.into());
            // Nobody sells them any more.
            movie.set_member(entry, "available", false.into());
            movie.set_member(entry, "disabled", (!add_on.is_there).into());
        };
        if let Ok(index) = usize::try_from(line) {
            if let (Value::Object(entry), Some(add_on)) = (movie.member(list, &index.to_string()), add_ons.get(index)) {
                describe(add_on, &entry, movie);
            }
            return;
        }
        objects::clear(movie, list);
        for add_on in &add_ons {
            let entry = movie.create_object(None);
            if let Value::Object(entry) = &entry {
                movie.set_member(entry, "text", Arc::clone(&add_on.plugin).into());
                describe(add_on, entry, movie);
            }
            objects::push(movie, list, entry);
        }
    }

    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.tell("ShowGamerTagAndIcon", &["".into()], reach);
        let fade = beginning(reach.engine).music_fade;
        reach.engine.stop_music(fade);
        if self.is_new_game {
            const LONGER: u32 = 1000;
            reach.engine.resume_sounds(fade.saturating_add(LONGER));
        }
        if !self.begins && !reach.engine.is_leaving() {
            // Somebody went into the world with the console.
            reach.engine.prepare_world();
            let menu = GameMenu::Hud.name();
            reach.engine.send(Message { menu, kind: MessageKind::Show, payload: Payload::None });
        }
        self.close_pages(reach);
        reach.engine.close();
    }
}

impl<E: Host> HasSaves<E> for MainMenu {
    fn saves(&mut self) -> &mut SaveList {
        &mut self.pages.saves
    }
}

impl<E: Host> HasMods<E> for MainMenu {
    fn mods(&mut self) -> &mut ModPage {
        &mut self.pages.mods
    }

    fn menu_object(&self) -> Option<Object> {
        self.pages.root.clone()
    }

    fn changes_mods(&self) -> bool {
        true
    }

    fn start_with_other_mods(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.start_again();
    }
}

impl<E: Host> HasPages<E> for MainMenu {
    fn pages(&mut self) -> &mut Pages {
        &mut self.pages
    }

    fn is_ready(&self) -> bool {
        self.is_ready
    }

    fn take_settings(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(difficulty) = self.pages.settings.take_difficulty() {
            reach.engine.set_difficulty(difficulty);
        }
    }
}

impl<E: Host> Menu<E> for MainMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("onContinuePress", _) => {
                if !std::mem::take(&mut self.ignores_choice) {
                    self.tell("ConfirmContinue", &[], reach);
                }
            }
            ("onNewPress", _) => self.ask_for_new_game(reach),
            ("ContinueGame", _) => {
                self.next = Some(Next::Continue);
                self.show_loading(true, reach);
            }
            ("StartNewGame", _) => {
                play(reach.engine, NEW_GAME_SOUND);
                self.show_loading(true, reach);
                self.next = Some(Next::NewGame);
            }
            ("InitialPopulateLoadList", [list, at_once]) => self.fill(list, at_once, true, reach),
            ("PopulateLoadList", [list, at_once]) => self.fill(list, at_once, false, reach),
            ("FinishLoadGame", [index]) => {
                self.show_loading(true, reach);
                self.next = Some(Next::Load(index.integer()));
            }
            ("onQuitPress", _) => reach.engine.quit(),
            ("ShowCreditMenu", _) => {
                self.shows_credits = true;
                self.tell("SetToCredits", &[], reach);
                let menu = GameMenu::Credits.name();
                reach.engine.send(Message { menu, kind: MessageKind::Show, payload: Payload::None });
            }
            ("ShowContinueSecondPanel" | "IsDLCReady", _) => return true.into(),
            ("UseMinimalModMenu", _) => return false.into(),
            ("PopulateDLCList", [Value::Object(list), line]) => Self::show_add_ons(list, line.integer(), reach),
            ("ReturnFromDLC", _) => {
                if reach.engine.add_ons().iter().any(|add_on| add_on.is_there && !add_on.is_loaded) {
                    reach.engine.ask(Question::AddOnsChanged);
                }
            }
            ("onFinishInit", _) => {
                let music = reach.engine.random().below(MOD_MUSIC.len() as u32);
                self.change_music(Some(MOD_MUSIC[music as usize]), reach);
                return self.answer(function, arguments, reach);
            }
            ("endModMusic", _) => self.change_music(None, reach),
            ("InitLoginObject", [_, Value::Object(login)]) => {
                reach.movie.set_member(login, "UseSkipInsteadOfCancel", true.into());
            }
            _ => return self.answer(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        if message.kind == MessageKind::Update && std::mem::take(&mut self.shows_credits) {
            self.show(reach);
        }
        match (message.kind, &message.payload) {
            (MessageKind::Show, payload) => self.open(*payload == Payload::Bool(true), reach),
            (MessageKind::Hide | MessageKind::ForceHide, _) if !self.pages.is_open => {}
            (MessageKind::Hide | MessageKind::ForceHide, _) => self.close(reach),
            // The credits are over, which is all about it.
            (MessageKind::Update, Payload::Bool(true)) => {}
            (MessageKind::Update, Payload::Named(what, is_so))
                if *what == Word::RefreshMenu.name() && **is_so == Payload::Bool(true) =>
            {
                self.back_out(reach);
            }
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu: &mut Self| &mut menu.pages.bar, reach);
            }
            (MessageKind::Custom, payload) => {
                if self.take_mod_answer(payload, reach) {
                    return Reaction::Handled;
                }
                if let Some((question @ Question::AddOnsChanged, button)) = Question::answer(payload)
                    && question.is_agreed(button)
                {
                    self.show_loading(false, reach);
                    reach.engine.start_again();
                }
            }
            (
                MessageKind::Update
                | MessageKind::ShowAgain
                | MessageKind::InventoryUpdate
                | MessageKind::InputDeviceChanged,
                _,
            ) => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, _: Input, reach: &mut Reach<'_, E>) -> Reaction {
        // The first picture goes away by a key, which comes as an action.
        if !self.has_begun {
            return Reaction::Refused;
        }
        self.point_at_pages(reach)
    }

    fn wants(&self, action: &Action) -> bool {
        if self.has_begun {
            self.is_ready && !action.is_forbidden && (action.is_new() || action.is_released())
        } else {
            action.is_released()
        }
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if self.has_begun {
            return false;
        }
        self.begin(action.name, reach);
        true
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.update_pages(seconds, reach);
        let picture_time = Duration::from_millis(beginning(reach.engine).picture_time.into());
        if !self.has_begun && !self.can_skip && self.now >= picture_time {
            self.can_skip = true;
            self.tell("SetAllowSkip", &[true.into(), self.shows_video.into()], reach);
        }
        self.now += Duration::try_from_secs_f32(seconds).unwrap_or_default();
        self.entertain(reach);
        if reach.engine.has_data()
            && let Some(next) = self.next.take()
        {
            self.go(next, reach);
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.pages.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}

#[cfg(test)]
mod tests {
    use super::banners;

    #[test]
    fn each_add_on_has_two_pictures() {
        let banners: Vec<_> = banners().collect();
        assert_eq!(banners.len(), 14);
        assert_eq!(banners[0], r"Textures\Interface\DLCBannerDLC01.dds");
        assert_eq!(banners[13], r"Textures\Interface\DLCBannerDLC07Grey.dds");
    }
}
