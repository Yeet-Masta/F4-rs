//! Small questions about heads that nothing in the game asks, but plugins may.

use f4_core::name::Name;
use f4_formats::face::FaceShape;

/// Whether a bone is another one, or the one for the skin there: `skin_bone_C_Nose` goes with `bone_C_Nose`.
pub fn is_bone_or_its_skin(bone: Name, of: Name) -> bool {
    let skin = || bone.split_at_checked("skin_".len());
    bone == of || skin().is_some_and(|(tag, rest)| tag.eq_ignore_ascii_case("skin_") && rest.eq_ignore_ascii_case(&of))
}

/// The mesh that has to be there for a file about a head: of the same name. Nothing for a name without an ending.
pub fn mesh_of(file: &str) -> Option<String> {
    Some(format!("{}.nif", file.rsplit_once('.')?.0))
}

/// What the changes of a face are called. The original has no room for more than this many.
pub fn names_of_changes(face: &FaceShape) -> impl Iterator<Item = &str> {
    const MOST: usize = 0xb0;
    face.morphs.iter().take(MOST).map(|change| &*change.name)
}
