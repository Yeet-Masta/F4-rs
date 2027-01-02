//! Questions about the templates of people.

use super::{Person, Templates};
use crate::{Form, FormId, FormType, Forms, Link};

impl Templates {
    /// The people among the templates: the one for everything, and those for parts of the person.
    fn people(&self, forms: &Forms) -> impl Iterator<Item = Link<Person>> {
        let all = self.base.into_iter().chain(self.parts.into_iter().flatten().flatten());
        all.filter(|template| forms.type_of(template.id) == Some(Person::TAG)).map(|template| Link::new(template.id))
    }
}

impl Form<Person> {
    /// Whether somebody is copied from themselves, or from somebody of whom that is true.
    pub fn has_circular_templates(&self, forms: &Forms) -> bool {
        self.leads_around(forms, &mut Vec::new(), &mut Vec::new())
    }

    /// `way` are those whose templates led here, and `done` those who are known to lead to no circle.
    fn leads_around(&self, forms: &Forms, way: &mut Vec<FormId>, done: &mut Vec<FormId>) -> bool {
        if way.contains(&self.id) {
            return true;
        }
        if done.contains(&self.id) {
            return false;
        }
        way.push(self.id);
        let mut templates = self.data.templates.people(forms).filter_map(|template| forms.get(template));
        let is_circle = templates.any(|template| template.leads_around(forms, way, done));
        way.pop();
        done.push(self.id);
        is_circle
    }

    /// Whether somebody is copied from a template, directly or through others. It can be a person or a list of people.
    pub fn is_copied_from(&self, template: FormId, forms: &Forms) -> bool {
        let mut open = vec![&self.data.templates];
        let mut seen = vec![self.id];
        while let Some(templates) = open.pop() {
            let mut all = templates.base.into_iter().chain(templates.parts.into_iter().flatten().flatten());
            if all.any(|other| other.id == template) {
                return true;
            }
            for person in templates.people(forms) {
                if !seen.contains(&person.id) {
                    seen.push(person.id);
                    open.extend(forms.get(person).map(|person| &person.data.templates));
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_up::{forms, numbers, record};

    fn people(templates: &[(u32, Option<u32>, &[u32])]) -> Forms {
        let person = |&(id, base, parts): &(u32, Option<u32>, &[u32])| {
            let base = base.map(|base| (b"TPLT", numbers(&[base])));
            let parts = [parts, &vec![0; 13 - parts.len()]].concat();
            let fields: Vec<_> = base.into_iter().chain([(b"TPTA", numbers(&parts))]).collect();
            record(Person::TAG, id, &fields)
        };
        forms(&templates.iter().map(person).collect::<Vec<_>>())
    }

    #[test]
    fn circles_are_found_and_shared_templates_are_none() {
        let forms =
            people(&[(1, Some(2), &[3]), (2, Some(3), &[]), (3, None, &[]), (4, Some(3), &[5]), (5, Some(4), &[])]);
        let person = |id| forms.get(Link::<Person>::new(FormId(id))).unwrap();
        assert_eq!(
            [1, 2, 3, 4, 5].map(|id| person(id).has_circular_templates(&forms)),
            [false, false, false, true, true]
        );
        assert!(person(1).is_copied_from(FormId(3), &forms) && person(5).is_copied_from(FormId(5), &forms));
        assert!(!person(5).is_copied_from(FormId(1), &forms) && !person(3).is_copied_from(FormId(3), &forms));
    }
}
