//! How objects are named after their parts.

use std::borrow::Cow;

use crate::{
    FormId, Forms, Link,
    equipment::Equipment,
    instance::{Assembly, Buildable, MadeArmor, MadeWeapon},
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
    pub fn name<T: Described>(&self, object: &T, forms: &Forms) -> Option<String> {
        if self.object_type != T::OBJECT_TYPE {
            return None;
        }
        let texts = self.sets.iter().filter_map(|rules| {
            let rule = rules.iter().find(|rule| rule.is_met_by(object, forms))?;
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
    /// Whether an object has all labels of the rule that there are, and the property is as it says.
    fn is_met_by<T: Described>(&self, object: &T, forms: &Forms) -> bool {
        let mut keywords = self.keywords.0.iter().filter(|keyword| forms.get(**keyword).is_some());
        keywords.all(|keyword| object.keywords().contains(keyword))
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

/// The name that its parts give an object: that of its template, or one that the rules make. Nothing if neither does.
fn name_of<'a, T: Described>(
    object: &'a T,
    equipment: &Equipment,
    templates: &'a [Template],
    assembly: &Assembly,
    forms: &Forms,
) -> Option<Cow<'a, str>> {
    title_of_template(templates, assembly).map(Cow::Borrowed).or_else(|| {
        let rules = forms.get(equipment.naming_rules?)?;
        rules.data.name(object, forms).map(Cow::Owned)
    })
}

/// The name of the template of an object, if players see that.
fn title_of_template<'a>(templates: &'a [Template], assembly: &Assembly) -> Option<&'a str> {
    let template = templates.get(usize::from(assembly.template?)).filter(|template| !template.is_title_internal)?;
    template.title.as_deref().filter(|title| !title.is_empty())
}

impl Assembly {
    /// The name that these parts give an object, or nothing if it keeps that of its form. Only weapons and armor have
    /// rules for it, but any template can have a name. As in the original, rules only count with a part or a template.
    pub fn name_for(&self, object: FormId, forms: &Forms) -> Option<String> {
        if self.template.is_none() && self.parts.is_empty() {
            return None;
        }
        if let Some(weapon) = forms.weapons.get(object) {
            return MadeWeapon::new(weapon, self, forms).name_by_parts(self, forms).map(Cow::into_owned);
        }
        if let Some(armor) = forms.armor.get(object) {
            return MadeArmor::new(armor, self, forms).name_by_parts(self, forms).map(Cow::into_owned);
        }
        title_of_template(Buildable::find(forms, object)?.templates, self).map(str::to_owned)
    }
}

macro_rules! named {
    ($($type:ident)*) => {$(
        impl $type<'_> {
            /// What players see as its name, if nobody gave it another one.
            ///
            /// That is the name of its template, or one that the rules make of its labels, or that of its form.
            pub fn name(&self, assembly: &Assembly, forms: &Forms) -> Cow<'_, str> {
                self.name_by_parts(assembly, forms).unwrap_or(Cow::Borrowed(self.title()))
            }

            /// The name that its parts give it: that of its template, or one that the rules make of its labels.
            fn name_by_parts(&self, assembly: &Assembly, forms: &Forms) -> Option<Cow<'_, str>> {
                name_of(self, &self.form.data.equipment, &self.form.templates, assembly, forms)
            }
        }
    )*};
}
named!(MadeWeapon MadeArmor);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FormId, FormType,
        keyword::Keywords,
        made_up::{forms, record},
    };

    const HEAVY: u32 = 1;
    const LIGHT: u32 = 2;
    const MISSING: u32 = 3;

    /// A weapon that is 30 worth and has a label.
    struct Pistol([Link<Keyword>; 1]);

    impl Described for Pistol {
        const OBJECT_TYPE: u32 = 43;
        const PROPERTY_COUNT: u8 = 95;

        fn title(&self) -> &str {
            "Pistol"
        }

        fn keywords(&self) -> &[Link<Keyword>] {
            &self.0
        }

        fn property(&self, property: u8) -> Option<f32> {
            (property == 29).then_some(30.0)
        }
    }

    fn rule(text: &str, labels: &[u32], property: Option<(u8, u8, f32)>, order: u16) -> NamingRule {
        let property = property.map(|(property, comparison, value)| PropertyRule { value, property, comparison });
        let keywords = Keywords(labels.iter().map(|&label| Link::new(FormId(label))).collect());
        NamingRule { text: text.to_owned(), keywords, property, order }
    }

    fn name(sets: Vec<Vec<NamingRule>>) -> Option<String> {
        name_by(&NamingRules { object_type: 43, sets })
    }

    fn name_by(rules: &NamingRules) -> Option<String> {
        let labels = [HEAVY, LIGHT].map(|id| record(Keyword::TAG, id, &[]));
        rules.name(&Pistol([Link::new(FormId(HEAVY))]), &forms(&labels))
    }

    #[test]
    fn the_first_rule_of_each_set_adds_to_the_name() {
        let sets = vec![
            vec![rule("Light", &[LIGHT], None, 0), rule("Heavy", &[HEAVY], None, 0), rule("Other", &[], None, 0)],
            vec![rule("Light", &[HEAVY, LIGHT], None, 0)],
            // It ends the set, but adds nothing.
            vec![rule(" - ", &[], None, 0), rule("Other", &[], None, 0)],
            vec![rule("*", &[], None, 0)],
        ];
        assert_eq!(name(sets).as_deref(), Some("Heavy Pistol"));
        assert_eq!(name(vec![vec![rule("-", &[], None, 0)]]), None);
        // Labels that do not exist do not count.
        assert_eq!(name(vec![vec![rule("Heavy", &[HEAVY, MISSING], None, 0)]]).as_deref(), Some("Heavy"));
    }

    #[test]
    fn properties_count_as_well() {
        let is_met = |rule_for| name(vec![vec![rule("Yes", &[], Some(rule_for), 0)]]).is_some();
        let compare = |value| [0, 1, 2, 3, 4, 5].map(|comparison| is_met((29, comparison, value)));
        assert_eq!(compare(30.0), [true, false, true, false, true, false]);
        assert_eq!(compare(20.0), [true, true, false, false, false, false]);
        // The original knows the first one and cannot compare it, and does not know the second.
        assert!(!is_met((31, 0, 0.0)));
        assert!(is_met((95, 0, 0.0)));
    }

    #[test]
    fn rules_for_other_objects_give_no_name() {
        let rules = NamingRules { object_type: 29, sets: vec![vec![rule("Heavy", &[], None, 0)]] };
        assert_eq!(name_by(&rules), None);
    }

    #[test]
    fn merged_rules_are_in_order() {
        let set = |orders: &[(&str, u16)]| orders.iter().map(|(text, order)| rule(text, &[], None, *order)).collect();
        let mut rules = NamingRules { object_type: 43, sets: vec![set(&[("a", 10), ("b", 20)])] };
        rules.merge(&NamingRules { object_type: 43, sets: vec![set(&[("c", 10), ("d", 5)]), set(&[("e", 1)])] });
        let texts: Vec<Vec<_>> =
            rules.sets.iter().map(|set| set.iter().map(|rule| rule.text.as_str()).collect()).collect();
        assert_eq!(texts, [vec!["d", "a", "c", "b"], vec!["e"]]);
    }
}
