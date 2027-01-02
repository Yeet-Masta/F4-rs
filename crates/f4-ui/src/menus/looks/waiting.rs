//! Changes that wait until a head is made.

use super::{
    choices::Choices,
    editor::Editor,
    lists::number_of,
    undo::{Before, Work},
};

/// Whether a place that the movie chose is another one than before. It can also choose the number that stands for none.
pub(super) fn is_other(before: Option<usize>, place: usize) -> bool {
    number_of(before) as usize != place
}

/// Changes that come as soon as they can, each kind only once.
#[derive(Clone, Debug, Default)]
struct Changes {
    /// How much there is of the chosen change of a region.
    amount: Option<(u32, f32)>,
    /// Places of parts by their kind.
    parts: Vec<(u32, usize)>,
    hair_color: Option<usize>,
    eyes: Option<usize>,
    skin: Option<usize>,
}

/// What the player has done while the head was made.
#[derive(Clone, Debug, Default)]
pub(super) struct Waiting {
    /// Those before the looks are remembered.
    first: Changes,
    /// Those after it.
    then: Changes,
    /// What to remember in between.
    save: Option<(Work, u32)>,
}

impl Waiting {
    /// Where changes go that cannot happen now.
    fn last(&mut self) -> &mut Changes {
        if self.save.is_some() { &mut self.then } else { &mut self.first }
    }

    /// Changes a part of the head, now or later. Says whether it is another one.
    pub fn set_part(&mut self, kind: u32, place: usize, editor: &mut Editor, is_loading: bool) -> bool {
        let is_new = is_other(editor.part(kind), place);
        if is_new && (is_loading || self.save.is_some()) {
            let parts = &mut self.last().parts;
            parts.retain(|(other, _)| *other != kind);
            parts.push((kind, place));
        } else if is_new {
            editor.set_part(kind, place);
        }
        is_new
    }

    /// Changes how much there is of the chosen change of a region, now or later.
    pub fn set_amount(&mut self, region: u32, amount: f32, editor: &mut Editor, is_loading: bool) {
        if is_loading || self.save.is_some() {
            self.last().amount = Some((region, amount));
        } else {
            let (active, _) = editor.chosen_shape(region);
            editor.choose_shape(region, active, amount);
        }
    }

    pub fn set_hair_color(&mut self, place: usize, editor: &mut Editor, is_loading: bool) {
        if is_loading || self.save.is_some() {
            self.last().hair_color = Some(place);
        } else {
            editor.set_hair_color(place);
        }
    }

    pub fn set_skin(&mut self, place: usize, editor: &mut Editor, is_loading: bool) {
        if is_loading || self.save.is_some() {
            self.last().skin = Some(place);
        } else {
            editor.set_skin(place);
        }
    }

    /// Changes the eyes. Says whether they are others, if they could be changed now.
    pub fn set_eyes(&mut self, place: usize, editor: &mut Editor, is_loading: bool) -> Option<bool> {
        if is_loading || self.save.is_some() {
            self.last().eyes = Some(place);
            return None;
        }
        Some(self.set_part(Choices::EYES, place, editor, is_loading))
    }

    /// Remembers how somebody looks, as soon as what waits is done.
    pub fn remember(&mut self, work: Option<Work>, region: u32) {
        if self.save.is_some() {
            // What waits behind the first time comes before it now.
            self.first = self.then.clone();
        } else if let Some(work) = work {
            self.save = Some((work, region));
            self.then = self.first.clone();
        }
    }

    /// Forgets that something is to be remembered. Says whether that was so.
    pub fn forget(&mut self) -> bool {
        self.save.take().is_some()
    }

    /// Does what waits, as the head is ready. Gives what was to be remembered, once nothing comes before it any more.
    pub fn carry_out(&mut self, editor: &mut Editor) -> Option<Before> {
        let Changes { amount, mut parts, hair_color, eyes, skin } = std::mem::take(&mut self.first);
        let has_changed =
            amount.is_some() || !parts.is_empty() || hair_color.is_some() || eyes.is_some() || skin.is_some();
        if let Some((region, amount)) = amount {
            self.set_amount(region, amount, editor, false);
        }
        // The order matters for the list of parts that somebody has.
        parts.sort_by_key(|(kind, _)| *kind);
        for (kind, place) in parts {
            self.set_part(kind, place, editor, false);
        }
        if let Some(place) = hair_color {
            editor.set_hair_color(place);
        }
        if let Some(place) = eyes {
            self.set_part(Choices::EYES, place, editor, false);
        }
        if let Some(place) = skin {
            editor.set_skin(place);
        }
        if has_changed {
            return None;
        }
        let (work, region) = self.save.take()?;
        self.first = self.then.clone();
        Some(editor.remember(work, region))
    }
}
