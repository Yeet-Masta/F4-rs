//! Which plugins the game loads, and in what order. Of two plugins that change the same form, the later one
//! counts.

use std::{cmp::Reverse, collections::HashSet, time::SystemTime};

use f4_formats::plugin::Header;

use crate::FormId;

mod library;
pub use library::{Entry, Library, State};

/// The plugin that everything else builds on.
pub const MAIN: &str = "Fallout4.esm";

/// The plugins of the official add-ons. If one is there, it is loaded.
pub const ADD_ONS: [&str; 7] = [
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
    "DLCUltraHighResolution.esm",
];

/// The highest version of the plugin format that the game loads.
const VERSION: f32 = 1.0;

/// A plugin in the `Data` folder.
#[derive(Clone, Debug)]
pub struct Found {
    /// Its file name.
    pub name: String,
    /// When the file was changed last.
    pub written: SystemTime,
    /// What it says about itself.
    pub header: Header,
}

impl Found {
    fn is_named(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    fn has_extension(&self, extensions: &[&str]) -> bool {
        let extension = self.name.rsplit_once('.').map_or("", |(_, extension)| extension);
        extensions.iter().any(|wanted| wanted.eq_ignore_ascii_case(extension))
    }

    /// Whether other plugins may build on it.
    pub fn is_master(&self) -> bool {
        self.header.master || self.has_extension(&["esm", "esl"])
    }

    /// Whether it shares one place of the load order with other small plugins.
    pub fn is_small(&self) -> bool {
        self.header.small || self.has_extension(&["esl"])
    }
}

/// The plugins that the game loads.
#[derive(Clone, Debug, Default)]
pub struct LoadOrder {
    plugins: Vec<Plugin>,
}

/// All plugins that are there, in the order in which the game keeps them. Others refer to them by their place in `found`.
struct Sorted {
    found: Vec<Found>,
    /// For each plugin those that it builds on, as far as they are there.
    masters: Vec<Vec<Option<usize>>>,
    /// The add-ons and creations, which are loaded in any case.
    official: Vec<usize>,
    /// For each plugin whether `Plugins.txt` turns it on and all that it builds on is there.
    chosen: Vec<bool>,
    order: Vec<usize>,
}

impl Sorted {
    fn new(mut found: Vec<Found>, creations: &[&str], chosen: &str) -> Result<Self, LoadOrderError> {
        // Of two with the same time, the original puts the one first that it found last.
        found.reverse();
        found.sort_by_key(|plugin| (Reverse(plugin.is_master()), plugin.written));
        let masters: Vec<Vec<Option<usize>>> =
            found.iter().map(|plugin| plugin.header.masters.iter().map(|name| find(&found, name)).collect()).collect();

        let mut turned_on = vec![false; found.len()];
        let mut listed = Vec::new();
        for line in chosen.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let name = line.strip_prefix('*');
            let plugin = find(&found, name.unwrap_or(line));
            if let Some(plugin) = plugin.filter(|&plugin| masters[plugin].iter().all(Option::is_some)) {
                turned_on[plugin] |= name.is_some();
                listed.push(plugin);
            }
        }
        let official: Vec<_> = ADD_ONS.iter().chain(creations).filter_map(|name| find(&found, name)).collect();

        let mut order = official.clone();
        for master in [true, false] {
            order.extend(
                listed.iter().copied().chain(0..found.len()).filter(|&plugin| found[plugin].is_master() == master),
            );
        }
        let mut seen = vec![false; found.len()];
        order.retain(|&plugin| !std::mem::replace(&mut seen[plugin], true));
        // Other plugins stay where they are, even in front of one that they build on.
        let parents = |(plugin, masters): (&Found, &Vec<Option<usize>>)| {
            if plugin.is_master() { masters.iter().copied().flatten().collect() } else { Vec::new() }
        };
        let parents: Vec<Vec<usize>> = found.iter().zip(&masters).map(parents).collect();
        put_parents_first(&mut order, &parents).map_err(|plugin| LoadOrderError::Circle(found[plugin].name.clone()))?;
        Ok(Self { found, masters, official, chosen: turned_on, order })
    }
}

/// A plugin that the game loads.
#[derive(Clone, Debug)]
pub struct Plugin {
    /// Its file name.
    pub name: String,
    /// What it says about itself.
    pub header: Header,
    /// Where the numbers of its forms begin.
    pub slot: Slot,
    /// The slots of the plugins that it builds on.
    pub masters: Vec<Slot>,
}

/// Which part of all numbers of forms belongs to a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// The highest byte.
    Normal(u8),
    /// The 12 bits below the highest byte, which is `FE`.
    Small(u16),
}

/// Why the plugins cannot be loaded.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadOrderError {
    /// A plugin builds on one that is not there, or is too new.
    #[error("{plugin} needs {master}")]
    MissingMaster {
        /// The plugin.
        plugin: String,
        /// What it needs.
        master: String,
    },
    /// A plugin builds on itself through others. The original never ends then.
    #[error("{0} builds on itself")]
    Circle(String),
    /// There are more than 254 plugins, or 4096 small ones. The original gives some the same numbers then.
    #[error("too many plugins")]
    TooMany,
}

impl LoadOrder {
    /// Puts plugins in order and chooses which to load.
    ///
    /// `creations` are the plugins that the file `Fallout4.ccc` lists; those that exist are loaded. `chosen`
    /// is the text of `Plugins.txt`: a plugin per line, with a star in front if it is to be loaded.
    ///
    /// # Errors
    ///
    /// If a plugin needs one that is not there or is too new, needs itself through others, or if there are too many.
    pub fn new(found: Vec<Found>, creations: &[&str], chosen: &str) -> Result<Self, LoadOrderError> {
        let Sorted { found, masters, official, chosen: mut active, mut order } = Sorted::new(found, creations, chosen)?;
        if !active.contains(&true)
            && let Some(main) = find(&found, MAIN)
        {
            active[main] = true;
        }
        for plugin in official {
            active[plugin] = true;
        }
        for &plugin in &order {
            activate(plugin, &found, &masters, &mut active)?;
        }
        order.retain(|&plugin| active[plugin]);
        Self::number(&found, &masters, &order)
    }

    fn number(found: &[Found], masters: &[Vec<Option<usize>>], order: &[usize]) -> Result<Self, LoadOrderError> {
        let mut slots = vec![Slot::Normal(0); found.len()];
        let [mut normal, mut small] = [0, 0];
        for &plugin in order {
            slots[plugin] = if found[plugin].is_small() {
                small += 1;
                Slot::Small(small - 1)
            } else {
                normal += 1;
                Slot::Normal(u8::try_from(normal - 1).map_err(|_| LoadOrderError::TooMany)?)
            };
            if normal > 0xfe || small > 0x1000 {
                return Err(LoadOrderError::TooMany);
            }
        }
        let plugins = order.iter().map(|&plugin| Plugin {
            name: found[plugin].name.clone(),
            header: found[plugin].header.clone(),
            slot: slots[plugin],
            masters: masters[plugin].iter().flatten().map(|&master| slots[master]).collect(),
        });
        Ok(Self { plugins: plugins.collect() })
    }

    /// The plugins in the order in which they are loaded.
    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }
}

impl Plugin {
    /// The number in the running game for a number in this plugin.
    ///
    /// Numbers up to 7FF belong to forms that the game itself makes, and stay as they are. As in the original,
    /// 0 does not: check for it first where it means that there is no form.
    pub fn form_id(&self, id: u32) -> FormId {
        if (1..=0x7ff).contains(&id) {
            return FormId(id);
        }
        self.masters.get((id >> 24) as usize).unwrap_or(&self.slot).form_id(id)
    }
}

impl Slot {
    /// The number in the running game for a form with this number in a plugin.
    pub fn form_id(self, id: u32) -> FormId {
        FormId(match self {
            Self::Normal(index) => u32::from(index) << 24 | id & 0xff_ffff,
            Self::Small(index) => 0xfe00_0000 | u32::from(index) << 12 | id & 0xfff,
        })
    }
}

fn find(found: &[Found], name: &str) -> Option<usize> {
    found.iter().position(|plugin| plugin.is_named(name))
}

/// Moves plugins in front of those that build on them. If one builds on itself, returns that.
fn put_parents_first(order: &mut [usize], parents: &[Vec<usize>]) -> Result<(), usize> {
    // Without circles, each move at one place brings a plugin there that was not there before.
    let mut index = 0;
    let mut were_here = HashSet::new();
    while let Some(&plugin) = order.get(index) {
        let mut moved = false;
        for parent in &parents[plugin] {
            if let Some(distance) = order[index..].iter().position(|other| other == parent) {
                order[index..=index + distance].rotate_right(1);
                moved = true;
            }
        }
        if !moved {
            index += 1;
            were_here.clear();
        } else if !were_here.insert(plugin) {
            return Err(plugin);
        }
    }
    Ok(())
}

/// Makes sure that everything is loaded that an active plugin builds on.
fn activate(
    plugin: usize,
    found: &[Found],
    masters: &[Vec<Option<usize>>],
    active: &mut [bool],
) -> Result<(), LoadOrderError> {
    if found[plugin].header.version > VERSION {
        active[plugin] = false;
    }
    if !active[plugin] {
        return Ok(());
    }
    for (master, name) in masters[plugin].iter().zip(&found[plugin].header.masters) {
        let usable = master.filter(|&master| found[master].header.version <= VERSION);
        let master = usable.ok_or_else(|| LoadOrderError::MissingMaster {
            plugin: found[plugin].name.clone(),
            master: name.clone(),
        })?;
        if !active[master] {
            active[master] = true;
            activate(master, found, masters, active)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// A plugin that was changed in this second of 1970.
    pub(super) fn plugin(name: &str, second: u64, masters: &[&str]) -> Found {
        let masters = masters.iter().map(|&name| name.to_owned()).collect();
        Found {
            name: name.into(),
            written: SystemTime::UNIX_EPOCH + Duration::from_secs(second),
            header: Header { version: 1.0, masters, ..Header::default() },
        }
    }

    fn names(order: &LoadOrder) -> Vec<&str> {
        order.plugins().iter().map(|plugin| &*plugin.name).collect()
    }

    #[test]
    fn official_plugins_come_before_others() {
        let found = vec![
            plugin("b.esp", 1, &[MAIN]),
            plugin("late.esm", 0, &["DLCRobot.esm"]),
            plugin("dlccoast.esm", 2, &[MAIN]),
            plugin("DLCRobot.esm", 3, &[MAIN]),
            plugin("cc.esl", 4, &[MAIN]),
            plugin("off.esp", 0, &[]),
            plugin("a.esp", 5, &["cc.esl", "late.esm"]),
            plugin(MAIN, 9, &[]),
        ];
        let order =
            LoadOrder::new(found, &["none.esl", "CC.esl"], "# text\r\n*A.esp\r\noff.esp\n*b.esp\n*gone.esp\n").unwrap();
        assert_eq!(names(&order), [MAIN, "DLCRobot.esm", "dlccoast.esm", "cc.esl", "late.esm", "a.esp", "b.esp"]);
        let slots = [Slot::Normal(0), Slot::Normal(1), Slot::Normal(2), Slot::Small(0), Slot::Normal(3)];
        assert_eq!(order.plugins().iter().map(|plugin| plugin.slot).collect::<Vec<_>>()[..5], slots);

        let last = &order.plugins()[5];
        assert_eq!(last.form_id(0x0012_3456), FormId(0xfe00_0456));
        assert_eq!(last.form_id(0x0112_3456), FormId(0x0312_3456));
        assert_eq!(last.form_id(0x0212_3456), FormId(0x0412_3456));
        assert_eq!(last.form_id(0x14), FormId(0x14));
    }

    #[test]
    fn the_main_plugin_is_loaded_alone() {
        let found = vec![plugin("a.esp", 1, &[MAIN]), plugin("b.esm", 0, &[]), plugin(MAIN, 2, &[])];
        assert_eq!(names(&LoadOrder::new(found, &[], "a.esp\n").unwrap()), [MAIN]);
    }

    #[test]
    fn what_cannot_be_loaded_is_an_error() {
        let circle = vec![plugin("a.esm", 0, &["b.esm"]), plugin("b.esm", 0, &["a.esm"])];
        assert!(matches!(LoadOrder::new(circle, &[], ""), Err(LoadOrderError::Circle(_))));

        let missing = vec![plugin("DLCCoast.esm", 0, &[MAIN])];
        let error = LoadOrderError::MissingMaster { plugin: "DLCCoast.esm".into(), master: MAIN.into() };
        assert_eq!(LoadOrder::new(missing, &[], "").unwrap_err(), error);

        // A chosen plugin without its masters is only left out, and so is one that is too new.
        let mut new = plugin("new.esp", 0, &[]);
        new.header.version = 1.1;
        let found = vec![plugin("a.esp", 0, &["b.esp"]), new, plugin(MAIN, 0, &[])];
        assert_eq!(names(&LoadOrder::new(found, &[], "*a.esp\n*new.esp").unwrap()), [""; 0]);
    }
}
