//! Loads the plugins and finds the files of the game.

use std::{collections::HashMap, fs, path::Path};

use anyhow::{Context, Result};
use f4_formats::plugin;
use f4_forms::{
    Forms,
    load_order::{ADD_ONS, Found, LoadOrder, Plugin},
};
use f4_platform::files::{Files, Settings};

/// What the owner's copy of the game has.
pub struct Game {
    /// All forms but those that are in cells.
    pub forms: Forms,
    /// The archives and loose files.
    pub files: Files,
    order: LoadOrder,
    contents: HashMap<String, Vec<u8>>,
}

impl Game {
    /// Loads the game's own plugins from its `Data` folder: the main one and the official add-ons.
    pub fn load(data: &Path) -> Result<Self> {
        let mut files = Files::new(data);
        files.add_all(&Settings::default(), &ADD_ONS, &[])?;
        let mut contents = HashMap::new();
        let mut found = Vec::new();
        for entry in fs::read_dir(data).with_context(|| format!("cannot read {}", data.display()))? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else { continue };
            if !name.to_ascii_lowercase().ends_with(".esm") {
                continue;
            }
            let written = entry.metadata()?.modified()?;
            let content = fs::read(entry.path())?;
            let (header, _) = plugin::read(&content).with_context(|| format!("cannot read {name}"))?;
            contents.insert(name.clone(), content);
            found.push(Found { name, written, header });
        }
        let order = LoadOrder::new(found, &[], "")?;
        let mut forms = Forms::default();
        for plugin in order.plugins() {
            // Nothing here shows texts.
            forms.load(plugin, &contents[&plugin.name], None)?;
        }
        Ok(Self { forms, files, order, contents })
    }

    /// The plugins in their order, with their contents.
    pub fn plugins(&self) -> impl Iterator<Item = (&Plugin, &[u8])> {
        self.order.plugins().iter().map(|plugin| (plugin, &self.contents[&plugin.name][..]))
    }
}
