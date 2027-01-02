//! Topics in the order in which players see them, and new answers in the middle of a topic.

use std::cmp::Ordering;

use super::Topic;
use crate::{Form, Forms, Link, answer::Answer};

/// What decides which of two topics comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopicOrder {
    /// Their names.
    Name,
    /// Their priorities, and the names of those with the same one.
    Priority,
}

impl TopicOrder {
    /// Whether a topic has to stand behind another one.
    pub fn is_behind(self, topic: &Form<Topic>, other: &Form<Topic>) -> bool {
        let is_later = compare_names(topic, other) == Ordering::Greater;
        match self {
            Self::Name => is_later,
            Self::Priority => match topic.data.priority.cmp(&other.data.priority) {
                Ordering::Less => true,
                Ordering::Equal => is_later,
                Ordering::Greater => false,
            },
        }
    }

    /// Adds a topic to a list in this order, before the first that has to stand behind it. If it is there before that,
    /// nothing happens.
    pub fn insert(self, topics: &mut Vec<Link<Topic>>, topic: Link<Topic>, forms: &Forms) {
        for (place, &other) in topics.iter().enumerate() {
            if other == topic {
                return;
            }
            if self.is_behind_in(other, topic, forms) {
                topics.insert(place, topic);
                return;
            }
        }
        topics.push(topic);
    }

    /// Puts a list into this order.
    ///
    /// As in the original, it takes out what has to stand behind its next one, and puts that back from the last to the
    /// first.
    pub fn sort(self, topics: &mut Vec<Link<Topic>>, forms: &Forms) {
        let mut waiting = Vec::new();
        let mut place = 0;
        while let Some(&[topic, next]) = topics.get(place..).and_then(|rest| rest.first_chunk()) {
            if self.is_behind_in(topic, next, forms) {
                waiting.push(topics.remove(place));
            } else {
                place += 1;
            }
        }
        for topic in waiting.into_iter().rev() {
            self.insert(topics, topic, forms);
        }
    }

    /// [`is_behind`](Self::is_behind) for links. What does not exist stays where it is.
    fn is_behind_in(self, topic: Link<Topic>, other: Link<Topic>, forms: &Forms) -> bool {
        forms.get(topic).zip(forms.get(other)).is_some_and(|(topic, other)| self.is_behind(topic, other))
    }
}

/// Compares the names of two topics in small letters. Topics without one come first.
fn compare_names(topic: &Form<Topic>, other: &Form<Topic>) -> Ordering {
    let letters = |topic: &Form<Topic>| {
        topic
            .name
            .into_iter()
            .flat_map(|name| name.bytes().collect::<Vec<_>>())
            .map(|letter| letter.to_ascii_lowercase())
    };
    letters(topic).cmp(letters(other))
}

impl Topic {
    /// Adds answers before the one at a place, or at the end if there is none.
    pub fn insert_answers(&mut self, place: usize, answers: &[Link<Answer>]) {
        let place = place.min(self.answers.len());
        self.answers.splice(place..place, answers.iter().copied());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FormId, FormType as _,
        made_up::{forms, record},
    };

    #[test]
    fn important_topics_come_first() {
        let topic = |id, name: &str, priority: f32| {
            let fields = [(b"EDID", [name.as_bytes(), b"\0"].concat()), (b"PNAM", priority.to_le_bytes().to_vec())];
            record(Topic::TAG, id, &fields)
        };
        let forms = forms(&[topic(1, "beta", 50.0), topic(2, "Alpha", 50.0), topic(3, "Zeta", 90.0)]);
        let topics = || [1, 2, 3].map(|id| Link::new(FormId(id))).to_vec();
        let sorted = |order: TopicOrder| {
            let mut topics = topics();
            order.sort(&mut topics, &forms);
            topics.iter().map(|topic| topic.id.0).collect::<Vec<_>>()
        };
        assert_eq!(sorted(TopicOrder::Name), [2, 1, 3]);
        assert_eq!(sorted(TopicOrder::Priority), [3, 2, 1]);
    }

    #[test]
    fn answers_come_in_between() {
        let links = |ids: &[u32]| ids.iter().map(|&id| Link::new(FormId(id))).collect::<Vec<_>>();
        let mut topic = Topic { answers: links(&[1, 2]), ..Topic::default() };
        topic.insert_answers(1, &links(&[3, 4]));
        topic.insert_answers(9, &links(&[5]));
        assert_eq!(topic.answers, links(&[1, 3, 4, 2, 5]));
    }
}
