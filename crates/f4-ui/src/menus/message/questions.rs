//! Questions that wait for the player.

use std::{cmp::Ordering, sync::Arc};

use crate::menu::Depth;

/// Something to read, with buttons to answer it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question<A> {
    /// The text. White space at its end is taken away.
    pub text: Arc<str>,
    /// What the buttons say. One that says nothing is not shown, but counts.
    pub buttons: Vec<Arc<str>>,
    /// Who wants to know which button was pressed.
    pub asker: Option<A>,
    /// What it is about.
    pub topic: Topic,
    /// Whether menus below get no keys meanwhile.
    pub is_modal: bool,
    /// Whether it is left out if the question before it had the same text.
    pub is_once: bool,
}

impl<A> Question<A> {
    /// Something that only has to be read.
    pub fn notice(text: &str, topic: Topic, asker: Option<A>) -> Self {
        Self::new(text, ["$OK"], topic, asker)
    }

    /// Something to agree to. "Yes" is the first button, or the second one if the answer should be "no" rather.
    pub fn yes_or_no(text: &str, no_is_first: bool, topic: Topic, asker: Option<A>) -> Self {
        let buttons = if no_is_first { ["$No", "$Yes"] } else { ["$Yes", "$No"] };
        Self::new(text, buttons, topic, asker)
    }

    /// Something with any buttons.
    pub fn new<'a>(text: &str, buttons: impl IntoIterator<Item = &'a str>, topic: Topic, asker: Option<A>) -> Self {
        let buttons = buttons.into_iter().map(Arc::from).collect();
        Self { text: text.into(), buttons, asker, topic, is_modal: true, is_once: false }
    }

    /// The buttons that say something, with their places.
    pub(super) fn shown_buttons(&self) -> impl Iterator<Item = (u32, Arc<str>)> {
        let buttons = (0..).zip(self.buttons.iter().cloned());
        buttons.filter(|(_, text)| !text.bytes().all(is_space))
    }
}

/// What a question is about. Topics can be [silenced](Questions::silence).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Topic {
    /// The game itself: quests, scripts, and what menus ask. Nothing else is shown below the menus that stop the game.
    #[default]
    Game,
    /// A warning for who makes the game or a mod, by its number in the original: 0 to 33 without 26.
    Warning(u8),
}

impl Topic {
    pub(super) fn depth(self) -> Depth {
        match self {
            Self::Game => Depth::GameMessage,
            Self::Warning(_) => Depth::AboveButtonBar,
        }
    }
}

/// The questions that wait for the player, in the order in which they are shown.
#[derive(Clone, Debug)]
pub struct Questions<A> {
    /// The next one is the last.
    waiting: Vec<Question<A>>,
    silent: Vec<Topic>,
    /// What the question was about that was answered last.
    answered: Option<Topic>,
}

impl<A> Default for Questions<A> {
    fn default() -> Self {
        Self { waiting: Vec::new(), silent: Vec::new(), answered: None }
    }
}

impl<A> Questions<A> {
    /// Adds a question, and after it, [`opening`](super::opening) is to be sent.
    ///
    /// Warnings come first. Among others, the first ones are in order, but a fourth one can be shown before the third, as
    /// in the original.
    pub fn ask(&mut self, mut question: Question<A>) {
        question.text = cleaned(&question.text).into();
        let depth = question.topic.depth();
        let place = self.place_for(depth);
        self.waiting.insert(place, question);
    }

    /// Adds a question if none with the same text waits already, in any case of its letters.
    pub fn ask_once(&mut self, question: Question<A>) {
        if !self.waiting.iter().any(|other| other.text.eq_ignore_ascii_case(&question.text)) {
            self.ask(Question { is_once: true, ..question });
        }
    }

    /// Where a question with this depth goes: beside the first one of its kind that a search by halves meets.
    fn place_for(&self, depth: Depth) -> usize {
        let (mut first, mut end) = (0, self.waiting.len());
        while first < end {
            let middle = first + (end - first - 1) / 2;
            match depth.cmp(&self.waiting[middle].topic.depth()) {
                Ordering::Greater => first = middle + 1,
                Ordering::Less => end = middle,
                Ordering::Equal => return middle,
            }
        }
        first
    }

    /// Whether nobody asks anything.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Takes the next question that is to be shown, after one with the text `before`.
    pub(super) fn next(&mut self, before: Option<&str>) -> Option<Question<A>> {
        while let Some(question) = self.waiting.pop() {
            let is_repeated = question.is_once
                && before.is_some_and(|before| !before.is_empty() && before.eq_ignore_ascii_case(&question.text));
            if !self.silent.contains(&question.topic) && !is_repeated {
                return Some(question);
            }
        }
        None
    }

    pub(super) fn note_answered(&mut self, topic: Topic) {
        self.answered = Some(topic);
    }

    /// Shows nothing more about what the last answered question was about.
    pub fn silence(&mut self) {
        self.silent.extend(self.answered);
    }
}

/// The text without white space at its end. Plugins have both signs for the end of a line, of which movies need one, so
/// the other one becomes a space. A text of white space alone keeps its length.
fn cleaned(text: &str) -> String {
    let end = text.trim_end_matches(|letter: char| letter.is_ascii() && is_space(letter as u8));
    let text = if end.is_empty() { text } else { end };
    text.replace('\r', " ")
}

fn is_space(letter: u8) -> bool {
    matches!(letter, b' ' | b'\t' | b'\n' | b'\r')
}

#[cfg(test)]
mod tests {
    use super::{Question, Questions, Topic, cleaned};

    fn about(text: &str, topic: Topic) -> Question<()> {
        Question::notice(text, topic, None)
    }

    fn texts(mut questions: Questions<()>) -> Vec<String> {
        std::iter::from_fn(|| questions.next(None)).map(|question| question.text.to_string()).collect()
    }

    #[test]
    fn warnings_come_first() {
        let mut questions = Questions::default();
        for (text, topic) in [("a", Topic::Game), ("b", Topic::Warning(3)), ("c", Topic::Game)] {
            questions.ask(about(text, topic));
        }
        assert_eq!(texts(questions), ["b", "a", "c"]);
    }

    #[test]
    fn the_fourth_question_overtakes_the_third() {
        let mut questions = Questions::default();
        for text in ["1", "2", "3", "4"] {
            questions.ask(about(text, Topic::Game));
        }
        assert_eq!(texts(questions), ["1", "2", "4", "3"]);
    }

    #[test]
    fn silent_and_repeated_questions_are_left_out() {
        let mut questions = Questions::default();
        questions.note_answered(Topic::Warning(4));
        questions.silence();
        questions.ask(about("loud", Topic::Warning(4)));
        questions.ask_once(about("Same", Topic::Game));
        questions.ask_once(about("SAME", Topic::Game));
        assert_eq!(questions.waiting.len(), 2);
        assert_eq!(questions.next(Some("same")), None);
    }

    #[test]
    fn texts_lose_their_end() {
        let texts = ["one\r\ntwo \r\n", " \r\n", "", "\u{e9} "];
        assert_eq!(texts.map(cleaned), ["one \ntwo", "  \n", "", "\u{e9}"]);
    }

    #[test]
    fn buttons_without_text_count() {
        let question = Question::<()>::new("", ["Yes", " ", "No"], Topic::Game, None);
        let shown: Vec<_> = question.shown_buttons().map(|(place, text)| (place, text.to_string())).collect();
        assert_eq!(shown, [(0, "Yes".to_owned()), (2, "No".to_owned())]);
    }
}
