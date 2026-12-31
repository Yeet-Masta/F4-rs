use encoding_rs::WINDOWS_1252;
use f4_core::crc::crc32;

/// What the game knows a file by: checksums of the parts of its path in the `Data` folder.
///
/// Case and the kind of slash do not matter:
///
/// ```
/// use f4_formats::archive::PathHash;
///
/// assert_eq!(PathHash::new(r"Meshes\Chair.nif"), PathHash::new("meshes/chair.NIF"));
/// ```
///
/// For letters outside ASCII, the original read memory in front of a table, with a random result. Here
/// they count as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PathHash {
    /// Of the name without extension.
    pub file: u32,
    /// The first four letters of the extension themselves.
    pub extension: u32,
    /// Of the folder, without the slash at its end.
    pub folder: u32,
}

impl PathHash {
    /// The hash of a path.
    pub fn new(path: &str) -> Self {
        let path = WINDOWS_1252.encode(path).0;
        let path = path.as_ref();
        let slash = path.iter().rposition(|&letter| matches!(letter, b'/' | b'\\'));
        let name = slash.map_or(0, |slash| slash + 1);
        // As in the game, a dot in the name of the folder counts if the file has none.
        let dot = path.iter().rposition(|&letter| letter == b'.');
        let end_of_name = dot.filter(|&dot| dot >= name).unwrap_or(path.len());
        let mut extension = [0; 4];
        if let Some(dot) = dot {
            extension.iter_mut().zip(&path[dot + 1..]).for_each(|(to, &from)| *to = plain(from));
        }
        Self {
            // A name that starts with a dot has no checksum, however long it is.
            file: if path[name..].starts_with(b".") { 0 } else { checksum(&path[name..end_of_name]) },
            extension: u32::from_le_bytes(extension),
            folder: checksum(&path[..slash.unwrap_or(0)]),
        }
    }
}

fn checksum(text: &[u8]) -> u32 {
    crc32(0, text.iter().map(|&letter| plain(letter)))
}

/// A letter in lower case, or a slash as a backslash.
fn plain(letter: u8) -> u8 {
    if letter == b'/' { b'\\' } else { letter.to_ascii_lowercase() }
}

#[cfg(test)]
mod tests {
    use f4_core::crc::crc32;

    use super::PathHash;

    #[test]
    fn splits_the_path() {
        let hash = PathHash::new(r"meshes\actors\chair.nif");
        assert_eq!(hash.extension.to_le_bytes(), *b"nif\0");
        assert_eq!(hash.folder, crc32(0, *br"meshes\actors"));
        assert_eq!(hash.file, crc32(0, *b"chair"));
        assert_eq!(PathHash::new("chair.nif"), PathHash { folder: 0, ..hash });
        assert_eq!(PathHash::new("chair"), PathHash { folder: 0, extension: 0, ..hash });
        assert_eq!(PathHash::new("chair.nifty").extension.to_le_bytes(), *b"nift");
    }

    #[test]
    fn a_dot_in_the_folder_counts_as_the_extension() {
        let hash = PathHash::new(r"voice\some.esm\line");
        assert_eq!(hash.extension.to_le_bytes(), *b"esm\\");
        assert_eq!(hash.file, PathHash::new("line").file);
    }

    #[test]
    fn has_no_checksum_for_nothing() {
        assert_eq!(PathHash::new(""), PathHash::default());
        assert_eq!(PathHash::new("meshes/").file, 0);
        assert_eq!(PathHash::new("/chair").folder, 0);
        assert_eq!(PathHash::new(".chair.nif").file, 0);
    }
}
