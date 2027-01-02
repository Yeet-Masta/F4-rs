//! Lightning between two points: bolts of laser weapons, of coils and of teleporters.
//!
//! A mesh has a controller for it, and its [`Numbers`] change with the time. [`Lightning`] says when there is a bolt and
//! gives it a new form now and then. A [`Bolt`] has branches, and those have branches too. Each is two strips of
//! triangles that cross each other, along the y axis of the node.

mod bolt;

use f4_core::random::Random;
use f4_formats::nif::animation::LightningController;

pub use self::bolt::{Bolt, Branch, Corner};
use crate::moving::{Number, Value, changes::LightningNumber};

/// What a bolt is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    /// How it is divided. This only counts when the bolt appears for the first time.
    pub division: Division,
    /// Its length.
    pub length: f32,
    /// How much that varies.
    pub length_variation: f32,
    /// Its width.
    pub width: f32,
    /// How wide a branch is, as a part of what it grows from.
    pub branch_width: f32,
    /// How far it bends to the side. Branches bend half as much as what they grow from.
    pub bend: f32,
    /// Whether the bolt itself gets weaker along its way.
    pub fades: bool,
    /// Whether its branches do.
    pub branches_fade: bool,
    /// Whether the bend changes between two forms.
    pub bend_moves: bool,
}

/// How a bolt is divided.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Division {
    /// How often it is cut in half. Branches are cut once less than what they grow from.
    pub halvings: u16,
    /// How many branches it has on average. Branches have half as many.
    pub branches: u16,
    /// How many more or fewer there can be.
    pub branches_variation: u16,
}

/// The bolt of a mesh, as it changes.
#[derive(Clone, Debug)]
pub struct Lightning {
    numbers: Numbers,
    bolt: Option<Bolt>,
    /// Whether there was one before, and on which side the switch for new forms was.
    before: Switches,
    now: Switches,
}

/// What the mesh says about a bolt at a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Switches {
    is_shown: bool,
    /// Each time it changes, the bolt gets a new form.
    form: bool,
}

/// What has happened to a bolt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened {
    /// It is as it was, or there is none.
    Nothing,
    /// It only bends more or less.
    Bent,
    /// It has a new form.
    Struck,
}

impl Numbers {
    /// What a mesh says before anything moves.
    pub fn new(controller: &LightningController) -> Self {
        Self {
            division: Division {
                halvings: controller.subdivisions,
                branches: controller.branches,
                branches_variation: controller.branches_variation,
            },
            length: controller.length,
            length_variation: controller.length_variation,
            width: controller.width,
            branch_width: controller.branch_width,
            bend: controller.arc_offset,
            fades: controller.fade_bolt,
            branches_fade: controller.fade_branches,
            bend_moves: controller.animate_arc,
        }
    }
}

impl Lightning {
    /// The lightning that a controller makes. There is no bolt yet.
    pub fn new(controller: &LightningController) -> Self {
        let none = Switches::default();
        Self { numbers: Numbers::new(controller), bolt: None, before: none, now: none }
    }

    /// Takes over what [`Moving`](crate::moving::Moving) has changed in its controller. All else is left out.
    pub fn change(&mut self, value: &Value) {
        let &Value::Number(Number::Lightning(number), value) = value else { return };
        let numbers = &mut self.numbers;
        match number {
            LightningNumber::Generation => self.now.is_shown = value != 0.0,
            LightningNumber::Mutation => self.now.form = value != 0.0,
            LightningNumber::Subdivisions => numbers.division.halvings = whole(value),
            LightningNumber::Branches => numbers.division.branches = whole(value),
            LightningNumber::BranchesVariation => numbers.division.branches_variation = whole(value),
            LightningNumber::Length => numbers.length = value,
            LightningNumber::LengthVariation => numbers.length_variation = value,
            LightningNumber::Width => numbers.width = value,
            LightningNumber::ArcOffset => numbers.bend = value,
        }
    }

    /// Lets the bolt follow what was changed since the last time. Call this once in each frame.
    pub fn update(&mut self, dice: &mut Random) -> Happened {
        let (before, now) = (std::mem::replace(&mut self.before, self.now), self.now);
        let bolt = match &mut self.bolt {
            Some(bolt) => bolt,
            none => {
                let Some(bolt) = Bolt::new(self.numbers.division, dice) else { return Happened::Nothing };
                none.insert(bolt)
            }
        };
        if !now.is_shown {
            Happened::Nothing
        } else if before != now {
            bolt.strike(&self.numbers, dice);
            Happened::Struck
        } else if self.numbers.bend_moves && bolt.bend_to(self.numbers.bend) {
            Happened::Bent
        } else {
            Happened::Nothing
        }
    }

    /// The bolt, if there is one now.
    pub fn bolt(&self) -> Option<&Bolt> {
        self.bolt.as_ref().filter(|_| self.now.is_shown)
    }
}

/// A count that a mesh has as a number. As in the original, only the lowest bits are kept.
fn whole(value: f32) -> u16 {
    value as i64 as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lightning() -> Lightning {
        let numbers = Numbers {
            division: Division { halvings: 3, branches: 2, branches_variation: 0 },
            length: 100.0,
            length_variation: 0.0,
            width: 4.0,
            branch_width: 0.5,
            bend: 10.0,
            fades: true,
            branches_fade: false,
            bend_moves: true,
        };
        let none = Switches::default();
        Lightning { numbers, bolt: None, before: none, now: none }
    }

    #[test]
    fn bolts_change_when_the_mesh_says_so() {
        let mut dice = Random::new(7);
        let mut lightning = lightning();
        let set = |lightning: &mut Lightning, number, value| {
            lightning.change(&Value::Number(Number::Lightning(number), value));
        };
        assert_eq!(lightning.update(&mut dice), Happened::Nothing);
        assert!(lightning.bolt().is_none());

        set(&mut lightning, LightningNumber::Generation, 1.0);
        assert_eq!(lightning.update(&mut dice), Happened::Struck);
        let first = lightning.bolt().unwrap().clone();
        set(&mut lightning, LightningNumber::Mutation, 1.0);
        assert_eq!(lightning.update(&mut dice), Happened::Struck);
        let second = lightning.bolt().unwrap().clone();
        assert_ne!(first.corners(), second.corners());

        assert_eq!(lightning.update(&mut dice), Happened::Bent);
        assert_eq!(lightning.bolt().unwrap().corners(), second.corners());
        set(&mut lightning, LightningNumber::ArcOffset, 0.0);
        assert_eq!(lightning.update(&mut dice), Happened::Bent);
        assert_ne!(lightning.bolt().unwrap().corners(), second.corners());
        // It is straight now, and stays so until it gets a new form.
        set(&mut lightning, LightningNumber::ArcOffset, 5.0);
        assert_eq!(lightning.update(&mut dice), Happened::Nothing);

        set(&mut lightning, LightningNumber::Mutation, 0.0);
        assert_eq!(lightning.update(&mut dice), Happened::Struck);
        lightning.numbers.bend_moves = false;
        set(&mut lightning, LightningNumber::ArcOffset, 9.0);
        assert_eq!(lightning.update(&mut dice), Happened::Nothing);

        set(&mut lightning, LightningNumber::Generation, 0.0);
        assert_eq!(lightning.update(&mut dice), Happened::Nothing);
        assert!(lightning.bolt().is_none());
    }

    #[test]
    fn bolts_that_cannot_be_divided_are_left_out() {
        let mut lightning = lightning();
        lightning.numbers.division.halvings = 13;
        lightning.now.is_shown = true;
        assert_eq!(lightning.update(&mut Random::new(1)), Happened::Nothing);
        assert!(lightning.bolt().is_none());
    }
}
