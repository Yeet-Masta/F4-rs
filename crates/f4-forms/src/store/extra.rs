//! New names for forms, and changes of the trees that some forms are in.

use f4_core::name::Name;

use super::{Forms, Stored, Table};
use crate::{Link, camera::CameraPath, idle::Idle};

/// How a new name for a form is made of another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NewName {
    /// Whether `DUPLICATE` stands before the number, unless the name has it already.
    pub says_duplicate: bool,
    /// How many digits the number has at least, if the old name ends with none.
    pub least_digits: usize,
}

impl Forms {
    /// A name that no form has: the given one, or that with a number behind it. If it ends with a number, the next
    /// higher ones are tried.
    ///
    /// The digits of that number are only counted if a letter stands before them that is not the first one, as in the
    /// original: `Door01` becomes `Door02`, but `D01` becomes `D2`.
    pub fn free_name(&self, name: &str, new: NewName) -> String {
        const DUPLICATE: &str = "DUPLICATE";
        let is_free = |name: &str| self.named(Name::new(name)).is_none();
        if is_free(name) {
            return name.to_owned();
        }
        let has_duplicate =
            name.as_bytes().windows(DUPLICATE.len()).any(|part| part.eq_ignore_ascii_case(DUPLICATE.as_bytes()));
        let duplicate = if new.says_duplicate && !has_duplicate { DUPLICATE } else { "" };
        // The first letter stays, also if it is a digit.
        let digits =
            name.bytes().skip(1).collect::<Vec<_>>().iter().rev().take_while(|letter| letter.is_ascii_digit()).count();
        let (start, number) = name.split_at(name.len() - digits);
        let width = if digits > 0 && start.len() > 1 { digits } else { new.least_digits };
        let mut number =
            number.bytes().fold(0_u32, |number, digit| number.wrapping_mul(10).wrapping_add((digit - b'0').into()));
        loop {
            number = number.wrapping_add(1);
            let name = format!("{start}{duplicate}{number:0width$}");
            if is_free(&name) {
                return name;
            }
        }
    }
}

/// Where a form is that can be below another one of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It is in a list: that of its parent, or for camera paths also that of all without a parent.
    Listed,
    /// It is the first one of a tree, and in no list.
    First,
    /// It is in no tree. There is a list of all these.
    Loose,
}

/// A form that is below another one of its type, and knows the one before it there.
pub trait Branch: Stored {
    /// Where it is.
    fn standing(&self, forms: &Forms) -> Standing;

    /// The one that it is below.
    fn parent(&self) -> Option<Link<Self>>;

    /// Puts it below another one.
    fn set_parent(&mut self, parent: Link<Self>);

    /// Lets it be in no tree, without being loose.
    fn release(&mut self);

    /// The one before it.
    fn previous_mut(&mut self) -> &mut Option<Link<Self>>;

    /// The table of its type.
    fn table_mut(forms: &mut Forms) -> &mut Table<Self>;
}

impl Branch for CameraPath {
    fn standing(&self, _: &Forms) -> Standing {
        Standing::Listed
    }

    fn release(&mut self) {
        self.parent = None;
    }

    fn parent(&self) -> Option<Link<Self>> {
        self.parent
    }

    fn set_parent(&mut self, parent: Link<Self>) {
        self.parent = Some(parent);
    }

    fn previous_mut(&mut self) -> &mut Option<Link<Self>> {
        &mut self.previous
    }

    fn table_mut(forms: &mut Forms) -> &mut Table<Self> {
        &mut forms.camera_paths
    }
}

impl Idle {
    /// The flag of one that is in no tree, and never chosen for an action.
    pub const IS_LOOSE: u8 = 1;
}

impl Branch for Idle {
    fn standing(&self, forms: &Forms) -> Standing {
        if self.flags & Self::IS_LOOSE != 0 {
            Standing::Loose
        } else if self.parent().is_some_and(|parent| forms.get(parent).is_some()) {
            Standing::Listed
        } else {
            Standing::First
        }
    }

    fn release(&mut self) {
        if self.flags & Self::IS_LOOSE != 0 {
            self.flags &= !Self::IS_LOOSE;
        } else {
            self.parent = None;
        }
    }

    fn parent(&self) -> Option<Link<Self>> {
        self.parent.and_then(|parent| parent.id.link())
    }

    fn set_parent(&mut self, parent: Link<Self>) {
        self.parent = parent.id.link();
    }

    fn previous_mut(&mut self) -> &mut Option<Link<Self>> {
        &mut self.previous
    }

    fn table_mut(forms: &mut Forms) -> &mut Table<Self> {
        &mut forms.idles
    }
}

impl Forms {
    /// Whether `form` is `top`, or is below it.
    pub fn is_in_branch<T: Branch>(&self, top: Link<T>, form: Link<T>) -> bool {
        let above = |form: &Link<T>| self.get(*form)?.data.parent();
        // No way up is longer than there are forms, unless it is a circle.
        std::iter::successors(Some(form), above).take(T::table(self).len() + 1).any(|form| form == top)
    }

    /// Puts a form below another one. `children` are those below it in their order, and the new one comes before the one
    /// at `place`.
    ///
    /// Without a place it comes last. Then it knows none before it, as in the original.
    pub fn insert_below<T: Branch>(
        &mut self,
        parent: Link<T>,
        children: &mut Vec<Link<T>>,
        place: Option<usize>,
        new: Link<T>,
    ) {
        let previous = place.and_then(|place| children.get(place.checked_sub(1)?)).copied();
        let Some(form) = T::table_mut(self).get_mut(new.id) else { return };
        form.data.set_parent(parent);
        *form.data.previous_mut() = previous;
        let place = place.unwrap_or(children.len()).min(children.len());
        if let Some(next) = children.get(place) {
            self.set_previous(*next, Some(new));
        }
        children.insert(place, new);
    }

    /// Takes a form out of the tree or the list that it is in. `siblings` are all that are in the same list, and nobody
    /// if it is the first one of a tree.
    ///
    /// The one behind it in a tree then knows the one before it.
    pub fn detach<T: Branch>(&mut self, siblings: &mut Vec<Link<T>>, form: Link<T>) {
        let Some(standing) = self.get(form).map(|form| form.data.standing(self)) else { return };
        let place = siblings.iter().position(|&other| other == form);
        if let Some(place) = place {
            siblings.remove(place);
        }
        if standing == Standing::Listed && place.is_none() {
            return;
        }
        let Some(detached) = T::table_mut(self).get_mut(form.id) else { return };
        detached.data.release();
        if let Some(next) = place.and_then(|place| siblings.get(place)).filter(|_| standing == Standing::Listed) {
            let previous = detached.data.previous_mut().take();
            self.set_previous(*next, previous);
        }
    }

    fn set_previous<T: Branch>(&mut self, form: Link<T>, previous: Option<Link<T>>) {
        if let Some(form) = T::table_mut(self).get_mut(form.id) {
            *form.data.previous_mut() = previous;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FormId, FormType as _,
        made_up::{forms, record},
    };

    fn named(id: u32, name: &str) -> Vec<u8> {
        record(CameraPath::TAG, id, &[(b"EDID", [name.as_bytes(), b"\0"].concat())])
    }

    #[test]
    fn new_names_count_on() {
        let forms = forms(&[named(1, "Door01"), named(2, "Door02"), named(3, "D01"), named(4, "Chair")]);
        let name = |old, says_duplicate| forms.free_name(old, NewName { says_duplicate, least_digits: 3 });
        assert_eq!(name("Table", true), "Table");
        assert_eq!(name("Door01", false), "Door03");
        assert_eq!(name("D01", false), "D002");
        assert_eq!(name("Chair", true), "ChairDUPLICATE001");
    }

    #[test]
    fn neighbors_know_each_other() {
        let mut forms = forms(&[1, 2, 3, 4].map(|id| named(id, &format!("Path{id}"))));
        let [top, first, second, new] = [1, 2, 3, 4].map(|id| Link::<CameraPath>::new(FormId(id)));
        let previous = |forms: &Forms, path: Link<CameraPath>| forms.get(path).unwrap().data.previous;
        let mut children = Vec::new();
        forms.insert_below(top, &mut children, Some(0), second);
        forms.insert_below(top, &mut children, Some(0), first);
        forms.insert_below(top, &mut children, Some(1), new);
        assert_eq!(children, [first, new, second]);
        assert_eq!([first, new, second].map(|path| previous(&forms, path)), [None, Some(first), Some(new)]);
        assert!(forms.is_in_branch(top, new) && !forms.is_in_branch(new, top));

        forms.detach(&mut children, new);
        assert_eq!(children, [first, second]);
        assert_eq!(previous(&forms, second), Some(first));
        assert!(!forms.is_in_branch(top, new));
    }
}
