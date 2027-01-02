//! The files that belong to a file with a behavior.

use f4_core::name::Name;
use f4_formats::{
    Error, Result,
    hkx::{Object, Packfile, Value},
    nif::{Block, Nif},
};

/// Where the skeleton and the animations of something are, as files below the folder `Meshes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// The folder of the project.
    folder: String,
    /// The file with the skeleton that animations move.
    pub skeleton: String,
}

impl Project {
    /// Finds the files of a project. `read` gives the contents of a file below `Meshes`.
    ///
    /// # Errors
    ///
    /// If a file cannot be read, or does not say where the next one is.
    pub fn load(path: &str, read: impl Fn(&str) -> Result<Vec<u8>>) -> Result<Self> {
        let path = path.trim_start_matches('\\');
        let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder).to_owned();
        let character = {
            let data = read(path)?;
            let file = Packfile::read(&data)?;
            let strings = the_only(&file, "hkbProjectStringData")?;
            let first = strings.get("characterFilenames").and_then(|files| files.as_list()?.get(0));
            beside(&folder, &text(strings, first)?)
        };
        let data = read(&character)?;
        let file = Packfile::read(&data)?;
        let strings = the_only(&file, "hkbCharacterStringData")?;
        let skeleton = beside(&folder, &text(strings, strings.get("rigName"))?);
        Ok(Self { folder, skeleton })
    }

    /// Where an animation can be, in the order in which one should look. The name can have folders before it.
    ///
    /// `folders` are those of a [`Body`](super::Body). Things only have a folder of their own.
    pub fn places_of<'a>(&'a self, animation: &'a str, folders: &'a [&str]) -> impl Iterator<Item = String> + 'a {
        let name = match animation.rsplit_once('.') {
            Some((stem, extension)) if extension.eq_ignore_ascii_case("hkx") => stem,
            _ => animation,
        };
        let own = [format!(r"{}\Animations\{name}.hkx", self.folder), format!("{name}.hkx")];
        own.into_iter().chain(folders.iter().map(move |folder| format!(r"{folder}\{name}.hkx")))
    }
}

/// The file that says how something in a mesh behaves, if there is one.
pub fn behavior_of(mesh: &Nif) -> Option<Name> {
    mesh.blocks.iter().find_map(|block| match block {
        Block::BSBehaviorGraphExtraData(graph) => Some(graph.file),
        _ => None,
    })
}

fn the_only<'a>(file: &'a Packfile, class: &str) -> Result<Object<'a>> {
    let found = file.objects().find(|object| object.class_name() == class);
    found.ok_or_else(|| Error::Invalid { position: 0, problem: format!("there is no {class}") })
}

fn text(object: Object, value: Option<Value>) -> Result<String> {
    match value {
        Some(Value::Text(Some(text))) if !text.is_empty() => Ok(text.into_owned()),
        _ => {
            let problem = format!("a {} does not name a file", object.class_name());
            Err(Error::Invalid { position: object.place(), problem })
        }
    }
}

/// A path that starts at a folder. Files name others as they were called before they were made for the game, when some
/// ended with `hkt`.
fn beside(folder: &str, path: &str) -> String {
    let mut folders: Vec<_> = folder.split('\\').filter(|folder| !folder.is_empty()).collect();
    for folder in path.split('\\') {
        if folder == ".." {
            folders.pop();
        } else {
            folders.push(folder);
        }
    }
    let path = folders.join(r"\");
    let stem = path.rsplit_once('.').map_or(&*path, |(stem, _)| stem);
    format!("{stem}.hkx")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_name_others_from_the_folder_of_the_project() {
        let folder = r"Actors\Dogmeat";
        assert_eq!(beside(folder, r"Characters\Dogmeat.hkt"), r"Actors\Dogmeat\Characters\Dogmeat.hkx");
        assert_eq!(beside(folder, r"..\Shared\rig.v2.HKX"), r"Actors\Shared\rig.v2.hkx");
        assert_eq!(beside("", "rig"), "rig.hkx");
    }

    #[test]
    fn animations_are_in_several_folders() {
        let project = Project { folder: r"Actors\Dogmeat".to_owned(), skeleton: String::new() };
        let places = |name| project.places_of(name, &[r"Actors\Dog\Animations"]).collect::<Vec<_>>();
        let expected = [r"Actors\Dogmeat\Animations\MT\Walk.hkx", r"MT\Walk.hkx", r"Actors\Dog\Animations\MT\Walk.hkx"];
        assert_eq!(places(r"MT\Walk"), expected);
        assert_eq!(places(r"MT\Walk.HKX"), expected);
        assert_eq!(places("Walk.1").last().unwrap(), r"Actors\Dog\Animations\Walk.1.hkx");
    }

    #[test]
    fn files_that_cannot_be_read_are_errors() {
        let missing = |_: &str| Err(Error::Invalid { position: 0, problem: "missing".to_owned() });
        assert!(Project::load(r"Actors\Dogmeat\Dogmeat.hkx", missing).is_err());
        assert!(Project::load(r"Actors\Dogmeat\Dogmeat.hkx", |_| Ok(vec![0; 100])).is_err());
    }
}
