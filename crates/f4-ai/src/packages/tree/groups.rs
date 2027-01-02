//! Which step of a group people do next.

use f4_forms::package::{Procedure, Step, StepKind, StepOrder, Steps};

use super::{Current, Outcome, Performer, Progress, Turn, needs::has_what_it_needs, shuffled};
use crate::packages::rules::flags::Flags;

/// What [`Steps::flags`] says.
mod flags {
    /// The steps begin again after the last one.
    pub(super) const REPEATS: u32 = 1 << 0;
    /// All steps have to be finished in the same frame, and not only one. Counts for steps that are done at once.
    pub(super) const NEEDS_ALL: u32 = 1 << 1;
}

/// The bit of [`Procedure::flags`] that ends the package if the procedure succeeds.
const ENDS_PACKAGE: u32 = 1 << 0;
/// The flag of a package for people who do not slow down at the end of their way.
const KEEPS_SPEED_AT_GOAL: Flags = Flags::from_bits_retain(1 << 3);

fn repeats(steps: &Steps) -> bool {
    steps.flags & flags::REPEATS != 0
}

/// What the steps of one person share for a frame.
pub(super) struct Frame<'a, P> {
    /// What kind of package it is, by the number in its record.
    pub(super) interrupt: i8,
    pub(super) performer: &'a mut P,
    pub(super) turn: Turn,
}

impl<P: Performer> Frame<'_, P> {
    /// Goes on with a step that the person does.
    pub(super) fn go_on(&mut self, step: &Step, progress: &mut Progress<P::State>) -> Outcome {
        match (&step.what, &mut *progress) {
            (StepKind::Procedure(procedure), Progress::Procedure(state)) => self.procedure(procedure, state),
            (StepKind::Steps(steps), Progress::Sequence(current)) if steps.order == StepOrder::Sequence => {
                self.sequence(steps, current)
            }
            (StepKind::Steps(steps), Progress::Stacked(current)) if steps.order == StepOrder::Stacked => {
                self.stacked(steps, current)
            }
            (StepKind::Steps(steps), Progress::Random { current, order }) if steps.order == StepOrder::Random => {
                self.random(steps, current, order)
            }
            (StepKind::Steps(steps), Progress::Simultaneous(running)) if steps.order == StepOrder::Simultaneous => {
                self.simultaneous(steps, running)
            }
            _ => {
                // It belongs to other steps, for example since a mod was updated. So they begin again.
                let new = Progress::new(step, self.performer);
                std::mem::replace(progress, new).stop(self.performer);
                Outcome::Continues
            }
        }
    }

    fn procedure(&mut self, procedure: &Procedure, state: &mut P::State) -> Outcome {
        if self.performer.manner().flags.contains(KEEPS_SPEED_AT_GOAL) {
            self.turn.keeps_speed_at_goal = true;
        }
        let outcome = self.performer.go_on(procedure, state, &mut self.turn);
        if self.turn.controls_speed_at_goal {
            self.turn.keeps_speed_at_goal = false;
        }
        if outcome == Outcome::Succeeded && procedure.flags & ENDS_PACKAGE != 0 {
            self.turn.is_done = true;
        }
        outcome
    }

    /// Does the steps one after the other. What cannot be done is left out.
    fn sequence(&mut self, steps: &Steps, current: &mut Current<P::State>) -> Outcome {
        if (current.progress.is_none() || self.turn.rechecks) && !self.find_next(steps, current) {
            current.place = 0;
            return if repeats(steps) { Outcome::Continues } else { Outcome::Failed };
        }
        let outcome = self.current(steps, current.place, &mut current.progress);
        if matches!(outcome, Outcome::Continues | Outcome::Left) {
            return outcome;
        }

        let next = current.place + 1;
        let is_last = next as usize >= steps.steps.len();
        if is_last && !repeats(steps) {
            return Outcome::Succeeded;
        }
        self.performer.forget_sandbox_place();
        current.stop(self.performer);
        current.place = if is_last { 0 } else { next };
        Outcome::Continues
    }

    /// Finds the next step that fits, beginning with the one that the person does, and tells whether there is one.
    fn find_next(&mut self, steps: &Steps, current: &mut Current<P::State>) -> bool {
        let count = steps.steps.len() as u32;
        let (before, after) = (0..current.place.min(count), current.place..count);
        // After the last one come those before, but only if they repeat.
        let before = if repeats(steps) { before } else { 0..0 };
        for place in after.chain(before) {
            if self.fits(&steps.steps[place as usize]) {
                current.place = place;
                return true;
            }
            current.stop(self.performer);
        }
        false
    }

    /// Does the first step that fits. Whether an earlier one fits again is only looked at if conditions are.
    fn stacked(&mut self, steps: &Steps, current: &mut Current<P::State>) -> Outcome {
        if current.progress.is_none() || self.turn.rechecks {
            let first = steps.steps.iter().position(|step| self.fits(step));
            if first != Some(current.place as usize) {
                current.stop(self.performer);
            }
            let Some(first) = first else {
                return if repeats(steps) { Outcome::Continues } else { Outcome::Failed };
            };
            current.place = first as u32;
        }
        let outcome = self.current(steps, current.place, &mut current.progress);
        if matches!(outcome, Outcome::Continues | Outcome::Left) {
            return outcome;
        }
        if !repeats(steps) {
            return Outcome::Succeeded;
        }
        current.stop(self.performer);
        current.place = 0;
        Outcome::Continues
    }

    /// Does the steps in the order that chance decided. If they do not repeat, one is enough.
    ///
    /// The group is finished when all had their turn, also if they repeat. It is then begun again in a new order.
    fn random(&mut self, steps: &Steps, current: &mut Current<P::State>, order: &mut Vec<u32>) -> Outcome {
        let step_at = |place: u32| *order.get(place as usize).unwrap_or(&u32::MAX);
        if current.progress.is_none() || self.turn.rechecks {
            let first = current.place;
            while (current.place as usize) < order.len()
                && !steps.steps.get(step_at(current.place) as usize).is_some_and(|step| self.fits(step))
            {
                current.place += 1;
            }
            if current.place != first {
                current.stop(self.performer);
            }
            if current.place as usize >= order.len() {
                if repeats(steps) {
                    self.shuffle(current, order);
                }
                return Outcome::Failed;
            }
        }
        let outcome = self.current(steps, step_at(current.place), &mut current.progress);
        if matches!(outcome, Outcome::Continues | Outcome::Left) {
            return outcome;
        }
        if !repeats(steps) {
            return Outcome::Succeeded;
        }
        self.performer.forget_sandbox_place();
        current.stop(self.performer);
        current.place += 1;
        if (current.place as usize) < order.len() {
            return Outcome::Continues;
        }
        self.shuffle(current, order);
        Outcome::Succeeded
    }

    fn shuffle(&mut self, current: &mut Current<P::State>, order: &mut Vec<u32>) {
        current.place = 0;
        *order = shuffled(order.len(), self.performer.random());
    }

    /// Does all steps that fit at once.
    ///
    /// It is finished if one of them is, or all in the same frame. If none fits it is finished as well.
    fn simultaneous(&mut self, steps: &Steps, running: &mut Vec<(u32, Progress<P::State>)>) -> Outcome {
        if running.is_empty() || self.turn.rechecks {
            for (place, step) in (0..).zip(&steps.steps) {
                let running_at = running.iter().position(|&(other, _)| other == place);
                match (self.fits(step), running_at) {
                    (true, None) => {
                        let progress = Progress::new(step, self.performer);
                        let at = running.partition_point(|&(other, _)| other < place);
                        running.insert(at, (place, progress));
                    }
                    // The original does not stop it, so what it began goes on: somebody may hold a position forever.
                    (false, Some(at)) => drop(running.remove(at)),
                    (true, Some(_)) | (false, None) => {}
                }
            }
        }

        let mut missing = if steps.flags & flags::NEEDS_ALL != 0 { running.len() } else { running.len().min(1) };
        for (place, progress) in running {
            let Some(step) = steps.steps.get(*place as usize) else { continue };
            // A step that has just begun changes nothing if conditions are not looked at. Others do.
            if self.turn.rechecks {
                self.behave(step);
            }
            match self.go_on(step, progress) {
                Outcome::Continues => {}
                Outcome::Succeeded | Outcome::Failed => missing -= 1,
                Outcome::Left => return Outcome::Left,
            }
            if missing == 0 {
                break;
            }
        }
        if missing == 0 { Outcome::Succeeded } else { Outcome::Continues }
    }

    /// Goes on with one step of a group, or begins it.
    fn current(&mut self, steps: &Steps, place: u32, progress: &mut Option<Box<Progress<P::State>>>) -> Outcome {
        let Some(step) = steps.steps.get(place as usize) else { return Outcome::Failed };
        let begins = progress.is_none();
        let progress = progress.get_or_insert_with(|| Box::new(Progress::new(step, self.performer)));
        if begins || self.turn.rechecks {
            self.behave(step);
        }
        self.go_on(step, progress)
    }

    /// Whether the person can do a step now. What is in a group is looked at later.
    fn fits(&mut self, step: &Step) -> bool {
        let can_begin = match &step.what {
            StepKind::Procedure(procedure) => has_what_it_needs(procedure, |input| self.performer.has_input(input)),
            StepKind::Steps(_) => true,
        };
        can_begin && self.performer.hold(&step.conditions.list)
    }
}
