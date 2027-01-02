//! What the movie of a terminal shows.

use std::{sync::Arc, time::Duration};

use super::{Entry, Host, Mode, Outcome, Part, Place, TerminalMenu, Word, buttons::ButtonsMessage, without_returns};
use crate::{
    menu::Reach,
    movie::{Nobody, Value},
    objects,
};

impl<T: Copy + PartialEq> TerminalMenu<T> {
    /// Calls a function of the menu in the movie.
    pub(super) fn tell<E: Host<Terminal = T>>(
        &mut self,
        reach: &mut Reach<'_, E>,
        function: &str,
        arguments: &[Value],
    ) -> Value {
        match self.root.clone() {
            Some(root) => reach.invoke(self, &root, function, arguments),
            None => Value::Undefined,
        }
    }

    pub(super) fn set<E>(&self, reach: &mut Reach<'_, E>, name: &str, value: impl Into<Value>) {
        if let Some(root) = &self.root {
            reach.movie.set_member(root, name, value.into());
        }
    }

    pub(super) fn show<E>(&self, reach: &mut Reach<'_, E>, part: Part, is_shown: bool) {
        if let Some(part) = self.parts.get(part as usize) {
            reach.movie.set_member(part, "visible", is_shown.into());
        }
    }

    pub(super) fn show_header<E: Host<Terminal = T>>(&self, reach: &mut Reach<'_, E>) {
        let own = self.page.and_then(|page| reach.engine.header(page)).filter(|text| !text.is_empty());
        let header = own.unwrap_or_else(|| reach.engine.word(Word::HEADER));
        self.set(reach, "headerText", header);
        self.show(reach, Part::Header, true);
    }

    pub(super) fn show_welcome<E: Host<Terminal = T>>(&self, reach: &mut Reach<'_, E>) {
        if let Some(first) = reach.engine.first() {
            let welcome = without_returns(&reach.engine.welcome(first));
            self.set(reach, "welcomeText", &*welcome);
            self.show(reach, Part::Welcome, true);
        }
    }

    /// Shows a text, which appears letter by letter.
    pub(super) fn show_text<E>(&self, reach: &mut Reach<'_, E>, text: &str) {
        self.set(reach, "displayText", text);
        self.show(reach, Part::Body, true);
    }

    pub(super) fn show_body<E: Host<Terminal = T>>(&self, page: T, reach: &mut Reach<'_, E>) {
        match reach.engine.body(page) {
            Some(text) => {
                self.disable_list(reach);
                self.show_text(reach, &without_returns(&text));
            }
            None => self.show(reach, Part::Body, false),
        }
    }

    pub(super) fn show_picture<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>, file: &str) {
        let picture = Some(file).filter(|file| !file.is_empty()).and_then(|file| reach.engine.load_picture(file));
        let is_loaded = picture.is_some();
        if let Some(picture) = picture {
            self.picture = Arc::clone(&picture);
            self.tell(reach, "LoadDisplayImage", &[picture.into()]);
        }
        self.show(reach, Part::Picture, is_loaded);
    }

    /// Shows what the terminal does, or nothing any more.
    pub(super) fn answer<E>(&mut self, reach: &mut Reach<'_, E>, text: &str, time: Duration) {
        self.set(reach, "responseText", text);
        self.answer_until = (!text.is_empty()).then(|| self.now + time);
    }

    /// Writes a line below the others while the player hacks.
    pub(super) fn log<E: Host<Terminal = T>>(
        &mut self,
        reach: &mut Reach<'_, E>,
        text: impl Into<Value>,
        is_first: bool,
    ) {
        self.tell(reach, "PushResponseLog", &[text.into(), is_first.into()]);
    }

    /// Whether letters still appear.
    pub(super) fn is_writing<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) -> bool {
        self.tell(reach, "IsTextAnimating", &[]).is_true()
    }

    /// Says what the button that goes back does now.
    pub(super) fn name_exit<E: Host<Terminal = T>>(&self, reach: &mut Reach<'_, E>) {
        let goes_back = matches!(self.mode, Mode::Text | Mode::Picture) || !self.history.is_empty();
        reach.engine.send(ButtonsMessage::NameExit { goes_back }.into());
    }

    pub(super) fn disable_list<E>(&self, reach: &mut Reach<'_, E>) {
        if let Some(list) = self.parts.get(Part::List as usize) {
            reach.movie.set_member(list, "disableInput", true.into());
        }
    }

    pub(super) fn hide_list<E>(&self, reach: &mut Reach<'_, E>) {
        self.show(reach, Part::List, false);
        self.disable_list(reach);
    }

    /// The number of the entry that is chosen in the movie.
    pub(super) fn selected<E>(&self, reach: &mut Reach<'_, E>) -> u32 {
        let list = self.parts.get(Part::List as usize);
        list.map_or(0, |list| reach.movie.member(list, "selectedIndex").unsigned())
    }

    /// Shows the page with its entries.
    pub(super) fn show_page<E: Host<Terminal = T>>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(page) = self.page else { return };
        self.show_body(page, reach);
        self.show_picture(reach, "");

        self.entries = reach.engine.entries(page);
        if reach.engine.first() == Some(page) && reach.engine.place() == Place::World && reach.engine.tape().is_some() {
            self.entries.push(self.tape_entry(page, reach.engine));
        }
        if let Some(list) = self.parts.get(Part::List as usize).cloned() {
            reach.movie.set_member(&list, "selectedIndex", Value::Integer(-1));
            if let Value::Object(shown) = reach.movie.member(&list, "entryList") {
                objects::clear(reach.movie, &shown);
                for entry in &self.entries {
                    let Value::Object(line) = reach.movie.create_object(None) else { continue };
                    let text = format!("[{}]", without_returns(&entry.text));
                    reach.movie.set_member(&line, "fullText", (&*text).into());
                    reach.movie.set_member(&line, "text", "".into());
                    objects::push(reach.movie, &shown, line.into());
                }
            }
            reach.movie.invoke(&list, "InvalidateData", &[], &mut Nobody);
        }
        self.show(reach, Part::List, true);
        self.tell(reach, "StartTimer", &[]);
    }

    pub(super) fn tape_entry<E: Host<Terminal = T>>(&self, page: T, host: &E) -> Entry<T> {
        Entry {
            terminal: page,
            id: None,
            text: host.word(if self.offers_stop { Word::STOP_TAPE } else { Word::PLAY_TAPE }),
            response: Arc::default(),
            outcome: Outcome::Tape,
            goes_to_top: false,
            redraws: false,
        }
    }
}
