//! `cargo xtask class`: all definitions of a C++ class, merged by offset.
//!
//! Clang works out the layouts, for the Windows target and from the unmodified source. It keeps
//! going after errors, so most files give their classes although few would compile this way.
//! Offsets can be wrong where a class holds a container of the C++ standard library by value,
//! because the library underneath is the Linux one.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::LazyLock,
};

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use regex::Regex;
use walkdir::WalkDir;

use crate::reference;

/// How many copies of Clang run at once. Each takes about 150 MB.
const JOBS: usize = 16;

/// Different files, to count them.
type Files<'a> = BTreeSet<&'a Path>;

/// Names, or types, by the files that use them.
type Uses<'a> = BTreeMap<&'a str, Files<'a>>;

/// A member of the class, or bytes that a definition gives no meaning to.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Member {
    offset: u64,
    /// `None` when Clang's output does not tell.
    size: Option<u64>,
    type_name: String,
    name: String,
}

/// One way in which the source lays the class out.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Layout {
    size: u64,
    bases: Vec<(u64, String)>,
    members: Vec<Member>,
}

/// Prints the merged layout of the class called `name`, with at most `limit` variants of each part.
pub fn run(out: &mut impl Write, name: &str, limit: usize) -> Result<()> {
    let files = files_defining(name)?;
    if files.is_empty() {
        bail!("no definition of {name} in the source");
    }
    let clang = Clang::new()?;
    let pool = rayon::ThreadPoolBuilder::new().num_threads(JOBS).build()?;
    let found: Vec<(PathBuf, Vec<Layout>)> = pool.install(|| {
        files.into_par_iter().map(|file| Ok((file.clone(), clang.layouts(&file, name)?))).collect::<Result<_>>()
    })?;

    let mut layouts: BTreeMap<Layout, Files> = BTreeMap::new();
    let mut unread = Vec::new();
    for (file, in_file) in &found {
        if in_file.is_empty() {
            unread.push(file.display().to_string());
        }
        for layout in in_file {
            layouts.entry(layout.clone()).or_default().insert(file);
        }
    }
    writeln!(out, "{name}: {} files define it, in {} different ways", found.len(), layouts.len())?;
    if !unread.is_empty() {
        let first: Vec<_> = unread.iter().take(5).map(String::as_str).collect();
        writeln!(out, "Clang gives no layout for {} of them, such as {}", unread.len(), first.join(", "))?;
    }
    warn_about_vtable_pointer(out, name)?;
    print_sizes(out, &layouts, limit)?;
    print_bases(out, &layouts, limit)?;
    Ok(print_members(out, &layouts, limit)?)
}

/// Files with a definition of the class, as paths within the decompilation.
fn files_defining(name: &str) -> Result<Vec<PathBuf>> {
    let definition = Regex::new(&format!(
        r"\b(?:class|struct|union)\s+(?:(?:alignas|__declspec)\s*\([^{{}};]*?\)\s*)*(?:\w+::)*{}\b\s*(?:<[^;{{}}]*>\s*)?(?:final\s*)?(?::[^;{{}}]*)?\{{",
        regex::escape(name)
    ))?;
    let folder = reference::folder();
    let paths: Vec<PathBuf> = ["include", "src"]
        .iter()
        .flat_map(|part| WalkDir::new(folder.join(part)))
        .filter_map(|entry| entry.map(|entry| entry.file_type().is_file().then(|| entry.into_path())).transpose())
        .collect::<Result<_, _>>()?;
    let mut files = paths
        .par_iter()
        .filter_map(|path| {
            let text = match fs::read(path) {
                Ok(text) => text,
                Err(error) => return Some(Err(error.into())),
            };
            let defines = definition.is_match(&String::from_utf8_lossy(&text));
            defines.then(|| Ok(path.strip_prefix(&folder)?.to_owned()))
        })
        .collect::<Result<Vec<_>>>()?;
    files.sort();
    Ok(files)
}

/// Clang with the options that make it lay classes out as on Windows.
struct Clang {
    system_headers: Vec<String>,
    /// Folder of empty files that stand in for headers this machine does not have.
    missing_headers: PathBuf,
    /// Additional include folders of the few files that have them.
    include: HashMap<PathBuf, Vec<String>>,
}

impl Clang {
    fn new() -> Result<Self> {
        let output = Command::new(crate::CLANG)
            .args(["-xc++", "-E", "-v", "/dev/null"])
            .output()
            .context("clang-21 is needed to read class layouts")?;
        let text = String::from_utf8_lossy(&output.stderr).into_owned();
        // Clang adds its own headers by itself, after those listed here.
        let system_headers = text
            .lines()
            .skip_while(|line| !line.starts_with("#include <...>"))
            .skip(1)
            .take_while(|line| line.starts_with(' '))
            .map(|line| line.trim().to_owned())
            .filter(|folder| !folder.contains("/clang/"))
            .collect();
        let include = reference::units()?
            .into_iter()
            .filter(|unit| !unit.include.is_empty())
            .map(|unit| (unit.source.into(), unit.include))
            .collect();
        let missing_headers = crate::root().join("target/xtask/missing-headers");
        fs::create_dir_all(&missing_headers)?;
        Ok(Self { system_headers, missing_headers, include })
    }

    /// The different layouts of the class `name` that `file` leads to.
    fn layouts(&self, file: &Path, name: &str) -> Result<Vec<Layout>> {
        // Without function bodies Clang takes half the time, and nearly all classes are outside them.
        let layouts = parse(&self.dump(file, &["-Xclang", "-skip-function-bodies"])?, name);
        if layouts.is_empty() { Ok(parse(&self.dump(file, &[])?, name)) } else { Ok(layouts) }
    }

    /// Clang's description of all classes that `file` leads to.
    fn dump(&self, file: &Path, options: &[&str]) -> Result<String> {
        static MISSING: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"fatal error: '(.+?)' file not found").expect("valid pattern"));

        let folder = reference::folder();
        let ours = crate::root().join("xtask/headers");
        let mut command = Command::new(crate::CLANG);
        command
            .current_dir(&folder)
            .args(["--target=x86_64-pc-windows-msvc", "-fsyntax-only", "-xc++", "-std=c++14", "-msse4.1", "-w"])
            .args(["-fms-extensions", "-fms-compatibility", "-fmsc-version=1700", "-ferror-limit=0"])
            .args(["-Wno-c++11-narrowing", "-Xclang", "-fno-access-control"])
            .args(["-Xclang", "-fdump-record-layouts-complete"])
            .args(options)
            .arg("-include")
            .arg(ours.join("prelude.h"))
            .arg("-isystem")
            .arg(ours);
        for headers in &self.system_headers {
            command.args(["-isystem", headers]);
        }
        command.arg("-idirafter").arg(&self.missing_headers).arg("-Iinclude");
        for extra in self.include.get(file).into_iter().flatten() {
            command.arg(format!("-I{extra}"));
        }
        command.arg("-I").arg(file.parent().unwrap_or(Path::new("."))).arg(file);

        // A header that is not there ends the run, so give Clang an empty one and try again.
        loop {
            let output = command.output()?;
            let errors = String::from_utf8_lossy(&output.stderr);
            let Some(header) = MISSING.captures(&errors).map(|found| self.missing_headers.join(&found[1])) else {
                return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
            };
            if header.exists() {
                bail!("{}: Clang does not find {}", file.display(), header.display());
            }
            fs::create_dir_all(header.parent().context("a header has a folder")?)?;
            fs::write(header, "")?;
        }
    }
}

/// Reads the layouts of the class `name` from Clang's dump of all classes.
fn parse(dump: &str, name: &str) -> Vec<Layout> {
    let blocks: Vec<&str> = dump.split("*** Dumping AST Record Layout").skip(1).collect();
    let sizes: HashMap<&str, u64> = blocks.iter().filter_map(|block| Some((title(block)?, size_of(block)?))).collect();
    let mut layouts: Vec<Layout> = blocks
        .iter()
        .filter(|block| title(block).is_some_and(|title| is_named(title, name)))
        .filter_map(|block| layout(block, &sizes))
        .collect();
    layouts.sort();
    layouts.dedup();
    layouts
}

/// The class a block of the dump describes, such as `ns_Actor_Update::Actor`.
fn title(block: &str) -> Option<&str> {
    let (_, class) = block.lines().find(|line| !line.trim().is_empty())?.split_once(" | ")?;
    Some(without_keyword(class.trim().trim_end_matches(" (empty)")))
}

fn size_of(block: &str) -> Option<u64> {
    block.split_once("[sizeof=")?.1.split(',').next()?.parse().ok()
}

fn without_keyword(type_name: &str) -> &str {
    ["class ", "struct ", "union ", "enum "]
        .iter()
        .find_map(|keyword| type_name.strip_prefix(keyword))
        .unwrap_or(type_name)
}

/// Whether the last part of a qualified class name is `name`, with or without template arguments.
fn is_named(title: &str, name: &str) -> bool {
    let plain = title.split('<').next().unwrap_or(title);
    plain == name || plain.strip_suffix(name).is_some_and(|scope| scope.ends_with("::"))
}

fn layout(block: &str, sizes: &HashMap<&str, u64>) -> Option<Layout> {
    let mut bases = Vec::new();
    let mut members = Vec::new();
    // Members of a member are listed below it, further to the right. They belong to its own class.
    let mut inside_member: Option<usize> = None;
    for line in block.lines().filter(|line| !line.trim().is_empty()).skip(1) {
        let Some((place, text)) = line.split_once(" | ") else { continue };
        let Ok(offset) = place.trim().split(':').next().unwrap_or_default().parse() else { continue };
        let depth = text.len() - text.trim_start().len();
        if inside_member.is_some_and(|member| depth > member) {
            continue;
        }
        inside_member = None;
        let text = text.trim().trim_end_matches(" (empty)");
        if let Some(base) = text.strip_suffix(" base)").and_then(|text| text.rsplit_once(" (")) {
            bases.push((offset, tidy_type(base.0)));
        } else if let Some(base) = text.strip_suffix(" (base)") {
            bases.push((offset, tidy_type(base)));
        } else if text.starts_with('(') {
            // the pointer to the vtable
        } else if text.contains("(anonymous") || text.contains("(unnamed") {
            // The members of an unnamed struct or union are members of the class around it, unless
            // the struct is the type of a named member.
            if !text.ends_with(')') {
                inside_member = Some(depth);
            }
        } else if let Some((type_name, member)) = text.rsplit_once(' ') {
            inside_member = Some(depth);
            let size = size_of_type(type_name, sizes);
            members.push(Member { offset, size, type_name: tidy_type(type_name), name: member.to_owned() });
        }
    }
    Some(Layout { size: size_of(block)?, bases, members })
}

/// A type name without what differs between copies of the same type.
fn tidy_type(type_name: &str) -> String {
    static NOISE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bns_\w+::|\b(?:class|struct|union|enum|const) ").expect("valid pattern"));

    let plain = NOISE.replace_all(type_name.trim(), "");
    let (element, array) = plain.find('[').map_or((&*plain, ""), |at| plain.split_at(at));
    let element = match element {
        "uint8_t" | "UInt8" | "BYTE" => "unsigned char",
        "int8_t" => "signed char",
        "uint16_t" | "UInt16" | "WORD" => "unsigned short",
        "int16_t" => "short",
        "uint32_t" | "UInt32" | "DWORD" | "unsigned long" => "unsigned int",
        "int32_t" | "long" => "int",
        "uint64_t" | "UInt64" | "size_t" | "uintptr_t" | "unsigned __int64" => "unsigned long long",
        "int64_t" | "intptr_t" | "ptrdiff_t" | "__int64" => "long long",
        other => other,
    };
    format!("{element}{array}")
}

fn size_of_type(type_name: &str, sizes: &HashMap<&str, u64>) -> Option<u64> {
    let (element, array) = type_name.find('[').map_or((type_name, ""), |at| type_name.split_at(at));
    let count = array
        .split(['[', ']'])
        .filter(|length| !length.is_empty())
        .try_fold(1, |count: u64, length| count.checked_mul(length.parse().ok()?))?;
    let element = element.trim();
    let one = if element.ends_with(['*', '&']) {
        8
    } else if let Some(size) = sizes.get(without_keyword(element)) {
        *size
    } else {
        match tidy_type(element).as_str() {
            "bool" | "char" | "signed char" | "unsigned char" => 1,
            "short" | "unsigned short" | "wchar_t" => 2,
            "int" | "unsigned int" | "float" => 4,
            "long long" | "unsigned long long" | "double" => 8,
            "__m128" | "__m128i" | "__m128d" => 16,
            _ => return None,
        }
    };
    one.checked_mul(count)
}

impl Member {
    /// Whether this only fills space: a run of bytes nearly always means "not known".
    fn is_filler(&self) -> bool {
        static PADDING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z]{0,2}_*pad").expect("valid pattern"));

        let element = self.type_name.split('[').next().unwrap_or_default();
        let bytes = matches!(element, "char" | "unsigned char" | "signed char") && self.type_name.contains('[');
        bytes || self.type_name.contains("aligned_storage") || PADDING.is_match(&self.name)
    }

    fn end(&self) -> u64 {
        self.offset + self.size.unwrap_or(1)
    }
}

/// `build.py` corrects some classes that Clang lays out differently. This tool does not.
fn warn_about_vtable_pointer(out: &mut impl Write, name: &str) -> Result<()> {
    let listed: BTreeMap<String, Vec<String>> = reference::list("layouts.json")?;
    if listed.values().flatten().any(|class| is_named(class, name)) {
        writeln!(out, "caution: clang/layouts.json lists it. Offsets after the vtable pointer may be 8 too high")?;
    }
    Ok(())
}

/// The most used first, with the number of files, and how many more there are.
fn most_used<K: Ord + Copy>(uses: &BTreeMap<K, Files>, limit: usize) -> (Vec<(K, usize)>, usize) {
    let mut counts: Vec<(K, usize)> = uses.iter().map(|(key, files)| (*key, files.len())).collect();
    counts.sort_by_key(|&(key, files)| (std::cmp::Reverse(files), key));
    let more = counts.len().saturating_sub(limit);
    counts.truncate(limit);
    (counts, more)
}

fn list_names(names: &Uses, limit: usize) -> String {
    let (names, more) = most_used(names, limit);
    let names: Vec<String> = names.iter().map(|(name, files)| format!("{name} ({files})")).collect();
    names.join(", ") + if more > 0 { ", ..." } else { "" }
}

fn print_sizes(out: &mut impl Write, layouts: &BTreeMap<Layout, Files>, limit: usize) -> io::Result<()> {
    let mut sizes: BTreeMap<u64, Files> = BTreeMap::new();
    for (layout, files) in layouts {
        sizes.entry(layout.size).or_default().extend(files);
    }
    let (sizes, more) = most_used(&sizes, limit);
    let sizes: Vec<String> = sizes.iter().map(|(size, files)| format!("{size:#x} ({files})")).collect();
    let more = if more > 0 { format!(", and {more} others (--all)") } else { String::new() };
    writeln!(out, "size, with the number of files: {}{more}", sizes.join(", "))
}

fn print_bases(out: &mut impl Write, layouts: &BTreeMap<Layout, Files>, limit: usize) -> io::Result<()> {
    let mut bases: BTreeMap<u64, Uses> = BTreeMap::new();
    for (layout, files) in layouts {
        for (offset, base) in &layout.bases {
            bases.entry(*offset).or_default().entry(base).or_default().extend(files);
        }
    }
    if !bases.is_empty() {
        writeln!(out, "\nbases and their bases: offset, types (files)")?;
    }
    for (offset, types) in &bases {
        writeln!(out, "  {offset:#06x}  {}", list_names(types, limit))?;
    }
    Ok(())
}

/// Prints each offset with the types and names it was given. `!` marks offsets where definitions
/// disagree about the type, or where a member starts inside another one.
fn print_members(out: &mut impl Write, layouts: &BTreeMap<Layout, Files>, limit: usize) -> io::Result<()> {
    #[derive(Default)]
    struct Variant<'a> {
        names: Uses<'a>,
        files: Files<'a>,
    }

    let mut known: BTreeMap<u64, BTreeMap<(&str, Option<u64>), Variant>> = BTreeMap::new();
    let mut fillers: BTreeMap<(u64, u64), Uses> = BTreeMap::new();
    for (layout, files) in layouts {
        for member in &layout.members {
            if member.is_filler() {
                let names = fillers.entry((member.offset, member.end())).or_default();
                names.entry(&member.name).or_default().extend(files);
            } else {
                let types = known.entry(member.offset).or_default();
                let variant = types.entry((&member.type_name, member.size)).or_default();
                variant.names.entry(&member.name).or_default().extend(files);
                variant.files.extend(files);
            }
        }
    }

    writeln!(out, "\nmembers: offset, size, type, names (files); `!` marks a conflict")?;
    let mut reached = 0;
    for (offset, types) in &known {
        let conflict = if types.len() > 1 || *offset < reached { '!' } else { ' ' };
        let files = types.iter().map(|(of_type, variant)| (*of_type, variant.files.clone())).collect();
        let (most, more) = most_used(&files, limit);
        for (of_type, _) in &most {
            let (type_name, size) = of_type;
            let size = size.map_or("?".to_owned(), |size| format!("{size:#x}"));
            let names = list_names(&types[of_type].names, limit);
            writeln!(out, "{conflict} {offset:#06x}  {size:>5}  {type_name}  {names}")?;
        }
        if more > 0 {
            writeln!(out, "{conflict} {offset:#06x}         ... and {more} other types (--all)")?;
        }
        // The type most definitions agree on decides how far the member reaches, not the widest guess.
        let usual = most.first().and_then(|((_, size), _)| *size).unwrap_or(1);
        reached = reached.max(offset + usual);
    }

    fillers.retain(|(start, end), _| known.range(start..end).next().is_none());
    if !fillers.is_empty() {
        writeln!(out, "\nruns of bytes in which no definition names a member")?;
    }
    for ((start, end), names) in &fillers {
        writeln!(out, "  {start:#06x}..{end:#06x}  {}", list_names(names, limit))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = "
*** Dumping AST Record Layout
         0 | class ns_Test::Owner
         0 |   (Owner vftable pointer)
           | [sizeof=8, align=8,
           |  nvsize=8, nvalign=8]

*** Dumping AST Record Layout
         0 | struct Point
         0 |   float x
         4 |   float y
           | [sizeof=8, align=4,
           |  nvsize=8, nvalign=4]

*** Dumping AST Record Layout
         0 | class ns_Test::Thing
         0 |   class ns_Test::Owner (primary base)
         0 |     (Owner vftable pointer)
         8 |   struct Point position
         8 |     float x
        12 |     float y
        16 |   union ns_Test::Thing::(anonymous at a.cpp:1:1) 
        16 |     uint32_t bits
        16 |     float value
        20 |   unsigned char[4] pad14
        24 |   class ns_Test::Owner * owner
           | [sizeof=32, align=8,
           |  nvsize=32, nvalign=8]
";

    #[test]
    fn reads_a_layout() {
        let layouts = parse(DUMP, "Thing");
        let [layout] = &layouts[..] else { panic!("one layout, not {}", layouts.len()) };
        let members: Vec<_> =
            layout.members.iter().map(|m| (m.offset, m.size, m.type_name.as_str(), m.name.as_str())).collect();

        assert_eq!(layout.size, 32);
        assert_eq!(layout.bases, [(0, "Owner".to_owned())]);
        assert_eq!(
            members,
            [
                (8, Some(8), "Point", "position"),
                (16, Some(4), "unsigned int", "bits"),
                (16, Some(4), "float", "value"),
                (20, Some(4), "unsigned char[4]", "pad14"),
                (24, Some(8), "Owner *", "owner"),
            ]
        );
        assert!(layout.members[3].is_filler());
    }
}
