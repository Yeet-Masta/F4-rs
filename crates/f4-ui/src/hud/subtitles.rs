//! Subtitles: who says something that the player can read, and how it fits into the picture.

mod text;

use std::{cmp::Ordering, sync::Arc};

use f4_core::settings::settings;
use f4_forms::FormId;
use f4_world::ReferenceKey;

pub use self::text::{Fitting, SubtitleText};
use super::values::Fact;

settings! {
    /// Which subtitles the player reads.
    pub struct Reading {
        /// Those of people who talk while the player is not in a dialogue.
        general: bool = Preferences("bGeneralSubtitles:Interface", false),
        /// Those of dialogues.
        dialogue: bool = Preferences("bDialogueSubtitles:Interface", false),
        /// How far away somebody can be, in game units.
        farthest: f32 = Ini("fMaxSubtitleDistance:Interface", 1500.0),
    }
}

impl Reading {
    fn is_on(&self, in_dialogue: bool) -> bool {
        if in_dialogue { self.dialogue } else { self.general }
    }
}

/// How important it is to read what somebody says. Only the most important line is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Importance {
    /// It is not shown if anybody else says something after it.
    Low,
    /// Somebody talks to somebody else.
    Usual,
    /// Somebody talks to the player.
    ToPlayer,
    /// It is shown from any distance.
    Always,
}

impl Importance {
    /// That of a line, from the number that the record of its answer has, if it comes from one.
    pub fn of(priority: Option<u8>, is_for_player: bool) -> Self {
        match priority {
            Some(0) => Self::Low,
            Some(3) => Self::Always,
            _ if is_for_player => Self::ToPlayer,
            _ => Self::Usual,
        }
    }
}

/// What somebody says.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Who says it.
    pub speaker: ReferenceKey,
    /// What they say.
    pub text: Arc<str>,
    /// How important it is.
    pub importance: Importance,
    /// Under whose name it is shown instead, if the record of the answer names somebody.
    pub named_after: Option<FormId>,
}

/// The player's dialogue, for somebody who says something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialogue {
    /// The player is in none.
    None,
    /// The player is in one, and the speaker belongs to it: as the player, as somebody in the player's scene, or without a
    /// scene as the one whom the player talks to.
    WithSpeaker,
    /// The player is in one with others.
    WithOthers,
}

/// Where somebody is who speaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Presence {
    /// The game does not know them any more.
    Unknown,
    /// They are disabled or deleted.
    Absent,
    /// The square of their distance from the player, or [`f32::MAX`] if they are in another worldspace or interior cell.
    At(f32),
}

/// What subtitles ask about people.
pub trait People {
    /// Where somebody is.
    fn presence(&self, speaker: ReferenceKey) -> Presence;

    /// The name of a record of somebody.
    fn name_of_record(&self, person: FormId) -> Option<Arc<str>>;

    /// The short name of a person, if it is one and the name was not changed by a script or an alias.
    fn short_name(&self, speaker: ReferenceKey) -> Option<Arc<str>>;

    /// The name that one reads when one looks at them.
    fn shown_name(&self, speaker: ReferenceKey) -> Arc<str>;
}

/// A subtitle as it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtitle {
    /// The name of who speaks.
    pub speaker: Arc<str>,
    /// What they say.
    pub text: Arc<str>,
}

/// A [`Line`] with the square of the distance from the player.
#[derive(Clone, Debug)]
struct Heard {
    line: Line,
    distance_squared: f32,
}

/// Whether one sees a subtitle of more than two lines, which needs the place of the compass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongSubtitle(pub bool);

/// Whether one sees a subtitle that is wider than the movie has it at first. It needs the place of the meters beside it: for
/// health and action points, and of the warning that the player is tired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WideSubtitle(pub bool);

/// What people say now, of which one line is shown.
#[derive(Debug, Default)]
pub struct Subtitles {
    lines: Vec<Heard>,
    /// Who says the one that is shown. They keep their place against others who are as far away.
    speaker: Option<ReferenceKey>,
    shown: Fact<Subtitle>,
    long: Fact<LongSubtitle>,
    wide: Fact<WideSubtitle>,
}

impl Subtitles {
    /// What is shown.
    pub fn shown(&self) -> &Fact<Subtitle> {
        &self.shown
    }

    /// Whether one sees a long one.
    pub fn long(&self) -> &Fact<LongSubtitle> {
        &self.long
    }

    /// Whether one sees a wide one.
    pub fn wide(&self) -> &Fact<WideSubtitle> {
        &self.wide
    }

    /// Takes over how the movie shows it.
    fn set_size(&mut self, is_long: bool, is_wide: bool) {
        self.long.update(LongSubtitle(is_long));
        self.wide.update(WideSubtitle(is_wide));
    }

    /// Somebody says something, if the player wants to read it.
    pub fn add(&mut self, line: Line, dialogue: Dialogue, reading: &Reading) {
        let is_blank = line.text.chars().all(|letter| matches!(letter, ' ' | '\t' | '\n' | '\r'));
        let is_wanted = match dialogue {
            Dialogue::None => reading.general,
            Dialogue::WithSpeaker => reading.dialogue,
            Dialogue::WithOthers => false,
        };
        if is_blank || !is_wanted {
            return;
        }
        if line.importance > Importance::Low {
            self.lines.retain(|other| other.line.importance > Importance::Low);
        }
        self.lines.push(Heard { line, distance_squared: f32::MAX });
    }

    /// Somebody is done with what they said, or stops. If that was shown, the result is true, and whoever lets them talk
    /// has to forget that there is a subtitle.
    pub fn remove(&mut self, speaker: ReferenceKey, people: &impl People) -> bool {
        self.lines
            .retain(|heard| heard.line.speaker != speaker && people.presence(heard.line.speaker) != Presence::Unknown);
        let was_shown = self.speaker == Some(speaker);
        if was_shown {
            self.shown.forget();
            self.speaker = None;
        }
        was_shown
    }

    /// Takes all away.
    pub fn clear(&mut self) {
        self.shown.forget();
        self.lines.clear();
        self.speaker = None;
    }

    /// Decides whose line is shown, once in a frame.
    pub fn update(&mut self, in_dialogue: bool, reading: &Reading, people: &impl People) {
        if self.lines.is_empty() {
            return;
        }
        let before = self.speaker;
        self.measure(people);
        // What is shown stays if the last line went just now, as in the original. It goes when its speaker is done.
        if self.lines.is_empty() {
            return;
        }
        let shown = self.speaker;
        sort(&mut self.lines, &|first, second| compare(first, second, shown));

        let can_be_read = |heard: &&Heard| match heard.line.importance {
            Importance::Always => true,
            _ => heard.distance_squared <= reading.farthest * reading.farthest,
        };
        let mut known = self.lines.iter().filter(|heard| people.presence(heard.line.speaker) != Presence::Unknown);
        let Some(Heard { line, .. }) = known.find(can_be_read) else {
            self.speaker = None;
            if before.is_some() {
                self.shown.forget();
            }
            return;
        };
        if self.speaker != Some(line.speaker) {
            if reading.is_on(in_dialogue) {
                self.shown.update(Subtitle { speaker: name(line, people), text: Arc::clone(&line.text) });
            }
            self.speaker = Some(line.speaker);
        }
    }

    /// Finds out how far away everybody is, and forgets who is not there any more.
    fn measure(&mut self, people: &impl People) {
        let Self { lines, speaker, shown, .. } = self;
        lines.retain_mut(|heard| {
            heard.distance_squared = match people.presence(heard.line.speaker) {
                Presence::At(distance_squared) => distance_squared,
                Presence::Unknown => f32::MAX,
                Presence::Absent => {
                    if *speaker == Some(heard.line.speaker) {
                        shown.forget();
                        *speaker = None;
                    }
                    return false;
                }
            };
            true
        });
    }
}

/// Under which name a line is shown.
fn name(line: &Line, people: &impl People) -> Arc<str> {
    line.named_after
        .and_then(|person| people.name_of_record(person))
        .or_else(|| people.short_name(line.speaker))
        .unwrap_or_else(|| people.shown_name(line.speaker))
}

/// Which of two lines comes first.
///
/// Who is shown now comes before others that are as far away. Two lines of theirs both come before each other.
fn compare(first: &Heard, second: &Heard, shown: Option<ReferenceKey>) -> Ordering {
    const AS_FAR: f32 = 1e-4;
    let by_importance = second.line.importance.cmp(&first.line.importance);
    let farther = first.distance_squared - second.distance_squared;
    if by_importance != Ordering::Equal {
        by_importance
    } else if farther.abs() > AS_FAR {
        if farther < 0.0 { Ordering::Less } else { Ordering::Greater }
    } else if Some(first.line.speaker) == shown {
        Ordering::Less
    } else if Some(second.line.speaker) == shown {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// Sorts as the original does, which decides between lines that are equal: of two lines of one person, the same one is
/// shown. Those of the standard library may panic, as [`compare`] contradicts itself.
fn sort<T>(items: &mut [T], compare: &impl Fn(&T, &T) -> Ordering) {
    let Some(mut right) = items.len().checked_sub(1).filter(|last| *last > 0) else { return };
    let mut left = 0;
    while left < right {
        while left < right && compare(&items[right], &items[0]).is_gt() {
            right -= 1;
        }
        while left < right && compare(&items[left], &items[0]).is_le() {
            left += 1;
        }
        items.swap(left, right);
    }
    items.swap(0, right);
    let (before, rest) = items.split_at_mut(right);
    sort(before, compare);
    sort(&mut rest[1..], compare);
}

#[cfg(test)]
mod tests {
    use super::{Importance, sort};

    #[test]
    fn importance_comes_from_the_record_only_at_its_ends() {
        let of = Importance::of;
        assert_eq!([of(None, false), of(Some(1), true), of(Some(2), false)].map(|it| it as u8), [1, 2, 1]);
        assert_eq!([of(Some(0), true), of(Some(3), false)], [Importance::Low, Importance::Always]);
    }

    #[test]
    fn everything_is_sorted() {
        for count in 0..40_u32 {
            let mut numbers: Vec<_> = (0..count).map(|number| number * 17 % 23).collect();
            sort(&mut numbers, &Ord::cmp);
            assert!(numbers.is_sorted(), "{numbers:?}");
        }
    }
}
