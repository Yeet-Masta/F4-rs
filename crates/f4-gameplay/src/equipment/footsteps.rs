//! Which events of animations are steps.
//!
//! An animation says with an event such as `FootLeft` when a foot comes down. The game takes any event for a step that
//! some set of footsteps has a sound and a print for.

use std::collections::HashSet;

use f4_core::name::Name;
use f4_forms::Forms;

/// The events that are steps.
#[derive(Clone, Debug, Default)]
pub struct StepEvents {
    steps: HashSet<Name>,
    in_air: HashSet<Name>,
}

impl StepEvents {
    /// Finds the events of all footsteps.
    ///
    /// `in_air` are those that also count while somebody is not on the ground: the setting `sValidMidairFootsteps`, with
    /// commas between them.
    pub fn find(forms: &Forms, in_air: &str) -> Self {
        /// The flag of a record that was deleted.
        const IS_DELETED: u32 = 1 << 5;
        let footsteps = forms.footsteps.iter().filter(|footstep| footstep.flags & IS_DELETED == 0);
        let tags = footsteps.map(|footstep| footstep.data.tag.as_str());
        let names = |names: &mut dyn Iterator<Item = &str>| {
            names.filter(|name| !name.is_empty()).map(Name::new).collect::<HashSet<_>>()
        };
        Self { steps: names(&mut tags.into_iter()), in_air: names(&mut in_air.split(',')) }
    }

    /// Whether an event is a step.
    pub fn is_step(&self, event: Name) -> bool {
        self.steps.contains(&event)
    }

    /// Whether an event is also a step for somebody who is not on the ground.
    pub fn is_step_in_air(&self, event: Name) -> bool {
        self.in_air.contains(&event)
    }
}
