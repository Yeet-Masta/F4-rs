//! The owner's `Data` folder: every file in it must be readable.

use std::{
    env, fs,
    num::NonZero,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use f4_formats::archive::{Archive, Entry};

/// The folder is `private/data`, which may be a link, or the one that `F4_DATA` names. Tests only read it.
pub fn folder() -> PathBuf {
    env::var_os("F4_DATA")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/data"), PathBuf::from)
}

/// The files directly in the folder with this extension, by name.
pub fn files(extension: &str) -> Vec<PathBuf> {
    let folder = folder();
    let files = fs::read_dir(&folder).unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
    let mut files: Vec<_> = files
        .map(|file| file.unwrap().path())
        .filter(|path| path.extension().is_some_and(|found| found.eq_ignore_ascii_case(extension)))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no .{extension} file in {}", folder.display());
    files
}

/// Opens every archive in the folder.
pub fn archives() -> Vec<(PathBuf, Archive)> {
    let open = |path: PathBuf| match Archive::open(&path) {
        Ok(archive) => (path, archive),
        Err(error) => panic!("{}: {error}", path.display()),
    };
    files("ba2").into_iter().map(open).collect()
}

/// Calls `check` with every file of the archives whose path ends with `extension`, on several threads.
/// Returns how many there were.
///
/// # Panics
///
/// If any check failed. The message has the number of failures and the first of them.
pub fn check_archived(extension: &str, check: impl Fn(&Entry, Vec<u8>) -> Result<(), String> + Sync) -> usize {
    let archives = archives();
    let files: Vec<_> = archives
        .iter()
        .flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)))
        .filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(extension))
        .collect();
    each(&files, |(archive, entry)| {
        let contents = archive.read(entry).map_err(|error| error.to_string());
        contents.and_then(|contents| check(entry, contents)).map_err(|error| format!("{}: {error}", path_of(entry)))
    });
    files.len()
}

/// The path of a file, or nothing if its archive has no names.
pub fn path_of(entry: &Entry) -> &str {
    entry.path.as_deref().unwrap_or_default()
}

/// Calls `check` with every item on up to eight threads, and panics if any failed.
pub fn each<T: Sync>(items: &[T], check: impl Fn(&T) -> Result<(), String> + Sync) {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let threads = thread::available_parallelism().map_or(1, NonZero::get).min(8);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(failure) = check(item) {
                        failures.lock().unwrap_or_else(PoisonError::into_inner).push(failure);
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap_or_else(PoisonError::into_inner);
    failures.sort();
    let shown = failures.iter().take(20).map(String::as_str).collect::<Vec<_>>().join("\n");
    assert!(failures.is_empty(), "{} of {} failed:\n{shown}", failures.len(), items.len());
}
