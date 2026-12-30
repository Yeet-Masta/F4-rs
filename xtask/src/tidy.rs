//! `cargo xtask tidy`: finds leftovers of decompilation in shipped crates.

use std::{fs, path::Path};

use anyhow::{Result, bail};
use regex::Regex;
use walkdir::WalkDir;

/// The only crate that may name things of the C++.
const NOT_SHIPPED: &str = "f4-oracle";

/// Addresses in the game's executable, and names that decompilation tools and contributors made up.
const LEFTOVERS: &str = r"(?ix)
    \b 0x_? 1_?4 (?: _? [0-9a-f] ){7} \b
  | \b ns_ \w+
  | \b unk_? [0-9a-f]* \d [0-9a-f]* \b | \b unk_ \w+
  | \b field_? (?: 0x )? [0-9a-f]* \d [0-9a-f]* \b
  | \b FUN_ \w+
  | \b lambda_ [0-9a-f]* \d [0-9a-f]* \b
  | \b real_ [0-9a-f]{8} \b
";

/// Fails when a shipped crate has any.
pub fn run() -> Result<()> {
    let leftovers = Regex::new(LEFTOVERS)?;
    let mut count = 0;
    for entry in fs::read_dir(crate::root().join("crates"))? {
        let folder = entry?;
        if folder.file_name() != NOT_SHIPPED {
            count += check_folder(&folder.path(), &leftovers)?;
        }
    }
    if count > 0 {
        bail!("{count} leftovers of decompilation in shipped crates");
    }
    println!("shipped crates have no leftovers of decompilation");
    Ok(())
}

fn check_folder(folder: &Path, leftovers: &Regex) -> Result<usize> {
    let mut count = 0;
    for entry in WalkDir::new(folder) {
        let entry = entry?;
        if entry.path().extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        let text = fs::read_to_string(entry.path())?;
        let path = entry.path().strip_prefix(crate::root())?.display();
        for (index, line) in text.lines().enumerate() {
            for found in leftovers.find_iter(line) {
                println!("{path}:{}: {}", index + 1, found.as_str());
                count += 1;
            }
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_decompilation_leaves() {
        let leftovers = Regex::new(LEFTOVERS).unwrap();
        for text in
            ["0x1406608f0", "0x1_4066_08f0", "ns_Actor_Update", "unk_18", "unk000", "field_1a0", "FUN_140001000"]
        {
            assert!(leftovers.is_match(text), "{text}");
        }
        assert!(leftovers.is_match("lambda_4b84"));
        assert!(leftovers.is_match("real_3c23d70a"));
    }

    #[test]
    fn leaves_ordinary_code_alone() {
        let leftovers = Regex::new(LEFTOVERS).unwrap();
        for text in ["0xedb8_8320", "0x14", "columns_per_row", "unknown_flags", "field_count", "field_added", "chunk_2"]
        {
            assert!(!leftovers.is_match(text), "{text}");
        }
    }
}
