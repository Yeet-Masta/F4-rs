//! `cargo xtask oracle`: C++ objects that tests compare the Rust with.

use std::{collections::BTreeMap, fs, path::Path, process::Command};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

use crate::reference;

/// What `clang/build.py` reports.
#[derive(Deserialize)]
struct Report {
    functions: usize,
    compiled: usize,
    files: usize,
    /// For each file, the functions that do not compile and why.
    failed: BTreeMap<String, BTreeMap<String, String>>,
}

/// Compiles `sources`, or the files listed for the tests, into `private/oracle`. Objects that are
/// already there are kept until the decompilation moves to another commit.
pub fn run(sources: &[&str]) -> Result<()> {
    let listed;
    let sources = if sources.is_empty() {
        listed = fs::read_to_string(crate::root().join("crates/f4-oracle/units.txt"))?;
        listed.lines().filter(|line| !line.is_empty()).collect()
    } else {
        sources.to_vec()
    };
    let folder = crate::root().join("private/oracle");
    fs::create_dir_all(&folder)?;
    forget_old_objects(&folder)?;

    let missing: Vec<&str> =
        sources.iter().copied().filter(|source| !folder.join(object_name(source)).exists()).collect();
    if missing.is_empty() {
        println!("{} objects are up to date in private/oracle", sources.len());
        return Ok(());
    }
    if let Some(unknown) = missing.iter().find(|source| !reference::folder().join(source).is_file()) {
        bail!("{unknown} is not in the decompilation; paths start with src/");
    }

    let list = folder.join("units.txt");
    let report = folder.join("report.json");
    fs::write(&list, missing.join("\n"))?;
    let status = Command::new("python3")
        .current_dir(reference::folder())
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args(["clang/build.py", "--target", "linux", "--clang", crate::CLANG, "--list"])
        .arg(&list)
        .arg("--out")
        .arg(&folder)
        .arg("--report")
        .arg(&report)
        .status()
        .context("python3 is needed to build the C++")?;
    ensure!(status.success(), "clang/build.py failed");

    let report: Report = serde_json::from_slice(&fs::read(report)?)?;
    ensure!(report.files == missing.len(), "build/units lists only {} of these files", report.files);
    println!("{} of {} functions are ready in private/oracle", report.compiled, report.functions);
    for (source, functions) in report.failed {
        let mut addresses: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (address, error) in functions {
            addresses.entry(error).or_default().push(address);
        }
        for (error, addresses) in addresses {
            println!("  not compiled in {source}: {} ({error})", addresses.join(", "));
        }
    }
    Ok(())
}

/// The name `clang/build.py` gives the object of a source file.
fn object_name(source: &str) -> String {
    source.replace('/', "__") + ".obj"
}

/// Removes objects built from another commit of the decompilation.
fn forget_old_objects(folder: &Path) -> Result<()> {
    let output = Command::new("git").current_dir(reference::folder()).args(["rev-parse", "HEAD"]).output()?;
    ensure!(output.status.success(), "git does not tell the commit of the decompilation");
    let commit = String::from_utf8(output.stdout)?;
    let stamp = folder.join("commit");
    if fs::read_to_string(&stamp).is_ok_and(|built| built == commit) {
        return Ok(());
    }
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "obj") {
            fs::remove_file(path)?;
        }
    }
    fs::write(stamp, commit)?;
    Ok(())
}
