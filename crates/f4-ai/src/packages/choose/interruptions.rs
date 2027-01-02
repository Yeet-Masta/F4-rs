//! What interrupts somebody: packages that the game gives them, and how they go on afterwards.

use std::sync::Arc;

use f4_forms::FormId;
use f4_world::ReferenceKey;

use super::{
    chosen::{Chosen, MadePackage},
    errand::{Errand, Terms, last_step_of},
    errands::{Closeness, Errands, Marks, Posture, Request, Surroundings, flags_of, kind_of},
};
use crate::packages::{
    inputs::Subject,
    rules::{flags::Flags, kind::Kind},
};

/// A package with which somebody goes on later.
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    /// Which one.
    pub package: Chosen,
    /// Its step, as in [`Errand::step`].
    pub step: u32,
    /// Who or what it was about.
    pub target: Option<ReferenceKey>,
    /// What was noted about it. [`Marks::HAS_PLAYED`] is not kept.
    pub marks: Marks,
}

/// What somebody does with a package that the game gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Priority {
    /// They do it in place of their own.
    Replaces,
    /// They do it first, and then go on with their own. Only those who are [near](Closeness::is_near) do it at all.
    First,
}

impl<S> Errands<S> {
    /// Gives them a package that the game made.
    ///
    /// Whoever calls this for one that [replaces](Priority::Replaces) another usually lets them
    /// [remember](Self::remember) that one before. `is_created` says that the package ends with the next interruption.
    pub fn give<W: Surroundings<State = S>>(
        &mut self,
        mut package: MadePackage,
        priority: Priority,
        is_created: bool,
        world: &mut W,
    ) {
        if self.is_mounting {
            return;
        }
        if is_created {
            package.set_created();
        }
        self.put(Chosen::Made(Arc::new(package)), priority, world);
    }

    /// Gives them a package for a command, or one that the game made.
    pub(super) fn put<W: Surroundings<State = S>>(&mut self, package: Chosen, priority: Priority, world: &mut W) {
        if self.is_mounting {
            return;
        }
        let kind = kind_of(&package, world.forms());
        let posture = world.posture();
        let fits_furniture = match kind {
            Some(Kind::GetUp | Kind::DoNothing | Kind::InGameDialogue) => true,
            Some(Kind::Alarm) => posture == Posture::Sits,
            _ => false,
        };
        if priority == Priority::Replaces && posture != Posture::Free && !fits_furniture {
            world.request(Request::LeaveFurniture);
        }
        world.request(Request::StopSprinting);
        let closeness = world.closeness();
        match priority {
            Priority::Replaces => {
                if self.command.stop_waiting() {
                    self.clear_interruption(world);
                    world.request(Request::LookAtPlayer);
                }
                self.set_current(package, world);
            }
            Priority::First => {
                if closeness.is_near() && self.interruption.as_ref().is_none_or(|old| old.package != package) {
                    if let Some(old) = self.interruption.take() {
                        world.request(Request::Stop(old));
                    }
                    let target = world.target_of(&package);
                    self.interruption = Errand::new(package, world.forms(), world.now().hour, target);
                }
            }
        }
        if let Some(errand) = self.running_mut()
            && priority == Priority::First
        {
            errand.step = 0;
        }
        self.clear_targets(closeness);
        self.reset(world);
        if !world.is_in_fight() && !world.is_immobile() {
            world.request(Request::LookAway);
        }
    }

    /// Keeps the package that they have, to go on with it when the one ends that they get now.
    ///
    /// One that the game made is not kept. One that nobody runs is not either, but what they did of it.
    pub fn remember<W: Surroundings<State = S>>(&mut self, world: &W) {
        let Some(errand) = &mut self.current else { return };
        let flags = flags_of(&errand.package, world.forms());
        if flags.contains(Flags::IS_CREATED) {
            return;
        }
        let kind = kind_of(&errand.package, world.forms());
        if !flags.contains(Flags::NEVER) && !matches!(kind, Some(Kind::Trespass | Kind::Spectator)) {
            self.before = Some(Before {
                package: errand.package.clone(),
                step: errand.step,
                target: self.target,
                marks: self.marks.difference(Marks::HAS_PLAYED),
            });
        }
        if let Some(doing) = errand.doing.take() {
            self.before_doing = Some(doing);
        }
    }

    /// Ends what interrupts them, and lets them go on with what they did before.
    ///
    /// `keeps_talking` lets a conversation go on that is the interruption.
    pub fn end_interruption<W: Surroundings<State = S>>(&mut self, keeps_talking: bool, world: &mut W) {
        self.is_mounting = false;
        if world.closeness().is_near() {
            world.request(Request::ForgetMount);
        }
        if !keeps_talking {
            world.request(Request::EndConversation);
        }
        if !world.takes_commands() {
            world.request(Request::CalmDown);
        }
        let package = self.current.as_ref().map(|errand| errand.package.clone());
        if !world.is_in_fight() || world.ignores_fights() {
            world.request(Request::LookAway);
        }
        let talks = self.interruption_kind(world) == Some(Kind::InGameDialogue);
        if !(keeps_talking && talks) {
            self.end_short_interruption(world);
        }

        let Some(package) = package else { return };
        let Some(terms) = Terms::of(&package, world.forms()).filter(Terms::is_interruption) else { return };
        let kind = terms.kind;
        match kind {
            Some(Kind::StealWarning) => world.request(Request::ReportTheft),
            Some(Kind::VampireFeed | Kind::Cannibal) => world.request(Request::FreePlayer),
            _ => {}
        }
        self.clear_current(world);
        self.resume(world);
        if self.current.is_none() {
            self.look_now(false, world);
        }
        if kind == Some(Kind::Spectator) && world.is_in_scene() {
            world.request(Request::TellScene);
        }
    }

    /// Lets them go on with what they did before, or look for something new if there was nothing.
    pub fn resume<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        world.request(Request::ForgetDoings);
        self.forget_doings(world.closeness());
        let Some(before) = self.before.take() else {
            self.drop_current(world);
            self.clear_targets(world.closeness());
            self.marks = Marks::empty();
            self.look_now(true, world);
            return;
        };
        if !self.has(&before.package) {
            self.clear_current(world);
            self.current = Errand::new(before.package, world.forms(), world.now().hour, before.target);
        }
        if let Some(errand) = &mut self.current {
            // The end does count as a step here, but not what lies behind it.
            errand.step = if before.step > last_step_of(&errand.package) { 0 } else { before.step };
        }
        self.set_target(before.target, world.closeness());
        self.marks = self.marks & Marks::HAS_PLAYED | before.marks;
        // As in the original, this can be of another package, if `before` itself had no steps. Then it does no harm, and
        // is stopped with this one.
        if let Some(doing) = self.before_doing.take()
            && let Some(errand) = &mut self.current
        {
            errand.doing = Some(doing);
        }
    }

    /// Gives them a package for a fight. Everything in it that means the opponent is about `opponent` then.
    pub fn fight<W: Surroundings<State = S>>(&mut self, package: Chosen, opponent: Option<FormId>, world: &mut W) {
        for _ in 0..2 {
            // The original does it twice. The second time can end what they found the first time.
            self.has_scene_package = false;
            self.end_interruption(false, world);
        }
        self.announce_change(&package, world);
        self.announce_begin(package.clone(), world);
        self.set_current(package, world);
        if let Some(doing) = self.current.as_mut().and_then(|errand| errand.doing.as_mut()) {
            doing.inputs.name_subject(Subject::Opponent, opponent);
        }
    }

    /// Ends what they do first, unless they get up or land, which they always finish.
    pub(super) fn end_short_interruption<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        if !matches!(self.interruption_kind(world), Some(Kind::GetUp | Kind::Land)) && self.interruption.is_some() {
            self.clear_interruption(world);
        }
    }

    /// Ends what they do first.
    pub fn clear_interruption<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        let errand = self.interruption.take();
        if world.closeness() == Closeness::High {
            (self.until_check, self.until_step) = (0.0, 0.0);
        }
        if let Some(errand) = errand {
            world.request(Request::Stop(errand));
            self.reset(world);
        }
    }

    fn interruption_kind<W: Surroundings<State = S>>(&self, world: &W) -> Option<Kind> {
        kind_of(&self.interruption.as_ref()?.package, world.forms())
    }
}
