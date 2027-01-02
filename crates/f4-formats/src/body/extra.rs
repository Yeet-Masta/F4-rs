//! Questions about the bones of segments that nothing in the game asks, but plugins may.

use super::SegmentBones;

impl SegmentBones {
    /// Whether no segment is [disabled](Self::DISABLED).
    pub fn all_are_enabled(&self) -> bool {
        [&self.base].into_iter().chain(self.others.values()).all(|bone| !bone.eq_ignore_ascii_case(Self::DISABLED))
    }

    /// The file with the bones of a mesh: beside it, from the folder `Meshes` on.
    pub fn file_of(mesh: &str) -> String {
        const FOLDER: &str = r"meshes\";
        let name_start = mesh.rfind(['\\', '/']).map_or(0, |slash| slash + 1);
        let end = mesh[name_start..].rfind('.').map_or(mesh.len(), |dot| name_start + dot);
        let mesh = &mesh[..end];
        match mesh.to_ascii_lowercase().find(FOLDER) {
            Some(folder) => format!("{}.ssf", &mesh[folder..]),
            None => format!("{FOLDER}{mesh}.ssf"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_beside_meshes() {
        let files = [r"Data\Meshes\Dog.v1\Dog.nif", r"Dog\Dog", r"a.b\Dog.nif"].map(SegmentBones::file_of);
        assert_eq!(files, [r"Meshes\Dog.v1\Dog.ssf", r"meshes\Dog\Dog.ssf", r"meshes\a.b\Dog.ssf"]);
    }
}
