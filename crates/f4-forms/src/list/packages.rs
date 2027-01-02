//! Lists of packages that belong to a quest.

use f4_formats::plugin::Tag;

use super::FormList;
use crate::{Forms, Link, package::Package, person::SpecialPackages, quest::Quest};

impl FormList {
    /// Whether a list has something in it, and nothing but forms of this type.
    pub fn has_only(&self, tag: Tag, forms: &Forms) -> bool {
        let is_right = |form: &Option<Link<_>>| form.is_some_and(|form| forms.type_of(form.id) == Some(tag));
        !self.forms.is_empty() && self.forms.iter().all(is_right)
    }

    /// Whether a quest can use a list: it only has packages, and none of them belongs to another quest.
    pub fn fits_quest(&self, quest: Link<Quest>, forms: &Forms) -> bool {
        self.forms.iter().all(|form| {
            let package = form.and_then(|form| forms.get(Link::<Package>::new(form.id)));
            package.is_some_and(|package| package.data.quest.is_none_or(|owner| owner == quest))
        })
    }
}

impl SpecialPackages {
    /// Forgets the lists that a quest cannot use, as happens for an alias of it. What the person does if nothing else
    /// fits is not looked at.
    pub fn keep_for_quest(&mut self, quest: Link<Quest>, forms: &Forms) {
        let Self { default: _, spectator, sees_body, guard_warns, enters_combat, follower_order, elevator } = self;
        for list in [spectator, sees_body, guard_warns, enters_combat, follower_order, elevator] {
            *list = list.filter(|&list| forms.get(list).is_some_and(|list| list.data.fits_quest(quest, forms)));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        FormId, FormType, Link,
        keyword::Keyword,
        list::FormList,
        made_up::{forms, numbers, record},
        package::Package,
        person::SpecialPackages,
    };

    #[test]
    fn quests_use_their_own_packages() {
        let list = |id, items: &[u32]| {
            let items: Vec<_> = items.iter().map(|&item| (b"LNAM", numbers(&[item]))).collect();
            record(FormList::TAG, id, &items)
        };
        let forms = forms(&[
            record(Package::TAG, 1, &[(b"QNAM", numbers(&[9]))]),
            record(Package::TAG, 2, &[(b"QNAM", numbers(&[8]))]),
            record(Package::TAG, 3, &[]),
            record(Keyword::TAG, 4, &[]),
            list(10, &[1, 3]),
            list(11, &[1, 2]),
            list(12, &[3, 4]),
            list(13, &[]),
        ]);
        let only_packages = |id| forms.lists.get(FormId(id)).unwrap().data.has_only(Package::TAG, &forms);
        assert_eq!([10, 11, 12, 13].map(only_packages), [true, true, false, false]);

        let link = |id| Some(Link::new(FormId(id)));
        let mut packages = SpecialPackages {
            default: Some(Link::new(FormId(1))),
            spectator: link(10),
            sees_body: link(11),
            guard_warns: link(12),
            enters_combat: link(13),
            follower_order: link(14),
            elevator: None,
        };
        packages.keep_for_quest(Link::new(FormId(9)), &forms);
        let kept = SpecialPackages { spectator: link(10), enters_combat: link(13), ..SpecialPackages::default() };
        assert_eq!(packages, SpecialPackages { default: packages.default, ..kept });
        assert_eq!(packages.default.map(|form| form.id), Some(FormId(1)));
    }
}
