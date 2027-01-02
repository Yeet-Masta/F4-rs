//! How a book comes closer when somebody begins to read it.

use std::{f32::consts::PI, time::Duration};

use f4_core::{maths::rotation, settings::settings};
use glam::{Mat3, Quat, Vec3};

settings! {
    /// How a book comes closer.
    pub struct Approaching {
        /// Where the book is on the screen in the end, as a share of its width.
        place_x: f32 = Ini("fBookPosWidthPercentage:Interface", 0.5),
        /// The same as a share of its height.
        place_y: f32 = Ini("fBookPosHeightPercentage:Interface", 0.5),
        /// How far it is from the camera then.
        distance: f32 = Ini("fNoteDistance:Interface", 36.0),
        /// How long it takes, in milliseconds.
        time: f32 = Ini("fBookOpenTime:Interface", 1000.0),
    }
}

/// Where a model is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Its place.
    pub place: Vec3,
    /// How it is turned.
    pub turn: Mat3,
    /// How large it is, where 1 is as it was made.
    pub scale: f32,
}

/// The way of a book to the reader. It begins slowly and ends slowly.
#[derive(Debug, Default)]
pub(super) enum Approach {
    /// It waits for so many frames more, as the first ones can be long.
    #[default]
    New,
    Waiting(u8),
    Moving {
        from: Pose,
        to: Pose,
        since: Duration,
    },
    Done,
}

impl Approach {
    /// For how many frames the book stays where it is.
    const WAIT: u8 = 5;

    /// Goes on by a frame, and says where the book is now if it moved. `end` says where it goes.
    pub fn next(
        &mut self,
        start: Pose,
        end: impl FnOnce() -> Pose,
        now: Duration,
        rules: &Approaching,
    ) -> Option<Pose> {
        match *self {
            Self::New => *self = Self::Waiting(Self::WAIT - 1),
            Self::Waiting(0) => *self = Self::Moving { from: start, to: end(), since: now },
            Self::Waiting(frames) => *self = Self::Waiting(frames - 1),
            Self::Moving { from, to, since } => {
                let part = now.saturating_sub(since).as_secs_f32() * 1000.0 / rules.time;
                // A time of 0 gives no number in the first frame.
                if part < 1.0 {
                    return Some(between(&from, &to, (1.0 - (part * PI).cos()) * 0.5));
                }
                *self = Self::Done;
                return Some(to);
            }
            Self::Done => {}
        }
        None
    }
}

fn between(from: &Pose, to: &Pose, part: f32) -> Pose {
    let (start, end) = (Quat::from_mat3(&from.turn), Quat::from_mat3(&to.turn));
    // The shorter way round.
    let end = if start.dot(end) < 0.0 { -end } else { end };
    Pose {
        place: from.place + (to.place - from.place) * part,
        turn: Mat3::from_quat(rotation::blend(start, end, part)),
        scale: (from.scale + (to.scale - from.scale) * part).abs(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use glam::{Mat3, Vec3};

    use super::{Approach, Approaching, Pose};

    #[test]
    fn a_book_waits_and_then_ends_at_the_reader() {
        let start = Pose { place: Vec3::ZERO, turn: Mat3::IDENTITY, scale: 0.5 };
        let end = Pose { place: Vec3::new(0.0, 8.0, 0.0), turn: Mat3::IDENTITY, scale: 1.0 };
        let (mut approach, rules) = (Approach::default(), Approaching::default());
        let mut frame = |milliseconds| {
            let pose = approach.next(start, || end, Duration::from_millis(milliseconds), &rules)?;
            Some((pose.place.y, pose.scale))
        };
        for waiting in 0..6 {
            assert_eq!(frame(waiting * 100), None);
        }
        // It began after 500 milliseconds, and is halfway after another 500.
        let (place, scale) = frame(1000).unwrap();
        assert!((place - 4.0).abs() < 1e-5 && (scale - 0.75).abs() < 1e-6, "{place} {scale}");
        assert_eq!(frame(1500), Some((8.0, 1.0)));
        assert_eq!(frame(1600), None);
    }
}
