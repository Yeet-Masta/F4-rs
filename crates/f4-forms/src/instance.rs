//! What an object is with its parts: which parts it has, where they fit, and what they change.
//!
//! An [`Assembly`] says which parts an object has. It is all that differs from one object of a form to another one.
//! [`MadeWeapon`], [`MadeArmor`] and [`MadePerson`] are calculated from it. They borrow from the forms what no part
//! changes, so that one can make them anew whenever they are needed.

mod armor;
mod change;
mod choice;
pub mod extra;
pub mod extra_filter;
mod person;
mod weapon;

pub use armor::MadeArmor;
pub use change::{Additions, Block, Labels, Tuned};
pub use choice::{Assembler, PartSettings, Wanted};
pub use person::MadePerson;
pub use weapon::MadeWeapon;

use std::{iter, slice};

use f4_formats::plugin::Tag;

use crate::{
    Form, FormId, FormType, Forms, Link,
    activator::Furniture,
    equipment::{Armor, Weapon},
    item::MiscItem,
    keyword::{Keyword, KeywordKind},
    part::Part,
    person::Person,
    template::Template,
};

/// The parts that an object has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assembly {
    /// The place of its template among those of the form. What the template changes counts too.
    pub template: Option<u16>,
    /// The parts. Collections, from which parts were chosen, are among them.
    pub parts: Vec<Attached>,
}

/// A part that an object has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attached {
    /// The part.
    pub part: Link<Part>,
    /// Which of several places with the same label it is at.
    pub index: u8,
    /// How good it is, from 1.
    pub rank: u8,
    /// Whether it changes nothing for now.
    pub is_disabled: bool,
}

/// What a form says about the parts that its objects can have.
#[derive(Clone, Copy, Debug)]
pub struct Buildable<'a> {
    /// The type of the form.
    pub tag: Tag,
    /// Ways to put one together.
    pub templates: &'a [Template],
    /// Labels of the places for parts.
    pub attach_points: &'a [Option<Link<Keyword>>],
}

impl<'a> Buildable<'a> {
    /// What a form without places for parts says, such as junk.
    pub const NOTHING: Self = Self { tag: MiscItem::TAG, templates: &[], attach_points: &[] };

    /// What a form says, or nothing if it is of a type without places for parts.
    pub fn find(forms: &'a Forms, id: FormId) -> Option<Self> {
        match forms.type_of(id)? {
            Weapon::TAG => forms.weapons.get(id).map(Self::from),
            Armor::TAG => forms.armor.get(id).map(Self::from),
            Person::TAG => forms.people.get(id).map(Self::from),
            Furniture::TAG => forms.furniture.get(id).map(Self::from),
            _ => None,
        }
    }

    /// A template and those that it adds to, beginning with itself. None comes twice, where the original would never
    /// end.
    fn lineage(&self, template: u16) -> impl Iterator<Item = &'a Template> + use<'a> {
        let templates = self.templates;
        let mut seen = Vec::new();
        let mut next = Some(template);
        iter::from_fn(move || {
            let place = next.take().filter(|place| !seen.contains(place))?;
            let template = templates.get(usize::from(place))?;
            seen.push(place);
            next = template.parent;
            Some(template)
        })
    }
}

macro_rules! buildable {
    ($($type:ident: $($attach_points:ident).+;)*) => {$(
        impl<'a> From<&'a Form<$type>> for Buildable<'a> {
            fn from(form: &'a Form<$type>) -> Self {
                Self {
                    tag: $type::TAG,
                    templates: &form.templates,
                    attach_points: &form.data.$($attach_points).+,
                }
            }
        }
    )*};
}
buildable! {
    Weapon: equipment.attach_points;
    Armor: equipment.attach_points;
    Person: attach_points;
    Furniture: attach_points;
}

/// Whether a part only stands for others, of which an object has some or one.
fn is_collection(part: &Form<Part>) -> bool {
    /// The flag of the record of such a part.
    const IS_COLLECTION: u32 = 1 << 7;
    part.flags & IS_COLLECTION != 0
}

/// The labels that there are and that are of this kind. The original forgets others when it reads them.
fn labels<'a>(
    labels: &'a [Option<Link<Keyword>>],
    kind: KeywordKind,
    forms: &'a Forms,
) -> impl Iterator<Item = Link<Keyword>> + use<'a> {
    labels.iter().flatten().copied().filter(move |&label| forms.get(label).is_some_and(|label| label.data.kind == kind))
}

/// The label of the places where a part can be attached.
fn point_of(part: &Part, forms: &Forms) -> Option<Link<Keyword>> {
    labels(slice::from_ref(&part.attach_point), KeywordKind::AttachPoint, forms).next()
}

/// The labels of places for parts.
fn points<'a>(points: &'a [Option<Link<Keyword>>], forms: &'a Forms) -> impl Iterator<Item = Link<Keyword>> + use<'a> {
    labels(points, KeywordKind::AttachPoint, forms)
}

impl Assembly {
    /// The parts that there are, with the form of each.
    fn known_parts<'a>(&self, forms: &'a Forms) -> impl Iterator<Item = (&Attached, &'a Form<Part>)> {
        self.parts.iter().filter_map(|attached| Some((attached, forms.get(attached.part)?)))
    }

    /// Whether an object with these parts can have another one.
    ///
    /// It must be of the right type, have a place for the part, which may be taken, and all labels that the part asks
    /// for. `keywords` are those that the object has with its parts.
    pub fn can_have(&self, part: &Part, object: Buildable<'_>, keywords: &[Link<Keyword>], forms: &Forms) -> bool {
        let Some(point) = point_of(part, forms) else { return false };
        let is_free_on = |labels| points(labels, forms).any(|label| label == point);
        part.target.is_none_or(|target| target == object.tag)
            && labels(&part.needed_labels, KeywordKind::ModAssociation, forms).all(|label| keywords.contains(&label))
            && (is_free_on(object.attach_points)
                || self
                    .known_parts(forms)
                    .any(|(attached, part)| !attached.is_disabled && is_free_on(&part.data.attach_points)))
    }

    /// Attaches a part, and says whether it stays on.
    ///
    /// It takes the place of another one with the same label and index. Parts that have no place any more go away.
    pub fn attach(&mut self, new: Attached, object: Buildable<'_>, forms: &Forms) -> bool {
        let Some(part) = forms.get(new.part) else { return false };
        let point = point_of(&part.data, forms);
        self.parts.retain(|old| {
            let is_in_the_way = |old: &Form<Part>| !is_collection(old) && point_of(&old.data, forms) == point;
            old.index != new.index || !forms.get(old.part).is_some_and(is_in_the_way)
        });
        self.parts.push(new);
        self.remove_loose(object, forms);
        self.parts.iter().any(|attached| attached.part == new.part)
    }

    /// Stands for the first place that has the part when it is taken off.
    pub const ANY_PLACE: u8 = u8::MAX;

    /// Takes off a part that is at one of several places with the same label, and says whether it was there. Parts that
    /// were on it stay until [`Self::remove_loose`].
    pub fn detach(&mut self, part: Link<Part>, index: u8) -> bool {
        let is_meant = |old: &Attached| old.part == part && (index == Self::ANY_PLACE || old.index == index);
        let place = self.parts.iter().position(is_meant);
        place.map(|place| self.parts.remove(place)).is_some()
    }

    /// Takes off all parts that have no place, and gives their number.
    ///
    /// Each place has room for one part. Of places in the same group, only one is used.
    pub fn remove_loose(&mut self, object: Buildable<'_>, forms: &Forms) -> usize {
        let count = self.parts.len();
        while let Some(loose) = self.first_loose(object, forms) {
            self.detach(loose.part, loose.index);
        }
        count - self.parts.len()
    }

    /// The first part that has no place on the object.
    fn first_loose(&self, object: Buildable<'_>, forms: &Forms) -> Option<Attached> {
        let mut free: Vec<_> = points(object.attach_points, forms).collect();
        for (_, part) in self.known_parts(forms) {
            free.extend(points(&part.data.attach_points, forms));
        }
        let mut take = |point| free.iter().position(|free| *free == point).map(|place| free.remove(place));
        let mut parts = self.known_parts(forms).filter(|(_, part)| !is_collection(part));
        parts.find_map(|(attached, part)| {
            let point = point_of(&part.data, forms)?;
            if take(point).is_none() {
                return Some(*attached);
            }
            for other in self.group_of(point, forms) {
                take(other);
            }
            None
        })
    }

    /// The labels of all places in the group of this one. The last part with such a place defines the group.
    fn group_of(&self, point: Link<Keyword>, forms: &Forms) -> Vec<Link<Keyword>> {
        let groups = self.known_parts(forms).filter_map(|(_, part)| {
            let Part { attach_points, attach_point_groups: groups, .. } = &part.data;
            let (_, group) = groups.iter().find(|(label, _)| *label == point)?;
            attach_points.contains(&Some(point)).then_some((groups, *group))
        });
        let Some((groups, group)) = groups.last() else { return Vec::new() };
        groups.iter().filter(|(_, other)| *other == group).map(|(label, _)| *label).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use f4_core::random::Random;

    use super::*;
    use crate::{
        added::AddedEntries,
        draw::{Conditions, Draw, DrawSettings, Levels},
        equipment::AimModel,
        made_up::{forms, numbers, record},
    };

    const WEAPON: u32 = 0x800;
    const AIM: u32 = 0x801;
    /// Labels of places for parts.
    const GRIP: u32 = 0x810;
    const SIGHT: u32 = 0x811;
    const MUZZLE: u32 = 0x812;
    /// Other labels.
    const HEAVY: u32 = 0x820;
    const LIGHT: u32 = 0x821;
    const PARTS: [u32; 4] = [0x900, 0x901, 0x902, 0x903];

    /// The numbers of the properties of weapons that are changed here.
    const DAMAGE: u32 = 28;
    const LABEL: u32 = 31;
    const LEAST_ANGLE: u32 = 33;
    const SET: u32 = 0;
    const MULTIPLY: u32 = 1;
    const ADD: u32 = 2;

    fn whole(property: u32, operation: u32, value: i32, step: f32) -> [u32; 6] {
        [0, operation, property, value.cast_unsigned(), 0, step.to_bits()]
    }

    fn float(property: u32, operation: u32, value: f32) -> [u32; 6] {
        [1, operation, property, value.to_bits(), 0, 0]
    }

    fn label(operation: u32, label: u32) -> [u32; 6] {
        [4, operation, LABEL, label, 0, 0]
    }

    /// A part, with everything that is not said as it is for most.
    #[derive(Default)]
    struct MadeUp<'a> {
        point: u32,
        points: &'a [u32],
        /// The number of the group of each place.
        groups: &'a [(u32, u32)],
        /// Parts that come with it, and their least levels.
        children: &'a [(u32, u8)],
        is_exclusive: bool,
        changes: &'a [[u32; 6]],
        priority: i8,
    }

    /// Parts and changes as the files have them. Parts are not optional.
    fn contents(parts: &[(u32, u8)], changes: &[[u32; 6]]) -> Vec<u8> {
        let parts = parts.iter().flat_map(|(part, index)| [&part.to_le_bytes()[..], &[*index, 0, 0]].concat());
        parts.chain(numbers(changes.as_flattened())).collect()
    }

    fn part(id: u32, part: &MadeUp<'_>) -> Vec<u8> {
        let list = |list: &[u32]| numbers(&[&[list.len() as u32], list].concat());
        let groups: Vec<_> = part.groups.iter().flat_map(|&(label, group)| [label, group]).collect();
        let data = [
            numbers(&[part.children.len() as u32, part.changes.len() as u32]),
            vec![0, part.is_exclusive.into()],
            b"NONE\0\0".to_vec(),
            numbers(&[part.point]),
            list(part.points),
            numbers(&[&[part.groups.len() as u32], &groups[..]].concat()),
            contents(part.children, part.changes),
        ];
        record(Part::TAG, id, &[(b"DATA", data.concat()), (b"NAM1", vec![part.priority.cast_unsigned()])])
    }

    /// A template with a parent.
    fn template(parent: u16, parts: &[(u32, u8)], changes: &[[u32; 6]]) -> (&'static [u8; 4], Vec<u8>) {
        let counts = numbers(&[parts.len() as u32, changes.len() as u32, 0]);
        let rest = [&parent.to_le_bytes()[..], &[0, 0, 0, 0]].concat();
        (b"OBTS", [counts, rest, contents(parts, changes)].concat())
    }

    /// A weapon with a damage of 20, a place for a grip and a label, and the parts for it.
    fn with_weapon(parts: &[Vec<u8>], templates: &[(&'static [u8; 4], Vec<u8>)]) -> Forms {
        let mut stats = vec![0; 132];
        stats[67..69].copy_from_slice(&20_u16.to_le_bytes());
        let mut fields = vec![(b"OBTE", numbers(&[templates.len() as u32]))];
        fields.extend(templates.iter().cloned());
        fields.extend([
            (b"DNAM", stats),
            (b"APPR", numbers(&[GRIP])),
            (b"KWDA", numbers(&[HEAVY])),
            (b"WAMD", numbers(&[AIM])),
        ]);
        let places = [GRIP, SIGHT, MUZZLE].map(|id| record(Keyword::TAG, id, &[(b"TNAM", numbers(&[2]))]));
        let labels = [HEAVY, LIGHT].map(|id| record(Keyword::TAG, id, &[]));
        let aim = record(AimModel::TAG, AIM, &[(b"DNAM", numbers(&[4.0_f32.to_bits()]))]);
        forms(&[places.concat(), labels.concat(), aim, parts.concat(), record(Weapon::TAG, WEAPON, &fields)])
    }

    fn weapon(forms: &Forms) -> &Form<Weapon> {
        forms.weapons.get(FormId(WEAPON)).unwrap()
    }

    fn attached(part: u32, rank: u8) -> Attached {
        Attached { part: Link::new(FormId(part)), index: 0, rank, is_disabled: false }
    }

    /// An assembly with all these parts, which have the rank 1.
    fn with(parts: &[u32]) -> Assembly {
        Assembly { template: None, parts: parts.iter().map(|&part| attached(part, 1)).collect() }
    }

    fn parts_of(assembly: &Assembly) -> Vec<u32> {
        assembly.parts.iter().map(|attached| attached.part.id.0).collect()
    }

    /// Chooses the parts of the first template.
    fn assemble(forms: &Forms, level: u32, seed: u32) -> Assembly {
        let draw = Draw {
            forms,
            added: &AddedEntries::default(),
            globals: &|_| None,
            settings: DrawSettings::default(),
            special_keyword: None,
            player_level: 1,
            is_limited_to_player: false,
            levels: Levels::OfList,
        };
        let assembler = Assembler { draw: &draw, settings: PartSettings::default() };
        let conditions = Conditions { level, ..Conditions::default() };
        assembler.assemble(weapon(forms).into(), 0, conditions, &mut Random::new(seed))
    }

    #[test]
    fn changes_are_applied_by_priority_and_then_by_kind() {
        let first = [whole(DAMAGE, ADD, 5, 0.0), float(DAMAGE, MULTIPLY, 0.5)];
        let parts = [
            part(PARTS[0], &MadeUp { changes: &first, ..MadeUp::default() }),
            part(PARTS[1], &MadeUp { changes: &[float(DAMAGE, MULTIPLY, 0.25)], ..MadeUp::default() }),
            part(PARTS[2], &MadeUp { changes: &[whole(DAMAGE, SET, 100, 0.0)], priority: 1, ..MadeUp::default() }),
            part(PARTS[3], &MadeUp { changes: &[whole(DAMAGE, SET, 50, 0.0)], ..MadeUp::default() }),
        ];
        let forms = with_weapon(&parts, &[]);
        let damage = |parts: &[u32]| MadeWeapon::new(weapon(&forms), &with(parts), &forms).stats.damage;
        assert_eq!(damage(&[]), 20);
        // Each is multiplied by what the form has: 20 + 10 + 5 and 20 + 10 + 5 + 5.
        assert_eq!(damage(&PARTS[..1]), 35);
        assert_eq!(damage(&PARTS[..2]), 40);
        // What sets comes first, even if its part comes last: 50 + 10 + 5.
        assert_eq!(damage(&[PARTS[0], PARTS[3]]), 65);
        assert_eq!(damage(&[PARTS[2], PARTS[0], PARTS[3]]), 100);
    }

    #[test]
    fn better_parts_change_more() {
        let changes = [whole(DAMAGE, ADD, 10, 1.25)];
        let forms = with_weapon(&[part(PARTS[0], &MadeUp { changes: &changes, ..MadeUp::default() })], &[]);
        let damage = |rank, is_disabled| {
            let parts = vec![Attached { is_disabled, ..attached(PARTS[0], rank) }];
            MadeWeapon::new(weapon(&forms), &Assembly { template: None, parts }, &forms).stats.damage
        };
        // 1.25 for each rank above the first one, without what is behind the point.
        assert_eq!([0, 1, 2, 3, 5].map(|rank| damage(rank, false)), [30, 30, 31, 32, 35]);
        assert_eq!(damage(5, true), 20);
    }

    #[test]
    fn labels_are_those_of_the_form_until_one_is_added() {
        let parts = [
            part(PARTS[0], &MadeUp { changes: &[label(MULTIPLY, HEAVY)], ..MadeUp::default() }),
            part(PARTS[1], &MadeUp { changes: &[label(ADD, LIGHT)], priority: -1, ..MadeUp::default() }),
            part(PARTS[2], &MadeUp { changes: &[label(MULTIPLY, LIGHT)], priority: 1, ..MadeUp::default() }),
        ];
        let forms = with_weapon(&parts, &[]);
        let labels = |parts: &[u32]| {
            let weapon = MadeWeapon::new(weapon(&forms), &with(parts), &forms);
            weapon.additions.keywords.as_slice().iter().map(|label| label.id.0).collect::<Vec<_>>()
        };
        assert_eq!(labels(&[PARTS[0]]), [HEAVY]);
        assert_eq!(labels(&[PARTS[1]]), [HEAVY, LIGHT]);
        assert_eq!(labels(&[PARTS[0], PARTS[1]]), [LIGHT]);
        // When the last one goes, that of the form is back.
        assert_eq!(labels(&PARTS[..3]), [HEAVY]);
    }

    #[test]
    fn what_no_part_changes_is_shared() {
        let changes = [float(LEAST_ANGLE, ADD, 1.5)];
        let forms = with_weapon(&[part(PARTS[0], &MadeUp { changes: &changes, ..MadeUp::default() })], &[]);
        let form = weapon(&forms);
        let usual = MadeWeapon::new(form, &Assembly::default(), &forms);
        assert!(std::ptr::eq(usual.additions.keywords.as_slice(), &raw const *form.data.equipment.keywords.0));
        assert!(matches!(usual.damage_types, Cow::Borrowed(_)));
        assert!(matches!(usual.aim, Some(Tuned::Form(aim)) if aim.id == FormId(AIM)));
        let tuned = MadeWeapon::new(form, &with(&PARTS[..1]), &forms);
        let Some(Tuned::Own(aim)) = tuned.aim else { panic!("{:?}", tuned.aim) };
        assert_eq!(aim, AimModel { least_angle: 5.5, ..AimModel::default() });
    }

    #[test]
    fn a_part_replaces_another_one_and_what_was_on_it() {
        let parts = [
            part(PARTS[0], &MadeUp { point: GRIP, points: &[SIGHT], ..MadeUp::default() }),
            part(PARTS[1], &MadeUp { point: GRIP, ..MadeUp::default() }),
            part(PARTS[2], &MadeUp { point: SIGHT, ..MadeUp::default() }),
        ];
        let forms = with_weapon(&parts, &[]);
        let object = Buildable::from(weapon(&forms));
        let sight = &forms.parts.get(FormId(PARTS[2])).unwrap().data;
        let mut assembly = Assembly::default();
        assert!(!assembly.can_have(sight, object, &[], &forms));
        assert!(!assembly.attach(attached(PARTS[2], 1), object, &forms));
        assert!(assembly.attach(attached(PARTS[0], 1), object, &forms));
        assert!(assembly.can_have(sight, object, &[], &forms));
        assert!(assembly.attach(attached(PARTS[2], 1), object, &forms));
        assert_eq!(parts_of(&assembly), [PARTS[0], PARTS[2]]);
        assert!(assembly.attach(attached(PARTS[1], 1), object, &forms));
        assert_eq!(parts_of(&assembly), [PARTS[1]]);
    }

    #[test]
    fn of_places_in_a_group_only_one_is_used() {
        let groups = [(SIGHT, 1), (MUZZLE, 1)];
        let base = MadeUp { point: GRIP, points: &[SIGHT, MUZZLE], groups: &groups, ..MadeUp::default() };
        let parts = [
            part(PARTS[0], &base),
            part(PARTS[1], &MadeUp { point: SIGHT, ..MadeUp::default() }),
            part(PARTS[2], &MadeUp { point: MUZZLE, ..MadeUp::default() }),
        ];
        let forms = with_weapon(&parts, &[]);
        let mut assembly = with(&PARTS[..3]);
        assert_eq!(assembly.remove_loose(weapon(&forms).into(), &forms), 1);
        assert_eq!(parts_of(&assembly), PARTS[..2]);
    }

    #[test]
    fn one_part_of_a_collection_is_chosen_up_to_the_level() {
        let choices = [(PARTS[1], 1), (PARTS[2], 10), (PARTS[3], 20)];
        let choice = MadeUp { point: GRIP, ..MadeUp::default() };
        let mut parts: Vec<_> = PARTS[1..].iter().map(|&id| part(id, &choice)).collect();
        parts.push(part(PARTS[0], &MadeUp { children: &choices, is_exclusive: true, ..MadeUp::default() }));
        let forms = with_weapon(&parts, &[template(u16::MAX, &[(PARTS[0], 0)], &[])]);
        let all_at = |level| {
            let mut chosen: Vec<_> = (1..60).map(|seed| parts_of(&assemble(&forms, level, seed))).collect();
            chosen.sort();
            chosen.dedup();
            chosen
        };
        assert_eq!(all_at(5), [[PARTS[0], PARTS[1]]]);
        assert_eq!(all_at(10), [[PARTS[0], PARTS[1]], [PARTS[0], PARTS[2]]]);
        assert_eq!(all_at(99).len(), 3);
    }

    #[test]
    fn parts_get_better_with_the_level() {
        let forms = with_weapon(
            &[part(PARTS[0], &MadeUp { point: GRIP, ..MadeUp::default() })],
            &[template(u16::MAX, &[(PARTS[0], 0)], &[])],
        );
        let best_at = |level| (1..200).map(|seed| assemble(&forms, level, seed).parts[0].rank).max();
        // There is another rank every five levels, up to the fourth.
        assert_eq!([1, 4, 5, 9, 10, 15, 60].map(best_at), [1, 1, 2, 2, 3, 4, 4].map(Some));
    }

    #[test]
    fn parts_and_templates_in_a_circle_end() {
        let parts = [
            part(PARTS[0], &MadeUp { children: &[(PARTS[1], 0)], ..MadeUp::default() }),
            part(PARTS[1], &MadeUp { children: &[(PARTS[0], 0), (PARTS[0], 0)], ..MadeUp::default() }),
        ];
        let add = [whole(DAMAGE, ADD, 1, 0.0)];
        let others = [template(u16::MAX, &[], &add), template(u16::MAX, &[], &add)];
        let circle = [template(1, &[(PARTS[0], 0)], &add), template(0, &[], &add)];
        let forms = with_weapon(&parts, &[circle, others].concat());
        let assembly = assemble(&forms, 1, 1);
        assert_eq!(assembly, Assembly { template: Some(0), parts: Vec::new() });
        // What both templates of the circle change counts once.
        assert_eq!(MadeWeapon::new(weapon(&forms), &assembly, &forms).stats.damage, 22);
    }
}
