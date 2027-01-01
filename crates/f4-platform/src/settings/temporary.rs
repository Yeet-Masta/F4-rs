//! Folders for tests.

use std::{
    env, fs,
    path::PathBuf,
    process,
    sync::atomic::{AtomicU32, Ordering},
};

/// A folder for one test, which is deleted at the end.
pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    /// Makes a folder with these files.
    pub(crate) fn new(files: &[(&str, &[u8])]) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);

        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir().join(format!("f4-settings-{}-{number}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (path, contents) in files {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // It is only in the way if this fails.
        _ = fs::remove_dir_all(&self.0);
    }
}
