//! Whether both sides say the same of somebody.

use std::fmt::Debug;

/// Checks that both say the same, field by field. Numbers that are no numbers count as the same too.
#[track_caller]
pub fn assert_same<T: Debug>(ours: &T, theirs: &T) {
    assert_same_as(ours, theirs, |text| text);
}

/// The same after `as_loaded` has changed what the game changes while it loads, in the way in which Rust shows it.
#[track_caller]
pub fn assert_same_as<T: Debug>(ours: &T, theirs: &T, as_loaded: impl Fn(String) -> String) {
    /// How much is shown around a difference.
    const AROUND: usize = 12;

    let (ours, theirs) = (as_loaded(format!("{ours:#?}")), as_loaded(format!("{theirs:#?}")));
    if ours == theirs {
        return;
    }
    let (ours, theirs): (Vec<_>, Vec<_>) = (ours.lines().collect(), theirs.lines().collect());
    let first = ours.iter().zip(&theirs).take_while(|(ours, theirs)| ours == theirs).count();
    let part = |lines: &[&str]| lines[first.saturating_sub(AROUND)..(first + AROUND).min(lines.len())].join("\n");
    panic!("ours:\n{}\n\ntheirs:\n{}", part(&ours), part(&theirs));
}
