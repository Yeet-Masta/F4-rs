//! Functions of the game, and the scripts that declare them.
//!
//! A script says which functions of its class the game does. Extenders of scripts add functions to classes of the game,
//! and new scripts that declare them. If one is there without the other, or they do not fit, the log says so.

use std::sync::Arc;

use f4_core::name::Name;

use super::{Body, Class, ClassId, Classes, Function, LinkProblem};
use crate::{Native, ValueType};

/// What is wrong between a function of the game and the script of its class. The function is not used then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BindProblem {
    /// The script does not have the function.
    #[error(
        "error: Native function {function} in empty state could find no matching function on linked type {class}. \
         Function will not be bound."
    )]
    NoMethod {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
    /// The function takes or gives something else in the script.
    #[error(
        "error: Native function {function} in empty state does not match existing signature on linked type {class}. \
         Function will not be bound."
    )]
    OtherMethod {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
    /// The script does not have the function, which needs no object.
    #[error(
        "error: Native static function {function} could find no matching static function on linked type {class}. \
         Function will not be bound."
    )]
    NoGlobal {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
    /// The function, which needs no object, takes or gives something else in the script.
    #[error(
        "error: Native static function {function} does not match existing signature on linked type {class}. \
         Function will not be bound."
    )]
    OtherGlobal {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
    /// Something took the place of a function before the script was there.
    #[error("warning: Replacing native function {function} on unlinked object {class}.")]
    Replaced {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
    /// The same, and the new one takes or gives something else.
    #[error("warning: Replacing native function {function} on unlinked object {class}, and the signature is changing.")]
    ReplacedByOther {
        /// The function.
        function: Name,
        /// The class.
        class: Name,
    },
}

/// What a function of the game takes and gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Signature {
    name: Name,
    is_global: bool,
    returns: ValueType,
    parameters: Vec<ValueType>,
}

impl Classes {
    /// Says that the game has a function. If its class is not linked yet, the two are compared once it is.
    ///
    /// The class is known then. As in the original, a script that only names it does not link it any more: whoever needs
    /// it does.
    pub fn expect_native<E>(&mut self, class: Name, name: Name, native: &Native<E>, problems: &mut Vec<LinkProblem>) {
        let (id, _) = self.name_class(class);
        let signature = Signature {
            name,
            is_global: !native.is_method(),
            returns: native.result().clone(),
            parameters: native.parameters().to_vec(),
        };
        if self.is_settled(id) {
            self.bind(id, &signature, problems);
            return;
        }
        let natives = &mut self.classes[id.0].natives;
        let old = natives.iter_mut().find(|old| old.name == name && old.is_global == signature.is_global);
        let Some(old) = old else {
            natives.push(signature);
            return;
        };
        let (function, is_same) = (name, *old == signature);
        *old = signature;
        problems.push(if is_same {
            BindProblem::Replaced { function, class }.into()
        } else {
            BindProblem::ReplacedByOther { function, class }.into()
        });
    }

    /// Compares a class with the functions that the game has for it. This is done for classes that cannot be used too.
    pub(super) fn bind_natives(&mut self, id: ClassId, problems: &mut Vec<LinkProblem>) {
        let natives = std::mem::take(&mut self.classes[id.0].natives);
        // The last one first, as in the original.
        for signature in natives.iter().rev() {
            self.bind(id, signature, problems);
        }
    }

    /// Lets the game do a function of a class, also if the script has code for it.
    fn bind(&mut self, id: ClassId, signature: &Signature, problems: &mut Vec<LinkProblem>) {
        let (function, class) = (signature.name, self.class(id).name);
        let Some(declared) = self.class(id).declared(signature) else {
            let problem = if signature.is_global {
                BindProblem::NoGlobal { function, class }
            } else {
                BindProblem::NoMethod { function, class }
            };
            problems.push(problem.into());
            return;
        };
        let parameters = declared.parameters.iter().map(|&(_, kind)| self.value_type(kind));
        let fits = self.value_type(declared.returns) == signature.returns
            && parameters.eq(signature.parameters.iter().cloned());
        if !fits {
            let problem = if signature.is_global {
                BindProblem::OtherGlobal { function, class }
            } else {
                BindProblem::OtherMethod { function, class }
            };
            problems.push(problem.into());
            return;
        }
        let bound = Function {
            parameters: declared.parameters.clone(),
            flags: declared.flags.clone(),
            body: Body::Native,
            ..**declared
        };
        let class = &mut self.classes[id.0];
        let functions =
            if signature.is_global { &mut class.globals } else { class.states.entry(Name::new("")).or_default() };
        functions.insert(function, Arc::new(bound));
    }
}

impl Class {
    /// The function of the script with this name, global or not. Those in states never belong to the game.
    fn declared(&self, signature: &Signature) -> Option<&Arc<Function>> {
        let functions = if signature.is_global { &self.globals } else { self.states.get(&Name::new(""))? };
        functions.get(&signature.name)
    }
}
