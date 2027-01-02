//! Which models a showcase needs, and for how long.

/// How many models a showcase keeps, so that they are there at once if the player goes back in a list.
const MOST: usize = 7;

/// The models that were shown last, and the one that is wanted now.
#[derive(Clone, Debug)]
pub struct Kept<Id> {
    /// The newest one is the last.
    models: Vec<Id>,
    wanted: Option<Id>,
}

/// What has to be done before something can be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Its model has to be loaded.
    Load,
    /// Its model is there.
    Ready,
    /// Nothing, as things are not shown.
    Nothing,
}

impl<Id> Default for Kept<Id> {
    fn default() -> Self {
        Self { models: Vec::new(), wanted: None }
    }
}

impl<Id: PartialEq> Kept<Id> {
    pub(super) fn ask(&mut self, id: Id) -> Need {
        let need = if self.models.contains(&id) { Need::Ready } else { Need::Load };
        self.wanted = Some(id);
        need
    }

    pub(super) fn is_wanted(&self, id: &Id) -> bool {
        self.wanted.as_ref() == Some(id)
    }

    /// Takes a model that is shown now, and gives back one that is too old.
    pub(super) fn arrive(&mut self, id: Id) -> Option<Id> {
        self.wanted = None;
        self.models.retain(|other| *other != id);
        self.models.push(id);
        (self.models.len() > MOST).then(|| self.models.remove(0))
    }

    pub(super) fn forget_wish(&mut self) {
        self.wanted = None;
    }

    pub(super) fn let_go(&mut self) -> Vec<Id> {
        std::mem::take(&mut self.models)
    }
}
