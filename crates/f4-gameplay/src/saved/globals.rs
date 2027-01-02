//! Global variables in the running game.

use std::collections::HashMap;

use f4_forms::{Form, FormId, Forms, Link, global::Global};
use f4_save::{player, quest::GlobalValue};
use f4_world::calendar::Calendar;

/// The values that global variables have now.
///
/// Those that the time is made of are in the [`Calendar`], so each call needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Globals {
    /// Those that are not as their records say.
    values: HashMap<FormId, f32>,
}

impl Globals {
    /// The flag of a variable that never changes. Saves do not have it.
    const IS_CONSTANT: u32 = 1 << 6;

    /// `PlayCredits`, which is 0 if no plugin has it.
    const PLAY_CREDITS: FormId = FormId(0x63);
    /// Those that are there without any plugin: the ones of the time, and [`PLAY_CREDITS`](Self::PLAY_CREDITS).
    const MADE_BY_GAME: [FormId; 7] =
        [FormId(0x35), FormId(0x36), FormId(0x37), FormId(0x38), FormId(0x39), FormId(0x3a), Self::PLAY_CREDITS];

    /// How much a variable is now, if there is one.
    pub fn get(&self, global: Link<Global>, calendar: &Calendar, forms: &Forms) -> Option<f32> {
        // Only asked for, so a copy will do.
        let of_time = calendar.clone().global_mut(global.id).copied();
        of_time
            .or_else(|| self.values.get(&global.id).copied())
            .or_else(|| forms.get(global).map(|global| global.data.value))
            .or((global.id == Self::PLAY_CREDITS).then_some(0.0))
    }

    /// Changes a variable.
    pub fn set(&mut self, global: Link<Global>, value: f32, calendar: &mut Calendar) {
        match calendar.global_mut(global.id) {
            Some(of_time) => *of_time = value,
            None => {
                self.values.insert(global.id, value);
            }
        }
    }

    /// Takes over the values of a save. All others are as their records say again.
    ///
    /// As in the original, variables whose plugin is gone are forgotten, and those stay as they are that became
    /// constant since.
    pub fn load(saved: &player::Globals, calendar: &mut Calendar, forms: &Forms) -> Self {
        let mut globals = Self::default();
        for &GlobalValue { global, value } in &saved.values {
            if forms.globals.get(global).map_or(Self::MADE_BY_GAME.contains(&global), Self::is_saved) {
                globals.set(Link::new(global), value, calendar);
            }
        }
        calendar.continue_from_save();
        globals
    }

    /// The values for a save: those that the original makes itself, and then the others in the order of the plugins.
    pub fn saved(&self, calendar: &Calendar, forms: &Forms) -> player::Globals {
        let others = forms.globals.iter().filter(|form| Self::is_saved(form)).map(|form| form.id);
        let others = others.filter(|id| !Self::MADE_BY_GAME.contains(id));
        let value = |global| Some(GlobalValue { global, value: self.get(Link::new(global), calendar, forms)? });
        player::Globals { values: Self::MADE_BY_GAME.into_iter().chain(others).filter_map(value).collect() }
    }

    fn is_saved(form: &Form<Global>) -> bool {
        form.flags & Self::IS_CONSTANT == 0
    }
}
