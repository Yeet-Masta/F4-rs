//! Which graph moves somebody, with which animations.

use f4_animation::library::{AnimationSet, LabelKind, Races, Role};
use f4_core::name::Name;
use f4_forms::{
    FormId, Forms, Link,
    keyword::{Keyword, KeywordKind},
    person::Person,
};

/// How somebody walks and stands around, if their race says so.
///
/// They have their own labels and those of their race. What labels women have besides is not known yet.
pub fn of(person: &Person, forms: &Forms) -> Option<AnimationSet<FormId>> {
    let race = person.race?;
    let labels = &forms.get(race)?.data.keywords;
    let has = |label| person.keywords.0.iter().chain(&labels.0).any(|own| own.id == label);
    // Nothing is in their hands.
    all(forms).find(race.id, Role::Movement, false, has, |_| false).cloned()
}

/// The sets of all races. One can have those of another.
fn all(forms: &Forms) -> Races<FormId, FormId> {
    let labels = |links: &[Option<Link<Keyword>>]| -> Vec<_> {
        links.iter().flatten().filter(|link| forms.get(**link).is_some()).map(|link| link.id).collect()
    };
    let kind = |label| match forms.keywords.get(label).map(|label| label.data.kind) {
        Some(KeywordKind::AnimArchetype) => LabelKind::Archetype,
        Some(KeywordKind::AnimGender) => LabelKind::Gender,
        _ => LabelKind::Other,
    };
    let mut races = Races::default();
    for race in &forms.races {
        let animations = &race.data.animations;
        let other = animations.shared_with.map(|other| other.id);
        if let Some(other) = other {
            races.uses(race.id, other);
        }
        let owner = other.filter(|_| animations.are_for_other).unwrap_or(race.id);
        for set in &animations.sets {
            let Some(role) = Role::from_number(set.role) else { continue };
            let set = AnimationSet {
                behavior: Name::new(&set.behavior),
                role,
                is_first_person: set.is_first_person,
                labels: labels(&set.keywords),
                target_labels: labels(&set.target_keywords),
                folders: set.folders.clone(),
            };
            races.add(owner, race.id, set, kind);
        }
    }
    races
}
