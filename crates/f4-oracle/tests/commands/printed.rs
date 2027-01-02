//! What the game's commands print.

use std::{
    cell::RefCell,
    ffi::{CString, c_char, c_void},
};

use f4_oracle::game::{Game, text};

thread_local! {
    static LINES: RefCell<Vec<String>> = RefCell::default();
}

/// Lets the console of the game print into a list, and commands print all that they can.
pub fn replace_console(game: &mut Game) {
    const PRINT_LINE: usize = 0x1_4126_2e90;
    /// Whether what a command does is shown, for each thread.
    const SHOWS_OUTPUT: usize = 0x830;
    // SAFETY: the function gets as many arguments as its format has, and reads no others. The variable is a `bool`.
    unsafe {
        game.replace(PRINT_LINE, print_line as *const c_void);
        *game.thread_local(SHOWS_OUTPUT) = true;
    }
}

/// What was printed since the last time.
pub fn take_lines() -> Vec<String> {
    LINES.take()
}

/// Stands in for `ConsoleLog::PrintLine`. On Windows, numbers with a point are among the whole ones too if a function
/// takes any number of arguments.
#[expect(clippy::too_many_arguments, reason = "the original takes any number, and no command has more")]
unsafe extern "win64" fn print_line(
    _: usize,
    format: *const u8,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
) {
    // SAFETY: the game passes a format, and what it asks for.
    let line = unsafe { formatted(&text(format), &[a, b, c, d, e, f]) };
    LINES.with_borrow_mut(|lines| lines.push(line));
}

/// Fills a format of the C library.
///
/// # Safety
///
/// The arguments have to be those that the format asks for.
unsafe fn formatted(format: &str, arguments: &[usize]) -> String {
    let mut arguments = arguments.iter().copied();
    let mut line = String::new();
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        line += &rest[..start];
        let end =
            start + 1 + rest[start + 1..].find(|letter: char| letter.is_ascii_alphabetic() || letter == '%').unwrap();
        let (place, letter) = (&rest[start..=end], rest.as_bytes()[end]);
        rest = &rest[end + 1..];
        if letter == b'%' {
            line.push('%');
            continue;
        }
        let argument = arguments.next().unwrap();
        // SAFETY: the caller vouches for the arguments. There is room for any number.
        line += &unsafe {
            match letter {
                // The C library would say `(null)`.
                b's' if argument == 0 => String::new(),
                b's' => text(argument as *const u8),
                b'f' => number(place, f64::from_bits(argument as u64)),
                _ => number(place, argument as u32),
            }
        };
    }
    line + rest
}

/// # Safety
///
/// The format has to ask for one number of this type.
unsafe fn number<T: Copy>(format: &str, number: T) -> String {
    let format = CString::new(format).unwrap();
    let mut room = [0_u8; 400];
    // SAFETY: the caller vouches for the type, and there is room for the highest number.
    unsafe {
        libc::snprintf(room.as_mut_ptr().cast::<c_char>(), room.len(), format.as_ptr(), number);
        text(room.as_ptr())
    }
}
