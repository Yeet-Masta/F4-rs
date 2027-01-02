//! Functions of `Terminal`.

use f4_forms::{Link, activator};
use f4_script::{Call, Natives, Object};

use super::{Basics, classes::Terminal, link};

/// Who can show terminals away from where they stand.
pub trait Pipboy: Basics {
    /// Lets the player raise their Pip-Boy, which shows a terminal.
    fn show_terminal(&mut self, terminal: Link<activator::Terminal>);
}

/// Adds the functions of this class.
pub fn add_to<W: Pipboy>(natives: &mut Natives<W>) {
    natives.class::<Terminal>().method("ShowOnPipboy", show_on_pipboy);
}

/// `Function ShowOnPipboy() native`
fn show_on_pipboy<W: Pipboy>(_: &mut Call<'_>, world: &mut W, terminal: Object<Terminal>) {
    if let Some(terminal) = link(Some(terminal)) {
        world.show_terminal(terminal);
    }
}
