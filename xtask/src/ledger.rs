//! `cargo xtask ledger`: what became of each C++ function.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use syn::{Item, Type};

use crate::reference::{self, Address};

/// One C++ function.
#[derive(Clone, Serialize, Deserialize)]
pub struct Row {
    pub address: String,
    pub status: Status,
    /// Where the behaviour went, such as `f4_core::formulas::combat::Target`.
    pub rust_path: String,
    pub note: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Not looked at.
    Todo,
    /// Behaviour is in `rust_path`; the note names the test that proves it.
    Ported,
    /// A copy of the function whose address is the note.
    Merged,
    /// Rust makes it by itself.
    Generated,
    /// Replaced by the crate in the note.
    Crate,
    /// Not needed; the note says why.
    Dropped,
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(match self {
            Self::Todo => "todo",
            Self::Ported => "ported",
            Self::Merged => "merged",
            Self::Generated => "generated",
            Self::Crate => "crate",
            Self::Dropped => "dropped",
        })
    }
}

/// Rows that were `ported` before the ledger asked for a proof. Lower this when some get one; never raise it.
const WITHOUT_PROOF: usize = 1791;

/// How the note of a `ported` row starts if no test was possible. The reason follows.
const UNTESTED: &str = "untested: ";

/// All rows by the name of their file.
type Ledger = BTreeMap<String, Vec<Row>>;

fn folder() -> PathBuf {
    crate::root().join("ledger")
}

fn read() -> Result<Ledger> {
    let mut ledger = Ledger::new();
    for entry in fs::read_dir(folder())? {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "csv") {
            continue;
        }
        let subsystem = path.file_stem().context("a CSV file has a name")?.to_string_lossy().into_owned();
        let rows = csv::Reader::from_path(&path)?
            .deserialize()
            .collect::<Result<_, _>>()
            .with_context(|| path.display().to_string())?;
        ledger.insert(subsystem, rows);
    }
    Ok(ledger)
}

/// The row of one function.
pub fn find(address: Address) -> Result<Option<Row>> {
    let address = address.to_string();
    Ok(read()?.into_values().flatten().find(|row| row.address == address))
}

/// The subsystem of every function in the source.
fn functions() -> Result<HashMap<String, String>> {
    let mut functions = HashMap::new();
    for unit in reference::units()? {
        let subsystem = unit.subsystem();
        functions.extend(unit.functions.iter().map(|function| (function.address.to_string(), subsystem.clone())));
    }
    Ok(functions)
}

/// Gives each function that has no row yet one with the status `todo`.
pub fn add_missing() -> Result<()> {
    let mut ledger = read()?;
    let mut missing = functions()?;
    for row in ledger.values().flatten() {
        missing.remove(&row.address);
    }
    println!("adding {} rows", missing.len());
    let mut changed: Vec<String> = missing.values().cloned().collect();
    changed.sort();
    changed.dedup();
    for (address, subsystem) in missing {
        let row = Row { address, status: Status::Todo, rust_path: String::new(), note: String::new() };
        ledger.entry(subsystem).or_default().push(row);
    }
    for subsystem in changed {
        let rows = ledger.get_mut(&subsystem).context("rows were just added")?;
        rows.sort_by(|a, b| a.address.cmp(&b.address));
        write(&subsystem, rows)?;
    }
    Ok(())
}

/// Records what became of functions. Each line of `marks` has a status, a text and addresses, with tabs
/// between the three. The text is the `rust_path` of what is generated, the `rust_path`, a space and the proof
/// of what is ported, and otherwise the note.
pub fn mark(marks: &str) -> Result<()> {
    let functions = functions()?;
    let mut paths = RustPaths::default();
    let mut new = BTreeMap::new();
    for line in marks.lines().filter(|line| !line.is_empty()) {
        let [status, text, addresses] = line.splitn(3, '\t').collect::<Vec<_>>()[..] else {
            bail!("not three columns: {line}")
        };
        let status = Status::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(status))?;
        let (rust_path, note) = match status {
            Status::Ported => {
                text.split_once(' ').context("the rust_path must be followed by a space and the proof")?
            }
            Status::Generated => (text, ""),
            _ => ("", text),
        };
        for address in addresses.split_whitespace() {
            let row =
                Row { address: address.to_owned(), status, rust_path: rust_path.to_owned(), note: note.to_owned() };
            check_row(&row, &functions, &mut paths)?;
            new.insert(address, row);
        }
    }
    let count = new.len();
    for (file, mut rows) in read()? {
        let mut changed = false;
        for row in &mut rows {
            if let Some(new) = new.remove(row.address.as_str()) {
                *row = new;
                changed = true;
            }
        }
        if changed {
            write(&file, &rows)?;
        }
    }
    if let Some(address) = new.keys().next() {
        bail!("{address} is not in the ledger");
    }
    println!("marked {count} functions");
    Ok(())
}

fn write(subsystem: &str, rows: &[Row]) -> Result<()> {
    let mut file = csv::Writer::from_path(folder().join(format!("{subsystem}.csv")))?;
    for row in rows {
        file.serialize(row)?;
    }
    Ok(file.flush()?)
}

/// Checks that every function has exactly one row that holds together, and prints progress.
pub fn check(out: &mut impl Write) -> Result<()> {
    let ledger = read()?;
    let functions = functions()?;
    let mut problems = Vec::new();
    let mut seen: HashMap<&str, &str> = HashMap::new();
    let mut paths = RustPaths::default();
    for (file, rows) in &ledger {
        for row in rows {
            let address = row.address.as_str();
            if let Some(other) = seen.insert(address, file) {
                problems.push(format!("{address} has rows in {other} and {file}"));
            }
            match functions.get(address) {
                None => problems.push(format!("{address} in {file} is not a function of the source")),
                Some(subsystem) if subsystem != file => {
                    problems.push(format!("{address} is in {file} and belongs in {subsystem}"));
                }
                Some(_) => {}
            }
            if let Err(problem) = check_row(row, &functions, &mut paths) {
                problems.push(format!("{address} in {file}: {problem:#}"));
            }
        }
    }
    let without_proof =
        ledger.values().flatten().filter(|row| row.status == Status::Ported && row.note.is_empty()).count();
    if without_proof > WITHOUT_PROOF {
        problems.push(format!("{without_proof} ported functions name no test; only the {WITHOUT_PROOF} old ones may"));
    }
    let missing = functions.keys().filter(|address| !seen.contains_key(address.as_str())).count();
    if missing > 0 {
        problems.push(format!("{missing} functions have no row; `cargo xtask ledger --add-missing` adds them"));
    }

    print_progress(out, &ledger)?;
    for problem in problems.iter().take(50) {
        writeln!(out, "{problem}")?;
    }
    if !problems.is_empty() {
        bail!("{} problems in the ledger", problems.len());
    }
    Ok(())
}

fn check_row(row: &Row, functions: &HashMap<String, String>, paths: &mut RustPaths) -> Result<()> {
    match row.status {
        Status::Ported => {
            paths.check(&row.rust_path)?;
            // `check` counts the old rows that have none.
            if !row.note.is_empty() {
                check_proof(&row.note)?;
            }
        }
        Status::Merged if !functions.contains_key(&row.note) => {
            bail!("the note must be the address of the function it is a copy of");
        }
        Status::Crate | Status::Dropped if row.note.is_empty() => bail!("the note must say what replaced it, or why"),
        _ if !row.rust_path.is_empty() => paths.check(&row.rust_path)?,
        _ => {}
    }
    Ok(())
}

/// Checks that `proof` names a test, such as `crates/f4-oracle/tests/maths.rs::angles_of_rotations`, or says
/// `untested:` and why.
fn check_proof(proof: &str) -> Result<()> {
    if let Some(reason) = proof.strip_prefix(UNTESTED) {
        if reason.trim().is_empty() {
            bail!("`{UNTESTED}` needs a reason");
        }
        return Ok(());
    }
    let (file, test) = proof
        .split_once("::")
        .filter(|(file, _)| file.starts_with("crates/"))
        .with_context(|| format!("the proof must be `crates/<file>.rs::<test>` or `{UNTESTED}<why>`, not `{proof}`"))?;
    let text = fs::read_to_string(crate::root().join(file)).with_context(|| format!("proof {proof}"))?;
    if !text.contains(&format!("fn {test}(")) {
        bail!("{file} has no test {test}");
    }
    Ok(())
}

fn print_progress(out: &mut impl Write, ledger: &Ledger) -> io::Result<()> {
    const STATUSES: [Status; 6] =
        [Status::Todo, Status::Ported, Status::Merged, Status::Generated, Status::Crate, Status::Dropped];

    let titles: String = STATUSES.iter().map(|status| format!("{status:>10}")).collect();
    writeln!(out, "{:<28}{:>10}{titles}", "subsystem", "functions")?;
    let all: Vec<&Row> = ledger.values().flatten().collect();
    let subsystems = ledger.iter().map(|(name, rows)| (name.as_str(), rows.iter().collect()));
    for (name, rows) in subsystems.chain([("all", all)]) {
        let columns: String = STATUSES
            .iter()
            .map(|status| format!("{:>10}", rows.iter().filter(|row| row.status == *status).count()))
            .collect();
        writeln!(out, "{name:<28}{:>10}{columns}", rows.len())?;
    }
    Ok(())
}

/// Checks paths such as `f4_core::formulas::combat::TargetScoring::initial_score` against the code.
#[derive(Default)]
struct RustPaths {
    /// Items of each file that was looked at: `function`, `Type` or `Type::member`.
    items: HashMap<PathBuf, Vec<String>>,
}

impl RustPaths {
    fn check(&mut self, path: &str) -> Result<()> {
        let mut parts = path.split("::").peekable();
        let package = parts.next().filter(|name| !name.is_empty()).context("rust_path is missing")?;
        let mut module = crate::root().join("crates").join(package.replace('_', "-")).join("src");
        let mut file = module.join("lib.rs");
        while let Some(part) = parts.peek() {
            let inner = module.join(part);
            let candidates = [inner.with_extension("rs"), inner.join("mod.rs")];
            let Some(found) = candidates.into_iter().find(|file| file.is_file()) else { break };
            (module, file) = (inner, found);
            parts.next();
        }
        let item = parts.collect::<Vec<_>>().join("::");
        if !self.items.contains_key(&file) {
            let items = items_of(&file).with_context(|| format!("rust_path {path}"))?;
            self.items.insert(file.clone(), items);
        }
        if !item.is_empty() && !self.items[&file].contains(&item) {
            bail!("rust_path {path} does not exist");
        }
        Ok(())
    }
}

fn items_of(file: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(file).with_context(|| file.display().to_string())?;
    let mut names = Vec::new();
    collect("", &syn::parse_file(&text)?.items, &mut names);
    Ok(names)
}

/// Adds the names of `items`, with those of members and inline modules, to `names`.
fn collect(prefix: &str, items: &[Item], names: &mut Vec<String>) {
    for item in items {
        let name = match item {
            Item::Const(item) => &item.ident,
            Item::Enum(item) => &item.ident,
            Item::Fn(item) => &item.sig.ident,
            Item::Static(item) => &item.ident,
            Item::Struct(item) => &item.ident,
            Item::Type(item) => &item.ident,
            Item::Trait(item) => {
                for member in &item.items {
                    if let syn::TraitItem::Fn(function) = member {
                        names.push(format!("{prefix}{}::{}", item.ident, function.sig.ident));
                    }
                }
                &item.ident
            }
            Item::Mod(item) => {
                let inner = item.content.as_ref().map_or(&[][..], |(_, items)| items);
                collect(&format!("{prefix}{}::", item.ident), inner, names);
                &item.ident
            }
            Item::Impl(item) => {
                let Type::Path(of) = &*item.self_ty else { continue };
                let Some(of) = of.path.segments.last() else { continue };
                for member in &item.items {
                    let member = match member {
                        syn::ImplItem::Fn(function) => &function.sig.ident,
                        syn::ImplItem::Const(constant) => &constant.ident,
                        _ => continue,
                    };
                    names.push(format!("{prefix}{}::{member}", of.ident));
                }
                continue;
            }
            // Some macros take ordinary items and add to them.
            Item::Macro(item) => {
                if let Ok(inner) = item.mac.parse_body::<syn::File>() {
                    collect(prefix, &inner.items, names);
                }
                continue;
            }
            _ => continue,
        };
        names.push(format!("{prefix}{name}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proof_is_a_test_or_a_reason() {
        for proof in ["crates/f4-oracle/tests/maths.rs::angles_of_rotations", "untested: needs a graphics card"] {
            check_proof(proof).unwrap();
        }
        for proof in [
            "",
            "untested: ",
            "angles_of_rotations",
            "crates/f4-oracle/tests/maths.rs",
            "crates/f4-oracle/tests/maths.rs::no_such_test",
            "crates/no_such_file.rs::angles_of_rotations",
        ] {
            assert!(check_proof(proof).is_err(), "{proof}");
        }
    }
}
