//! Questions about global variables, chance, menus and the platform.

use f4_ai::conditions::ParameterKind::{Form, Number};

use super::{Function, Player, form, one};

/// What these questions have to know.
pub trait Game: Player {
    /// Any whole number from 0 that is less than `count`.
    fn random_below(&mut self, count: u32) -> u32;

    /// Whether a menu is open that stops the game.
    fn is_in_menu(&self) -> bool;

    /// Whether the player does not want to see blood and lost limbs (`bDisableAllGore`).
    fn is_gore_disabled(&self) -> bool;
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Game>(id: u16) -> Option<Function<W>> {
    Some(match id {
        // The menu in the parameter is ignored, as in the original.
        36 => {
            Function::<W>::whether_asked("MenuMode", |world, _| world.is_in_menu()).with(one(Number)).without_subject()
        }
        74 => Function::<W>::asked("GetGlobalValue", |world, question| {
            form(question, 0).map_or(-1.0, |global| world.global(global))
        })
        .with(one(Form))
        .without_subject(),
        // From 0 to 99.
        77 => Function::<W>::special("GetRandomPercent", |world, _| Some(world.random_below(100) as f32))
            .without_subject(),
        309 => Function::<W>::whether_asked("IsXBox", |_, _| false).without_subject(),
        520 => Function::<W>::whether_asked("IsPS3", |_, _| false).without_subject(),
        547 => Function::<W>::whether_asked("IsGoreDisabled", |world, _| world.is_gore_disabled()).without_subject(),
        _ => return None,
    })
}
