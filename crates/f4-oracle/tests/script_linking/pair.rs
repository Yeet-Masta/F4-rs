//! The two machines side by side, as far as they link classes.

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_oracle::game::Game;
use f4_script::{
    Handle, LinkProblem, Machine, NoScript, Report, Surroundings,
    class::{FileProblem, read_script},
};

use super::original::{Files, Original};

/// Where the port gets its scripts.
struct Shelf {
    files: Files,
    /// Whether it refused a file for something that the original does not mind.
    is_stricter: bool,
}

impl Surroundings for Shelf {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        let script = read_script(class, self.files.get(&class.to_lowercase()).ok_or(NoScript::Missing)?);
        self.is_stricter |= matches!(script, Err(FileProblem::Other(_)));
        Ok(script?)
    }

    fn describe(&self, _: Option<Handle>) -> String {
        String::new()
    }

    fn is_kind(&self, _: Handle, _: Name) -> Option<bool> {
        None
    }
}

/// Both machines, which know the same scripts.
pub struct Pair<'a> {
    pub original: Original<'a>,
    pub machine: Machine,
    shelf: Shelf,
}

/// What both said when they linked a class.
#[derive(Debug)]
pub struct Linked {
    /// The class of the original, if it can be used.
    pub class: Option<usize>,
    /// In the order of the alphabet, as the original takes some of it from hash tables.
    pub log: Vec<String>,
    /// Whether only the port refuses the file, for something that the original does not mind. Nothing was compared then.
    pub is_stricter: bool,
}

impl<'a> Pair<'a> {
    pub fn new(game: &'a mut Game, files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        let files = Files::new(files.into_iter().map(|(name, data)| (name.to_lowercase(), data)).collect());
        let shelf = Shelf { files: Files::clone(&files), is_stricter: false };
        Self { original: Original::new(game, files), machine: Machine::default(), shelf }
    }

    /// Links a class with both, or says what differs.
    pub fn link(&mut self, class: &str) -> Result<Linked, String> {
        let found = self.original.class(class);
        let can_be_used = self.machine.link(&mut self.shelf, Name::new(class));
        if std::mem::take(&mut self.shelf.is_stricter) {
            _ = (self.original.log(), self.machine.take_log());
            return Ok(Linked { class: None, log: Vec::new(), is_stricter: true });
        }
        let log = self.compare_logs(class)?;
        if can_be_used == found.is_some() {
            Ok(Linked { class: found, log, is_stricter: false })
        } else {
            Err(format!("{class} can be used: ours {can_be_used}, theirs {}; {log:#?}", found.is_some()))
        }
    }

    /// Links a class with both. Gives what the original said about it and what the port said, in their order.
    pub fn link_in_order(&mut self, class: &str) -> [Vec<String>; 2] {
        self.original.class(class);
        self.machine.link(&mut self.shelf, Name::new(class));
        let theirs = self.original.log().into_iter().map(|(_, text)| text.to_lowercase()).collect();
        let ours = self.machine.take_log().iter().map(|report| report.text(|_| String::new()).to_lowercase()).collect();
        [theirs, ours]
    }

    /// Compares what both said since the last time, without its order.
    pub fn compare_logs(&mut self, what: &str) -> Result<Vec<String>, String> {
        let theirs = self.original.log().into_iter().map(|(_, text)| {
            // What is wrong with a file begins with its name.
            let text = text.to_lowercase();
            ["fatal", "error", "warning"]
                .iter()
                .find_map(|severity| Some(text.strip_prefix(&format!("made up : {severity}: "))?.to_owned()))
                .unwrap_or(text)
        });
        let mut theirs: Vec<_> = theirs.collect();
        let mut is_refused = false;
        let ours = self.machine.take_log().into_iter().map(|report| match report {
            Report::Link(LinkProblem::Broken { reason, .. }) => {
                is_refused = true;
                reason.to_lowercase()
            }
            report => report.text(|_| String::new()).to_lowercase(),
        });
        let mut ours: Vec<_> = ours.collect();
        if is_refused {
            // The original may have found something else before it, and goes on behind a broken getter.
            theirs.retain(|line| ours.contains(line));
        }
        ours.sort();
        theirs.sort();
        if ours == theirs { Ok(ours) } else { Err(format!("{what}: ours {ours:#?}, theirs {theirs:#?}")) }
    }
}

/// Fails if there are differences, and shows the first ones.
pub fn assert_same(differences: &[String]) {
    const SHOWN: usize = 12;
    let first = differences.iter().take(SHOWN).cloned().collect::<Vec<_>>().join("\n");
    assert!(differences.is_empty(), "{} differ:\n{first}", differences.len());
}
