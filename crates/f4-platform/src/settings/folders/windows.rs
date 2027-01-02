//! Asks Windows for folders. The player can have moved them, for example into OneDrive.

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr};

/// The size of the buffer that Windows wants for a path.
const LONGEST_PATH: usize = 260;

const DOCUMENTS: i32 = 5;
const LOCAL: i32 = 28;

#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHGetFolderPathW(window: *const (), folder: i32, user: *const (), flags: u32, path: *mut u16) -> i32;
}

/// The player's documents.
pub(super) fn documents() -> Option<PathBuf> {
    folder(DOCUMENTS)
}

/// Where programs keep what belongs to this computer.
pub(super) fn local() -> Option<PathBuf> {
    folder(LOCAL)
}

fn folder(number: i32) -> Option<PathBuf> {
    let mut path = [0; LONGEST_PATH];
    // SAFETY: the signature is that of Microsoft's documentation, which asks for a buffer of 260 letters. The window
    // and the user may be missing.
    let result = unsafe { SHGetFolderPathW(ptr::null(), number, ptr::null(), 0, path.as_mut_ptr()) };
    let length = path.iter().position(|&letter| letter == 0)?;
    (result == 0 && length > 0).then(|| OsString::from_wide(&path[..length]).into())
}
