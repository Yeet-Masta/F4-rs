//! Which animation is for whom.
//!
//! People have little in their own behavior graph. What they do with a weapon, how they walk, and how they sit are graphs
//! of their own, each with folders that its animations come from. Which of them somebody gets depends on the race, on the
//! labels of the person, and on those of what is used: [`races`] chooses.
//!
//! A graph with its folders has a number, a [`GraphId`]. The editor wrote down for each number what the game would otherwise
//! have to find out from many files, in `Meshes\AnimTextData`: which files there are ([`files`]), which animation a clip of
//! the graph is, how long it takes and what it says while it plays ([`clips`]), and which idles there are ([`idles`]). How
//! fast somebody walks with it is in [`speeds`](crate::speeds). Which clip comes after which event is in [`events`], and
//! which animations of two people belong together in [`partners`].

pub mod clips;
pub mod events;
pub mod files;
pub mod idles;
pub mod partners;
pub mod races;

mod lines;

use std::{borrow::Cow, fmt};

use f4_core::crc::crc32;
use f4_formats::{Result, reader::Reader};

pub(crate) use self::lines::name;
pub use self::{
    clips::{Clip, Clips, Found, Track},
    events::Events,
    files::FileList,
    idles::Idles,
    partners::Partners,
    races::{AnimationSet, LabelKind, Races, Role},
};

/// The number of a behavior graph that is added to that of somebody, together with the folders of its animations.
///
/// Files in `AnimTextData` are named after it: its [`Display`](fmt::Display) is the name without the extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GraphId(pub u64);

impl GraphId {
    /// The number of a graph, by its file and the folders that its animations come from, in their order.
    ///
    /// Case does not matter, but for a folder that is alone: the editor named the files after the spelling that is in the
    /// record of the race. It wanted to have small letters there too, but its names keep the spelling that came first.
    pub fn new<S: AsRef<str>>(behavior: &str, folders: &[S]) -> Self {
        let lower = |text: &str| text.bytes().map(|letter| letter.to_ascii_lowercase()).collect::<Vec<_>>();
        let folders = match folders {
            [only] => crc32(0, only.as_ref().bytes()),
            _ => crc32(0, folders.iter().map(|folder| lower(folder.as_ref())).collect::<Vec<_>>().join(&b'|')),
        };
        Self(u64::from(folders) << 32 | u64::from(crc32(0, lower(behavior))))
    }

    /// The number in a line of a file, or in the name of one. Like the original, this stops at the first letter that is no
    /// digit.
    fn read(text: &str) -> Self {
        let digits = text.bytes().take_while(u8::is_ascii_digit);
        // The original gives the highest number if there are too many digits.
        Self(digits.fold(0, |number: u64, digit| number.saturating_mul(10).saturating_add(u64::from(digit - b'0'))))
    }
}

impl fmt::Display for GraphId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// The version in a first line such as `V4`.
fn version(reader: &mut Reader) -> Result<u32> {
    let line = lines::next(reader)?;
    let digits: Cow<str> = line.chars().skip(1).collect();
    Ok(lines::whole(&digits))
}

#[cfg(test)]
mod tests {
    use f4_core::crc::crc32;

    use super::GraphId;

    #[test]
    fn numbers_are_made_of_two_checksums() {
        let id = GraphId::new(r"Actors\A.hkx", &[r"Actors\Walk", r"Actors\MT"]);
        assert_eq!(id.0 as u32, crc32(0, *br"actors\a.hkx"));
        assert_eq!((id.0 >> 32) as u32, crc32(0, *br"actors\walk|actors\mt"));
        assert_ne!(id, GraphId::new(r"Actors\A.hkx", &[r"Actors\MT", r"Actors\Walk"]));
        assert_eq!(GraphId::new::<&str>("", &[]), GraphId(0));
    }

    #[test]
    fn a_folder_that_is_alone_keeps_its_spelling() {
        let id = GraphId::new("A.hkx", &[r"Actors\Walk"]);
        assert_eq!((id.0 >> 32) as u32, crc32(0, *br"Actors\Walk"));
    }

    #[test]
    fn numbers_are_read_as_far_as_they_go() {
        assert_eq!(GraphId::read("10008498266921984614.txt"), GraphId(10_008_498_266_921_984_614));
        assert_eq!(GraphId::read("x"), GraphId(0));
        assert_eq!(GraphId::read("99999999999999999999"), GraphId(u64::MAX));
        assert_eq!(GraphId(7).to_string(), "7");
    }
}
