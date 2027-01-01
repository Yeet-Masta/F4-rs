//! Project tools. Run them as `cargo xtask <command>`.

mod class;
mod ledger;
mod oracle;
mod reference;
mod tidy;
mod where_is;

use std::{
    io::{self, BufWriter, ErrorKind, Write},
    path::Path,
};

use anyhow::{Result, bail};

/// The Clang that reads and builds the C++. Pinned, as class layouts and float results come from it.
const CLANG: &str = "clang-21";

const USAGE: &str = "\
usage: cargo xtask <command>

  where <address or name> [--all]   everything the decompilation knows about one address
  class <name> [--all]              all definitions of a C++ class, merged by offset
  oracle [<source file>...]         build C++ objects for tests; without files, those the tests need
  ledger [--add-missing]            check the ledger and print progress
  mark <status> <rust_path or note> <address>...
                                    record in the ledger what became of functions
  mark ported \"<rust_path> <proof>\" <address>...
                                    the proof is crates/<file>.rs::<test>, or untested: <why>
  mark -                            the same for many: lines with tabs between the three
  tidy                              find leftovers of decompilation in shipped crates, and
                                    files that do not belong in a public repository";

fn main() -> Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    match run(&mut out).and_then(|()| Ok(out.flush()?)) {
        // Whoever reads the output, such as `head`, has seen enough.
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) => Ok(()),
        result => result,
    }
}

fn run(out: &mut impl Write) -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["where", query] => where_is::run(out, query, 10),
        ["where", query, "--all"] => where_is::run(out, query, usize::MAX),
        ["class", name] => class::run(out, name, 6),
        ["class", name, "--all"] => class::run(out, name, usize::MAX),
        ["oracle", ref sources @ ..] => oracle::run(sources),
        ["ledger"] => ledger::check(out),
        ["ledger", "--add-missing"] => ledger::add_missing(),
        ["mark", "-"] => ledger::mark(&io::read_to_string(io::stdin())?),
        ["mark", status, text, ref addresses @ ..] => {
            ledger::mark(&format!("{status}\t{text}\t{}", addresses.join(" ")))
        }
        ["tidy"] => tidy::run(),
        _ => bail!("{USAGE}"),
    }
}

/// The root of this repository.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask is a folder of the repository")
}
