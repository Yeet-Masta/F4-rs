//! Holotapes in a terminal.

use std::time::Duration;

use super::{Content, Host, Mode, Part, Place, TerminalMenu, Word, buttons::ButtonsMessage};
use crate::menu::Reach;

impl<T: Copy + PartialEq> TerminalMenu<T> {
    /// Loads the holotape, which takes a moment.
    pub(super) fn load_tape<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        const LOADING_TIME: Duration = Duration::from_secs(2);

        if let Some(tape) = reach.engine.tape() {
            if tape.content == Content::Scene && tape.is_playing {
                self.offers_stop = reach.engine.pause_tape();
                self.show_page(reach);
                self.enter(Mode::List, reach);
                return;
            }
            if let Content::Pages(_) = tape.content {
                self.history.extend(self.page);
            }
            reach.engine.play("UITerminalHolotapeProgramLoad");
            for part in [Part::Header, Part::Welcome, Part::Body] {
                self.show(reach, part, false);
            }
            self.hide_list(reach);
            let text = reach.engine.word(Word::WAIT_FOR_HOLOTAPE);
            self.answer(reach, &text, if self.plays_tape_at_once { Duration::ZERO } else { LOADING_TIME });
            reach.engine.tell_tape_loaded();
        }
        self.enter(Mode::Tape, reach);
    }

    /// Plays the holotape, after it was loaded.
    pub(super) fn play_tape<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(tape) = reach.engine.tape() else { return };
        match tape.content {
            Content::Scene => {
                reach.engine.play_tape();
                self.offers_stop = true;
                self.go_to_list(reach);
            }
            Content::Program(file) if file.to_ascii_lowercase().contains(".swf") => {
                reach.engine.show_program(&file);
                self.page = reach.engine.first();
            }
            Content::Pages(page) => {
                self.page = page.or_else(|| reach.engine.first());
                self.go_to_list(reach);
            }
            Content::Program(_) | Content::Other => {}
        }
    }

    /// Gives the holotape back to the player, or asks for one. Terminals on the Pip-Boy have no place for one.
    pub(super) fn use_slot<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        if reach.engine.place() != Place::World {
            return;
        }
        if reach.engine.tape().is_some() {
            reach.engine.play("UITerminalHolotapeOut");
            reach.engine.eject_tape();
            reach.engine.send(ButtonsMessage::NameTape.into());
            self.show_page(reach);
        } else {
            reach.engine.ask_for_tape();
        }
    }

    pub(super) fn insert_tape<E: Host<Terminal = T>>(&mut self, number: u32, reach: &mut Reach<'_, E>) {
        if reach.engine.insert_tape(number) {
            reach.engine.play("UITerminalHolotapeIn");
            reach.engine.send(ButtonsMessage::NameTape.into());
            self.has_inserted_tape = true;
            self.load_tape(reach);
        }
    }

    /// Notices that a holotape came to its end, or that the button for it is of use now.
    pub(super) fn watch_tape<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let is_at_first_page = self.mode == Mode::List && self.page == reach.engine.first();
        if is_at_first_page && self.offers_stop && reach.engine.tape().is_some_and(|tape| !tape.is_playing) {
            self.offers_stop = false;
            self.show_page(reach);
        }
        let is_of_use = reach.engine.has_slot() && is_at_first_page && !self.is_writing(reach);
        if is_of_use != self.is_tape_button_on {
            self.is_tape_button_on = is_of_use;
            reach.engine.send(ButtonsMessage::SwitchTape.into());
        }
    }
}
