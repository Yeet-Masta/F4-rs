//! How the changes of parts are applied: in which order, and what each does to a number, a flag or a list.

use std::{borrow::Cow, collections::BTreeSet, iter, ops::Deref};

use super::{Assembly, Buildable, is_collection};
use crate::{
    Any, Form, FormId, Forms, Link,
    actor_value::ActorValue,
    class::Properties,
    equipment::Equipment,
    impact::ImpactSet,
    keyword::Keyword,
    magic::Enchantment,
    material::MaterialSwap,
    physics::MaterialType,
    store::Stored,
    template::{Operation, PropertyChange, Value},
};

/// A change that a part of some rank makes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Change {
    /// The number of the property.
    pub property: u16,
    pub operation: Operation,
    value: Value,
    /// How much the rank adds to the value.
    growth: f32,
}

impl Assembly {
    /// What the parts and the template change, in the order in which it is applied.
    ///
    /// Parts with a larger priority come later. Of those with the same one, all changes that set something come first,
    /// then those that multiply, and then those that add. The template counts as the first part with the priority 0.
    /// What collections change themselves counts only if something else has their priority.
    pub(super) fn changes(&self, object: Buildable<'_>, forms: &Forms) -> Vec<Change> {
        const OF_TEMPLATE: i8 = 0;

        let parts: Vec<_> = self.known_parts(forms).filter(|(attached, _)| !attached.is_disabled).collect();
        let of_parts = parts.iter().filter(|(_, part)| !is_collection(part)).map(|(_, part)| part.data.priority);
        let priorities: BTreeSet<i8> = iter::once(OF_TEMPLATE).chain(of_parts).collect();
        let of_template: Vec<_> =
            self.template.into_iter().flat_map(|template| object.lineage(template)).map(|own| (1, own)).collect();
        let mut changes = Vec::new();
        for priority in priorities {
            let of_template = of_template.iter().filter(|_| priority == OF_TEMPLATE);
            let of_template = of_template.map(|(rank, template)| (*rank, &template.modifications));
            let parts = parts.iter().filter(|(_, part)| {
                part.data.priority == priority && part.data.target.is_none_or(|target| target == object.tag)
            });
            let parts = parts.map(|(attached, part)| (attached.rank, &part.data.modifications));
            let all: Vec<_> = of_template
                .chain(parts)
                .flat_map(|(rank, modifications)| iter::repeat(rank).zip(&modifications.changes))
                .collect();
            for operation in [Operation::Set, Operation::Multiply, Operation::Add] {
                let now = all.iter().filter(|(_, change)| change.operation == operation);
                changes.extend(now.map(|(rank, change)| Change::new(change, *rank)));
            }
        }
        changes
    }
}

impl Change {
    fn new(change: &PropertyChange, rank: u8) -> Self {
        const HUNDREDTH: f32 = 0.01;
        let PropertyChange { property, operation, value, step } = *change;
        let growth = f32::from(step) * HUNDREDTH * f32::from(rank.saturating_sub(1));
        Self { property, operation, value, growth }
    }

    /// The bits of the value, if it is a number. The original does not look at which kind it is.
    fn bits(&self) -> Option<u32> {
        match self.value {
            Value::Int([least, _]) => Some(least.cast_unsigned()),
            Value::Float([least, _]) => Some(least.to_bits()),
            Value::Bool([least, _]) => Some(least.into()),
            Value::Enum(choice) => Some(choice),
            Value::Form(_) | Value::Pair(..) | Value::Other => None,
        }
    }

    /// The number of a choice, if this makes one. Nothing but that can be done with a choice.
    pub fn choice(&self) -> Option<u32> {
        self.bits().filter(|_| self.operation == Operation::Set)
    }

    /// The link that replaces another one, if this sets one. It is empty if there is no such form.
    pub fn link<T: Stored>(&self, forms: &Forms) -> Option<Option<Link<T>>> {
        (self.operation == Operation::Set).then(|| self.form(forms))
    }

    /// The same as [`Self::link`] for a form of any type.
    pub fn any_link(&self, forms: &Forms) -> Option<Option<Link<Any>>> {
        (self.operation == Operation::Set).then(|| self.any_form(forms).map(Link::new))
    }

    /// The form that it is about, if that exists.
    pub fn any_form(&self, forms: &Forms) -> Option<FormId> {
        let Value::Form(Some(link)) = self.value else { return None };
        forms.type_of(link.id).map(|_| link.id)
    }

    /// The form that it is about, if that exists and is of this type.
    pub fn form<T: Stored>(&self, forms: &Forms) -> Option<Link<T>> {
        let Value::Form(Some(link)) = self.value else { return None };
        Some(Link::new(link.id)).filter(|&link| forms.get(link).is_some())
    }

    /// Changes a number. What it is multiplied by counts for the original one, and is added to what it is now.
    pub fn apply_to(&self, number: NumberMut<'_>, original: f32) {
        let Some(bits) = self.bits() else { return };
        let value = f32::from_bits(bits) + self.growth;
        if let NumberMut::Float(number) = number {
            match self.operation {
                Operation::Set => *number = value,
                Operation::Multiply => *number += value * original,
                Operation::Add => *number += value,
                Operation::Other => {}
            }
            return;
        }
        let old = Number::from(&number).whole();
        let whole_value = bits.cast_signed().wrapping_add(self.growth as i32);
        number.set_whole(match self.operation {
            Operation::Set => whole_value,
            Operation::Multiply => old.wrapping_add(truncated(value * original)),
            Operation::Add => old.wrapping_add(whole_value),
            Operation::Other => old,
        });
    }

    /// Changes the property that it is about, if that is one of these numbers.
    pub fn apply_to_one_of<T: Numbers>(&self, numbers: &mut T, original: &T) {
        if let (Some(number), Some(original)) = (numbers.number_mut(self.property), original.number(self.property)) {
            self.apply_to(number, original.float());
        }
    }

    /// Changes one of several flags.
    pub fn apply_to_flag(&self, flags: &mut u32, flag: u32) {
        let Some(bits) = self.bits() else { return };
        match (self.operation, bits != 0) {
            (Operation::Set | Operation::Add, true) => *flags |= flag,
            (Operation::Set | Operation::Multiply, false) => *flags &= !flag,
            (Operation::Multiply, true) | (Operation::Add, false) | (Operation::Other, _) => {}
        }
    }

    /// Changes the place in the texture with the colors of a palette.
    pub fn apply_to_color(&self, color: &mut Option<f32>, original: f32) {
        let mut number = color.unwrap_or(NO_COLOR);
        self.apply_to(NumberMut::Float(&mut number), original);
        *color = Some(number).filter(|number| *number != NO_COLOR);
    }

    /// Changes a list of forms.
    pub fn apply_to_list<T: Stored>(&self, list: &mut Vec<Link<T>>, forms: &Forms) {
        let Some(form) = self.form(forms) else { return };
        match self.operation {
            Operation::Set => *list = vec![form],
            Operation::Multiply => list.retain(|other| *other != form),
            Operation::Add => list.push(form),
            Operation::Other => {}
        }
    }

    /// Changes a list that has a whole number for each form.
    pub fn apply_to_amounts<T: Stored>(
        &self,
        amounts: &mut Cow<'_, [(Link<T>, u32)]>,
        original: &[(Link<T>, u32)],
        forms: &Forms,
    ) {
        let Value::Pair(Some(link), number) = self.value else { return };
        let form = Link::new(link.id);
        if forms.get::<T>(form).is_none() {
            return;
        }
        let amount_in = |amounts: &[(Link<T>, u32)]| {
            amounts.iter().find(|(other, _)| *other == form).map_or(0.0, |(_, amount)| *amount as f32)
        };
        let value = self.growth + number;
        let new = match self.operation {
            Operation::Set => value,
            Operation::Multiply => amount_in(original) * value + amount_in(amounts),
            Operation::Add => amount_in(amounts) + value,
            Operation::Other => return,
        };
        let new = lowest_bytes(new);
        let amounts = amounts.to_mut();
        match amounts.iter_mut().find(|(other, _)| *other == form) {
            Some((_, amount)) => *amount = new,
            None => amounts.push((form, new)),
        }
    }
}

/// The actor values that a form changes, as the original uses them for weapons and armor.
///
/// It reads them as numbers with a point and then takes their bits for whole ones. The owner's files have none.
pub(super) fn whole_values(values: &Properties) -> Cow<'static, [(Link<ActorValue>, u32)]> {
    values.0.iter().map(|(link, value)| (*link, value.to_bits())).collect()
}

/// A whole number without what is behind the point. Like in the original, it is the least one if it does not fit.
fn truncated(number: f32) -> i32 {
    const LIMIT: f32 = -(i32::MIN as f32);
    if number.abs() < LIMIT { number as i32 } else { i32::MIN }
}

/// The lowest bytes of a whole number with 64 bits. Like in the original, they are 0 if the number does not fit.
fn lowest_bytes(number: f32) -> u32 {
    const LIMIT: f32 = -(i64::MIN as f32);
    if number.abs() < LIMIT { number as i64 as u32 } else { 0 }
}

/// The value of a property that is a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Number {
    Float(f32),
    Whole(i32),
}

impl Number {
    /// The number as the original compares and multiplies it.
    pub fn float(self) -> f32 {
        match self {
            Self::Float(number) => number,
            Self::Whole(number) => number as f32,
        }
    }

    fn whole(self) -> i32 {
        match self {
            Self::Float(number) => truncated(number),
            Self::Whole(number) => number,
        }
    }
}

/// A property that is a number, to change it.
#[derive(Debug)]
pub(super) enum NumberMut<'a> {
    Float(&'a mut f32),
    Long(&'a mut u32),
    Short(&'a mut u16),
    SignedShort(&'a mut i16),
    Byte(&'a mut u8),
}

impl NumberMut<'_> {
    /// Like in the original, only the lowest bytes stay of a number that is too large.
    fn set_whole(self, number: i32) {
        match self {
            Self::Float(old) => *old = number as f32,
            Self::Long(old) => *old = number.cast_unsigned(),
            Self::Short(old) => *old = number as u16,
            Self::SignedShort(old) => *old = number as i16,
            Self::Byte(old) => *old = number as u8,
        }
    }
}

impl From<&NumberMut<'_>> for Number {
    fn from(number: &NumberMut<'_>) -> Self {
        match number {
            NumberMut::Float(number) => (**number).into(),
            NumberMut::Long(number) => (**number).into(),
            NumberMut::Short(number) => (**number).into(),
            NumberMut::SignedShort(number) => (**number).into(),
            NumberMut::Byte(number) => (**number).into(),
        }
    }
}

macro_rules! number_from {
    ($($type:ty => $variant:ident, $number:ident => $value:expr;)*) => {$(
        impl From<$type> for Number {
            fn from($number: $type) -> Self {
                $value
            }
        }

        impl<'a> From<&'a mut $type> for NumberMut<'a> {
            fn from(number: &'a mut $type) -> Self {
                Self::$variant(number)
            }
        }
    )*};
}
number_from! {
    f32 => Float, number => Self::Float(number);
    u32 => Long, number => Self::Whole(number.cast_signed());
    u16 => Short, number => Self::Whole(number.into());
    i16 => SignedShort, number => Self::Whole(number.into());
    u8 => Byte, number => Self::Whole(number.into());
}

/// Something with properties that are numbers.
pub(super) trait Numbers {
    /// The numbers of these properties.
    const PROPERTIES: &[u16];

    /// The value of the property with this number, if it is one of them.
    fn number(&self, property: u16) -> Option<Number>;

    /// The same, to change it.
    fn number_mut(&mut self, property: u16) -> Option<NumberMut<'_>>;
}

/// Says which fields of a type the numbers of properties mean.
macro_rules! numbers {
    ($type:ty { $($property:literal => ($($field:tt)+),)* }) => {
        impl $crate::instance::change::Numbers for $type {
            const PROPERTIES: &[u16] = &[$($property),*];

            fn number(&self, property: u16) -> Option<$crate::instance::change::Number> {
                match property {
                    $($property => Some(self.$($field)+.into()),)*
                    _ => None,
                }
            }

            fn number_mut(&mut self, property: u16) -> Option<$crate::instance::change::NumberMut<'_>> {
                match property {
                    $($property => Some((&mut self.$($field)+).into()),)*
                    _ => None,
                }
            }
        }
    };
}
pub(super) use numbers;

/// Labels that are those of the form until a part adds one.
///
/// Like in the original, a part can only take away a label if others were added before. If none is left, those of the
/// form count again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels<'a> {
    usual: Cow<'a, [Link<Keyword>]>,
    own: Vec<Link<Keyword>>,
}

impl<'a> Labels<'a> {
    pub(super) fn new(usual: impl Into<Cow<'a, [Link<Keyword>]>>) -> Self {
        Self { usual: usual.into(), own: Vec::new() }
    }

    /// The labels that the object has.
    pub fn as_slice(&self) -> &[Link<Keyword>] {
        if self.own.is_empty() { &self.usual } else { &self.own }
    }

    fn apply(&mut self, change: &Change, forms: &Forms) {
        let Some(label) = change.form(forms) else { return };
        match change.operation {
            Operation::Set => self.own = vec![label],
            Operation::Multiply => {
                if let Some(place) = self.own.iter().position(|other| *other == label) {
                    self.own.swap_remove(place);
                }
            }
            Operation::Add => {
                if self.own.is_empty() {
                    self.own = self.usual.to_vec();
                }
                if !self.own.contains(&label) {
                    self.own.push(label);
                }
            }
            Operation::Other => {}
        }
    }
}

/// The number that the original has if there is no color, and with which it calculates.
pub(super) const NO_COLOR: f32 = f32::MAX;

/// What parts can add to objects of all types.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Additions<'a> {
    /// The labels.
    pub keywords: Labels<'a>,
    /// Magic that is on the object besides that of its form.
    pub enchantments: Vec<Link<Enchantment>>,
    /// Other materials for its models.
    pub material_swaps: Vec<Link<MaterialSwap>>,
    /// The place in the texture with the colors of a palette. Without it, that of the model counts.
    pub color: Option<f32>,
}

/// Which of the [`Additions`] a property is.
#[derive(Clone, Copy, Debug)]
pub(super) enum Addition {
    Keyword,
    Enchantment,
    MaterialSwap,
    Color {
        /// What counts as the color of the form.
        original: f32,
    },
}

impl<'a> Additions<'a> {
    pub(super) fn new(keywords: impl Into<Cow<'a, [Link<Keyword>]>>) -> Self {
        Self { keywords: Labels::new(keywords), ..Self::default() }
    }

    pub(super) fn apply(&mut self, addition: Addition, change: &Change, forms: &Forms) {
        match addition {
            Addition::Keyword => self.keywords.apply(change, forms),
            Addition::Enchantment => change.apply_to_list(&mut self.enchantments, forms),
            Addition::MaterialSwap => change.apply_to_list(&mut self.material_swaps, forms),
            Addition::Color { original } => change.apply_to_color(&mut self.color, original),
        }
    }
}

/// What happens where something hits an object while it blocks.
///
/// Parts can set both. If they set both to nothing, those of the form count again, as in the original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block {
    usual: BlockParts,
    own: Option<BlockParts>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BlockParts {
    impacts: Option<Link<ImpactSet>>,
    material: Option<Link<MaterialType>>,
}

impl Block {
    pub(super) fn new(equipment: &Equipment) -> Self {
        let usual = BlockParts { impacts: equipment.block_impacts, material: equipment.block_material };
        Self { usual, own: None }
    }

    /// What happens there.
    pub fn impacts(&self) -> Option<Link<ImpactSet>> {
        self.own.unwrap_or(self.usual).impacts
    }

    /// What the object is made of then, if that is something else than usual.
    pub fn material(&self) -> Option<Link<MaterialType>> {
        self.own.unwrap_or(self.usual).material
    }

    pub(super) fn set_impacts(&mut self, impacts: Option<Link<ImpactSet>>) {
        self.set(impacts.is_some(), |own| own.impacts = impacts);
    }

    pub(super) fn set_material(&mut self, material: Option<Link<MaterialType>>) {
        self.set(material.is_some(), |own| own.material = material);
    }

    /// Changes the own ones. Only a new value that `is_something` makes them differ from those of the form.
    fn set(&mut self, is_something: bool, set: impl FnOnce(&mut BlockParts)) {
        if self.own.is_none() && !is_something {
            return;
        }
        let mut own = self.own.unwrap_or(self.usual);
        set(&mut own);
        self.own = Some(own).filter(|own| *own != BlockParts::default());
    }
}

/// Numbers that come from a form, until a part changes one of them.
#[derive(Clone, Debug)]
pub enum Tuned<'a, T> {
    /// Those of a form.
    Form(&'a Form<T>),
    /// Others.
    Own(T),
}

impl<T> Deref for Tuned<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self {
            Self::Form(form) => &form.data,
            Self::Own(own) => own,
        }
    }
}

impl<T: Clone + Default> Tuned<'_, T> {
    /// Changes the numbers of an object alone. If it has none, they begin with the usual ones.
    pub(super) fn change(numbers: &mut Option<Self>, change: impl FnOnce(&mut T)) {
        let mut own = match numbers.take() {
            Some(Self::Own(own)) => own,
            Some(Self::Form(form)) => form.data.clone(),
            None => T::default(),
        };
        change(&mut own);
        *numbers = Some(Self::Own(own));
    }
}
