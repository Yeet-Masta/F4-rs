//! What the page with mods knows about the plugins on the disk, without the movie.

use std::collections::{HashMap, HashSet};

use f4_forms::load_order::{ADD_ONS, Entry, Found, Library, LoadOrder, LoadOrderError, MAIN, Slot, State};
use f4_platform::mods::{Lack, PluginFile};

/// The highest version of a plugin that the game reads.
const NEWEST: f32 = 1.0;

/// How many plugins of each kind the game can load.
pub const MOST: Places = Places { full: 254, light: 4096 };

/// How many plugins of each kind there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Places {
    /// Those with a place of their own.
    pub full: usize,
    /// Small ones, which share one place.
    pub light: usize,
}

/// Why a plugin cannot be used at all, whatever `Plugins.txt` says.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Broken {
    /// The reader says why.
    Unreadable(String),
    TooNew,
    /// It builds on itself through others.
    Circle,
}

/// Why a plugin was not turned on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Something is wrong with it, which [`Shelf::about`] says.
    Unusable,
    /// There would be more plugins than the game can load.
    TooMany,
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    /// The file name of the plugin.
    pub name: &'a str,
    /// How many bytes it has, with its archives.
    pub size: u64,
    /// Its place in the load order, or nothing if it cannot be turned on.
    pub place: Option<usize>,
    /// Whether it is turned on.
    pub is_on: bool,
}

/// The plugins of mods, and what is wrong with them.
#[derive(Debug)]
pub struct Shelf {
    /// All that one can read, also those of the game itself.
    found: Vec<Found>,
    creations: Vec<String>,
    library: Library,
    /// Those of mods that cannot be used, in the order of their names.
    broken: Vec<(String, Broken)>,
    sizes: HashMap<String, u64>,
    lacks: HashMap<String, Vec<Lack>>,
    /// What is loaded when the game starts the next time, or why it does not.
    loaded: Result<LoadOrder, LoadOrderError>,
}

impl Shelf {
    /// Puts the plugins of the folder `Data` in order. `creations` are those that `Fallout4.ccc` lists, and `chosen` is the
    /// text of `Plugins.txt`.
    pub fn new(files: Vec<PluginFile>, creations: Vec<String>, chosen: &str) -> Self {
        let (mut found, mut broken) = (Vec::new(), Vec::new());
        let (mut sizes, mut lacks) = (HashMap::new(), HashMap::new());
        for PluginFile { name, written, size, header, lacks: of_plugin } in files {
            sizes.insert(name.clone(), size);
            lacks.insert(name.clone(), of_plugin);
            match header {
                Ok(header) if header.version <= NEWEST => found.push(Found { name, written, header }),
                Ok(_) => broken.push((name, Broken::TooNew)),
                Err(problem) => broken.push((name, Broken::Unreadable(problem))),
            }
        }
        let names: Vec<_> = creations.iter().map(|name| &**name).collect();
        let library = loop {
            match Library::new(found.clone(), &names, chosen) {
                Ok(library) => break library,
                Err(LoadOrderError::Circle(name)) => {
                    found.retain(|plugin| plugin.name != name);
                    broken.push((name, Broken::Circle));
                }
                // A library has no limits, and lists what lacks a master. This only makes sure that the loop ends.
                Err(LoadOrderError::MissingMaster { .. } | LoadOrderError::TooMany) => drop(found.pop()),
            }
        };
        broken.retain(|(name, _)| is_of_mod(name, &creations));
        broken.sort_by(|(left, _), (right, _)| left.cmp(right));
        let loaded = LoadOrder::new(found.clone(), &names, &library.to_text().unwrap_or_default());
        Self { found, library, broken, sizes, lacks, loaded, creations }
    }

    /// The lines of the list: first what can be turned on in the order in which it is loaded, then the rest by name.
    pub fn lines(&self) -> Vec<Line<'_>> {
        let size = |name: &str| self.sizes.get(name).copied().unwrap_or(0);
        let official = self.found.iter().filter(|plugin| !is_of_mod(&plugin.name, &self.creations)).count();
        let of_library = self.library.plugins().iter().enumerate().map(|(place, plugin)| Line {
            name: &plugin.name,
            size: size(&plugin.name),
            place: (!matches!(plugin.state, State::Needs(_))).then_some(official + place),
            is_on: plugin.state == State::On,
        });
        let broken = self.broken.iter().map(|(name, _)| Line { name, size: size(name), place: None, is_on: false });
        let mut lines: Vec<_> = of_library.chain(broken).collect();
        lines.sort_by_key(|line| (line.place.is_none(), line.place, line.name));
        lines
    }

    /// Whether a plugin is in the list.
    pub fn has(&self, name: &str) -> bool {
        self.lines().iter().any(|line| line.name.eq_ignore_ascii_case(name))
    }

    /// What `Plugins.txt` has to contain, or nothing if it has to be deleted.
    pub fn to_text(&self) -> Option<String> {
        self.library.to_text()
    }

    /// The plugins of the game itself, whose files stay whatever a mod says.
    pub fn official(&self) -> Vec<&str> {
        [MAIN].into_iter().chain(ADD_ONS).chain(self.creations.iter().map(|name| &**name)).collect()
    }

    /// How many plugins are loaded when the game starts the next time. Nothing if it cannot start.
    pub fn loaded(&self) -> Option<Places> {
        let mut places = Places::default();
        for plugin in self.loaded.as_ref().ok()?.plugins() {
            match plugin.slot {
                Slot::Normal(_) => places.full += 1,
                Slot::Small(_) => places.light += 1,
            }
        }
        Some(places)
    }

    /// Turns on a plugin.
    ///
    /// # Errors
    ///
    /// If the game could not load it. Then nothing changes.
    pub fn turn_on(&mut self, name: &str) -> Result<(), Refusal> {
        if self.broken.iter().any(|(broken, _)| broken.eq_ignore_ascii_case(name)) {
            return Err(Refusal::Unusable);
        }
        let mut changed = self.library.clone();
        changed.turn_on([name]).map_err(|_| Refusal::Unusable)?;
        let creations: Vec<_> = self.creations.iter().map(|name| &**name).collect();
        let text = changed.to_text().unwrap_or_default();
        if LoadOrder::new(self.found.clone(), &creations, &text).is_err_and(|error| error == LoadOrderError::TooMany) {
            return Err(Refusal::TooMany);
        }
        self.library = changed;
        Ok(())
    }

    /// Turns off plugins.
    pub fn turn_off<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        self.library.turn_off(names);
    }

    /// Turns off all plugins of mods.
    pub fn turn_all_off(&mut self) {
        self.library.turn_all_off();
    }

    /// Puts the plugins in this order. Those that are not named follow behind.
    pub fn put_in_order<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        let known: Vec<_> = names.into_iter().filter(|name| self.entry(name).is_some()).collect();
        for (place, name) in known.into_iter().enumerate() {
            self.library.move_to(name, place);
        }
    }

    fn entry(&self, name: &str) -> Option<&Entry> {
        self.library.plugins().iter().find(|plugin| plugin.name.eq_ignore_ascii_case(name))
    }

    /// Why a plugin cannot be turned on, for the player to read. Nothing if it can.
    pub fn obstacle(&self, name: &str) -> Option<String> {
        if let Some((_, broken)) = self.broken.iter().find(|(broken, _)| broken.eq_ignore_ascii_case(name)) {
            return Some(match broken {
                Broken::Unreadable(problem) => format!("The game cannot read {name}: {problem}."),
                Broken::TooNew => format!("{name} was made for a newer version of the game."),
                Broken::Circle => format!("{name} needs itself, through other plugins that it needs."),
            });
        }
        let needed = self.found.iter().find(|plugin| plugin.name.eq_ignore_ascii_case(name))?;
        let missing = needed.header.masters.iter().filter(|master| !self.is_found(master));
        let (unusable, gone): (Vec<_>, Vec<_>) =
            missing.map(|name| &**name).partition(|master| self.is_on_disk(master));
        let gone = (!gone.is_empty()).then(|| format!("{name} needs what is not there: {}.", gone.join(", ")));
        let unusable =
            (!unusable.is_empty()).then(|| format!("{name} needs what cannot be used: {}.", unusable.join(", ")));
        let sentences: Vec<_> = gone.into_iter().chain(unusable).collect();
        (!sentences.is_empty()).then(|| sentences.join("\n"))
    }

    /// Whether a plugin can be read, but not what it needs.
    pub fn lacks_others(&self, name: &str) -> bool {
        self.entry(name).is_some_and(|plugin| matches!(plugin.state, State::Needs(_)))
    }

    fn is_found(&self, name: &str) -> bool {
        self.found.iter().any(|plugin| plugin.name.eq_ignore_ascii_case(name))
    }

    fn is_on_disk(&self, name: &str) -> bool {
        self.sizes.keys().any(|plugin| plugin.eq_ignore_ascii_case(name))
    }

    /// The plugins that are turned on and need this one, directly or through others, in the order in which they are loaded.
    fn users(&self, name: &str) -> Vec<&str> {
        let masters: HashMap<_, _> =
            self.found.iter().map(|plugin| (plugin.name.to_ascii_lowercase(), &plugin.header.masters)).collect();
        let wanted = name.to_ascii_lowercase();
        let needs = |plugin: &str| {
            let (mut seen, mut next) = (HashSet::new(), vec![plugin.to_ascii_lowercase()]);
            while let Some(plugin) = next.pop() {
                let of_plugin = masters.get(&plugin).into_iter().flat_map(|masters| masters.iter());
                for master in of_plugin.map(|master| master.to_ascii_lowercase()) {
                    if master == wanted {
                        return true;
                    }
                    if seen.insert(master.clone()) {
                        next.push(master);
                    }
                }
            }
            false
        };
        let on = self.library.plugins().iter().filter(|plugin| plugin.state == State::On);
        on.map(|plugin| &*plugin.name).filter(|plugin| needs(plugin)).collect()
    }

    /// The plugins that this one needs and that stand behind it in the order.
    fn needed_later(&self, name: &str) -> Vec<&str> {
        let plugins = self.library.plugins();
        let Some(place) = plugins.iter().position(|plugin| plugin.name.eq_ignore_ascii_case(name)) else {
            return Vec::new();
        };
        let Some(found) = self.found.iter().find(|plugin| plugin.name.eq_ignore_ascii_case(name)) else {
            return Vec::new();
        };
        let is_needed = |later: &&Entry| found.header.masters.iter().any(|name| name.eq_ignore_ascii_case(&later.name));
        plugins[place + 1..].iter().filter(is_needed).map(|plugin| &*plugin.name).collect()
    }

    /// What the player should know about a plugin, a line for each thing. The last one is how much room there is.
    pub fn about(&self, name: &str) -> String {
        let mut lines: Vec<String> = self.obstacle(name).into_iter().collect();
        if let Some(plugin) = self.entry(name).filter(|plugin| !matches!(plugin.state, State::Needs(_))) {
            let later = self.needed_later(name);
            if !later.is_empty() {
                lines.push(format!("Wrong order: it has to be below what it needs: {}.", later.join(", ")));
            }
            let users = self.users(name);
            if !users.is_empty() {
                let effect = if plugin.state == State::On { "" } else { " So it is loaded although it is turned off." };
                lines.push(format!("Needed by {}.{effect}", users.join(", ")));
            } else if self.is_alone(name) {
                lines.push(
                    "It needs no other plugin, not even that of the game. Such plugins cannot be turned on.".into(),
                );
            }
        }
        let lacks = self.lacks.iter().find(|(plugin, _)| plugin.eq_ignore_ascii_case(name));
        lines.extend(lacks.into_iter().flat_map(|(_, lacks)| lacks).map(|lack| match lack {
            Lack::Missing(archive) => format!("The archive {archive} of this mod is not there."),
            Lack::Texts(archive) => format!("It has no texts, as the archive {archive} is not there."),
            Lack::Broken(archive) => format!("The archive {archive} is damaged."),
        }));
        lines.push(self.room());
        lines.join("\n")
    }

    /// Whether a plugin builds on no other. The original never writes those into `Plugins.txt`.
    fn is_alone(&self, name: &str) -> bool {
        self.found.iter().any(|plugin| plugin.name.eq_ignore_ascii_case(name) && plugin.header.masters.is_empty())
    }

    /// How many plugins are loaded, and how many can be.
    pub fn room(&self) -> String {
        /// From here on the player is told how many are left.
        const FEW: Places = Places { full: 20, light: 100 };

        let Some(loaded) = self.loaded() else {
            return match &self.loaded {
                Err(LoadOrderError::TooMany) => format!(
                    "Too many plugins are turned on. The game can load {} plugins and {} light ones.",
                    MOST.full, MOST.light
                ),
                Err(LoadOrderError::MissingMaster { plugin, master }) => {
                    format!("The game cannot start: {plugin} needs {master}.")
                }
                Err(error @ LoadOrderError::Circle(_)) => format!("The game cannot start: {error}."),
                Ok(_) => String::new(),
            };
        };
        let part = |kind, loaded: usize, most: usize, few| {
            let left = most.saturating_sub(loaded);
            let left = if left <= few { format!(", only {left} left") } else { String::new() };
            format!("{kind}: {loaded} of {most}{left}.")
        };
        let full = part("Plugins", loaded.full, MOST.full, FEW.full);
        format!("{full} {}", part("Light plugins", loaded.light, MOST.light, FEW.light))
    }
}

/// Whether a plugin belongs to a mod. As in the original, one whose name contains that of the main plugin does not.
fn is_of_mod(name: &str, creations: &[String]) -> bool {
    let is_listed =
        ADD_ONS.into_iter().chain(creations.iter().map(|name| &**name)).any(|other| other.eq_ignore_ascii_case(name));
    !is_listed && !name.to_ascii_lowercase().contains(&MAIN.to_ascii_lowercase())
}

#[cfg(test)]
mod tests;
