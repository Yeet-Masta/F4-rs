//! Whether there is anything to show: whether a game runs.
//!
//! The original also keeps here whether the player is dead, talks, is in V.A.T.S. and so on. Only the app on a phone gets
//! that, which is left out.

use f4_core::name::Name;

use super::data::{Group, Source, Tree};

/// Fills [`Group::Status`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Status;

impl<E> Source<E> for Status {
    fn group(&self) -> Group {
        Group::Status
    }

    fn fill(&mut self, tree: &mut Tree, _: &E, _: bool) {
        // Without this entry there is nothing to show either, as before the first game.
        tree.insert(tree.group(Group::Status), Name::new("IsDataUnavailable"), false);
    }

    fn update(&mut self, _: &mut Tree, _: &E) {}
}

#[cfg(test)]
mod tests {
    use super::Status;
    use crate::pipboy::data::{Group, Source, Tree};

    #[test]
    fn there_is_something_to_show_while_a_game_runs() {
        let mut tree = Tree::default();
        assert!(!tree.is_available());
        Status.fill(&mut tree, &(), true);
        assert!(tree.is_available());
        tree.clear(tree.group(Group::Status));
        assert!(!tree.is_available());
    }
}
