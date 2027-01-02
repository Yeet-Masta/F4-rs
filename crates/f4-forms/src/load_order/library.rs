//! The plugins of mods that are on the disk, and which of them are turned on.

use super::{Found, LoadOrderError, MAIN, Sorted};

/// The plugins of mods, as the menu for mods shows them and `Plugins.txt` lists them.
///
/// The main plugin, the official add-ons and the creations are not among them: the game loads those in any case.
///
/// `Plugins.txt` is what counts. After a change, write [`Self::to_text`] into it. The order that it gives can be
/// another one than here, as masters come before other plugins: make a new library to see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    plugins: Vec<Entry>,
}

/// A plugin of a mod.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its file name.
    pub name: String,
    /// Whether it is to be loaded.
    pub state: State,
    /// Whether it builds on any other plugin.
    has_masters: bool,
}

/// Whether a plugin is to be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// It is loaded.
    On,
    /// It is there, but not loaded.
    Off,
    /// It cannot be turned on, because it builds on this plugin, which is not there.
    Needs(String),
}

impl Library {
    /// The plugins of mods among those that are in the `Data` folder.
    ///
    /// `creations` and `chosen` are as for [`LoadOrder::new`](super::LoadOrder::new). A plugin that builds on one that
    /// is not there is turned off, whatever `chosen` says. Such plugins are last, by name.
    ///
    /// As in the original, a plugin whose name contains `Fallout4.esm` counts as the main one.
    ///
    /// # Errors
    ///
    /// If a plugin builds on itself through others.
    pub fn new(found: Vec<Found>, creations: &[&str], chosen: &str) -> Result<Self, LoadOrderError> {
        let Sorted { found, masters, official, chosen, order } = Sorted::new(found, creations, chosen)?;
        let main = MAIN.to_ascii_lowercase();
        let of_mods = order.into_iter().filter(|plugin| {
            let found = &found[*plugin];
            found.has_extension(&["esm", "esp", "esl"])
                && !found.name.to_ascii_lowercase().contains(&main)
                && !official.contains(plugin)
        });
        let entries = of_mods.map(|plugin| {
            let needed = &found[plugin].header.masters;
            let missing = masters[plugin].iter().zip(needed).find(|(master, _)| master.is_none());
            let state = match missing {
                Some((_, name)) => State::Needs(name.clone()),
                None if chosen[plugin] => State::On,
                None => State::Off,
            };
            Entry { name: found[plugin].name.clone(), state, has_masters: !needed.is_empty() }
        });
        let (mut plugins, mut unusable): (Vec<_>, Vec<_>) =
            entries.partition(|entry| !matches!(entry.state, State::Needs(_)));
        unusable.sort_by(|left, right| left.name.cmp(&right.name));
        plugins.append(&mut unusable);
        Ok(Self { plugins })
    }

    /// The plugins in the order in which they are loaded.
    pub fn plugins(&self) -> &[Entry] {
        &self.plugins
    }

    /// Turns on a plugin, or all plugins of a mod. Names that are not in the library are ignored.
    ///
    /// # Errors
    ///
    /// If one of them builds on a plugin that is not there. Then none is turned on.
    pub fn turn_on<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) -> Result<(), LoadOrderError> {
        let places: Vec<_> = names.into_iter().filter_map(|name| self.find(name)).collect();
        for &place in &places {
            let Entry { name, state, .. } = &self.plugins[place];
            if let State::Needs(master) = state {
                return Err(LoadOrderError::MissingMaster { plugin: name.clone(), master: master.clone() });
            }
        }
        for place in places {
            self.plugins[place].state = State::On;
        }
        Ok(())
    }

    /// Turns off a plugin, or all plugins of a mod. Names that are not in the library are ignored.
    pub fn turn_off<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        for name in names {
            if let Some(place) = self.find(name) {
                self.plugins[place].turn_off();
            }
        }
    }

    /// Turns off all plugins of mods.
    pub fn turn_all_off(&mut self) {
        self.plugins.iter_mut().for_each(Entry::turn_off);
    }

    /// Moves a plugin to another place in the order, or to the end if there are fewer places. A name that is not in
    /// the library is ignored.
    pub fn move_to(&mut self, name: &str, place: usize) {
        if let Some(from) = self.find(name) {
            let plugin = self.plugins.remove(from);
            self.plugins.insert(place.min(self.plugins.len()), plugin);
        }
    }

    /// What `Plugins.txt` has to contain, or nothing if that file has to be deleted, as there are no mods.
    ///
    /// As in the original, a plugin that builds on no other is left out, so turning it on has no effect.
    pub fn to_text(&self) -> Option<String> {
        /// `strPluginsFileHeader`
        const HEADER: &str = "# This file is used by Fallout4 to keep track of your downloaded content.\n\
                              # Please do not modify this file.\n";

        if self.plugins.is_empty() {
            return None;
        }
        let mut text = HEADER.to_owned();
        for plugin in self.plugins.iter().filter(|plugin| plugin.has_masters) {
            if plugin.state == State::On {
                text.push('*');
            }
            text.push_str(&plugin.name);
            text.push('\n');
        }
        Some(text)
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.plugins.iter().position(|plugin| plugin.name.eq_ignore_ascii_case(name))
    }
}

impl Entry {
    fn turn_off(&mut self) {
        if self.state == State::On {
            self.state = State::Off;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Library, LoadOrderError, State};
    use crate::load_order::{LoadOrder, MAIN, tests::plugin};

    const HEADER: &str = "# This file is used by Fallout4 to keep track of your downloaded content.\n# Please do not modify this file.\n";

    fn names(library: &Library) -> Vec<&str> {
        library.plugins().iter().map(|plugin| &*plugin.name).collect()
    }

    #[test]
    fn only_plugins_of_mods_are_listed() {
        let found = vec![
            plugin(MAIN, 0, &[]),
            plugin("DLCCoast.esm", 1, &[MAIN]),
            plugin("cc.esl", 2, &[MAIN]),
            plugin("My Fallout4.esm", 3, &[MAIN]),
            plugin("z.esp", 4, &["gone.esm", "gone too.esm"]),
            plugin("a.esp", 5, &[MAIN]),
            plugin("B.esp", 6, &["gone.esm"]),
            plugin("b.esl", 7, &[MAIN]),
            plugin("alone.esp", 8, &[]),
            plugin("notes.txt", 9, &[MAIN]),
        ];
        let chosen = "*CC.esl\n*z.esp\n*alone.esp\n*A.ESP\nb.esl\n";
        let library = Library::new(found.clone(), &["cc.esl"], chosen).unwrap();
        assert_eq!(names(&library), ["b.esl", "alone.esp", "a.esp", "B.esp", "z.esp"]);
        let states: Vec<_> = library.plugins().iter().map(|plugin| plugin.state.clone()).collect();
        let needs = || State::Needs("gone.esm".into());
        assert_eq!(states, [State::Off, State::On, State::On, needs(), needs()]);

        let text = library.to_text().unwrap();
        assert_eq!(text, format!("{HEADER}b.esl\n*a.esp\nB.esp\nz.esp\n"));
        assert_eq!(Library::new(found, &["cc.esl"], &text).unwrap().to_text().unwrap(), text);
    }

    #[test]
    fn without_mods_there_is_no_file() {
        let library = Library::new(vec![plugin(MAIN, 0, &[])], &[], "*gone.esp\n").unwrap();
        assert_eq!(library.to_text(), None);
        // One that builds on no other is a mod all the same.
        let library = Library::new(vec![plugin("alone.esp", 0, &[])], &[], "").unwrap();
        assert_eq!(library.to_text().unwrap(), HEADER);
    }

    #[test]
    fn a_mod_is_turned_on_whole_or_not_at_all() {
        let found =
            vec![plugin("a.esp", 0, &[MAIN]), plugin("b.esp", 1, &["a.esp"]), plugin("c.esp", 2, &["gone.esp"])];
        let found = [vec![plugin(MAIN, 0, &[])], found].concat();
        let mut library = Library::new(found, &[], "").unwrap();
        let error = LoadOrderError::MissingMaster { plugin: "c.esp".into(), master: "gone.esp".into() };
        assert_eq!(library.turn_on(["a.esp", "C.esp"]), Err(error));
        assert_eq!(library.to_text().unwrap(), format!("{HEADER}a.esp\nb.esp\nc.esp\n"));

        library.turn_on(["B.esp", "unknown.esp", "a.esp"]).unwrap();
        library.turn_off(["A.esp", "unknown.esp", "c.esp"]);
        assert_eq!(library.to_text().unwrap(), format!("{HEADER}a.esp\n*b.esp\nc.esp\n"));
        library.turn_all_off();
        assert_eq!(library.to_text().unwrap(), format!("{HEADER}a.esp\nb.esp\nc.esp\n"));
        assert!(matches!(library.plugins()[2].state, State::Needs(_)));
    }

    #[test]
    fn the_order_can_be_changed() {
        let found = vec![
            plugin(MAIN, 0, &[]),
            plugin("m.esm", 1, &[MAIN]),
            plugin("a.esp", 2, &[MAIN]),
            plugin("b.esp", 3, &[MAIN]),
            plugin("c.esp", 4, &[MAIN]),
        ];
        let mut library = Library::new(found.clone(), &[], "*a.esp\n*b.esp\n*c.esp\n*m.esm\n").unwrap();
        assert_eq!(names(&library), ["m.esm", "a.esp", "b.esp", "c.esp"]);
        library.move_to("C.esp", 1);
        library.move_to("a.esp", 9);
        library.move_to("unknown.esp", 0);
        assert_eq!(names(&library), ["m.esm", "c.esp", "b.esp", "a.esp"]);
        library.move_to("m.esm", 2);
        let text = library.to_text().unwrap();
        assert_eq!(text, format!("{HEADER}*c.esp\n*b.esp\n*m.esm\n*a.esp\n"));

        // A master is loaded first, wherever it is in the file.
        let order = LoadOrder::new(found, &[], &text).unwrap();
        let order: Vec<_> = order.plugins().iter().map(|plugin| &*plugin.name).collect();
        assert_eq!(order, [MAIN, "m.esm", "c.esp", "b.esp", "a.esp"]);
    }
}
