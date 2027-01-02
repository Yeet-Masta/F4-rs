//! Conditions: questions about somebody that decide what they say, do or can use.
//!
//! [`Scope::holds`] works out whom a condition is about and what its function is asked, and compares the answer.
//! What the functions know stands elsewhere: whoever has the world implements [`Surroundings`].

use std::borrow::Cow;

use f4_forms::{
    Any, FormId, Forms, Link,
    condition::{Condition, Conditions, Parameter, ParametersAre, Subject, Value},
    global::Global,
    keyword::Keyword,
    quest::Quest,
};
use f4_world::{ActorKey, ReferenceKey};

use crate::packages::inputs::{self, Inputs};

/// What a parameter of a function is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParameterKind {
    /// Something that is in the world.
    Reference,
    /// Any other form.
    Form,
    /// Text.
    Text,
    /// A number. What it means depends on the function.
    Number,
}

/// What a function for conditions wants to know before it answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Signature {
    /// Whether it can only be asked about something that is in the world.
    pub needs_subject: bool,
    /// What its parameters are. Nothing for those that it does not have.
    pub parameters: [Option<ParameterKind>; 2],
}

/// What a function gets for a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Argument<'a> {
    /// Nothing, as the condition or the world has nothing for it.
    Nothing,
    /// Something that is in the world.
    Reference(ReferenceKey),
    /// Any other form.
    Form(Link<Any>),
    /// Text.
    Text(&'a str),
    /// The bits of a number. See [`halves`] for functions with three parameters.
    Number(u32),
}

/// What a function is asked.
#[derive(Clone, Debug, PartialEq)]
pub struct Question<'a> {
    /// Whom or what it is about.
    pub subject: Option<ReferenceKey>,
    /// Whom or what else it is about.
    pub target: Option<ReferenceKey>,
    /// Its parameters.
    pub arguments: [Argument<'a>; 2],
    /// Where it is asked.
    pub scope: &'a Scope<'a>,
}

/// Whom conditions are about, and where they are asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope<'a> {
    /// Whom or what they are about, if they do not say something else.
    pub subject: Option<ReferenceKey>,
    /// What the subject does something with.
    pub target: Option<ReferenceKey>,
    /// The quest that they belong to, whose aliases they can name.
    pub quest: Option<Link<Quest>>,
    /// The inputs of the package that they belong to. Those of somebody who does it can be others than its record has,
    /// such as what they found.
    pub inputs: Option<Cow<'a, Inputs>>,
    /// The person who does the package, if that is not the subject.
    pub actor: Option<ActorKey>,
    /// Other forms that an entry of a perk is about.
    pub other_forms: OtherForms,
}

/// A few forms, each once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OtherForms(Vec<FormId>);

impl OtherForms {
    /// How many there can be. As in the original, more of them are ignored.
    const MOST: usize = 5;

    /// Adds a form, if it is not there yet.
    pub fn add(&mut self, form: FormId) {
        if self.0.len() < Self::MOST && !self.0.contains(&form) {
            self.0.push(form);
        }
    }

    /// All of them, in the order in which they were added.
    pub fn as_slice(&self) -> &[FormId] {
        &self.0
    }
}

/// What conditions have to know about the world, and the functions that answer.
pub trait Surroundings {
    /// The reference with this number, if it is in the world.
    fn reference(&self, id: FormId) -> Option<ReferenceKey>;

    /// The actor that a reference is, if it is one.
    fn actor(&self, reference: ReferenceKey) -> Option<ActorKey>;

    /// What a reference is linked to with this label.
    fn linked(&self, reference: ReferenceKey, label: Option<Link<Keyword>>) -> Option<ReferenceKey>;

    /// Whom an actor fights.
    fn combat_target(&self, actor: ActorKey) -> Option<ReferenceKey>;

    /// Who killed an actor.
    fn killer(&self, actor: ActorKey) -> Option<ReferenceKey>;

    /// What the player points at to give a command.
    fn command_target(&self) -> Option<ReferenceKey>;

    /// What the camera shows at this moment, if it follows an event, such as a shot in V.A.T.S.
    fn camera_subject(&self) -> Option<ReferenceKey>;

    /// What fills an alias of a quest.
    fn alias(&self, quest: Link<Quest>, alias: u32) -> Option<ReferenceKey>;

    /// A part of the event for which the quest starts or has started, such as who was killed.
    fn event_member(&self, scope: &Scope<'_>, member: u32) -> Option<ReferenceKey>;

    /// What the input of a package with a number [means now](Inputs::target): a reference, or the one of a list of
    /// objects that is its turn.
    fn target_of_input(
        &self,
        inputs: &Inputs,
        number: u8,
        person: Option<ReferenceKey>,
        quest: Option<Link<Quest>>,
    ) -> Option<ReferenceKey>;

    /// The value of a global variable.
    fn global(&self, global: Link<Global>) -> f32;

    /// What the function of a condition wants to know, or nothing if there is no such function.
    ///
    /// It can depend on the other parameters, as for what V.A.T.S. knows.
    fn signature(&self, condition: &Condition) -> Option<Signature>;

    /// Asks the function with this number. It says nothing if it cannot answer, and then the condition is not true.
    fn ask(&mut self, function: u16, question: &Question<'_>) -> Option<f32>;
}

impl<'a> Scope<'a> {
    /// The scope for conditions of a form, without whom they are about.
    ///
    /// Answers, quests, packages and scenes belong to a quest. Others have no scope of their own. For packages, the
    /// inputs are those of the record, as for somebody who thinks about whether to begin with it.
    pub fn of(forms: &'a Forms, form: FormId) -> Self {
        let quest = match forms.type_of(form).map(|tag| tag.0).as_ref() {
            Some(b"INFO") => forms
                .answers
                .get(form)
                .and_then(|answer| forms.get(answer.data.topic?))
                .and_then(|topic| topic.data.quest),
            Some(b"QUST") => Some(Link::new(form)),
            Some(b"PACK") => forms.packages.get(form).and_then(|package| package.data.quest),
            Some(b"SCEN") => forms.scenes.get(form).and_then(|scene| scene.data.quest),
            _ => None,
        };
        let inputs = forms.packages.get(form).map(|package| Cow::Owned(Inputs::from(&package.data)));
        Self { quest, inputs, ..Self::default() }
    }

    /// Whether all conditions are true here.
    pub fn all_hold(&self, conditions: &Conditions, world: &mut impl Surroundings) -> bool {
        conditions.hold(|condition| self.holds(condition, world))
    }

    /// Whether all conditions are true here if those with one function are not looked at, but taken as true.
    ///
    /// Menus for crafting and workshops ask this way.
    pub fn all_hold_but_for(&self, function: u16, conditions: &Conditions, world: &mut impl Surroundings) -> bool {
        conditions.hold(|condition| condition.function == function || self.holds(condition, world))
    }

    /// Whether a condition is true here.
    pub fn holds(&self, condition: &Condition, world: &mut impl Surroundings) -> bool {
        let Some(signature) = world.signature(condition) else { return false };
        let (mut subject, mut target) = self.subject_and_target(condition, world);
        // The flag swaps them, if there are both.
        if condition.has_flag_16 && subject.is_some() && target.is_some() {
            (subject, target) = (target, subject);
        }
        if signature.needs_subject && subject.is_none() {
            return false;
        }

        let argument = |place: usize| {
            let Some(kind) = signature.parameters[place] else { return Argument::Nothing };
            self.argument(kind, &condition.parameters[place], condition.parameters_are, world)
        };
        let mut arguments = [argument(0), argument(1)];
        if condition.parameters_are == ParametersAre::Themselves
            && signature.parameters[0] == Some(ParameterKind::Reference)
            && arguments[0] == Argument::Nothing
        {
            arguments[0] = target.map_or(Argument::Nothing, Argument::Reference);
        }

        let question = Question { subject, target, arguments, scope: self };
        let Some(answer) = world.ask(condition.function, &question) else { return false };
        let value = match condition.value {
            Value::Number(number) => number,
            Value::Global(global) => global.map_or(0.0, |global| world.global(global)),
        };
        condition.comparison.holds(answer, value)
    }

    /// Whom or what a condition is about, and its target.
    fn subject_and_target(
        &self,
        condition: &Condition,
        world: &impl Surroundings,
    ) -> (Option<ReferenceKey>, Option<ReferenceKey>) {
        let Self { subject, target, .. } = *self;
        match condition.subject {
            Subject::Itself | Subject::Unknown(_) => (subject, target),
            Subject::Target => (target, subject),
            Subject::Reference => (condition.reference.and_then(|link| world.reference(link.id)), target),
            Subject::CombatTarget => {
                let enemy = subject.and_then(|subject| world.combat_target(world.actor(subject)?));
                (enemy, subject)
            }
            Subject::LinkedReference => {
                (subject.and_then(|subject| world.linked(subject, condition.link_keyword)), None)
            }
            Subject::QuestAlias => (self.quest.and_then(|quest| world.alias(quest, condition.subject_data)), None),
            Subject::PackageData => {
                // Only the lowest byte counts.
                let number = condition.subject_data as u8;
                let person = subject.map(|subject| self.actor.map_or(subject, ReferenceKey::from));
                (person.and_then(|person| self.target_of_input(number, Some(person), world)), None)
            }
            Subject::EventData => (world.event_member(self, condition.subject_data), None),
            Subject::CommandTarget => (world.command_target(), target),
            Subject::EventCameraReference => (world.camera_subject(), target),
            // What is no actor has no killer, and is asked itself.
            Subject::MyKiller => match subject.and_then(|subject| world.actor(subject)) {
                Some(actor) => (world.killer(actor), target),
                None => (subject, target),
            },
        }
    }

    /// What a function gets for a parameter of this kind.
    fn argument<'p>(
        &self,
        kind: ParameterKind,
        parameter: &'p Parameter,
        meaning: ParametersAre,
        world: &impl Surroundings,
    ) -> Argument<'p> {
        let reference = |found: Option<ReferenceKey>| found.map_or(Argument::Nothing, Argument::Reference);
        match (meaning, kind) {
            (ParametersAre::Themselves, ParameterKind::Reference) => reference(world.reference(parameter.form)),
            (ParametersAre::Aliases, ParameterKind::Reference) => {
                reference(self.quest.and_then(|quest| world.alias(quest, parameter.number)))
            }
            (ParametersAre::PackageData, ParameterKind::Reference) => {
                reference(self.target_of_input(parameter.number as u8, self.subject, world))
            }
            (ParametersAre::PackageData, ParameterKind::Number) => {
                Argument::Number(self.input(parameter.number as u8).map_or(0, number_of))
            }
            // A package has neither text nor forms for functions.
            (ParametersAre::PackageData, ParameterKind::Form | ParameterKind::Text) => Argument::Nothing,
            (_, ParameterKind::Form) => parameter.form.link().map_or(Argument::Nothing, Argument::Form),
            (_, ParameterKind::Text) => parameter.text.as_deref().map_or(Argument::Nothing, Argument::Text),
            (_, ParameterKind::Number) => Argument::Number(parameter.number),
        }
    }

    /// The input of the package with this number.
    fn input(&self, number: u8) -> Option<&inputs::Value> {
        self.inputs.as_ref()?.get(number)
    }

    /// What the input with this number means for a person, if it is for something that is in the world.
    fn target_of_input(
        &self,
        number: u8,
        person: Option<ReferenceKey>,
        world: &impl Surroundings,
    ) -> Option<ReferenceKey> {
        match self.input(number)? {
            inputs::Value::Reference(_) | inputs::Value::Objects(_) => {
                world.target_of_input(self.inputs.as_ref()?, number, person, self.quest)
            }
            // Only procedures look for these. The original would take their bytes for something else.
            inputs::Value::Target(_)
            | inputs::Value::Bool(_)
            | inputs::Value::Int(_)
            | inputs::Value::Float(_)
            | inputs::Value::Place(_)
            | inputs::Value::Area(_)
            | inputs::Value::Topic(_) => None,
        }
    }
}

/// The bits of the whole number that a function gets for an input of a package. Only inputs with one number have one.
fn number_of(input: &inputs::Value) -> u32 {
    match *input {
        inputs::Value::Bool(value) => value.into(),
        inputs::Value::Int(value) => value as u32,
        // What does not fit becomes the lowest number, as in the original.
        inputs::Value::Float(value) if value.abs() < 2_147_483_648.0 => value as i32 as u32,
        inputs::Value::Float(_) => i32::MIN as u32,
        inputs::Value::Place(_)
        | inputs::Value::Area(_)
        | inputs::Value::Reference(_)
        | inputs::Value::Target(_)
        | inputs::Value::Topic(_)
        | inputs::Value::Objects(_) => 0,
    }
}

/// The first two parameters of a function with three, which share the first number. The third one is in the second.
pub fn halves(number: u32) -> [u16; 2] {
    [number as u16, (number >> 16) as u16]
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use f4_forms::{
        FormId, Link,
        condition::{Comparison, Condition, Conditions, Parameter, ParametersAre, Subject, Value},
        global::Global,
        keyword::Keyword,
        quest::Quest,
    };
    use f4_world::{ActorKey, Reference, ReferenceKey, References};

    use super::{Argument, OtherForms, ParameterKind, Question, Scope, Signature, Surroundings, halves};
    use crate::packages::inputs::{self, Inputs};

    /// The function that says which of the world's references it is asked about, from 1, or 0 for none.
    const WHO: u16 = 1;
    /// The one that gives its first number back.
    const ECHO: u16 = 2;
    /// The one that says which reference its first parameter is.
    const WHICH: u16 = 3;

    /// Two actors who fight each other.
    struct Duel {
        references: References,
        actors: [ReferenceKey; 2],
    }

    impl Duel {
        fn new() -> Self {
            let mut references = References::default();
            let actors = [1, 2].map(|id| references.add(Reference::actor(FormId(id))).unwrap());
            Self { references, actors }
        }

        fn place(&self, key: Option<ReferenceKey>) -> f32 {
            self.actors.iter().position(|&actor| Some(actor) == key).map_or(0.0, |place| place as f32 + 1.0)
        }
    }

    impl Surroundings for Duel {
        fn reference(&self, id: FormId) -> Option<ReferenceKey> {
            self.references.key(id)
        }

        fn actor(&self, reference: ReferenceKey) -> Option<ActorKey> {
            self.references.actor(reference)
        }

        fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
            None
        }

        fn combat_target(&self, actor: ActorKey) -> Option<ReferenceKey> {
            self.actors.into_iter().find(|&other| other != actor.into())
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

        fn alias(&self, _: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
            self.actors.get(alias as usize).copied()
        }

        fn event_member(&self, _: &Scope<'_>, _: u32) -> Option<ReferenceKey> {
            None
        }

        fn target_of_input(
            &self,
            _: &Inputs,
            _: u8,
            person: Option<ReferenceKey>,
            _: Option<Link<Quest>>,
        ) -> Option<ReferenceKey> {
            person
        }

        fn global(&self, _: Link<Global>) -> f32 {
            2.0
        }

        fn signature(&self, condition: &Condition) -> Option<Signature> {
            let first = match condition.function {
                WHO => None,
                ECHO => Some(ParameterKind::Number),
                WHICH => Some(ParameterKind::Reference),
                _ => return None,
            };
            Some(Signature { needs_subject: condition.function == WHO, parameters: [first, None] })
        }

        fn ask(&mut self, _: u16, question: &Question<'_>) -> Option<f32> {
            Some(match question.arguments[0] {
                Argument::Nothing => self.place(question.subject),
                Argument::Number(number) => number as i32 as f32,
                Argument::Reference(reference) => self.place(Some(reference)),
                _ => return None,
            })
        }
    }

    fn is(function: u16, value: f32) -> Condition {
        Condition {
            comparison: Comparison::Equal,
            value: Value::Number(value),
            or_next: false,
            function,
            parameters: Default::default(),
            parameters_are: ParametersAre::Themselves,
            subject: Subject::Itself,
            reference: None,
            subject_data: 0,
            link_keyword: None,
            has_flag_16: false,
            has_old_actor_values: false,
        }
    }

    #[test]
    fn a_condition_says_whom_it_is_about() {
        let mut world = Duel::new();
        let scope = Scope { subject: Some(world.actors[0]), ..Scope::default() };
        assert!(scope.holds(&is(WHO, 1.0), &mut world));
        assert!(scope.holds(&Condition { subject: Subject::CombatTarget, ..is(WHO, 2.0) }, &mut world));
        // Without somebody, the function is not asked, and even "is not" is not true.
        let nobody = Condition { subject: Subject::Target, comparison: Comparison::NotEqual, ..is(WHO, 5.0) };
        assert!(!scope.holds(&nobody, &mut world));
        // The original would crash here.
        let killer = Condition { subject: Subject::MyKiller, ..is(ECHO, 0.0) };
        assert!(Scope::default().holds(&killer, &mut world));
        assert!(!scope.holds(&Condition { comparison: Comparison::Always, ..is(99, 0.0) }, &mut world));
    }

    #[test]
    fn a_missing_reference_is_the_target() {
        let mut world = Duel::new();
        let scope = Scope { target: Some(world.actors[1]), quest: Some(Link::new(FormId(9))), ..Scope::default() };
        assert!(scope.holds(&is(WHICH, 2.0), &mut world));
        let mut alias = Condition { parameters_are: ParametersAre::Aliases, ..is(WHICH, 1.0) };
        assert!(scope.holds(&alias, &mut world));
        // An empty alias stays empty.
        alias.parameters[0].number = 7;
        assert!(!scope.holds(&alias, &mut world));
    }

    #[test]
    fn inputs_of_a_package_become_whole_numbers() {
        let mut inputs = Inputs::default();
        inputs.set(3, inputs::Value::Int(-4));
        inputs.set(5, inputs::Value::Float(-7.9));
        inputs.set(6, inputs::Value::Float(1e10));
        inputs.set(7, inputs::Value::Bool(true));
        let scope = Scope { inputs: Some(Cow::Borrowed(&inputs)), ..Scope::default() };
        for (number, expected) in [(3, -4.0), (5, -7.0), (6, -2_147_483_648.0), (7, 1.0), (8, 0.0), (0x105, -7.0)] {
            let parameter = Parameter { number, ..Parameter::default() };
            let condition = Condition {
                parameters: [parameter, Parameter::default()],
                parameters_are: ParametersAre::PackageData,
                ..is(ECHO, expected)
            };
            assert!(scope.holds(&condition, &mut Duel::new()), "{number}");
        }
    }

    #[test]
    fn conditions_with_one_function_can_be_left_out() {
        let mut world = Duel::new();
        let conditions = Conditions(vec![is(ECHO, 0.0), is(WHO, 1.0)]);
        assert!(!Scope::default().all_hold(&conditions, &mut world));
        assert!(Scope::default().all_hold_but_for(WHO, &conditions, &mut world));
        assert!(!Scope::default().all_hold_but_for(ECHO, &conditions, &mut world));
    }

    #[test]
    fn a_value_can_be_a_global() {
        let global = |link| Condition { value: Value::Global(link), ..is(ECHO, 0.0) };
        let is_two = Condition {
            parameters: [Parameter { number: 2, ..Parameter::default() }, Parameter::default()],
            ..global(Some(Link::new(FormId(1))))
        };
        assert!(Scope::default().holds(&is_two, &mut Duel::new()));
        assert!(Scope::default().holds(&global(None), &mut Duel::new()));
    }

    #[test]
    fn there_are_at_most_five_other_forms() {
        let mut forms = OtherForms::default();
        [1, 2, 1, 3, 4, 5, 6].into_iter().for_each(|form| forms.add(FormId(form)));
        assert_eq!(forms.as_slice(), [1, 2, 3, 4, 5].map(FormId));
    }

    #[test]
    fn two_parameters_share_a_number() {
        assert_eq!(halves(0x0002_ffff), [0xffff, 2]);
    }
}
