//! Hacking, as one sees it. The game of words itself belongs to the [`Host`].

use std::time::Duration;

use super::{ANSWER_TIME, Answer, Direction, Host, Lit, LitKind, MENU, Mode, TerminalMenu, Word, hide};
use crate::{menu::Reach, movie::Value};

/// What the menu knows about the game of words.
#[derive(Clone, Debug, Default)]
pub(super) struct Hacking {
    /// Whether all letters of the board are there, so that the player can begin.
    has_begun: bool,
    /// Whether the player went to another place, which is not lit up yet.
    has_moved: bool,
    /// What is lit up.
    lit: Option<Lit>,
    is_locked_out: bool,
    /// When the terminal closes after the last wrong word.
    closes_at: Option<Duration>,
}

impl Hacking {
    fn is_going_on(&self) -> bool {
        self.has_begun && !self.is_locked_out
    }
}

impl<T: Copy + PartialEq> TerminalMenu<T> {
    /// Shows the board.
    pub(super) fn hack<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let text = reach.engine.word(Word::PASSWORD_REQUIRED);
        self.set(reach, "welcomeText", text);
        self.hide_list(reach);
        self.hacking = Hacking::default();
        let board = reach.engine.begin_hacking();
        self.tell(reach, "SetDisplayMode", &[true.into()]);
        self.show_text(reach, &board);
        self.enter(Mode::Hacking, reach);
    }

    /// Goes to what is next, with the number of an arrow key.
    pub(super) fn step<E: Host<Terminal = T>>(&mut self, key: u32, reach: &mut Reach<'_, E>) {
        let direction = match key {
            0x25 => Direction::Left,
            0x26 => Direction::Up,
            0x27 => Direction::Right,
            0x28 => Direction::Down,
            _ => return,
        };
        if self.hacking.is_going_on() {
            self.hacking.has_moved |= reach.engine.step(direction);
        }
    }

    /// Goes to what is under the mouse.
    pub(super) fn point_at<E: Host<Terminal = T>>(&mut self, letter: u32, line: u32, reach: &mut Reach<'_, E>) {
        self.hacking.has_moved |= reach.engine.point_at(letter, line);
    }

    /// Lights up what the player points at, and closes the terminal after the last wrong word.
    pub(super) fn go_on_hacking<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        const LOCKOUT_TIME: Duration = Duration::from_secs(3);

        if !self.hacking.has_begun {
            if !self.is_writing(reach) {
                self.hacking.has_begun = true;
                self.hacking.has_moved = true;
                reach.engine.show_help("HackingEntered");
            }
        } else if self.hacking.is_locked_out {
            let closes_at = *self.hacking.closes_at.get_or_insert(self.now + LOCKOUT_TIME);
            if self.now > closes_at {
                reach.engine.send(hide(MENU));
            }
        } else if std::mem::take(&mut self.hacking.has_moved) {
            self.light(reach);
        }
    }

    fn light<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let lit = reach.engine.lit();
        if lit.kind == LitKind::Word && self.hacking.lit.as_ref() == Some(&lit) {
            return;
        }
        reach.engine.play(match lit.kind {
            LitKind::Word | LitKind::Brackets => "UITerminalCharMultiple",
            LitKind::Letter => "UITerminalCharSingle",
        });
        let (rest_start, rest) = match &lit.rest {
            Some((start, letters)) => (f64::from(*start), &**letters),
            None => (-1.0, ""),
        };
        self.tell(
            reach,
            "ShowHackingHighlight",
            &[f64::from(lit.start).into(), (&*lit.letters).into(), rest_start.into(), rest.into()],
        );
        self.answer(reach, &format!("{}{rest}", lit.letters), ANSWER_TIME);
        self.hacking.lit = Some(lit);
    }

    /// Chooses what is lit up. Says whether the player can choose now.
    pub(super) fn choose_word<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        if !self.hacking.is_going_on() {
            return false;
        }
        match reach.engine.choose() {
            Answer::Accepted => self.get_in(reach),
            Answer::Denied { likeness } => {
                let text = reach.engine.word(Word::LIKENESS).replace("%d", &likeness.to_string());
                self.deny(&text, reach);
            }
            Answer::LockedOut => {
                reach.engine.show_help("TerminalLockout");
                self.hacking.is_locked_out = true;
                let text = reach.engine.word(Word::LOCKOUT);
                self.deny(&text, reach);
            }
            Answer::TriesReset => {
                self.log_word(reach, Word::TRIES_RESET);
                self.tell(reach, "ShowHackingGuesses", &[true.into()]);
                reach.engine.play("UITerminalPasswordHelpAttempts");
            }
            Answer::DudRemoved => {
                let board = reach.engine.board();
                self.show_text(reach, &board);
                self.tell(reach, "FinishAnimatingText", &[]);
                self.log_word(reach, Word::DUD_REMOVED);
                reach.engine.play("UITerminalPasswordHelpDud");
            }
            Answer::Error => self.log_word(reach, Word::ERROR),
        }
        reach.engine.play("UITerminalCharEnter");
        true
    }

    fn get_in<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let text = reach.engine.word(Word::ACCEPTED);
        self.answer(reach, &text, ANSWER_TIME);
        reach.engine.play("UITerminalPasswordGood");
        let nothing = [(-1.0).into(), Value::Null, (-1.0).into(), Value::Null];
        self.tell(reach, "ShowHackingHighlight", &nothing);
        self.go_to_list(reach);
    }

    fn deny<E: Host<Terminal = T>>(&mut self, reason: &str, reach: &mut Reach<'_, E>) {
        reach.engine.play("UITerminalPasswordBad");
        self.log_word(reach, Word::DENIED);
        self.log(reach, reason, false);
        self.tell(reach, "RemoveGuessBlock", &[]);
    }

    fn log_word<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>, word: Word) {
        let text = reach.engine.word(word);
        self.log(reach, text, true);
    }
}
