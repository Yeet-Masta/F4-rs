//! What the game says while it looks for a path: what a tracker hears that takes the place of the one that does nothing.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{Remark, Severity};
use f4_oracle::game::{Game, text};
use glam::Vec3;

thread_local! {
    static HEARD: RefCell<Vec<Remark>> = RefCell::default();
}

/// Puts numbers into a format of C that has `%u`, `%d` and `%08x` in it.
///
/// # Safety
///
/// There have to be as many arguments.
unsafe fn fill(format: &str, mut arguments: *const u64) -> String {
    let (mut filled, mut rest) = (String::new(), format);
    while let Some((before, after)) = rest.split_once('%') {
        // SAFETY: the caller vouches for it.
        let number = unsafe { arguments.read() } as u32;
        // SAFETY: as above. The end of the list is never read.
        arguments = unsafe { arguments.add(1) };
        filled += before;
        rest = if let Some(after) = after.strip_prefix("08x") {
            filled += &format!("{number:08x}");
            after
        } else {
            filled += &number.to_string();
            after.strip_prefix(['u', 'd']).unwrap_or_else(|| panic!("{format} has something else"))
        };
    }
    filled + rest
}

fn severity(number: u32) -> Severity {
    [Severity::Message, Severity::Warning, Severity::Error][number as usize]
}

/// Takes the place of `NullPathBuilderTracker::TrackMessage`.
unsafe extern "win64" fn hear(_: usize, level: u32, format: *const u8, arguments: *const u64) {
    // SAFETY: the game passes a format and what it needs.
    let text = unsafe { fill(&text(format), arguments) };
    HEARD.with_borrow_mut(|heard| heard.push(Remark { severity: severity(level), at: None, text }));
}

/// Takes the place of `NullPathBuilderTracker::TrackMessageWithPathingLocation`.
unsafe extern "win64" fn hear_where(
    _: usize,
    location: *const [f32; 3],
    level: u32,
    format: *const u8,
    arguments: *const u64,
) {
    // SAFETY: as above, and a location begins with its position.
    let (text, at) = unsafe { (fill(&text(format), arguments), Vec3::from_array(*location)) };
    HEARD.with_borrow_mut(|heard| heard.push(Remark { severity: severity(level), at: Some(at), text }));
}

/// Lets the game be heard, for as long as the process runs.
pub fn listen(game: &mut Game) {
    /// `BSPathBuilder::bCreateDebugText`, without which the game says less about ends that are not on meshes.
    const SAYS_ALL: usize = 0x1_4659_4938;
    // SAFETY: the signatures of the originals, and a flag.
    unsafe {
        game.replace(0x1_4252_05a0, hear as *const c_void);
        game.replace(0x1_4252_0590, hear_where as *const c_void);
        *game.global::<bool>(SAYS_ALL) = true;
    }
}

/// What the game said since the last time.
pub fn take() -> Vec<Remark> {
    HEARD.take()
}

/// A text without its numbers.
pub fn pattern(text: &str) -> String {
    text.split(' ')
        .map(|word| if word.contains(|sign: char| sign.is_ascii_digit()) { "#" } else { word })
        .collect::<Vec<_>>()
        .join(" ")
}
