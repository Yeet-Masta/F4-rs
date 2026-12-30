//! `cargo xtask where`: everything the decompilation knows about one address.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
};

use anyhow::{Result, bail};
use serde_json::Value;

use crate::{
    ledger,
    reference::{self, Address, Registers, Unit},
};

/// The files that use a name, by name.
type Names<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

/// Prints what is known about `query`, an address or a name. A name that fits several addresses
/// prints those instead. `limit` caps the files and matches listed.
pub fn run(out: &mut impl Write, query: &str, limit: usize) -> Result<()> {
    let units = reference::units()?;
    if query.starts_with("0x") {
        return report(out, &units, query.parse()?, limit);
    }
    let matches = find(&units, query);
    match matches.len() {
        0 => bail!("no name matches {query}"),
        1 => report(out, &units, matches[0].0, limit),
        count => {
            writeln!(out, "{count} addresses match {query}:")?;
            for (address, name) in matches.iter().take(limit.max(40)) {
                writeln!(out, "  {address}  {name}")?;
            }
            if count > limit.max(40) {
                writeln!(out, "  ... (--all shows the rest)")?;
            }
            Ok(())
        }
    }
}

/// Addresses whose name is `query`, or, when there is none, whose name contains it.
fn find<'a>(units: &'a [Unit], query: &str) -> Vec<(Address, &'a str)> {
    let method = query.rsplit_once("::").map(|(class, method)| format!("?{method}@{class}@"));
    let flat = query.replace("::", "_");
    let lower = flat.to_lowercase();
    let is_exact = |name: &str| {
        name == query || identifier(name) == flat || method.as_ref().is_some_and(|start| name.starts_with(start))
    };

    let mut exact = BTreeMap::new();
    let mut partial = BTreeMap::new();
    for unit in units {
        let defined = unit.functions.iter().map(|function| (function.address, function.symbol.as_str()));
        let used = unit
            .symbols
            .iter()
            .flat_map(|(name, addresses)| addresses.addresses().iter().map(move |address| (*address, name.as_str())));
        for (address, name) in defined.chain(used) {
            if is_exact(name) {
                exact.entry(address).or_insert(name);
            } else if exact.is_empty() && identifier(name).to_lowercase().contains(&lower) {
                partial.entry(address).or_insert(name);
            }
        }
    }
    if exact.is_empty() { partial } else { exact }.into_iter().collect()
}

/// The name a person would use, from one decorated by Visual C++: `?Update@Actor@@...` is `Update`.
fn identifier(symbol: &str) -> &str {
    let Some(name) = symbol.strip_prefix('?') else { return symbol };
    let name = match name.strip_prefix('?') {
        // special members: `??0Actor@@` (constructor), `??_7Actor@@` (vtable), `??$Add@...` (template)
        Some(special) => special.strip_prefix('_').unwrap_or(special).get(1..).unwrap_or_default(),
        None => name,
    };
    name.split('@').next().unwrap_or(name)
}

fn report(out: &mut impl Write, units: &[Unit], address: Address, limit: usize) -> Result<()> {
    let mut names = Names::new();
    writeln!(out, "{address}")?;
    for unit in units {
        for function in unit.functions.iter().filter(|function| function.address == address) {
            writeln!(out, "  defined in {} ({} bytes)", location(unit, address)?, function.size)?;
            names.entry(&function.symbol).or_default().insert(&unit.source);
        }
        for (name, addresses) in &unit.symbols {
            if addresses.addresses().contains(&address) {
                names.entry(name).or_default().insert(&unit.source);
            }
        }
    }
    let row = ledger::find(address)?;
    if let Some(row) = &row {
        writeln!(out, "  ledger: {}", format!("{} {} {}", row.status, row.rust_path, row.note).trim_end())?;
    } else {
        writeln!(out, "  not a function of this source: data, an import or an unknown address")?;
    }

    writeln!(out, "\nnames ({})", names.len())?;
    for (name, files) in &names {
        writeln!(out, "  {name}")?;
        for file in files.iter().take(limit) {
            writeln!(out, "    {file}")?;
        }
        if files.len() > limit {
            writeln!(out, "    ... and {} more (--all)", files.len() - limit)?;
        }
    }
    let address = address.to_string();
    print_registers(out, &address, limit)?;
    print_lists(out, &address)
}

/// Prints a heading and its lines, or nothing when there are none.
fn section(out: &mut impl Write, heading: &str, lines: &[String]) -> io::Result<()> {
    if !lines.is_empty() {
        writeln!(out, "\n{heading}")?;
    }
    lines.iter().try_for_each(|line| writeln!(out, "  {line}"))
}

/// Path and line of a function, with its place in the original source where a comment gives it.
fn location(unit: &Unit, address: Address) -> Result<String> {
    let text = fs::read(reference::folder().join(&unit.source))?;
    let text = String::from_utf8_lossy(&text);
    let marker = format!("// @f4 {address}");
    let place =
        text.lines().enumerate().find_map(|(index, line)| Some((index + 1, line.strip_prefix(&marker)?.trim())));
    Ok(match place {
        Some((line, "")) => format!("{}:{line}", unit.source),
        Some((line, original)) => format!("{}:{line}, originally {original}", unit.source),
        None => unit.source.clone(),
    })
}

/// Arguments and results that declarations leave out.
fn print_registers(out: &mut impl Write, address: &str, limit: usize) -> Result<()> {
    let registers: BTreeMap<String, Registers> = reference::list("registers.json")?;
    // Several files can say the same about one function.
    let needs: BTreeSet<String> = registers
        .values()
        .filter_map(|file| file.needs.get(address))
        .map(|bytes| format!("reads arguments, with their size in bytes: {bytes}"))
        .collect();
    let results: BTreeSet<String> = registers
        .values()
        .filter_map(|file| file.results.get(address))
        .map(|value| format!("returns a value that callers read: {value}"))
        .collect();
    let passes = registers.values().filter_map(|file| file.calls.get(address)).flatten();
    let callers: Vec<String> = registers
        .values()
        .flat_map(|file| &file.calls)
        .filter_map(|(caller, calls)| Some(format!("gets from {caller}: {}", calls.get(address)?)))
        .collect();

    let mut lines: Vec<String> = needs.into_iter().chain(results).collect();
    lines.extend(passes.map(|(callee, values)| format!("passes to {callee}: {values}")));
    lines.extend(callers.iter().take(limit).cloned());
    if callers.len() > limit {
        lines.push(format!("... and {} more callers (--all)", callers.len() - limit));
    }
    let heading = "registers.json (positions count from 0; `f` is a float register, `in` is the caller's own argument)";
    Ok(section(out, heading, &lines)?)
}

/// Entries of the shorter lists.
fn print_lists(out: &mut impl Write, address: &str) -> Result<()> {
    let tables: BTreeMap<String, BTreeMap<String, Value>> = reference::list("tables.json")?;
    let calls: Vec<String> = tables.values().filter_map(|file| file.get(address)).map(Value::to_string).collect();
    section(out, "tables.json (what it passes in calls through a vtable, by offset in the table)", &calls)?;

    let names: BTreeMap<String, BTreeMap<String, String>> = reference::list("names.json")?;
    let names: Vec<String> = names
        .iter()
        .flat_map(|(file, names)| names.iter().map(move |(name, at)| (file, name, at)))
        .filter(|(_, _, at)| *at == address)
        .map(|(file, name, _)| format!("{name}  in {file}"))
        .collect();
    section(out, "names.json (names the build lists lack; an inline body of one may be a guess)", &names)?;

    let wide: BTreeMap<String, BTreeSet<String>> = reference::list("wide.json")?;
    if wide.values().any(|functions| functions.contains(address)) {
        let line = "declared to return a small type, but fills all of eax, and callers may read that";
        section(out, "wide.json", &[line.to_owned()])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::identifier;

    #[test]
    fn reads_decorated_names() {
        assert_eq!(identifier("?Update@Actor@@UEAAXM@Z"), "Update");
        assert_eq!(identifier("??0Actor@@QEAA@XZ"), "Actor");
        assert_eq!(identifier("??_7Actor@@6B@"), "Actor");
        assert_eq!(identifier("??$AddChild@VThing@@@Menu@@QEAAXXZ"), "AddChild");
        assert_eq!(identifier("inflate"), "inflate");
    }
}
