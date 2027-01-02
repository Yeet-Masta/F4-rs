//! Lists of files that belong together.

use f4_formats::{Result, reader::Reader};

use super::{
    GraphId,
    lines::{next, whole},
};

/// All files of a project, or of a graph that is added to one. A file in `AnimTextData\AnimationFileData`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileList {
    /// What it is a list for.
    pub owner: Owner,
    /// The files, by their paths. Those of a project start in its own folder, the others in `Meshes`.
    pub files: Vec<String>,
}

/// What a list of files is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// A project, by the name of its file without the extension.
    Project(String),
    /// A graph with its folders.
    Graph(GraphId),
}

impl FileList {
    /// Reads a list. `file` is its own name without the extension, which counts for old files that do not say what they are
    /// for.
    ///
    /// # Errors
    ///
    /// If there are fewer files than the list says.
    pub fn read(file: &str, data: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(data);
        let version = whole(&next(&mut reader)?);
        let is_for_graph = version >= 2 && whole(&next(&mut reader)?) > 0;
        let owner = if version >= 3 { next(&mut reader)? } else { file.into() };
        let owner = if is_for_graph { Owner::Graph(GraphId::read(&owner)) } else { Owner::Project(owner.into_owned()) };
        let count = whole(&next(&mut reader)?);
        let mut files = Vec::new();
        for _ in 0..count {
            if reader.left() == 0 {
                return Err(reader.invalid(format!("only {} of {count} files", files.len())));
            }
            files.push(next(&mut reader)?.into_owned());
        }
        Ok(Self { owner, files })
    }

    /// The behavior graph with which a project starts.
    pub fn root_behavior(&self) -> Option<&str> {
        self.files.first().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::{FileList, GraphId, Owner};

    #[test]
    fn each_version_says_more_about_itself() {
        let files = vec![r"Behaviors\A.hkx".to_owned(), "B.hkx".to_owned()];
        let read = |text: &str| FileList::read("12", text.as_bytes()).unwrap();
        let old = read("1\n2\nBehaviors\\A.hkx\nB.hkx\n");
        assert_eq!(old, FileList { owner: Owner::Project("12".to_owned()), files: files.clone() });
        assert_eq!(old.root_behavior(), Some(r"Behaviors\A.hkx"));
        let graph = FileList { owner: Owner::Graph(GraphId(12)), files: files.clone() };
        assert_eq!(read("2\n1\n2\nBehaviors\\A.hkx\nB.hkx\n"), graph);
        let project = FileList { owner: Owner::Project("Dogmeat".to_owned()), files };
        assert_eq!(read("3\r\n0\r\nDogmeat\r\n2\r\nBehaviors\\A.hkx\r\nB.hkx\r\n\r\n"), project);
    }

    #[test]
    fn missing_files_are_an_error() {
        assert!(FileList::read("", b"3\n0\nDogmeat\n4000000000\nA.hkx\n").is_err());
    }
}
