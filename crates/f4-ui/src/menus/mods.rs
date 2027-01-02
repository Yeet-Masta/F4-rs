//! The page with mods, in the main menu and in the menu that stops the game.
//!
//! The movie `Main_ModManager` shows it, which the movie of both menus loads. In the original, it also finds mods at
//! Bethesda.net and loads them from there. What is left is the list of plugins on the disk, which the movie calls the load
//! order. The page opens with that list, without signing in.
//!
//! The list only shows the plugins in the menu that stops the game, as in the original. In the main menu, the player turns
//! them on and off, moves them and deletes mods. Each change is written into `Plugins.txt` at once, but the game reads
//! plugins only when it starts. So it starts again after the page is closed.
//!
//! [`Shelf`] has the rules, and [`ModFolder`] the files.

mod question;
mod shelf;

use std::{collections::HashSet, path::PathBuf};

use f4_platform::mods::{DeleteError, ModFolder};
use f4_world::Payload;

pub use self::{
    question::{About, Question},
    shelf::{Line, MOST, Places, Refusal, Shelf},
};
use crate::{
    menu::{Menu, Reach},
    menus::pause::PagesHost,
    movie::{Object, Value},
    objects,
};

/// What the page needs from the rest of the game.
pub trait Host {
    /// Where the mods are.
    fn mod_folder(&self) -> &ModFolder;

    /// Asks the player something. The answer has to come back as [`About::answered`].
    fn ask_about_mods(&mut self, question: Question);

    /// Lets go of a plugin and its archives, as Windows deletes no file that is open.
    fn release_plugin(&mut self, plugin: &str);
}

/// How far the page is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    /// It is closed.
    #[default]
    Closed,
    /// The movie waits for the plugins.
    Opening,
    Open,
    /// It closes as soon as the game has read its plugins, as it cannot start again before that.
    Waiting,
}

/// What belongs to the page in the movie.
#[derive(Clone, Debug)]
struct Parts {
    /// The `Main_ModManager`.
    page: Object,
    /// What the original signs in with. It also shows that the game is busy.
    login: Object,
    /// The `Array` with the plugins.
    list: Object,
}

/// Files that the player may want to delete.
#[derive(Debug)]
pub(in crate::menus) struct Deletion {
    plugins: Vec<String>,
    files: Vec<PathBuf>,
    /// Their paths as the player sees them.
    shown: Vec<String>,
    /// The question.
    text: &'static str,
    /// How many pages of files the player has seen.
    page: usize,
}

/// What a menu keeps for its page with mods.
#[derive(Debug, Default)]
pub struct ModPage {
    stage: Stage,
    parts: Option<Parts>,
    shelf: Option<Shelf>,
    /// The plugin whose text is shown.
    described: Option<String>,
    deletion: Option<Deletion>,
    /// Whether the game has to start again.
    has_changes: bool,
}

/// The text in the list where the original shows what the author of a mod says about it.
const ABOUT: &str = "LibraryPage_mc.Description_tf";
/// The text that waiting players see.
const WAITING: &str = "$Waiting for data...";

/// A menu with this page.
pub(in crate::menus) trait HasMods<E: PagesHost>: Menu<E> + Sized {
    /// The page.
    fn mods(&mut self) -> &mut ModPage;

    /// The menu in the movie.
    fn menu_object(&self) -> Option<Object>;

    /// Whether the player can change something here, and not only look.
    fn changes_mods(&self) -> bool;

    /// Lets the game start again, as there are other plugins now.
    fn start_with_other_mods(&mut self, reach: &mut Reach<'_, E>);

    /// Calls a function of the page in the movie.
    fn tell_mods(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        if let Some(parts) = self.mods().parts.clone() {
            reach.invoke(self, &parts.page, function, arguments);
        }
    }

    /// Shows that the game is busy.
    fn show_busy(&mut self, text: &str, reach: &mut Reach<'_, E>) {
        if let Some(parts) = self.mods().parts.clone() {
            reach.invoke(self, &parts.login, "ShowSpinner", &[text.into()]);
        }
    }

    /// Answers what the page calls. All that belonged to the service of Bethesda does nothing any more. It is known all
    /// the same, as movies of mods may call it.
    fn answer_mods(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("InitModManager", [Value::Object(page), Value::Object(login), Value::Object(list)]) => {
                let parts = Parts { page: page.clone(), login: login.clone(), list: list.clone() };
                *self.mods() = ModPage { stage: Stage::Opening, parts: Some(parts), ..ModPage::default() };
                self.show_busy("$Initializing...", reach);
            }
            ("confirmCloseManager", _) => self.tell_mods("onConfirmCloseManager", &[], reach),
            ("attemptCloseManager", _) => return self.close_mods(reach).into(),
            ("onDisabledLibraryPress", _) => self.explain_obstacle(reach),
            _ if !self.changes_mods() => {}
            ("InstallMod_NonBnet", [entry]) => self.turn_on(&name_of(entry, reach), reach),
            ("UninstallMod_NonBnet", [entry]) => {
                let name = name_of(entry, reach);
                self.change(|shelf| shelf.turn_off([&*name]), reach);
            }
            ("DisableAllMods", _) => self.change(Shelf::turn_all_off, reach),
            ("onLibraryReorderComplete", _) => {
                let names = self.names_in_movie(reach);
                self.change(|shelf| shelf.put_in_order(names.iter().map(|name| &**name)), reach);
            }
            ("DeleteModFromLibrary", [entry]) => {
                let name = name_of(entry, reach);
                self.ask_to_delete("$DeleteLibraryMod_Confirm", vec![name], reach);
            }
            ("DeleteAllMods", _) => {
                let names = self.names_in_movie(reach);
                self.ask_to_delete("$DeleteAllMods_Confirm", names, reach);
            }
            _ => {}
        }
        Value::Undefined
    }

    /// Goes on, right before the movie does.
    fn update_mods(&mut self, reach: &mut Reach<'_, E>) {
        match self.mods().stage {
            Stage::Closed => {}
            Stage::Opening => self.open_mods(reach),
            Stage::Open => self.describe_chosen(reach),
            Stage::Waiting => {
                self.close_mods(reach);
            }
        }
    }

    /// Gives the movie the plugins, and lets it begin.
    fn open_mods(&mut self, reach: &mut Reach<'_, E>) {
        let Some(parts) = self.mods().parts.clone() else { return };
        self.mods().stage = Stage::Open;
        self.read_shelf(reach);
        self.show_shelf(reach);
        if let Value::Object(categories) = reach.movie.member(&parts.page, "dataArray") {
            // The movie begins with the first two categories of mods that one can load. It hides those that are empty.
            for _ in 0..2 {
                let entries = reach.movie.create_array(&[]);
                let category = reach.movie.create_object(None);
                if let Value::Object(category) = &category {
                    reach.movie.set_member(category, "entries", entries);
                }
                objects::push(reach.movie, &categories, category);
            }
        }
        self.tell_mods("onInitDataComplete", &[], reach);
    }

    /// The movie is ready. In the menu that stops the game it shows the list by itself, and here it does as if the player
    /// had pressed the button for the list.
    fn show_library(&mut self, reach: &mut Reach<'_, E>) {
        if self.changes_mods() {
            self.tell_mods("ProcessUserEvent", &["YButton".into(), false.into()], reach);
        }
    }

    /// Closes the page if the player has left the list, behind which the original has what one can load.
    fn leave_library(&mut self, reach: &mut Reach<'_, E>) {
        if self.mods().stage != Stage::Open || !self.changes_mods() {
            return;
        }
        let Some(parts) = self.mods().parts.clone() else { return };
        let mut is_visible = |path| objects::find(reach.movie, &parts.page, path).is_true();
        if !is_visible("LibraryPage_mc.visible") && is_visible("ListsHolder_mc.visible") {
            self.tell_mods("onConfirmCloseManager", &[], reach);
        }
    }

    /// Reads the folder again. What cannot be read is told to the player, and counts as empty.
    fn read_shelf(&mut self, reach: &mut Reach<'_, E>) {
        let folder = reach.engine.mod_folder();
        let (plugins, creations, chosen) = (folder.plugins(), folder.creations(), folder.chosen());
        let mut problems = Vec::new();
        let plugins = plugins.map_err(|error| problems.push(format!("The mods cannot be read: {error}"))).ok();
        let creations = creations.map_err(|error| problems.push(format!("Fallout4.ccc cannot be read: {error}"))).ok();
        let is_readable = problems.is_empty();
        let chosen = chosen.map_err(|error| problems.push(format!("Plugins.txt cannot be read: {error}"))).ok();
        // Nothing may be written from a list that is not whole.
        self.mods().shelf = match (is_readable, chosen) {
            (true, Some(chosen)) => {
                Some(Shelf::new(plugins.unwrap_or_default(), creations.unwrap_or_default(), &chosen))
            }
            _ => None,
        };
        for text in problems {
            reach.engine.ask_about_mods(Question { about: About::Notice, text });
        }
    }

    /// Fills the list in the movie, which puts it in order itself.
    fn show_shelf(&mut self, reach: &mut Reach<'_, E>) {
        let Some(parts) = self.mods().parts.clone() else { return };
        self.mods().described = None;
        objects::clear(reach.movie, &parts.list);
        let lines = self.mods().shelf.as_ref().map(Shelf::lines).unwrap_or_default();
        for Line { name, size, place, is_on } in lines {
            let entry = reach.movie.create_object(None);
            if let Value::Object(entry) = &entry {
                let movie = &mut *reach.movie;
                movie.set_member(entry, "text", name.into());
                movie.set_member(entry, "filename", name.into());
                movie.set_member(entry, "fileSizeDisplay", (size as f64).into());
                movie.set_member(entry, "checked", is_on.into());
                match place {
                    Some(place) => movie.set_member(entry, "sortIndex", (place as u32).into()),
                    None => movie.set_member(entry, "disabled", true.into()),
                }
            }
            objects::push(reach.movie, &parts.list, entry);
        }
        self.tell_mods("onLibraryArrayChange", &[], reach);
    }

    /// The names of the plugins in the order of the movie.
    fn names_in_movie(&mut self, reach: &mut Reach<'_, E>) -> Vec<String> {
        let Some(parts) = &self.mods().parts else { return Vec::new() };
        let entries = objects::items(reach.movie, &parts.list);
        entries.iter().map(|entry| name_of(entry, reach)).collect()
    }

    /// Turns on a plugin, or says why that cannot be.
    fn turn_on(&mut self, name: &str, reach: &mut Reach<'_, E>) {
        let Some(shelf) = &mut self.mods().shelf else { return };
        let text = match shelf.turn_on(name) {
            Ok(()) => return self.change(|_| {}, reach),
            Err(Refusal::Unusable) => shelf.obstacle(name).unwrap_or_default(),
            Err(Refusal::TooMany) => format!("{name} cannot be turned on. {}", shelf.room()),
        };
        reach.engine.ask_about_mods(Question { about: About::Notice, text });
    }

    /// Says why the chosen plugin cannot be turned on.
    fn explain_obstacle(&mut self, reach: &mut Reach<'_, E>) {
        let Some(name) = self.chosen_plugin(reach) else { return };
        let Some(obstacle) = self.mods().shelf.as_ref().and_then(|shelf| shelf.obstacle(&name)) else { return };
        let text = format!("$$CantInstallMod_Dependency\n\n{obstacle}");
        reach.engine.ask_about_mods(Question { about: About::Notice, text });
    }

    /// Changes the plugins, writes that down, and shows what came of it.
    fn change(&mut self, change: impl FnOnce(&mut Shelf), reach: &mut Reach<'_, E>) {
        let page = self.mods();
        let Some(shelf) = &mut page.shelf else { return };
        change(shelf);
        let text = shelf.to_text();
        match reach.engine.mod_folder().choose(text.as_deref()) {
            Ok(()) => page.has_changes = true,
            Err(error) => {
                let text = format!("Plugins.txt cannot be written: {error}");
                reach.engine.ask_about_mods(Question { about: About::Notice, text });
            }
        }
        self.read_shelf(reach);
        self.show_shelf(reach);
    }

    /// Asks before the files of mods are deleted.
    fn ask_to_delete(&mut self, text: &'static str, plugins: Vec<String>, reach: &mut Reach<'_, E>) {
        let Some(shelf) = &self.mods().shelf else { return };
        let folder = reach.engine.mod_folder();
        let official = shelf.official();
        // Only what is in the list can go, whatever the movie says.
        let plugins: Vec<String> = plugins.into_iter().filter(|plugin| shelf.has(plugin)).collect();
        let (mut files, mut seen): (Vec<PathBuf>, _) = (Vec::new(), HashSet::new());
        for plugin in &plugins {
            match folder.files_to_delete(plugin, &official) {
                Ok(more) => files.extend(more.into_iter().filter(|file| seen.insert(file.clone()))),
                Err(error) => {
                    let text = format!("The files of {plugin} cannot be found: {error}");
                    return reach.engine.ask_about_mods(Question { about: About::Notice, text });
                }
            }
        }
        if files.is_empty() {
            return;
        }
        let shown: Vec<_> = files.iter().map(|file| folder.shown(file).display().to_string()).collect();
        reach.engine.ask_about_mods(question::before_deleting(text, &shown, 0));
        self.mods().deletion = Some(Deletion { plugins, files, shown, text, page: 0 });
    }

    /// Takes an answer to a question of this page. Says whether the message was one.
    fn take_mod_answer(&mut self, payload: &Payload, reach: &mut Reach<'_, E>) -> bool {
        let Some((about, button)) = About::answer(payload) else { return false };
        match about {
            About::Notice => {}
            About::Changed => self.start_with_other_mods(reach),
            About::MoreFiles | About::Delete => {
                // Only the last question counts, and only while the page is open.
                let deletion = self.mods().deletion.take();
                if let Some(mut deletion) = deletion.filter(|_| about.is_agreed(button)) {
                    if about == About::Delete {
                        self.delete(&deletion, reach);
                    } else {
                        deletion.page += 1;
                        let question = question::before_deleting(deletion.text, &deletion.shown, deletion.page);
                        reach.engine.ask_about_mods(question);
                        self.mods().deletion = Some(deletion);
                    }
                }
            }
        }
        true
    }

    /// Deletes what the player has agreed to.
    fn delete(&mut self, deletion: &Deletion, reach: &mut Reach<'_, E>) {
        for plugin in &deletion.plugins {
            reach.engine.release_plugin(plugin);
        }
        if let Err(errors) = reach.engine.mod_folder().delete(&deletion.files) {
            let errors: Vec<_> = errors.iter().map(DeleteError::to_string).collect();
            let text = format!("Not everything could be deleted:\n{}", errors.join("\n"));
            reach.engine.ask_about_mods(Question { about: About::Notice, text });
        }
        self.mods().has_changes = true;
        // First the order that the player sees, which can be another one than in the file, and then without what is gone.
        self.change(|_| {}, reach);
        self.change(|_| {}, reach);
    }

    /// The plugin that is chosen in the list.
    fn chosen_plugin(&mut self, reach: &mut Reach<'_, E>) -> Option<String> {
        let parts = self.mods().parts.as_ref()?;
        let entry = objects::find(reach.movie, &parts.page, "LibraryPage_mc.List_mc.selectedEntry");
        Some(name_of(&entry, reach)).filter(|name| !name.is_empty())
    }

    /// Shows what there is to know about the chosen plugin, where the original has the words of a mod's author.
    fn describe_chosen(&mut self, reach: &mut Reach<'_, E>) {
        let Some(chosen) = self.chosen_plugin(reach) else { return };
        let page = self.mods();
        let (Some(parts), Some(shelf)) = (&page.parts, &page.shelf) else { return };
        let Value::Object(text) = objects::find(reach.movie, &parts.page, ABOUT) else { return };
        // The movie hides it whenever another line is chosen.
        if page.described.as_ref() == Some(&chosen) && reach.movie.member(&text, "visible").is_true() {
            return;
        }
        reach.movie.set_member(&text, "text", shelf.about(&chosen).as_str().into());
        reach.movie.set_member(&text, "scrollV", 0.into());
        reach.movie.set_member(&text, "visible", true.into());
        page.described = Some(chosen);
        if let Value::Object(library) = reach.movie.member(&parts.page, "LibraryPage_mc") {
            reach.invoke(self, &library, "UpdateTextScrollIndicators", &[]);
        }
    }

    /// Closes the page, or lets the player wait if the game still reads the plugins that it has to forget again. Says
    /// whether it closed.
    fn close_mods(&mut self, reach: &mut Reach<'_, E>) -> bool {
        if self.mods().has_changes && !reach.engine.has_data() {
            if self.mods().stage != Stage::Waiting {
                self.mods().stage = Stage::Waiting;
                self.show_busy(WAITING, reach);
            }
            return false;
        }
        // From here on, nothing that the movie calls may close it again.
        self.mods().stage = Stage::Closed;
        self.tell_mods("BackToLogin", &[], reach);
        if let Some(menu) = self.menu_object() {
            reach.invoke(self, &menu, "onCancelPress", &[]);
        }
        let has_changes = std::mem::take(self.mods()).has_changes;
        if has_changes {
            let text = "$ChangedMods_ConfirmReset".to_owned();
            reach.engine.ask_about_mods(Question { about: About::Changed, text });
        }
        true
    }
}

/// The plugin of a line in the movie.
fn name_of<E>(entry: &Value, reach: &mut Reach<'_, E>) -> String {
    entry.object().map_or_else(String::new, |entry| reach.movie.member(entry, "filename").text().to_string())
}
