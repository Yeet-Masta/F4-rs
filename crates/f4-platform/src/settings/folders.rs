//! Where the files are that belong to the player and not to the game: settings, saves and the list of plugins.
//!
//! On Windows, the system knows. On Linux, the game has so far run with Proton, which keeps a folder that looks like
//! a Windows drive, called a prefix. Its files are used if there is one, so that the player finds their settings and
//! saves again.

#[cfg(not(windows))]
use std::env;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(windows)]
mod windows;

/// The folders with the player's files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    /// Settings and saves: `Documents\My Games\Fallout4`.
    pub documents: PathBuf,
    /// The list of plugins, `Plugins.txt`: `AppData\Local\Fallout4`.
    pub local: PathBuf,
}

impl Folders {
    /// Finds the folders for the game that is installed in `game`. They need not exist yet.
    ///
    /// On Linux, the first of these that is there counts:
    ///
    /// 1. the prefix that `WINEPREFIX` names, for games that do not come from Steam
    /// 2. the prefix that Steam made for the game, in the same library
    /// 3. `Fallout4` in the folder for data of programs, mostly `~/.local/share`
    ///
    /// Nothing is found if the system does not say where the player's folders are.
    pub fn find(game: &Path) -> Option<Self> {
        #[cfg(windows)]
        {
            _ = game;
            Some(Self::in_folders(&windows::documents()?, &windows::local()?))
        }
        #[cfg(not(windows))]
        Self::find_on_linux(game, |name| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from))
    }

    #[cfg(any(not(windows), test))]
    fn find_on_linux(game: &Path, variable: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
        let named = variable("WINEPREFIX").and_then(|prefix| Self::in_prefix(&prefix));
        let of_steam = || Self::in_prefix(&steam_prefix(game)?);
        let own = || {
            let data = variable("XDG_DATA_HOME").filter(|path| path.is_absolute());
            let folder = data.or_else(|| Some(variable("HOME")?.join(".local/share")))?.join("Fallout4");
            Some(Self { documents: folder.clone(), local: folder })
        };
        named.or_else(of_steam).or_else(own)
    }

    /// The folders in a prefix of Proton or Wine, if it has a user.
    ///
    /// Proton calls the user `steamuser`, and Wine by the name on Linux.
    pub fn in_prefix(prefix: &Path) -> Option<Self> {
        let users = prefix.join("drive_c/users");
        let folders = |user: &Path| {
            // Old versions of Wine have the second name.
            let documents = ["Documents", "My Documents"].iter().find_map(|name| find_folder(user, name))?;
            Some(Self::in_folders(&documents, &user.join("AppData/Local")))
        };
        let mut names: Vec<_> = fs::read_dir(&users).ok()?.filter_map(|entry| Some(entry.ok()?.file_name())).collect();
        names.sort();
        let all: Vec<_> = (names.iter().filter(|name| !name.eq_ignore_ascii_case("Public")))
            .filter_map(|name| Some((name, folders(&users.join(name))?)))
            .collect();
        let found = all.iter().find(|(name, _)| *name == "steamuser");
        let found = found.or_else(|| all.iter().find(|(_, folders)| folders.documents.is_dir())).or(all.first());
        found.map(|(_, folders)| folders.clone())
    }

    fn in_folders(documents: &Path, local: &Path) -> Self {
        let inside = |folder: &Path, name| find_folder(folder, name).unwrap_or_else(|| folder.join(name));
        Self { documents: inside(&inside(documents, "My Games"), "Fallout4"), local: inside(local, "Fallout4") }
    }
}

/// The prefix of the game in `steamapps/common/Fallout 4`. Only the folder `steamapps` decides, as the game's own
/// folder can be a link or have another name.
#[cfg(any(not(windows), test))]
fn steam_prefix(game: &Path) -> Option<PathBuf> {
    /// The number of the game in Steam.
    const NUMBER: &str = "377160";

    let in_library = |game: &Path| {
        let library = game.parent()?.parent()?;
        Some(library.join("compatdata").join(NUMBER).join("pfx")).filter(|prefix| prefix.is_dir())
    };
    in_library(game).or_else(|| in_library(&game.canonicalize().ok()?))
}

/// A file with this name in a folder. Upper and lower case are the same, as on Windows.
pub(super) fn find_file(folder: &Path, name: &str) -> Option<PathBuf> {
    find(folder, name, Path::is_file)
}

fn find_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    find(folder, name, Path::is_dir)
}

fn find(folder: &Path, name: &str, is_wanted: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut found: Vec<_> = (fs::read_dir(folder).ok()?.filter_map(Result::ok))
        .filter(|entry| entry.file_name().eq_ignore_ascii_case(name))
        .map(|entry| entry.path())
        .filter(|path| is_wanted(path))
        .collect();
    // Linux can have several. The one with the exact name counts, or else the first by name, not by chance.
    found.sort();
    let exact = found.iter().position(|path| path.ends_with(name)).unwrap_or(0);
    (exact < found.len()).then(|| found.swap_remove(exact))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::temporary::Folder;

    const IN_STEAM: &str = "steamapps/compatdata/377160/pfx/drive_c/users";

    /// Finds the folders for the game in Steam's library, and gives them without the folder of the test.
    fn find(folders: &[&str], variables: &[(&str, &str)]) -> Option<[String; 2]> {
        let test = Folder::new(&[]);
        for folder in folders.iter().chain(&["steamapps/common/Fallout 4"]) {
            fs::create_dir_all(test.0.join(folder)).unwrap();
        }
        let variable = |wanted: &str| {
            let (_, value) = variables.iter().find(|(name, _)| *name == wanted)?;
            Some(test.0.join(value))
        };
        let found = Folders::find_on_linux(&test.0.join("steamapps/common/Fallout 4"), variable)?;
        let inside = |path: PathBuf| path.strip_prefix(&test.0).unwrap().to_str().unwrap().replace('\\', "/");
        Some([inside(found.documents), inside(found.local)])
    }

    #[test]
    fn the_prefix_of_steam_counts() {
        let user = format!("{IN_STEAM}/steamuser");
        let [documents, other] = [format!("{user}/Documents/my games"), format!("{IN_STEAM}/anna/Documents")];
        let found = find(&[&documents, &other, &format!("{IN_STEAM}/Public/Documents")], &[("HOME", "home")]);
        let expected = [format!("{user}/Documents/my games/Fallout4"), format!("{user}/AppData/Local/Fallout4")];
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn a_named_prefix_wins() {
        let steam = format!("{IN_STEAM}/steamuser/Documents");
        let used = "wine/drive_c/users/zoe/My Documents/My Games/Fallout4";
        let folders = [&*steam, used, "wine/drive_c/users/anna/Documents", "wine/drive_c/users/Public/Documents"];
        let found = find(&folders, &[("WINEPREFIX", "wine"), ("HOME", "home")]);
        assert_eq!(found.unwrap()[0], used);
        let found = find(&folders, &[("WINEPREFIX", "gone"), ("HOME", "home")]);
        assert_eq!(found.unwrap()[0], format!("{steam}/My Games/Fallout4"));
    }

    #[test]
    fn without_a_prefix_there_is_a_folder_of_our_own() {
        let own = |path: &str| Some([path.to_owned(), path.to_owned()]);
        assert_eq!(find(&[], &[("HOME", "home")]), own("home/.local/share/Fallout4"));
        assert_eq!(find(&[], &[("HOME", "home"), ("XDG_DATA_HOME", "data")]), own("data/Fallout4"));
        assert_eq!(find(&[], &[]), None);
    }

    #[test]
    fn the_exact_name_wins() {
        let folder = Folder::new(&[("A.ini", b""), ("a.INI", b""), ("a.ini", b""), ("b/x", b"")]);
        assert_eq!(find_file(&folder.0, "a.ini"), Some(folder.0.join("a.ini")));
        assert_eq!(find_file(&folder.0, "a.Ini"), Some(folder.0.join("A.ini")));
        assert_eq!(find_file(&folder.0, "b"), None);
    }
}
