//! Who is to blame for what happens later, such as an explosion or a fire.

use f4_forms::FormId;
use f4_save::people::{ActorCause, ActorCauses};

/// The number of a [`Cause`], by which whatever it caused remembers it. Saves name it so too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CauseId(pub i32);

/// Who is to blame for something, and where they were when they began it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cause {
    id: CauseId,
    /// The actor, by their number, as saves have it. 0 if nobody is to blame.
    pub actor: FormId,
    /// Where they were then, in game units.
    pub origin: [f32; 3],
}

/// All causes of things that still go on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Causes {
    causes: Vec<Cause>,
    /// The number of the next one. They are never used again.
    next: u32,
}

impl Causes {
    /// Remembers that an actor at `origin` is to blame for something that begins now.
    pub fn add(&mut self, actor: FormId, origin: [f32; 3]) -> CauseId {
        let id = CauseId(self.next.cast_signed());
        self.next = self.next.wrapping_add(1);
        self.causes.push(Cause { id, actor, origin });
        id
    }

    /// The cause with a number, if it is still there. Those below 0 stand for none.
    pub fn get(&self, id: CauseId) -> Option<&Cause> {
        self.causes.iter().find(|cause| cause.id == id)
    }

    /// Forgets those that nothing needs any more.
    ///
    /// The original counts who uses each. Here, whoever saves or cleans up asks those who keep numbers.
    pub fn retain(&mut self, mut is_used: impl FnMut(CauseId) -> bool) {
        self.causes.retain(|cause| is_used(cause.id));
    }
}

impl Causes {
    /// The causes for a save.
    pub fn saved(&self) -> ActorCauses {
        let cause = |cause: &Cause| ActorCause { origin: cause.origin, number: cause.id.0, actor: cause.actor };
        ActorCauses { next: self.next, causes: self.causes.iter().map(cause).collect() }
    }

    /// Goes back to how a new game begins.
    pub fn revert(&mut self) {
        *self = Self::default();
    }
}

impl From<&ActorCauses> for Causes {
    fn from(saved: &ActorCauses) -> Self {
        let cause = |cause: &ActorCause| Cause { id: CauseId(cause.number), actor: cause.actor, origin: cause.origin };
        Self { causes: saved.causes.iter().map(cause).collect(), next: saved.next }
    }
}

impl Cause {
    /// Its number.
    pub fn id(&self) -> CauseId {
        self.id
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;
    use f4_save::{FormNumbers, Part, PartContents, Reader, Writer};

    use super::{CauseId, Causes};

    #[test]
    fn numbers_are_not_used_again() {
        let mut causes = Causes::default();
        let [first, second] = [0x14, 0x801].map(|actor| causes.add(FormId(actor), [0.0; 3]));
        causes.retain(|id| id == second);
        assert_eq!((causes.get(first), causes.get(second).unwrap().actor), (None, FormId(0x801)));
        assert_eq!(causes.add(FormId(0x14), [0.0; 3]), CauseId(2));
        assert_eq!(causes.get(CauseId(-1)), None);
    }

    #[test]
    fn a_save_has_the_next_number_first() {
        let mut causes = Causes::default();
        causes.add(FormId(0x14), [0.0; 3]);
        let id = causes.add(FormId(0x14), [1.0, 0.0, -2.0]);
        causes.retain(|other| other == id);
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        PartContents::ActorCauses(causes.saved()).write(&mut writer);
        let data = writer.finish();
        let cause = [0, 0, 0x80, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0xc0, 1, 0, 0, 0, 0x40, 0, 0x14];
        // Of the count, the two lowest bits say that it has one byte.
        assert_eq!(data, [&[2, 0, 0, 0, 1 << 2][..], &cause].concat());

        let read = |data| PartContents::read(Part::ActorCauses, Reader::new(data, &numbers, 68));
        let PartContents::ActorCauses(saved) = read(&data).unwrap() else { panic!("another part") };
        let mut loaded = Causes::from(&saved);
        assert_eq!(loaded, causes);
        read(&data[..20]).unwrap_err();
        loaded.revert();
        assert_eq!(loaded, Causes::default());
    }
}
