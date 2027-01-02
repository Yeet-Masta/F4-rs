//! What happens when somebody is done with a package, and when others ask them to look for a new one.

use super::{
    chosen::Chosen,
    commands::CommandMode,
    errand::{Terms, record},
    errands::{Closeness, Errands, Marks, Moment, Posture, Request, Surroundings, flags_of, kind_of},
};
use crate::packages::rules::{flags::Flags, kind::Kind};

impl<S> Errands<S> {
    /// Asks them to look for a package in their next frame. `begins_anew` is as for [`begin_anew`](Self::restart).
    ///
    /// Others, such as scripts, ask this way most of the time. The game also takes an hour off the time when it dealt
    /// with them last, so that somebody far away has a turn soon.
    pub fn ask_to_look<W: Surroundings<State = S>>(&mut self, begins_anew: bool, world: &W) {
        if self.can_look(begins_anew, world) {
            self.is_asked = Some(begins_anew || self.is_asked == Some(true));
        }
    }

    /// Whether somebody asked them to look, and whether they have to begin anew. Whoever gives them their turn then
    /// calls [`reconsider`](Self::reconsider) or [`restart`](Self::restart).
    pub fn is_asked_to_look(&self) -> Option<bool> {
        self.is_asked
    }

    /// Lets them look for another package at once, if nothing keeps them from it.
    pub fn reconsider<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        if !self.can_look(false, world) || world.posture() == Posture::Changes {
            return;
        }
        let interrupts =
            |chosen: &Chosen| Terms::of(chosen, world.forms()).is_some_and(|terms| terms.is_interruption());
        let lands = self.running().is_some_and(|it| kind_of(&it.package, world.forms()) == Some(Kind::Land));
        if lands || self.current.as_ref().is_some_and(|errand| interrupts(&errand.package)) {
            return;
        }
        world.request(Request::ForgetDoings);
        self.forget_doings(world.closeness());
        self.marks.insert(Marks::IS_STEP_DONE);
        if !self.look_now(true, world) && world.closeness() == Closeness::High {
            self.until_step = 0.0;
        }
        self.is_asked = None;
    }

    /// Lets them forget all commands, fights and interruptions, and begin anew with what fits now.
    pub fn restart<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        self.set_command_mode(None, world);
        if world.has_fight() {
            world.request(Request::StopFighting);
        }
        self.command.clear();
        let unlocks = self
            .current
            .as_ref()
            .is_some_and(|errand| flags_of(&errand.package, world.forms()).contains(Flags::UNLOCKS_DOORS_AT_END));
        if unlocks {
            world.request(Request::UnlockDoors);
        }
        let own = self.own_package(world).cloned().filter(|own| record(own).is_some());
        self.end_interruption(false, world);
        if self.current.is_some() && !world.is_in_scene() {
            self.clear_current(world);
            world.request(Request::ForgetDoings);
            self.forget_doings(world.closeness());
        }
        self.marks.remove(Marks::HAS_USED_TARGET);
        self.look_now(true, world);
        if let Some(own) = own
            && !self.has(&own)
        {
            world.request(Request::Announce(own, Moment::Changes));
            self.marks.remove(Marks::IS_ENDED);
        }
        if world.posture() == Posture::Changes {
            world.request(Request::LeaveFurniture);
        }
        self.is_asked = None;
    }

    /// The package that they have for themselves: the one before, while they do one that the game made.
    pub fn own_package<W: Surroundings<State = S>>(&self, world: &W) -> Option<&Chosen> {
        let current = &self.current.as_ref()?.package;
        if Terms::of(current, world.forms()).is_some_and(|terms| terms.is_interruption()) {
            self.before.as_ref().map(|before| &before.package)
        } else {
            Some(current)
        }
    }

    fn can_look<W: Surroundings<State = S>>(&self, begins_anew: bool, world: &W) -> bool {
        begins_anew
            || !world.waits_for_player()
                && !self.command.kind.is_some_and(|kind| match kind.blocks() {
                    super::commands::Blocks::Nothing => false,
                    super::commands::Blocks::UntilDone => !self.is_done(),
                    super::commands::Blocks::Always => true,
                })
    }

    /// They did all [steps](crate::packages::tree::go_on) of what they do now. Packages of older kinds have several
    /// [steps of their own](crate::packages::rules::kind::Action::steps), of which they did one.
    pub fn finish_step<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        let Some(package) = self.running().map(|errand| errand.package.clone()) else { return };
        if let Some(terms) = Terms::of(&package, world.forms())
            && terms.package.schedule.minutes == 0
        {
            let flags = terms.flags;
            self.note_done(&package, flags, world.now().day);
        }
        let Some(errand) = self.running_mut() else { return };
        errand.set_step(errand.step + 1);
        if !errand.is_done() {
            return;
        }
        let Some(terms) = Terms::of(&package, world.forms()) else { return };
        let (flags, is_interruption) = (terms.flags, terms.is_interruption());
        if flags.contains(Flags::IS_FROM_SCRIPT) {
            world.request(Request::EndSceneAction);
        }
        let is_command = self.command.package.as_ref() == Some(&package);
        if !is_command && (self.marks.contains(Marks::IS_ENDED) || is_interruption) {
            return;
        }
        self.end_package(package, world);
        self.marks.insert(Marks::IS_ENDED);
    }

    /// Says that a package has ended, and does what the player told them if they went there for that.
    fn end_package<W: Surroundings<State = S>>(&mut self, package: Chosen, world: &mut W) {
        let is_high = world.closeness() == Closeness::High;
        if let Some(terms) = Terms::of(&package, world.forms()) {
            let has_animation = terms.package.end.animation.is_some();
            self.plays_end |= is_high && has_animation && terms.flags.contains(Flags::MUST_COMPLETE);
        }
        let is_command = is_high && self.command.package.as_ref() == Some(&package);
        world.request(Request::Announce(package, Moment::Ends));
        if !is_command {
            return;
        }
        if !world.is_at_command_goal() {
            self.set_command_mode(None, world);
            self.command.clear();
            world.request(Request::GiveUpCommand);
        } else if self.command.mode == Some(CommandMode::Workshop) {
            self.command.clear();
            self.ask_to_look(false, world);
        } else {
            world.request(Request::Obey);
        }
    }
}
