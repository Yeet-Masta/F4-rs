//! `cargo xtask tidy`: finds leftovers of decompilation in shipped crates, and files that do not belong in a
//! public repository.

use std::{fs, path::Path, process::Command};

use anyhow::{Result, bail, ensure};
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

/// Larger files are likely to be data of the game. Only the ledger has some.
const LARGEST: usize = 1_000_000;

/// Fails when a shipped crate has leftovers, or the repository a file that may be the game's.
pub fn run() -> Result<()> {
    check_files()?;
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

/// The game's files are binary, and this repository is public. So it holds text only.
fn check_files() -> Result<()> {
    // With those that are not added yet, as it is too late once they are pushed.
    let listed = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .current_dir(crate::root())
        .output()?;
    ensure!(listed.status.success(), "git ls-files failed");
    let mut count = 0;
    for name in String::from_utf8(listed.stdout)?.split_terminator('\0') {
        let path = crate::root().join(name);
        // Submodules are folders, and deleted files are still listed.
        if !path.is_file() {
            continue;
        }
        if let Some(problem) = problem_of_file(name, &fs::read(path)?) {
            println!("{name}: {problem}");
            count += 1;
        }
    }
    ensure!(count == 0, "{count} files do not belong in a public repository");
    println!("the repository has only text files of ordinary size");
    Ok(())
}

fn problem_of_file(name: &str, contents: &[u8]) -> Option<&'static str> {
    if contents.contains(&0) || str::from_utf8(contents).is_err() {
        Some("is not text")
    } else if contents.len() > LARGEST && !name.starts_with("ledger/") {
        Some("is too large")
    } else {
        None
    }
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
    fn finds_files_that_may_be_the_games() {
        let large = vec![b'a'; LARGEST + 1];
        assert!(problem_of_file("crates/a/mesh.nif", b"Gamebryo File Format\n\0\x02").is_some());
        assert!(problem_of_file("notes/renamed.txt", b"\xff\xd8\xff").is_some());
        assert!(problem_of_file("crates/a/table.csv", &large).is_some());
        assert!(problem_of_file("ledger/game-ai.csv", &large).is_none());
        assert!(problem_of_file("README.md", "Größe".as_bytes()).is_none());
    }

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
