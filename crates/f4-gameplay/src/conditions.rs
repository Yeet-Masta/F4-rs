//! What conditions can ask, such as whether somebody is dead or in a faction.
//!
//! [`f4_ai::conditions`] works out whom a condition is about and compares the answer. The answers come from here:
//! each function of the game has one line in the file of its subject, with its number, its name and what it wants to
//! know. What the functions have to know about the world they ask through small traits, one for each subject.
//!
//! Whoever has the world implements these traits, and answers [`Surroundings::signature`] and [`Surroundings::ask`]
//! with the [`Function`] that [`people::function`] or [`world::function`] finds.

pub mod people;
pub mod world;

use f4_ai::conditions::{Argument, ParameterKind, Question, Signature, Surroundings};
use f4_forms::Link;
use f4_world::{ActorKey, ReferenceKey};

/// A function that conditions can ask, for a world `W`.
#[derive(Debug)]
pub struct Function<W> {
    /// Its name in the game, in the console and in the editor.
    pub name: &'static str,
    /// What it wants to know.
    pub signature: Signature,
    answer: Answer<W>,
}

/// How a function finds its answer. What is true or false becomes 1 or 0.
#[derive(Debug)]
enum Answer<W> {
    /// Something that is true or false about somebody. It is false for what is no actor.
    Whether(fn(&W, ActorKey) -> bool),
    /// A number for somebody. It is 0 for what is no actor.
    HowMuch(fn(&W, ActorKey) -> f32),
    /// Something that is true or false, for functions that look at the whole question.
    WhetherAsked(fn(&W, &Question<'_>) -> bool),
    /// A number, for functions that look at the whole question.
    Asked(fn(&W, &Question<'_>) -> f32),
    /// For the few functions that may have no answer, or that make somebody look again.
    Special(fn(&mut W, &Question<'_>) -> Option<f32>),
}

impl<W: Surroundings> Function<W> {
    const fn about_somebody(name: &'static str, answer: Answer<W>) -> Self {
        Self { name, signature: Signature { needs_subject: true, parameters: [None; 2] }, answer }
    }

    /// The same function with these parameters.
    const fn with(mut self, parameters: [Option<ParameterKind>; 2]) -> Self {
        self.signature.parameters = parameters;
        self
    }

    /// The same function, which can also be asked about nobody.
    const fn without_subject(mut self) -> Self {
        self.signature.needs_subject = false;
        self
    }

    const fn whether(name: &'static str, is_true: fn(&W, ActorKey) -> bool) -> Self {
        Self::about_somebody(name, Answer::Whether(is_true))
    }

    const fn how_much(name: &'static str, number: fn(&W, ActorKey) -> f32) -> Self {
        Self::about_somebody(name, Answer::HowMuch(number))
    }

    const fn whether_asked(name: &'static str, is_true: fn(&W, &Question<'_>) -> bool) -> Self {
        Self::about_somebody(name, Answer::WhetherAsked(is_true))
    }

    const fn asked(name: &'static str, number: fn(&W, &Question<'_>) -> f32) -> Self {
        Self::about_somebody(name, Answer::Asked(number))
    }

    const fn special(name: &'static str, answer: fn(&mut W, &Question<'_>) -> Option<f32>) -> Self {
        Self::about_somebody(name, Answer::Special(answer))
    }

    /// Asks it. It says nothing if it cannot answer, and then the condition is not true.
    pub fn ask(&self, world: &mut W, question: &Question<'_>) -> Option<f32> {
        Some(match self.answer {
            Answer::Whether(is_true) => truth(subject(world, question).is_some_and(|actor| is_true(world, actor))),
            Answer::HowMuch(number) => subject(world, question).map_or(0.0, |actor| number(world, actor)),
            Answer::WhetherAsked(is_true) => truth(is_true(world, question)),
            Answer::Asked(number) => number(world, question),
            Answer::Special(answer) => return answer(world, question),
        })
    }
}

/// One parameter of a kind.
const fn one(kind: ParameterKind) -> [Option<ParameterKind>; 2] {
    [Some(kind), None]
}

/// Two parameters of these kinds.
const fn two(first: ParameterKind, second: ParameterKind) -> [Option<ParameterKind>; 2] {
    [Some(first), Some(second)]
}

/// The answer for something that is true or false.
fn truth(is_true: bool) -> f32 {
    if is_true { 1.0 } else { 0.0 }
}

/// Whom a question is about, if that is an actor.
fn subject(world: &impl Surroundings, question: &Question<'_>) -> Option<ActorKey> {
    world.actor(question.subject?)
}

/// Whom a question is about and the actor in its first parameter, if both are actors.
fn both(world: &impl Surroundings, question: &Question<'_>) -> Option<(ActorKey, ActorKey)> {
    Some((subject(world, question)?, actor(world, question, 0)?))
}

/// The actor in a parameter.
fn actor(world: &impl Surroundings, question: &Question<'_>, place: usize) -> Option<ActorKey> {
    world.actor(reference(question, place)?)
}

/// What is in the world in a parameter.
fn reference(question: &Question<'_>, place: usize) -> Option<ReferenceKey> {
    match question.arguments[place] {
        Argument::Reference(reference) => Some(reference),
        Argument::Nothing | Argument::Form(_) | Argument::Text(_) | Argument::Number(_) => None,
    }
}

/// The form in a parameter.
fn form<T>(question: &Question<'_>, place: usize) -> Option<Link<T>> {
    match question.arguments[place] {
        Argument::Form(form) => Some(Link::new(form.id)),
        Argument::Nothing | Argument::Reference(_) | Argument::Text(_) | Argument::Number(_) => None,
    }
}

/// The bits of the number in a parameter.
fn number(question: &Question<'_>, place: usize) -> u32 {
    match question.arguments[place] {
        Argument::Number(number) => number,
        Argument::Nothing | Argument::Reference(_) | Argument::Form(_) | Argument::Text(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use f4_ai::{conditions::Scope, packages::inputs::Inputs};
    use f4_forms::{FormId, condition::Condition, global::Global, keyword::Keyword, quest::Quest};
    use f4_world::{Reference, References};

    use super::{ActorKey, Argument, Function, Link, Question, ReferenceKey, Signature, Surroundings};

    /// A world of which only the references are known.
    #[derive(Default)]
    struct Place {
        references: References,
        looks: usize,
    }

    impl Surroundings for Place {
        fn reference(&self, id: FormId) -> Option<ReferenceKey> {
            self.references.key(id)
        }

        fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
            self.references.actor(reference)
        }

        fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
            None
        }

        fn combat_target(&self, _: ActorKey) -> Option<ReferenceKey> {
            None
        }

        fn killer(&self, _: ActorKey) -> Option<ReferenceKey> {
            None
        }

        fn command_target(&self) -> Option<ReferenceKey> {
            None
        }

        fn camera_subject(&self) -> Option<ReferenceKey> {
            None
        }

        fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
            None
        }

        fn event_member(&self, _: &Scope<'_>, _: u32) -> Option<ReferenceKey> {
            None
        }

        fn target_of_input(
            &self,
            _: &Inputs,
            _: u8,
            _: Option<ReferenceKey>,
            _: Option<Link<Quest>>,
        ) -> Option<ReferenceKey> {
            None
        }

        fn global(&self, _: Link<Global>) -> f32 {
            0.0
        }

        fn signature(&self, _: &Condition) -> Option<Signature> {
            None
        }

        fn ask(&mut self, _: u16, _: &Question<'_>) -> Option<f32> {
            None
        }
    }

    #[test]
    fn what_is_no_actor_has_the_answer_0() {
        let mut place = Place::default();
        let somebody = place.references.add(Reference::actor(FormId(1))).unwrap();
        let thing = place.references.add(Reference::object(FormId(2))).unwrap();
        let scope = Scope::default();
        let about = |subject| Question { subject, target: None, arguments: [Argument::Nothing; 2], scope: &scope };
        let whether = Function::<Place>::whether("IsSomebody", |_, _| true);
        let how_much = Function::<Place>::how_much("GetFingers", |_, _| 10.0);
        for (subject, answers) in [(Some(somebody), [1.0, 10.0]), (Some(thing), [0.0; 2]), (None, [0.0; 2])] {
            let asked = [&whether, &how_much].map(|function| function.ask(&mut place, &about(subject)));
            assert_eq!(asked, answers.map(Some));
        }
    }

    #[test]
    fn a_function_can_have_no_answer_and_change_the_world() {
        let function = Function::<Place>::special("Look", |place, _| {
            place.looks += 1;
            (place.looks > 1).then_some(3.0)
        });
        let mut place = Place::default();
        let scope = Scope::default();
        let question = Question { subject: None, target: None, arguments: [Argument::Nothing; 2], scope: &scope };
        assert_eq!([(); 2].map(|()| function.ask(&mut place, &question)), [None, Some(3.0)]);
    }
}
