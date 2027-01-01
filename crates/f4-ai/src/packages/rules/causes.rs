//! Who is to blame for what happens later, such as an explosion or a fire.

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{Reader, Writer};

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
    next: i32,
}

impl Causes {
    /// Remembers that an actor at `origin` is to blame for something that begins now.
    pub fn add(&mut self, actor: FormId, origin: [f32; 3]) -> CauseId {
        let id = CauseId(self.next);
        self.next = self.next.wrapping_add(1);
        self.causes.push(Cause { id, actor, origin });
        id
    }

    /// The cause with a number, if it is still there. Numbers below 0 stand for none.
    pub fn get(&self, id: CauseId) -> Option<&Cause> {
        self.causes.iter().find(|cause| id.0 >= 0 && cause.id == id)
    }

    /// Forgets those that nothing needs any more.
    ///
    /// The original counts who uses each. Here, whoever saves or cleans up asks those who keep numbers.
    pub fn retain(&mut self, mut is_used: impl FnMut(CauseId) -> bool) {
        self.causes.retain(|cause| is_used(cause.id));
    }
}

impl Cause {
    /// Its number.
    pub fn id(&self) -> CauseId {
        self.id
    }

    /// Writes it into a save.
    pub fn save(&self, writer: &mut Writer<'_>) {
        self.origin.iter().for_each(|number| writer.bytes(number.to_le_bytes()));
        writer.bytes(self.id.0.to_le_bytes());
        writer.form(self.actor);
    }

    /// Reads one from a save.
    ///
    /// # Errors
    ///
    /// If there is not enough data left, or the save does not have its actor.
    pub fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { origin: reader.read()?, id: CauseId(reader.read()?), actor: reader.form()? })
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;
    use f4_save::{FormNumbers, Reader, Writer};

    use super::{Cause, CauseId, Causes};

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
    fn a_save_has_the_origin_first() {
        let mut causes = Causes::default();
        let id = causes.add(FormId(0x14), [1.0, 0.0, -2.0]);
        let mut numbers = FormNumbers::default();
        let mut writer = Writer::new(&mut numbers);
        causes.get(id).unwrap().save(&mut writer);
        let data = writer.finish();
        assert_eq!(data, [0, 0, 0x80, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0x40, 0, 0x14]);
        assert_eq!(Cause::load(&mut Reader::new(&data, &numbers, 68)).unwrap(), *causes.get(id).unwrap());
    }
}
