//! Keywords that say what to do with a model.
//!
//! When a weapon or another object is put together, each of its keywords of the kind
//! [`FunctionCall`](super::KeywordKind::FunctionCall) is carried out. Its name has the function and what it works on,
//! as in `remapNode_CMuzzle_P-MuzzleMove`.

use f4_core::name::Name;

use super::{Keyword, KeywordKind};
use crate::Form;

/// What a keyword does with a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelCall {
    /// Hangs a node, with all that hangs on it, where a part of the model has room for it. So a muzzle flash gets to
    /// the end of a longer barrel.
    MoveNode {
        /// The node.
        node: Name,
        /// The name of the connect point where it belongs.
        to: Name,
    },
}

impl ModelCall {
    /// What a keyword does. Only those of the right kind do something, and only if the game knows the function.
    pub fn of(keyword: &Form<Keyword>) -> Option<Self> {
        if keyword.data.kind != KeywordKind::FunctionCall {
            return None;
        }
        Self::parse(&keyword.name?)
    }

    /// Takes the name of a keyword apart. Words are separated by one or more underscores.
    fn parse(name: &str) -> Option<Self> {
        const USUAL_NODE: &str = "ProjectileNode";
        const USUAL_PLACE: &str = "P-ProjectileNode";

        let mut words = name.split('_').filter(|word| !word.is_empty());
        if !words.next()?.eq_ignore_ascii_case("remapNode") {
            return None;
        }
        let node = Name::new(words.next().unwrap_or(USUAL_NODE));
        Some(Self::MoveNode { node, to: Name::new(words.next().unwrap_or(USUAL_PLACE)) })
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::ModelCall;

    #[test]
    fn names_say_what_to_do() {
        let call = |node, to| Some(ModelCall::MoveNode { node: Name::new(node), to: Name::new(to) });
        assert_eq!(ModelCall::parse("remapNode_CMuzzle_P-MuzzleMove"), call("CMuzzle", "P-MuzzleMove"));
        assert_eq!(ModelCall::parse("__REMAPNODE__CMuzzle"), call("CMuzzle", "P-ProjectileNode"));
        assert_eq!(ModelCall::parse("remapNode"), call("ProjectileNode", "P-ProjectileNode"));
        assert_eq!(ModelCall::parse("remap_CMuzzle"), None);
        assert_eq!(ModelCall::parse("_"), None);
    }
}
