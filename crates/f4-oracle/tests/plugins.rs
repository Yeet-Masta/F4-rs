//! Plugins and string tables of the owner's `Data` folder.

use std::{fs, path::PathBuf};

use f4_formats::{
    plugin::{self, Fields, Item, Items},
    strings::{StringTable, TextEnds},
};
use f4_oracle::data;

/// Goes through all records, unpacks them and counts them and the groups.
fn count(items: Items) -> Result<u32, String> {
    let mut found = 0;
    for item in items {
        found += 1;
        match item.map_err(|error| error.to_string())? {
            Item::Group(group) => found += count(group.items)?,
            Item::Record(record) => {
                let fail = |error| format!("{} {:08X}: {error}", record.tag, record.id);
                let data = record.data().map_err(fail)?;
                Fields::new(&data).try_for_each(|field| field.map(drop)).map_err(fail)?;
            }
        }
    }
    Ok(found)
}

#[test]
#[ignore = "needs the game's files"]
fn every_record_can_be_read() {
    data::each(&data::files("esm"), |path: &PathBuf| {
        let data = fs::read(path).map_err(|error| error.to_string())?;
        let (header, items) = plugin::read(&data).map_err(|error| error.to_string())?;
        let found = count(items).map_err(|error| format!("{}: {error}", path.display()))?;
        println!("{found} items in {}", path.display());
        // The header of `Fallout4.esm` itself counts 80,196 items that were taken out before the release.
        let stated = if path.ends_with("Fallout4.esm") { header.items - 80_196 } else { header.items };
        if found == stated { Ok(()) } else { Err(format!("{}: {found}, not {stated}", path.display())) }
    });
}

#[test]
#[ignore = "needs the game's files"]
fn every_string_can_be_read() {
    for (extension, ends) in
        [(".strings", TextEnds::Zero), (".dlstrings", TextEnds::Size), (".ilstrings", TextEnds::Size)]
    {
        let count = data::check_archived(extension, |_, contents| {
            let table = StringTable::read(&contents, ends).map_err(|error| error.to_string())?;
            if table.unused() == 0 { Ok(()) } else { Err(format!("{} bytes unused", table.unused())) }
        });
        println!("{count} files with {extension}");
        assert_ne!(count, 0);
    }
}
