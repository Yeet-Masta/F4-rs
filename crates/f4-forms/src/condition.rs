//! Conditions, which many forms have: when somebody says a line, what an effect needs, who may use an object.

mod suggest;

use std::cmp::Ordering;

use crate::{Any, FormId, Link, actor_value::ActorValue, global::Global, keyword::Keyword, record::Field};

/// A list of conditions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conditions(pub Vec<Condition>);

/// A question about the game, and the answer that it needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    /// How the answer is compared with `value`.
    pub comparison: Comparison,
    /// What the answer is compared with.
    pub value: Value,
    /// Whether it is enough if this condition or the next one is true.
    pub or_next: bool,
    /// The number of the function that gives the answer.
    pub function: u16,
    /// What the function is asked about.
    pub parameters: [Parameter; 2],
    /// What the parameters mean.
    pub parameters_are: ParametersAre,
    /// Whom the function is asked about.
    pub subject: Subject,
    /// The one that is meant by [`Subject::Reference`].
    pub reference: Option<Link<Any>>,
    /// More about the subject, such as which alias it is.
    pub subject_data: u32,
    /// The keyword of the link for [`Subject::LinkedReference`].
    pub link_keyword: Option<Link<Keyword>>,
    /// Whether it has flag 16, whose meaning is not known yet.
    pub has_flag_16: bool,
    /// Whether numbers of actor values in the parameters are of an older version of the game.
    pub has_old_actor_values: bool,
}

/// How two numbers are compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum Comparison {
    #[default]
    Equal,
    NotEqual,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
    /// Always true. Files do not have this.
    Always,
}

impl Comparison {
    fn new(number: u8) -> Self {
        match number {
            0 => Self::Equal,
            1 => Self::NotEqual,
            2 => Self::Greater,
            3 => Self::GreaterOrEqual,
            4 => Self::Less,
            5 => Self::LessOrEqual,
            _ => Self::Always,
        }
    }

    /// Whether it holds for these numbers. As in the original, a number that is not one (NaN) equals all others.
    pub fn holds(self, left: f32, right: f32) -> bool {
        let differ = left.partial_cmp(&right).is_some_and(Ordering::is_ne);
        match self {
            Self::Equal => !differ,
            Self::NotEqual => differ,
            Self::Greater => left > right,
            Self::GreaterOrEqual => left >= right,
            Self::Less => left < right,
            Self::LessOrEqual => left <= right,
            Self::Always => true,
        }
    }
}

/// What an answer is compared with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// This number.
    Number(f32),
    /// The value of a global variable. Without one, 0.
    Global(Option<Link<Global>>),
}

/// What a function is asked about. The function decides which of these it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parameter {
    /// A number, as it is in the plugin.
    pub number: u32,
    /// The number of a form, if `number` is one.
    pub form: FormId,
    /// Text.
    pub text: Option<String>,
}

/// What the parameters of a condition mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParametersAre {
    /// What they say.
    Themselves,
    /// Numbers of aliases of the quest.
    Aliases,
    /// Numbers of values of the package.
    PackageData,
}

/// Whom a function is asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the original has only these names")]
pub enum Subject {
    Itself,
    Target,
    Reference,
    CombatTarget,
    LinkedReference,
    QuestAlias,
    PackageData,
    EventData,
    CommandTarget,
    EventCameraReference,
    MyKiller,
    /// A number that the original does not know.
    Unknown(u8),
}

impl Subject {
    fn new(number: u8) -> Self {
        match number {
            0 => Self::Itself,
            1 => Self::Target,
            2 => Self::Reference,
            3 => Self::CombatTarget,
            4 => Self::LinkedReference,
            5 => Self::QuestAlias,
            6 => Self::PackageData,
            7 => Self::EventData,
            8 => Self::CommandTarget,
            9 => Self::EventCameraReference,
            10 => Self::MyKiller,
            _ => Self::Unknown(number),
        }
    }
}

impl Condition {
    fn read(field: &mut Field<'_>) -> Self {
        let [flags, _, _, _]: [u8; 4] = field.number().unwrap_or_default();
        let value =
            if flags & 4 == 0 { Value::Number(field.number().unwrap_or(0.0)) } else { Value::Global(field.link()) };
        let [function, _]: [u16; 2] = field.number().unwrap_or_default();
        let mut parameter = || {
            let (number, form) = field.number_and_form();
            Parameter { number, form, text: None }
        };
        let parameters = [parameter(), parameter()];
        let [subject, _, _, _]: [u8; 4] = field.number().unwrap_or_default();
        let subject = Subject::new(subject);
        let reference = field.link();
        let (subject_data, link_keyword) = field.number_and_form();
        Self {
            comparison: Comparison::new(flags >> 5),
            value,
            or_next: flags & 1 != 0,
            function,
            parameters,
            parameters_are: match flags {
                _ if flags & 2 != 0 => ParametersAre::Aliases,
                _ if flags & 8 != 0 => ParametersAre::PackageData,
                _ => ParametersAre::Themselves,
            },
            subject,
            reference,
            subject_data,
            link_keyword: link_keyword
                .link()
                .filter(|_| subject == Subject::LinkedReference && subject_data != u32::MAX),
            has_flag_16: flags & 16 != 0,
            has_old_actor_values: field.version < ActorValue::FORMS,
        }
    }
}

/// A list of conditions of which only as many count as the record says there are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CountedConditions {
    /// The conditions.
    pub list: Conditions,
    /// How many more count.
    left: u32,
    /// Whether the last one counts.
    last_counts: bool,
}

impl CountedConditions {
    /// Takes what a field says, if it belongs to conditions.
    pub fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            // If there is another number, its conditions are added.
            b"CITC" => self.left = field.number().unwrap_or(0),
            b"CTDA" => {
                self.last_counts = self.left > 0;
                if self.last_counts {
                    self.left -= 1;
                    self.list.read(field);
                }
            }
            // The texts of one that does not count do not either.
            b"CIS1" | b"CIS2" if self.last_counts => self.list.read(field),
            _ => {}
        }
    }
}

impl Conditions {
    /// Takes what a field says, if it belongs to conditions.
    pub fn read(&mut self, field: &mut Field<'_>) {
        let parameter = match &field.tag.0 {
            b"CTDA" => return self.0.push(Condition::read(field)),
            b"CIS1" => 0,
            b"CIS2" => 1,
            _ => return,
        };
        if let Some(condition) = self.0.last_mut() {
            condition.parameters[parameter].text = Some(field.text()).filter(|text| !text.is_empty());
        }
    }

    /// Whether all conditions are true, where `is_true` tells it of one. Without conditions they are.
    ///
    /// Conditions that are joined by "or" form a group, of which one must be true.
    pub fn hold(&self, mut is_true: impl FnMut(&Condition) -> bool) -> bool {
        self.0.chunk_by(|condition, _| condition.or_next).all(|group| group.iter().any(&mut is_true))
    }
}
