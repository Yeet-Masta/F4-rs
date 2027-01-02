//! Footsteps.

use f4_formats::plugin::Tag;

use crate::{FormType, Forms, Link, impact::ImpactSet, record::Field};

/// What a foot does to the ground.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Footstep {
    /// The name that animations use for this foot.
    pub tag: String,
    /// Its marks and sounds, by the ground.
    pub impacts: Option<Link<ImpactSet>>,
}

impl FormType for Footstep {
    const TAG: Tag = Tag(*b"FSTP");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"ANAM" => self.tag = field.text(),
            b"DATA" => self.impacts = field.link(),
            _ => {}
        }
    }
}

/// The footsteps of somebody.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FootstepSet {
    /// The footsteps for each of five ways to move.
    pub steps: [Vec<Link<Footstep>>; 5],
    /// How many there are in the next field.
    counts: [u32; 5],
}

impl FormType for FootstepSet {
    const TAG: Tag = Tag(*b"FSTS");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"XCNT" if field.left() == size_of_val(&self.counts) => field.set_all(&mut self.counts),
            b"DATA" => {
                // The last ones are for the first way to move, and in the opposite order.
                let all = field.links();
                let mut left = all.into_iter().rev();
                for (steps, count) in self.steps.iter_mut().zip(self.counts) {
                    *steps = left.by_ref().take(count as usize).flatten().collect();
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.steps.iter_mut().for_each(|steps| steps.retain(|&step| forms.has(step)));
    }
}
