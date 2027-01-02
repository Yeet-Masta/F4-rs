//! Which text and which model a loading screen shows.

use f4_core::random::Random;
use f4_forms::{Form, FormId, Forms, message::LoadingScreen};

/// The screens that can be shown while the player waits, in the order in which they are chosen from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hints {
    /// Those for the text. The ones with conditions come first.
    waiting: Vec<FormId>,
    /// How many at the beginning of `waiting` have conditions, which are chosen before all others.
    special: usize,
    /// The one with the model, until its text is shown.
    with_model: Option<FormId>,
}

impl Hints {
    /// Finds the screens that can be shown, and chooses one with a model.
    ///
    /// `can_show` says whether the conditions of a screen are true for the player. Screens with conditions go before those
    /// without, as they are about the place or what the player does.
    pub fn new(forms: &Forms, mut can_show: impl FnMut(&LoadingScreen) -> bool, random: &mut Random) -> Self {
        let screens = forms.loading_screens.iter().filter(|screen| can_show(&screen.data));
        let mut all: Vec<&Form<LoadingScreen>> = screens.collect();
        let mut models: Vec<_> = all.iter().copied().filter(|screen| has_model(&screen.data)).collect();
        let special = all.iter().filter(|screen| is_special(&screen.data)).count();
        let special_models = models.iter().filter(|screen| is_special(&screen.data)).count();
        sort(&mut all);
        sort(&mut models);

        let count = if special_models > 0 { special_models } else { models.len() };
        let with_model = (count > 0).then(|| models[random.below(count as u32) as usize].id);
        let waiting = all.iter().map(|screen| screen.id).filter(|id| Some(*id) != with_model).collect();
        Self { waiting, special, with_model }
    }

    /// The screen with the model, if its text was not shown yet.
    pub fn with_model(&self) -> Option<FormId> {
        self.with_model
    }

    /// The model is shown now. The next text is that of another screen.
    pub(super) fn forget_model(&mut self) {
        self.with_model = None;
    }

    /// Chooses the next text. Each is shown once.
    ///
    /// Screens with conditions come first only the first time, or as long as there are some if `special_first` is set.
    pub fn next(&mut self, special_first: bool, random: &mut Random) -> Option<FormId> {
        if let Some(screen) = self.with_model {
            self.special = 0;
            return Some(screen);
        }
        let count = if self.special > 0 { self.special } else { self.waiting.len() };
        if count == 0 {
            return None;
        }
        let place = random.below(count as u32) as usize;
        self.special = if special_first { self.special.saturating_sub(1) } else { 0 };
        (place < self.waiting.len()).then(|| self.waiting.remove(place))
    }
}

fn has_model(screen: &LoadingScreen) -> bool {
    screen.model.as_ref().is_some_and(|model| model.object.is_some())
}

fn is_special(screen: &LoadingScreen) -> bool {
    !screen.conditions.0.is_empty()
}

/// Brings the screens with conditions to the front, in the order in which the original has them after its quicksort. That
/// one mixes the others, and the same dice have to choose the same screen.
fn sort(screens: &mut [&Form<LoadingScreen>]) {
    let mut rest = screens;
    while rest.len() > 1 {
        let pivot = is_special(&rest[0].data);
        let (mut left, mut right) = (0, rest.len() - 1);
        while left < right {
            while left < right && pivot && !is_special(&rest[right].data) {
                right -= 1;
            }
            while left < right && (!pivot || is_special(&rest[left].data)) {
                left += 1;
            }
            if left < right {
                rest.swap(left, right);
            }
        }
        rest.swap(0, right);
        let (before, after) = rest.split_at_mut(right);
        sort(before);
        rest = &mut after[1..];
    }
}
