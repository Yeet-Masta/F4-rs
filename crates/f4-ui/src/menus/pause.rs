//! The menu that stops the game, `PauseMenu`.
//!
//! It saves and loads, leads to the settings and to help, and leaves the game. Its pages for saves and settings are those
//! of the main menu, see [`Pages`]. Who does what the player wants implements [`Host`].

mod pages;
mod question;

use std::sync::Arc;

use f4_core::{formulas::difficulty::Difficulty, settings::settings};
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

pub(super) use self::pages::{FUNCTIONS, HasPages, MOVIE, play, text_setting};
pub use self::{
    pages::{Hidden, Host as PagesHost, MOD_FUNCTIONS, Pages, ROOT},
    question::{Question, Text},
};
use super::{
    lock::Bar,
    mods::{HasMods, ModPage},
    saves::{HasSaves, Save, SaveList},
    settings::Limits,
};
use crate::{
    hud::{message::set_mode, modes::Mode},
    menu::{Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Input, Object, Value},
    names::{GameMenu, Named, Word},
    objects,
};

/// What others tell the menu, besides the names in [`Word`].
mod told {
    /// The key for this menu was pressed while it is open.
    pub const TOGGLED: &str = "TogglePause";
    /// The player leaves to the main menu. This is the name of that menu.
    pub const QUIT: &str = "MainMenu";
    /// The player ends the program.
    pub const QUIT_TO_DESKTOP: &str = "QuitToDesktop";
}

settings! {
    /// How the player leaves the game.
    pub struct Leaving {
        /// Whether the game is saved then.
        saves: bool = Ini("bSaveGameOnQuitToMainMenu:General", true),
        /// How long the picture takes to come back after a game was not loaded after all, in seconds.
        fade: f32 = Ini("fLoadGameFadeSecs:General", 1.0),
    }
}

/// What the menu needs from the rest of the game, besides what its pages need.
pub trait Host: PagesHost {
    /// The menu opens: the time that the player has played stands still, and the gamepad does not shake any more. Effects on
    /// the picture end, and with them those of V.A.T.S. and the smoothing of edges over time. Books and models of items
    /// are not drawn. The picture behind the menu comes.
    fn open(&mut self);

    /// The menu closes, and everything is as it was before [`Self::open`].
    fn close(&mut self);

    /// Plays a sound of menus.
    fn play(&mut self, sound: &str);

    /// Shows the help for somebody who opens the menu for the first time.
    fn show_first_help(&mut self);

    /// Whether the game can be saved now.
    fn can_save(&self) -> bool;

    /// Whether another game can be loaded now.
    fn can_load(&self) -> bool;

    /// Does something with saves, or leaves the game.
    fn request(&mut self, request: Request);

    /// Closes the workshop, as another game comes.
    fn close_workshop(&mut self);

    /// Whether the player has left survival before, by the statistic `Survival Denied`.
    fn has_left_survival(&self) -> bool;

    /// Remembers that the player has left survival.
    fn leave_survival(&mut self);

    /// Works out again what the armor does that the player wears, as that depends on survival.
    fn refresh_armor(&mut self);

    /// Turns the light of the Pip-Boy off and on again if it is on, as its color may be another one now. The light of power
    /// armor stays.
    fn refresh_light(&mut self);

    /// Lets the picture come back within so many seconds.
    fn fade_in(&mut self, seconds: f32);

    /// The topics of help: what is in the list `HelpManualPC`, or `HelpManualXBox` if the player uses a gamepad.
    fn help(&self) -> Vec<Topic>;
}

/// What the player wants from the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Save, without replacing an older save.
    Save,
    /// Save over an older one.
    SaveOver(Save),
    /// Save in the place for quick saves.
    QuickSave,
    /// Save although that is not allowed, right after survival began.
    ForceSave,
    /// Save, and go to the main menu.
    SaveAndQuit,
    /// Go to the main menu.
    Quit,
    /// Save if that is possible, and end the program.
    SaveAndQuitToDesktop,
}

/// A topic of help.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    /// What it is about, as the full name of the message has it.
    pub title: Arc<str>,
    /// The text, with the names of keys filled in.
    pub text: Arc<str>,
}

/// The messages for the key of this menu. `is_open` says whether the menu is open.
///
/// Nothing may be sent while another menu forbids this one ([`Stack::blocks_pause_menu`]), or while the player goes through a
/// door that loads.
///
/// [`Stack::blocks_pause_menu`]: crate::stack::Stack
pub fn toggle(is_open: bool) -> Vec<Message> {
    if is_open {
        return vec![to_itself(told::TOGGLED)];
    }
    let message = |menu: GameMenu, kind| Message { menu: menu.name(), kind, payload: Payload::None };
    vec![message(GameMenu::Favorites, MessageKind::Hide), message(GameMenu::Pause, MessageKind::Show)]
}

/// Says to the menu that the game which the player chose was not loaded. `to_main_page` is for when that was their answer.
pub fn not_loaded(to_main_page: bool) -> Message {
    let payload = Payload::Named(Word::PauseMenuBackOutFromLoadGame.name(), Box::new(Payload::Bool(to_main_page)));
    Message { menu: GameMenu::Pause.name(), kind: MessageKind::Update, payload }
}

fn to_itself(what: &str) -> Message {
    Message { menu: GameMenu::Pause.name(), kind: MessageKind::Custom, payload: Payload::Text(what.into()) }
}

fn hide() -> Message {
    Message { menu: GameMenu::Pause.name(), kind: MessageKind::Hide, payload: Payload::None }
}

/// Where the player goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exit {
    MainMenu,
    Desktop,
}

/// The game's half of `PauseMenu`.
#[derive(Debug, Default)]
pub struct PauseMenu {
    pages: Pages,
    /// The player leaves as soon as the movie has shown that the game is saved.
    leaves: Option<Exit>,
    /// Whether the player agreed to leave without a save.
    leaves_unsaved: bool,
    /// The difficulty that comes after survival, if the player agrees.
    after_survival: Option<Difficulty>,
    /// Whether the game has to be saved because survival began.
    saves_survival: bool,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::NAVIGATES
        | Features::HIDES_OTHERS
        | Features::ALLOWS_SAVING
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::IS_MODAL
        | Features::BLURS_WORLD
        | Features::WALKING_IS_DIRECTION
        | Features::HAS_BUTTONS;
    let functions = FUNCTIONS.into_iter().chain(MOD_FUNCTIONS).chain([
        "PopulateHelpTopics",
        "RequestHelpTitle",
        "RequestHelpText",
        "DoQuicksave",
        "onQuitToDesktopPress",
    ]);
    let mut kind = MenuKind::new(MOVIE, ROOT, Depth::Pause, features, functions, |_| Box::new(PauseMenu::default()));
    kind.behavior.keys = Some(Context::Pause);
    kind
}

/// What only this menu has in the movie.
const HELP: [&str; 7] = [
    "HelpPanel_mc.HelpList_mc",
    "BackgroundAndBracketsHelpTopic_mc.HelpPanelBrackets_mc",
    "HelpPanel_mc.HelpListBrackets_mc",
    "BackgroundAndBracketsHelpTopic_mc.HelpText",
    "BackgroundAndBracketsHelpTopic_mc.HelpTitleText",
    "BackgroundAndBracketsHelpTopic_mc.ScrollUp",
    "BackgroundAndBracketsHelpTopic_mc.ScrollDown",
];

impl PauseMenu {
    /// What the menu has in common with the main menu.
    pub fn pages(&self) -> &Pages {
        &self.pages
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.open_pages(GameMenu::Pause.text(), reach);
        reach.engine.send(to_hud(true));
        if let Some(root) = self.pages.root.clone() {
            reach.movie.set_member(&root, "pauseMode", true.into());
            reach.engine.play("UIMenuPauseEnter");
            reach.movie.set_member(&root, "allowQuitToDesktop", true.into());
        }
        self.tell("SetToMenu", &[], reach);
        self.pages.color_more(&HELP, reach);
        self.pages.color_help_background(reach);

        let can_save = reach.engine.can_save() && reach.engine.difficulty() != Difficulty::TrueSurvival;
        let can_load = reach.engine.can_load();
        // Whether one can quit, buy add-ons, has nothing chosen at first, can change who plays, save, load, and save quickly.
        let list = [true, false, false, false, can_save, can_load, true].map(Value::from);
        self.tell("InitList", &list, reach);
        self.show_version(reach);
        reach.engine.open();
        reach.engine.show_first_help();
        self.check_saves(reach);
    }

    /// Tells the movie whether the game can be saved and loaded now.
    fn check_saves<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let engine = &mut *reach.engine;
        let cannot_save = !engine.can_save() || engine.difficulty() == Difficulty::TrueSurvival;
        let cannot_load = !engine.can_load() || !engine.has_saves();
        let has_survival = engine.settings().group::<Limits>().has_true_survival;
        let can_begin_survival = !engine.has_left_survival();
        self.tell("afterSaveLoadCheck", &[cannot_save.into(), cannot_load.into()], reach);
        if has_survival
            && self.pages.version >= 1
            && let Some(root) = &self.pages.root
        {
            reach.movie.set_member(root, "isSurvivalAvailable", can_begin_survival.into());
        }
    }

    /// The player wants to leave. At first the movie says that the game is saved, and in the next frame it really is.
    fn leave<E: Host>(&mut self, exit: Exit, reach: &mut Reach<'_, E>) {
        let saves = reach.engine.settings().group::<Leaving>().saves;
        let can_save = reach.engine.can_save();
        let is_second_time = self.leaves == Some(exit);
        let is_agreed = std::mem::take(&mut self.leaves_unsaved);
        if is_second_time {
            self.leaves = None;
            match exit {
                Exit::MainMenu => {
                    reach.engine.close_workshop();
                    reach.behavior.is_hidden = true;
                    if saves && can_save {
                        reach.engine.request(Request::SaveAndQuit);
                        reach.engine.send(hide());
                    } else {
                        reach.engine.request(Request::Quit);
                    }
                }
                Exit::Desktop => reach.engine.request(Request::SaveAndQuitToDesktop),
            }
        } else if saves && !can_save && !is_agreed {
            reach.engine.ask(match exit {
                Exit::MainMenu => Question::QuitUnsaved,
                Exit::Desktop => Question::QuitToDesktopUnsaved,
            });
            self.tell("ReturnToMainState", &[], reach);
        } else {
            self.leaves = Some(exit);
            if saves && can_save {
                self.tell("SetSavingText", &[], reach);
            }
        }
    }

    /// Does what the player answered to a question.
    fn take_answer<E: Host>(&mut self, question: Question, button: u32, reach: &mut Reach<'_, E>) {
        let is_agreed = question.is_agreed(button);
        match question {
            Question::QuitUnsaved | Question::QuitToDesktopUnsaved => {
                self.leaves_unsaved = is_agreed;
                if is_agreed {
                    let is_quit = question == Question::QuitUnsaved;
                    reach.engine.send(to_itself(if is_quit { told::QUIT } else { told::QUIT_TO_DESKTOP }));
                }
            }
            Question::EnterSurvival => {
                if is_agreed {
                    reach.engine.set_difficulty(Difficulty::TrueSurvival);
                    reach.engine.refresh_armor();
                    self.saves_survival = true;
                    reach.engine.send(refresh());
                }
                reach.engine.save_settings();
            }
            Question::LeaveSurvival => {
                if let Some(difficulty) = self.after_survival.take().filter(|_| is_agreed) {
                    reach.engine.set_difficulty(difficulty);
                    reach.engine.leave_survival();
                    reach.engine.send(refresh());
                    reach.engine.refresh_armor();
                }
                reach.engine.save_settings();
            }
            Question::Corrupt | Question::NoSave | Question::AddOnsChanged => {}
        }
    }

    fn back_out<E: Host>(&mut self, to_main_page: bool, reach: &mut Reach<'_, E>) {
        reach.behavior.is_hidden = false;
        let seconds = reach.engine.settings().group::<Leaving>().fade;
        reach.engine.fade_in(seconds);
        self.tell(if to_main_page { "ReturnToMainState" } else { "BackOutFromLoadGame" }, &[], reach);
    }

    fn show_topics<E: Host>(list: &Object, reach: &mut Reach<'_, E>) {
        for (index, topic) in (0_u32..).zip(reach.engine.help()) {
            let line = reach.movie.create_object(None);
            if let Value::Object(line) = &line {
                reach.movie.set_member(line, "text", topic.title.into());
                reach.movie.set_member(line, "index", index.into());
            }
            objects::push(reach.movie, list, line);
        }
    }
}

fn refresh() -> Message {
    let payload = Payload::Text(Word::RefreshMenu.text().into());
    Message { menu: GameMenu::Pause.name(), kind: MessageKind::Update, payload }
}

fn to_hud(is_open: bool) -> Message {
    let payload = Payload::Hud(set_mode(Mode::Pause, is_open));
    Message { menu: GameMenu::Hud.name(), kind: MessageKind::Update, payload }
}

impl<E: Host> HasSaves<E> for PauseMenu {
    fn saves(&mut self) -> &mut SaveList {
        &mut self.pages.saves
    }
}

impl<E: Host> HasMods<E> for PauseMenu {
    fn mods(&mut self) -> &mut ModPage {
        &mut self.pages.mods
    }

    fn menu_object(&self) -> Option<Object> {
        self.pages.root.clone()
    }

    /// The game reads plugins only when it starts, so that here one can only look at them.
    fn changes_mods(&self) -> bool {
        false
    }

    fn start_with_other_mods(&mut self, _: &mut Reach<'_, E>) {}
}

impl<E: Host> HasPages<E> for PauseMenu {
    fn pages(&mut self) -> &mut Pages {
        &mut self.pages
    }

    fn is_ready(&self) -> bool {
        true
    }

    fn take_settings(&mut self, reach: &mut Reach<'_, E>) {
        if let Some(chosen) = self.pages.settings.take_difficulty() {
            let now = reach.engine.difficulty();
            let is_usual = |difficulty| !matches!(difficulty, Difficulty::Survival | Difficulty::TrueSurvival);
            if is_usual(now) && chosen == Difficulty::TrueSurvival {
                reach.engine.ask(Question::EnterSurvival);
            } else if now == Difficulty::TrueSurvival && is_usual(chosen) {
                self.after_survival = Some(chosen);
                reach.engine.ask(Question::LeaveSurvival);
            } else {
                reach.engine.set_difficulty(chosen);
            }
        }
        reach.engine.refresh_light();
    }
}

impl<E: Host> Menu<E> for PauseMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("onContinuePress", _) => reach.engine.send(hide()),
            ("onQuitPress", _) => reach.engine.send(to_itself(told::QUIT)),
            ("onQuitToDesktopPress", _) => reach.engine.send(to_itself(told::QUIT_TO_DESKTOP)),
            ("PopulateSaveList" | "PopulateLoadList", [list, at_once]) => self.fill(list, at_once, false, reach),
            ("FinishSaveGame", [line]) => {
                // The first line is for a new save.
                match line.integer() {
                    0 => reach.engine.request(Request::Save),
                    line => {
                        if let Some(save) = self.pages.saves.find(line.wrapping_sub(1)).cloned() {
                            reach.engine.request(Request::SaveOver(save));
                        }
                    }
                }
                reach.engine.send(hide());
            }
            ("FinishLoadGame", [index]) => {
                reach.engine.close_workshop();
                reach.behavior.is_hidden = true;
                if let Some(save) = self.pages.saves.find(index.integer()) {
                    reach.engine.load(save);
                }
            }
            ("DoQuicksave", _) => {
                if reach.engine.can_save() {
                    reach.engine.request(Request::QuickSave);
                    reach.engine.send(hide());
                }
            }
            ("PopulateHelpTopics", [Value::Object(list)]) => Self::show_topics(list, reach),
            ("RequestHelpTitle", [index]) => {
                let topic = reach.engine.help().into_iter().nth(index.unsigned() as usize);
                return topic.map_or(Value::Undefined, |topic| topic.title.into());
            }
            ("RequestHelpText", [index]) => {
                let topic = reach.engine.help().into_iter().nth(index.unsigned() as usize);
                return topic.map_or(Value::Undefined, |topic| topic.text.into());
            }
            // One cannot buy or look for mods while one plays.
            ("UseMinimalModMenu", _) => return true.into(),
            _ => return self.answer(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => self.open(reach),
            (MessageKind::Hide | MessageKind::ForceHide, _) if !self.pages.is_open => {}
            (MessageKind::Hide | MessageKind::ForceHide, _) => {
                self.close_pages(reach);
                reach.engine.send(to_hud(false));
                reach.engine.close();
            }
            (MessageKind::Update, Payload::Text(what)) => {
                if **what == *Word::ShowJournal.text() {
                    self.tell("ShowMenu", &[], reach);
                } else if **what == *Word::JournalSettingsSaved.text() {
                    self.tell("onSettingsSaved", &[], reach);
                } else if **what == *Word::RefreshMenu.text() {
                    self.check_saves(reach);
                } else {
                    return Reaction::PassOn;
                }
            }
            (MessageKind::Update, Payload::Named(what, to_main_page))
                if *what == Word::PauseMenuBackOutFromLoadGame.name() =>
            {
                self.back_out(**to_main_page == Payload::Bool(true), reach);
            }
            (MessageKind::Update, Payload::Named(..)) => return Reaction::PassOn,
            (MessageKind::Custom, Payload::Text(what)) => match &**what {
                told::TOGGLED => {
                    let arguments = ["Cancel".into(), false.into()];
                    if self.tell("ProcessUserEvent", &arguments, reach) == Value::Bool(false) {
                        reach.engine.send(hide());
                    }
                }
                told::QUIT => self.leave(Exit::MainMenu, reach),
                told::QUIT_TO_DESKTOP => self.leave(Exit::Desktop, reach),
                _ => {}
            },
            (MessageKind::Custom, payload) => {
                if let Payload::Unsigned(button) = payload {
                    Bar::click(*button, self, |menu: &mut Self| &mut menu.pages.bar, reach);
                } else if let Some((question, button)) = Question::answer(payload) {
                    self.take_answer(question, button, reach);
                }
            }
            (MessageKind::Update | MessageKind::ShowAgain | MessageKind::InventoryUpdate, _)
            | (MessageKind::InputDeviceChanged, _) => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, _: Input, reach: &mut Reach<'_, E>) -> Reaction {
        self.point_at_pages(reach)
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.update_pages(seconds, reach);
        if std::mem::take(&mut self.saves_survival) {
            reach.engine.request(Request::ForceSave);
        }
        match self.leaves {
            Some(Exit::MainMenu) => reach.engine.send(to_itself(told::QUIT)),
            Some(Exit::Desktop) => reach.engine.send(to_itself(told::QUIT_TO_DESKTOP)),
            None => {}
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.pages.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}
