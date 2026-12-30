//! What the decompilation says about itself: `build/units` and the lists in `clang/`.
//!
//! Everything is read anew on each run. That takes about as long as opening a prepared index
//! would, and cannot go stale.

use std::{
    collections::{BTreeMap, HashMap},
    fmt, fs,
    path::PathBuf,
    str::FromStr,
};

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::Value;

/// Address of a function or of data in the game's executable. It is the only reliable identity:
/// the same thing has different names in different files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Address(u64);

impl FromStr for Address {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let digits = text.strip_prefix("0x").context("an address starts with 0x")?;
        let address = u64::from_str_radix(digits, 16).with_context(|| format!("bad address {text}"))?;
        Ok(Self(address))
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

impl<'de> Deserialize<'de> for Address {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <&str>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}

/// One C++ file and what the build knows about it.
#[derive(Deserialize)]
pub struct Unit {
    /// Path within the decompilation, such as `src/bscore/BSCRC.cpp`.
    pub source: String,
    pub functions: Vec<Function>,
    /// The address behind each name the file refers to.
    pub symbols: HashMap<String, OneOrMany>,
    /// Additional include folders.
    #[serde(default)]
    pub include: Vec<String>,
}

#[derive(Deserialize)]
pub struct Function {
    pub address: Address,
    pub symbol: String,
    pub size: u32,
}

/// Most names stand for one address; a few string constants have several copies.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(Address),
    Many(Vec<Address>),
}

impl OneOrMany {
    pub fn addresses(&self) -> &[Address] {
        match self {
            Self::One(address) => std::slice::from_ref(address),
            Self::Many(addresses) => addresses,
        }
    }
}

impl Unit {
    /// The part of the game the file belongs to, which is also the name of its ledger file.
    pub fn subsystem(&self) -> String {
        /// Folders too broad to be one subsystem: their subfolders are.
        const SPLIT: [&str; 5] = ["game", "gamebryo", "Havok", "lib", "shared"];

        let mut folders = self.source.split('/').skip(1);
        let top = folders.next().unwrap_or_default();
        match folders.next() {
            Some(sub) if SPLIT.contains(&top) => format!("{top}-{sub}").replace(' ', "-"),
            _ => top.to_owned(),
        }
    }
}

/// Arguments and results that the C++ declarations leave out, from `clang/registers.json`.
#[derive(Deserialize)]
pub struct Registers {
    /// For each function, the argument positions it reads and how many bytes of each.
    pub needs: HashMap<String, Value>,
    /// For each caller, what it passes to the functions it calls.
    pub calls: HashMap<String, BTreeMap<String, Value>>,
    /// Functions whose result is read although they are declared without one.
    pub results: HashMap<String, Value>,
}

/// Folder of the decompilation.
pub fn folder() -> PathBuf {
    crate::root().join("reference/f4_decomp")
}

/// All C++ files, in the order of `build/units`.
pub fn units() -> Result<Vec<Unit>> {
    #[derive(Deserialize)]
    struct Shard {
        units: Vec<Unit>,
    }

    let folder = folder().join("build/units");
    let mut paths = fs::read_dir(&folder)
        .with_context(|| format!("{}: run `git submodule update --init`", folder.display()))?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    paths.sort();
    if paths.is_empty() {
        bail!("{} is empty", folder.display());
    }
    let shards = paths
        .par_iter()
        .map(|path| {
            let shard: Shard = serde_json::from_slice(&fs::read(path)?).with_context(|| path.display().to_string())?;
            Ok(shard.units)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(shards.into_iter().flatten().collect())
}

/// Reads one of the lists in `clang/`, which are all keyed by source file.
pub fn list<T: DeserializeOwned>(name: &str) -> Result<BTreeMap<String, T>> {
    let path = folder().join("clang").join(name);
    let text = fs::read(&path).with_context(|| path.display().to_string())?;
    serde_json::from_slice(&text).with_context(|| path.display().to_string())
}
