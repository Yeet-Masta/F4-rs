//! Gives the game the text files that Scaleform's start reads, without its own system for files.

use std::{
    ffi::{c_char, c_void},
    ptr,
};

use super::stage;
use crate::game::{stop, text};

/// The code of the game for a file that is not there.
const DOES_NOT_EXIST: i32 = 2;

/// A `BSResource::Stream` that has its file in memory.
#[repr(C)]
struct TextFile {
    table: *const Table,
    size: u32,
    /// How many use it, in units of [`ONE_USER`]. The lower bits say how it was opened, and that one cannot write to it.
    users: u32,
    contents: Vec<u8>,
    position: usize,
}

/// What one user adds to [`TextFile::users`].
const ONE_USER: u32 = 0x1000;

/// The functions of a stream, in the order in which the game has them.
#[repr(C)]
struct Table {
    destroy: unsafe extern "win64" fn(*mut TextFile, u32),
    open: extern "win64" fn() -> i32,
    close: extern "win64" fn(),
    unused: [extern "win64" fn(); 3],
    read: unsafe extern "win64" fn(&mut TextFile, *mut u8, u64, *mut u64) -> i32,
    unused_too: [extern "win64" fn(); 2],
    seek: unsafe extern "win64" fn(&mut TextFile, i64, u32, *mut u64) -> i32,
    unused_at_the_end: [extern "win64" fn(); 4],
}

static TABLE: Table = Table {
    destroy,
    open: succeed,
    close: nothing,
    unused: [unexpected; 3],
    read,
    unused_too: [unexpected; 2],
    seek,
    unused_at_the_end: [unexpected; 4],
};

/// Stands for `BSResource::GetOrCreateStream`, and finds files where the movies are.
///
/// # Safety
///
/// Only for the game, which gives a name and a place for the stream.
pub(super) unsafe extern "win64" fn open_text_file(
    name: *const c_char,
    result: *mut *mut c_void,
    _is_writable: bool,
    _location: *const c_void,
) -> i32 {
    // SAFETY: the game gives a name that ends with a zero byte.
    let name = unsafe { text(name.cast()) };
    let Some(contents) = stage().find(&name) else { return DOES_NOT_EXIST };
    let size = u32::try_from(contents.len()).expect("text files are small");
    let file = Box::new(TextFile { table: &TABLE, size, users: ONE_USER, contents, position: 0 });
    // SAFETY: the game gives a place for the stream, which has none yet.
    unsafe { result.write(Box::into_raw(file).cast()) };
    0
}

/// # Safety
///
/// Only for the game, when nothing uses the file any more.
unsafe extern "win64" fn destroy(file: *mut TextFile, _: u32) {
    // SAFETY: the file comes from `open_text_file`.
    drop(unsafe { Box::from_raw(file) });
}

extern "win64" fn succeed() -> i32 {
    0
}

extern "win64" fn nothing() {}

extern "win64" fn unexpected() {
    stop(format_args!("the game called a function of a text file that the stand-in does not have"));
}

/// # Safety
///
/// Only for the game, which gives room for so many bytes and a place for how many there were.
unsafe extern "win64" fn read(file: &mut TextFile, to: *mut u8, most: u64, count: *mut u64) -> i32 {
    let rest = &file.contents[file.position..];
    let length = rest.len().min(usize::try_from(most).unwrap_or(usize::MAX));
    // SAFETY: the game gives the room.
    unsafe {
        ptr::copy_nonoverlapping(rest.as_ptr(), to, length);
        count.write(length as u64);
    }
    file.position += length;
    0
}

/// # Safety
///
/// Only for the game, which gives a place for the new position.
unsafe extern "win64" fn seek(file: &mut TextFile, distance: i64, from: u32, position: *mut u64) -> i32 {
    const HERE: u32 = 1;
    if from != HERE {
        stop(format_args!("the game moves in a text file in a way that the stand-in does not have"));
    }
    file.position = file.position.saturating_add_signed(distance as isize).min(file.contents.len());
    // SAFETY: the game gives the place.
    unsafe { position.write(file.position as u64) };
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads up to four bytes, as the game does.
    fn next(file: &mut TextFile) -> Vec<u8> {
        let (mut bytes, mut count) = ([0; 4], 0);
        // SAFETY: there is room for so many bytes and for their number.
        let result = unsafe { read(file, bytes.as_mut_ptr(), 4, &mut count) };
        assert_eq!(result, 0);
        bytes[..count as usize].to_vec()
    }

    #[test]
    fn a_file_is_read_from_where_the_game_is_in_it() {
        let contents = b"fontlib".to_vec();
        let mut file = TextFile { table: &TABLE, size: 7, users: ONE_USER, contents, position: 0 };
        assert_eq!([next(&mut file), next(&mut file), next(&mut file)], [&b"font"[..], b"lib", b""]);

        let mut position = 0;
        for (distance, expected) in [(-3, 4), (-9, 0), (99, 7)] {
            // SAFETY: there is a place for the position.
            assert_eq!(unsafe { seek(&mut file, distance, 1, &mut position) }, 0);
            assert_eq!(position, expected);
        }
    }
}
