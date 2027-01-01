//! How objects are named after their parts.

use std::borrow::Cow;

use crate::{
    Forms, Link,
    equipment::Equipment,
    instance::{Assembly, MadeArmor, MadeWeapon},
    keyword::Keyword,
    part::{NamingRule, NamingRules, PropertyRule},
    template::Template,
};

/// An object that rules can give a name.
pub trait Described {
    /// The original's number for its type, which the rules name.
    const OBJECT_TYPE: u32;
    /// How many properties the original knows for it. Rules for others count as met.
    const PROPERTY_COUNT: u8;

    /// The name of its form.
    fn title(&self) -> &str;

    /// Its labels.
    fn keywords(&self) -> &[Link<Keyword>];

    /// The value of a property, if it is one that the original can compare.
    fn property(&self, property: u8) -> Option<f32>;
}

impl NamingRules {
    /// Makes a name from the first rule of each set that the object meets. Gives nothing if none adds a text.
    pub fn name<T: Described>(&self, object: &T) -> Option<String> {
        if self.object_type != T::OBJECT_TYPE {
            return None;
        }
        let texts = self.sets.iter().filter_map(|rules| {
            let rule = rules.iter().find(|rule| rule.is_met_by(object))?;
            // The name of the object itself.
            let text = if rule.text.starts_with('*') { object.title() } else { &rule.text };
            text.contains(|letter| !matches!(letter, ' ' | '-')).then_some(text)
        });
        let texts: Vec<_> = texts.collect();
        (!texts.is_empty()).then(|| texts.join(" "))
    }

    /// Adds the rules of another form, each to the set at the same place. Those with the same order go behind.
    pub fn merge(&mut self, others: &Self) {
        if self.sets.len() < others.sets.len() {
            self.sets.resize(others.sets.len(), Vec::new());
        }
        for (rules, others) in self.sets.iter_mut().zip(&others.sets) {
            for other in others {
                let place = rules.iter().position(|rule| rule.order > other.order).unwrap_or(rules.len());
                rules.insert(place, other.clone());
            }
        }
    }
}

impl NamingRule {
    /// Whether an object has all labels of the rule, and the property is as it says.
    fn is_met_by<T: Described>(&self, object: &T) -> bool {
        self.keywords.0.iter().all(|keyword| object.keywords().contains(keyword))
            && self.property.is_none_or(|rule| {
                rule.property >= T::PROPERTY_COUNT
                    || object.property(rule.property).is_some_and(|value| rule.holds_for(value))
            })
    }
}

impl PropertyRule {
    /// Whether a value is as the rule says. A comparison that the original does not know never holds.
    fn holds_for(&self, value: f32) -> bool {
        match self.comparison {
            0 => value >= self.value,
            1 => value > self.value,
            2 => value <= self.value,
            3 => value < self.value,
            4 => value == self.value,
            _ => false,
        }
    }
}

/// The name of an object with its parts: that of its template, or one that the rules make, or that of its form.
fn name_of<'a, T: Described>(
    object: &'a T,
    equipment: &Equipment,
    templates: &'a [Template],
    assembly: &Assembly,
    forms: &Forms,
) -> Cow<'a, str> {
    let template = assembly.template.and_then(|template| templates.get(usize::from(template)));
    let of_template =
        template.filter(|template| !template.is_title_internal).and_then(|template| template.title.as_deref());
    if let Some(title) = of_template.filter(|title| !title.is_empty()) {
        return Cow::Borrowed(title);
    }
    let rules = equipment.naming_rules.and_then(|rules| forms.get(rules));
    rules.and_then(|rules| rules.data.name(object)).map_or(Cow::Borrowed(object.title()), Cow::Owned)
}

macro_rules! named {
    ($($type:ident)*) => {$(
        impl $type<'_> {
            /// What players see as its name, if nobody gave it another one.
            ///
            /// That is the name of its template, or one that the rules make of its labels, or that of its form.
            pub fn name(&self, assembly: &Assembly, forms: &Forms) -> Cow<'_, str> {
                name_of(self, &self.form.data.equipment, &self.form.templates, assembly, forms)
            }
        }
    )*};
}
named!(MadeWeapon MadeArmor);
