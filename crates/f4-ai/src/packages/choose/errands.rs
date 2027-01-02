//! What somebody has to do now, and when they look for something else.

use f4_forms::{FormId, Forms, Link, package::Package};
use f4_world::ReferenceKey;

use super::{
    Occasion,
    chosen::Chosen,
    commands::Command,
    daily::DoneToday,
    errand::{Errand, Terms, record, steps_of},
    interruptions::Before,
};
use crate::packages::{
    places::Spot,
    rules::{
        flags::Flags,
        kind::Kind,
        schedule::{self, Moment as Time},
    },
};

/// How closely the game looks at somebody, which depends on how far away the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Closeness {
    /// In all that they do.
    High,
    /// Nearly so, but for example without what they say.
    MiddleHigh,
    /// Only where they are.
    MiddleLow,
    /// Now and then.
    Low,
}

impl Closeness {
    /// Whether the game keeps what a person does in detail, such as a package that interrupts another one.
    pub const fn is_near(self) -> bool {
        matches!(self, Self::High | Self::MiddleHigh)
    }
}

/// How somebody is in their furniture or bed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Posture {
    /// They are not.
    Free,
    /// They sit, or ride.
    Sits,
    /// They sleep.
    Sleeps,
    /// They sit or lie down, or get up.
    Changes,
}

/// A moment of a package. Its record says what people play and say then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Moment {
    /// Somebody begins with it.
    Begins,
    /// They are done.
    Ends,
    /// Another one takes its place.
    Changes,
}

/// What somebody has to do besides, when something changes. They come in the order in which to do them.
#[derive(Clone, Debug, PartialEq)]
pub enum Request<S> {
    /// Tell scripts about a moment of a package. Then play its animation, if the person is near enough for
    /// [all that they do](Closeness::High), and say its topic.
    Announce(Chosen, Moment),
    /// Stop what they do for a package that they do not have any more.
    Stop(Errand<S>),
    /// Forget what they wanted to get, what they reserved and what they look at.
    ForgetDoings,
    /// Forget whom they follow.
    ForgetLeader,
    /// Tell the one whom they follow that they do not do so any more.
    LeaveLeader,
    /// Unlock the doors around them.
    UnlockDoors,
    /// Find out anew whether they ignore fights, as the flags of the package may say something else.
    ///
    /// Those of this one count if they have none yet.
    ReconsiderCombat(Chosen),
    /// Tell their fight that they have another package, which can say how they fight.
    TellFight,
    /// Look at nothing in particular.
    LookAway,
    /// Look at the player.
    LookAtPlayer,
    /// Do not shoot any more.
    StopShooting,
    /// Take the best weapon, as the package before this one wanted to have none.
    TakeWeapon,
    /// Put on what they usually wear, as they slept or had no weapon.
    Dress {
        /// Whether a weapon belongs to it.
        with_weapon: bool,
    },
    /// End the conversation that they are in.
    EndConversation,
    /// Get out of their furniture.
    LeaveFurniture,
    /// Do not sprint.
    StopSprinting,
    /// Do not wait for somebody to get on or off.
    ForgetMount,
    /// Be calm again.
    CalmDown,
    /// Tell others about a theft that they saw, as they cannot warn the thief any more.
    ReportTheft,
    /// Let the scene that they are in look at them again.
    TellScene,
    /// Tell the scene that they are done with its package.
    EndSceneAction,
    /// Give the controls back to the player, who was busy with a corpse.
    FreePlayer,
    /// Fight no more.
    StopFighting,
    /// Wait for the player, or not any more. This is what [`waits_for_player`](Surroundings::waits_for_player) says.
    WaitForPlayer(bool),
    /// Forget the way that they are on, and stop the idle that they play.
    StopWay,
    /// Do what they were told to, as they are there now. If they have no package for a command afterwards, scripts hear
    /// that the command is done.
    Obey,
    /// Say that they cannot do what they were told to, if there was no way, and stay where they are.
    GiveUpCommand,
}

/// How time goes by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// How long this frame takes.
    pub seconds: f32,
    /// How many seconds people wait before they look for another package, the setting `fEvaluatePackageTimer`.
    pub check_interval: f32,
    /// How many seconds people wait before they look at the conditions of steps again, the setting
    /// `fEvaluateProcedureTimer`.
    pub step_interval: f32,
}

/// What people have to know about the world and about themselves to choose a package.
pub trait Surroundings {
    /// What is kept of a [procedure](crate::packages::tree::Performer::State).
    type State;

    /// All forms.
    fn forms(&self) -> &Forms;

    /// The time.
    fn now(&self) -> Time;

    /// How long the frame takes.
    fn timing(&self) -> Timing;

    /// How closely the game looks at the person.
    fn closeness(&self) -> Closeness;

    /// How they are in their furniture.
    fn posture(&self) -> Posture;

    /// Whether their model is there.
    fn has_model(&self) -> bool;

    /// Whether they can do nothing of this kind: they are the player, or are made for something else.
    fn has_no_packages(&self) -> bool;

    /// Whether they wait for the player, as the actor value `WaitingForPlayer` says.
    fn waits_for_player(&self) -> bool;

    /// Whether they take part in a scene.
    fn is_in_scene(&self) -> bool;

    /// Whether they are on a way.
    fn is_moving(&self) -> bool;

    /// Whether they are in the same cell as the player.
    fn is_with_player(&self) -> bool;

    /// Whether they have a fight, even if they stopped with it.
    fn has_fight(&self) -> bool;

    /// Whether the player fights.
    fn is_player_in_fight(&self) -> bool;

    /// Whether they are in a fight, which they can ignore.
    fn is_in_fight(&self) -> bool;

    /// Whether they [ignore fights](Request::ReconsiderCombat).
    fn ignores_fights(&self) -> bool;

    /// Whom they fight.
    fn opponent(&self) -> Option<FormId>;

    /// Whether they never turn or go, which depends on their race.
    fn is_immobile(&self) -> bool;

    /// Whether the player can tell them what to do.
    fn takes_commands(&self) -> bool;

    /// Where they are, and where they look.
    fn spot(&self) -> Spot;

    /// The package for this time, from their [`Candidates`](super::Candidates).
    ///
    /// Whether they did one today says `done_today`. Those who follow the player get one of their own in an elevator.
    fn everyday_package(&mut self, done_today: &DoneToday) -> Option<Link<Package>>;

    /// The package for a moment, from the same.
    fn special_package(&mut self, occasion: Occasion, done_today: &DoneToday) -> Option<Link<Package>>;

    /// What a package of an older kind is about now: a reference, what the person is linked to, or the person.
    fn target_of(&self, package: &Chosen) -> Option<ReferenceKey>;

    /// Whether they are where a command leads, or near enough to what it is about.
    fn is_at_command_goal(&self) -> bool;

    /// Does what follows from a change.
    fn request(&mut self, request: Request<Self::State>);
}

bitflags::bitflags! {
    /// What the game notes about the package that somebody does now.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Marks: u8 {
        /// They used what they went to.
        const HAS_USED_TARGET = 1 << 0;
        /// They are done with the step that they do.
        const IS_STEP_DONE = 1 << 1;
        /// They did all of it, and it counts as ended.
        const IS_ENDED = 1 << 5;
        /// They played its animations.
        const HAS_PLAYED = 1 << 6;
    }
}

/// What others can ask somebody to do in their next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Asked {
    /// To [look](Errands::reconsider) for another package.
    ToLook,
    /// To [begin anew](Errands::restart).
    ToBeginAnew,
}

/// What somebody has to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Errands<S> {
    /// The package that they have.
    pub current: Option<Errand<S>>,
    /// One that they do first, for example to react to somebody who bumps into them. Only those who are
    /// [near](Closeness::is_near) can have one.
    pub interruption: Option<Errand<S>>,
    /// The one that they go on with when `current` ends, as the game made that one.
    pub before: Option<Before>,
    /// What was kept of the steps of `before`.
    pub(super) before_doing: Option<super::Doing<S>>,
    /// Who or what the package is about that they do.
    pub target: Option<ReferenceKey>,
    /// What is noted about it.
    pub marks: Marks,
    /// What the player told them.
    pub command: Command,
    /// The packages that they do not do again today.
    pub done_today: DoneToday,
    /// Where they began, for packages with [such a place](crate::packages::inputs::Inputs::uses_start).
    pub start: Option<Spot>,
    /// Whether they go on with an old package, as the player would see them change.
    pub goes_on_for_player: bool,
    /// Whether they play the animation for the end of a package that they have to complete.
    pub plays_end: bool,
    /// Whether their package comes from a scene.
    pub has_scene_package: bool,
    /// Whether they are getting on or off somebody else. They take no packages from the game then.
    pub is_mounting: bool,
    /// Seconds until they look for another package, if they are [near](Closeness::High).
    pub until_check: f32,
    /// Seconds until they look at the conditions of steps again.
    pub until_step: f32,
    /// The hour in which they looked last.
    pub checked_hour: Option<i32>,
    /// What somebody asked them to do in their next frame.
    pub(super) asked: Option<Asked>,
}

impl<S> Default for Errands<S> {
    fn default() -> Self {
        Self {
            current: None,
            interruption: None,
            before: None,
            before_doing: None,
            target: None,
            marks: Marks::default(),
            command: Command::default(),
            done_today: DoneToday::default(),
            start: None,
            goes_on_for_player: false,
            plays_end: false,
            has_scene_package: false,
            is_mounting: false,
            until_check: 0.0,
            until_step: 0.0,
            checked_hour: None,
            asked: None,
        }
    }
}

/// Whether people go on with a package while the player is near, also if another one fits better. This is a bit of
/// [`Package::flags`].
const CONTINUES_NEAR_PLAYER: Flags = Flags::from_bits_retain(1 << 9);

impl<S> Errands<S> {
    /// What they do now: what interrupts them, or else their package.
    pub fn running(&self) -> Option<&Errand<S>> {
        self.interruption.as_ref().or(self.current.as_ref())
    }

    /// The same, to go on with its steps.
    pub fn running_mut(&mut self) -> Option<&mut Errand<S>> {
        self.interruption.as_mut().or(self.current.as_mut())
    }

    /// Whether what they do now is done.
    pub fn is_done(&self) -> bool {
        self.running().is_none_or(Errand::is_done)
    }

    /// Looks for another package if it is time for it. Returns whether they have another one now and began with it.
    ///
    /// Everybody does this in each of their frames.
    pub fn check<W: Surroundings<State = S>>(&mut self, world: &mut W) -> bool {
        self.look_now(false, world)
    }

    /// The same, but if it `is_forced`, they look in any case.
    pub(super) fn look_now<W: Surroundings<State = S>>(&mut self, is_forced: bool, world: &mut W) -> bool {
        if world.has_no_packages() || world.waits_for_player() {
            return false;
        }
        match world.closeness() {
            Closeness::High => self.check_high(is_forced, world),
            Closeness::MiddleHigh => self.check_middle_high(is_forced, world),
            Closeness::MiddleLow => {
                let is_time = is_forced || self.current.is_none() || self.checked_hour != Some(whole_hour(world));
                is_time && self.look(is_forced, world)
            }
            Closeness::Low => self.look(is_forced, world),
        }
    }

    fn check_high<W: Surroundings<State = S>>(&mut self, is_forced: bool, world: &mut W) -> bool {
        let Timing { seconds, check_interval, .. } = world.timing();
        if self.command.kind.is_some()
            || world.posture() == Posture::Changes
            || self.interruption.is_some() && !is_forced
            || self.plays_end
        {
            return false;
        }
        let was_without_weapon = self.has_flag(Flags::WEAPON_UNEQUIPPED);
        self.end_short_interruption(world);
        let hour = whole_hour(world);
        let is_time = self.current.is_none() || self.until_check <= 0.0 || self.checked_hour != Some(hour);
        let mut is_changed = false;
        if is_forced || is_time {
            if world.is_in_fight()
                && !world.ignores_fights()
                && let Some(package) = world.special_package(Occasion::Combat, &self.done_today).map(Chosen::Record)
                && !self.has(&package)
            {
                let opponent = world.opponent();
                self.fight(package, opponent, world);
            }
            is_changed = self.look(is_forced, world);
            self.checked_hour = Some(hour);
            self.until_check = check_interval;
        }
        self.until_check -= seconds;
        self.until_step -= seconds;
        if is_changed {
            self.end_short_interruption(world);
            world.request(Request::StopShooting);
            self.remember_start(world);
            if was_without_weapon && self.current.is_some() && !self.has_flag(Flags::WEAPON_UNEQUIPPED) {
                world.request(Request::TakeWeapon);
            }
        }
        is_changed
    }

    fn check_middle_high<W: Surroundings<State = S>>(&mut self, is_forced: bool, world: &mut W) -> bool {
        let running = self.running().and_then(|errand| kind_of(&errand.package, world.forms()));
        if running == Some(Kind::InGameDialogue)
            || self.is_alarmed(world.forms())
            // Who does something else first goes on with it.
            || self.interruption.is_some()
            || world.posture() == Posture::Changes
        {
            return false;
        }
        let has_to_dress = running == Some(Kind::Sleep) || self.has_flag(Flags::WEAPON_UNEQUIPPED);
        let is_changed = self.look(is_forced, world);
        self.checked_hour = Some(whole_hour(world));
        if is_changed {
            self.goes_on_for_player = false;
            self.marks.remove(Marks::IS_STEP_DONE | Marks::HAS_PLAYED | Marks::HAS_USED_TARGET);
            if has_to_dress {
                world.request(Request::Dress { with_weapon: !self.has_flag(Flags::WEAPON_UNEQUIPPED) });
            }
            self.remember_start(world);
        }
        is_changed
    }

    /// Looks for another package, if the one that they have may end now.
    fn look<W: Surroundings<State = S>>(&mut self, is_forced: bool, world: &mut W) -> bool {
        if !is_forced && self.is_alarmed(world.forms()) {
            return false;
        }
        let old = self.current.as_ref().map(|errand| errand.package.clone());
        let old_kind = old.as_ref().and_then(|old| kind_of(old, world.forms()));
        if self.has_scene_package && (world.is_in_scene() || old_kind == Some(Kind::InGameDialogue)) {
            return false;
        }
        if old.is_some() && self.command.package == old && !self.marks.contains(Marks::IS_STEP_DONE) && !self.is_done()
        {
            return false;
        }

        let Some(mut old) = old else {
            self.take_package_for_now(world);
            self.clear_targets(world.closeness());
            self.marks.remove(Marks::HAS_USED_TARGET);
            let new = self.current.as_ref().map(|errand| errand.package.clone());
            if new.is_some() {
                self.begin_anew(new.as_ref(), world);
            }
            return new.is_some();
        };

        let continues = self.has_flag(CONTINUES_NEAR_PLAYER);
        let verdict = self.verdict(&old, is_forced, world);
        let is_from_script = flags_of(&old, world.forms()).contains(Flags::IS_FROM_SCRIPT);
        let may_end = match verdict {
            Verdict::Ends => true,
            Verdict::GoesOn => is_forced && !is_from_script,
            Verdict::CannotEnd => false,
        };
        if !may_end {
            return false;
        }
        let mut old_is_gone = false;
        if flags_of(&old, world.forms()).contains(Flags::IS_CREATED) {
            self.end_interruption(false, world);
            if self.has(&old) {
                world.request(Request::ForgetDoings);
                self.forget_doings(world.closeness());
                self.clear_current(world);
            }
            match &self.current {
                Some(errand) => old = errand.package.clone(),
                None => old_is_gone = true,
            }
        }
        if !self.take_package_for_now(world) {
            return false;
        }
        let new = self.current.as_ref().map(|errand| errand.package.clone());
        let is_interruption =
            new.as_ref().and_then(|new| Terms::of(new, world.forms())).is_some_and(|terms| terms.is_interruption());
        if !is_interruption && continues && world.is_with_player() {
            self.goes_on_for_player |= self.running().is_some_and(|errand| errand.step != 0);
            if old_is_gone {
                self.drop_current(world);
            } else {
                self.set_current(old, world);
            }
            return false;
        }
        // Somebody who had to look can have another package without any ceremony, as in the original.
        if is_interruption || verdict == Verdict::GoesOn {
            return false;
        }
        self.begin_anew(if old_is_gone { None } else { Some(&old) }, world);
        true
    }

    /// Whether the package that they have may end, as far as only its own record, the time and its steps say.
    fn verdict<W: Surroundings<State = S>>(&mut self, old: &Chosen, is_forced: bool, world: &W) -> Verdict {
        let Some(terms) = Terms::of(old, world.forms()) else { return Verdict::Ends };
        // The original takes the step of what they do now, also if that is another package.
        let did_all = self.running().is_some_and(|errand| errand.step == steps_of(old));
        let is_step_done = did_all || self.marks.contains(Marks::IS_STEP_DONE);
        let now = world.now();
        if terms.flags.contains(Flags::MUST_COMPLETE) && terms.package.schedule.minutes != 0 {
            let takes_all_its_time =
                matches!(terms.kind, Some(Kind::Eat | Kind::Sleep | Kind::Wander | Kind::Sandbox)) && !is_step_done;
            if is_forced || !is_step_done && !takes_all_its_time {
                return Verdict::GoesOn;
            }
            let since = self.current.as_ref().map_or(0.0, |errand| errand.since);
            if takes_all_its_time {
                self.note_done(old, terms.flags, now.day);
            }
            if is_over(terms.package, since, now.hour) { Verdict::Ends } else { Verdict::GoesOn }
        } else if terms.flags.contains(Flags::MUST_COMPLETE) && (record(old).is_some() || world.is_moving()) {
            if !is_step_done {
                return Verdict::CannotEnd;
            }
            self.note_done(old, terms.flags, now.day);
            Verdict::Ends
        } else {
            if terms.flags.contains(Flags::MUST_REACH_PLACE) && self.asked.is_none() && did_all {
                self.note_done(old, terms.flags, now.day);
            }
            Verdict::Ends
        }
    }

    /// Takes the package for this time. Returns whether it is another one.
    fn take_package_for_now<W: Surroundings<State = S>>(&mut self, world: &mut W) -> bool {
        let package = self.package_for_now(world);
        if self.current.as_ref().map(|errand| &errand.package) == package.as_ref() {
            return false;
        }
        match package {
            Some(package) => self.set_current(package, world),
            None => self.drop_current(world),
        }
        self.reset(world);
        if !(world.is_in_fight() && !world.ignores_fights()) {
            world.request(Request::LookAway);
        }
        true
    }

    /// The package for this time. What they do now stays if there is no other one.
    fn package_for_now<W: Surroundings<State = S>>(&mut self, world: &mut W) -> Option<Chosen> {
        let everyday = world.everyday_package(&self.done_today).map(Chosen::Record);
        let mut package = everyday.or_else(|| self.running().map(|errand| errand.package.clone()));
        let ignores_fights =
            package.as_ref().is_some_and(|package| flags_of(package, world.forms()).contains(Flags::IGNORES_COMBAT));
        if world.has_fight()
            && !ignores_fights
            && (world.closeness() != Closeness::High || world.has_model())
            && let Some(special) = world.special_package(Occasion::Combat, &self.done_today)
        {
            package = Some(Chosen::Record(special));
        }
        if let Some(package) = &package {
            self.announce_change(package, world);
        }
        package
    }

    /// Says that another package takes the place of what they do now.
    pub(super) fn announce_change<W: Surroundings<State = S>>(&mut self, new: &Chosen, world: &mut W) {
        if let Some(running) = self.running()
            && running.package != *new
        {
            if kind_of(&running.package, world.forms()) == Some(Kind::Follow) {
                world.request(Request::LeaveLeader);
            }
            world.request(Request::Announce(running.package.clone(), Moment::Changes));
            self.marks.remove(Marks::IS_ENDED);
        }
    }

    /// Begins with the package that they have since a moment ago, after the old one.
    fn begin_anew<W: Surroundings<State = S>>(&mut self, old: Option<&Chosen>, world: &mut W) {
        let new = self.current.as_ref().map(|errand| errand.package.clone());
        let is_other = new.as_ref() != old;
        let unlocks_at_end = old.is_some_and(|old| flags_of(old, world.forms()).contains(Flags::UNLOCKS_DOORS_AT_END));
        if is_other && unlocks_at_end {
            world.request(Request::UnlockDoors);
        }
        if let Some(terms) = new.as_ref().and_then(|new| Terms::of(new, world.forms()))
            && terms.flags.contains(Flags::UNLOCKS_DOORS_AT_START)
            && (is_other || !terms.is_interruption())
        {
            world.request(Request::UnlockDoors);
        }
        self.goes_on_for_player = false;
        self.clear_targets(world.closeness());
        self.end_short_interruption(world);
        self.marks.remove(Marks::HAS_USED_TARGET | Marks::IS_STEP_DONE | Marks::HAS_PLAYED);
        world.request(Request::ForgetDoings);
        self.forget_doings(world.closeness());
        self.remember_start(world);
        if let Some(new) = new {
            self.announce_begin(new, world);
        }
        self.marks.remove(Marks::IS_ENDED);
    }

    pub(super) fn announce_begin<W: Surroundings<State = S>>(&self, package: Chosen, world: &mut W) {
        world.request(Request::Announce(package.clone(), Moment::Begins));
        world.request(Request::ReconsiderCombat(package));
    }

    /// Gives them a package, unless they have it.
    pub(super) fn set_current<W: Surroundings<State = S>>(&mut self, package: Chosen, world: &mut W) {
        if !self.has(&package) {
            self.clear_current(world);
            let target = world.target_of(&package);
            self.current = Errand::new(package, world.forms(), world.now().hour, target);
        }
        self.start = None;
        if world.has_fight() {
            world.request(Request::TellFight);
        }
    }

    /// Lets them have no package.
    pub(super) fn drop_current<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        self.clear_current(world);
        self.start = None;
        if world.has_fight() {
            world.request(Request::TellFight);
        }
    }

    pub(super) fn clear_current<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        if let Some(errand) = self.current.take() {
            world.request(Request::Stop(errand));
        }
    }

    /// Whether this is the package that they have, apart from what interrupts it.
    pub(super) fn has(&self, package: &Chosen) -> bool {
        self.current.as_ref().is_some_and(|errand| errand.package == *package)
    }

    /// Forgets how far they are, for a new package.
    pub(super) fn reset<W: Surroundings<State = S>>(&mut self, world: &mut W) {
        if world.closeness().is_near() {
            self.goes_on_for_player = false;
            self.marks = Marks::empty();
            self.clear_targets(world.closeness());
            world.request(Request::ForgetLeader);
        }
    }

    /// The part of [`Request::ForgetDoings`] that is here.
    pub(super) fn forget_doings(&mut self, closeness: Closeness) {
        self.marks.remove(Marks::IS_STEP_DONE | Marks::HAS_PLAYED);
        if closeness.is_near() {
            self.plays_end = false;
        } else {
            self.marks.remove(Marks::HAS_USED_TARGET);
        }
        self.clear_targets(closeness);
    }

    /// Lets what they do now be about nobody.
    pub(super) fn clear_targets(&mut self, closeness: Closeness) {
        self.set_target(None, closeness);
    }

    /// Says who or what it is about that they do now.
    pub(super) fn set_target(&mut self, target: Option<ReferenceKey>, closeness: Closeness) {
        self.target = target;
        if closeness.is_near()
            && let Some(errand) = self.running_mut()
        {
            errand.target = target;
        }
    }

    /// Notes where they are, if one of the places of what they do now is where they began.
    pub(super) fn remember_start(&mut self, world: &impl Surroundings) {
        let uses_start = self.running().is_some_and(|errand| match &errand.package {
            Chosen::Record(_) => errand.doing.as_ref().is_some_and(|doing| doing.inputs.uses_start()),
            Chosen::Made(made) => made.uses_start(),
        });
        if uses_start {
            self.note_start(world);
        }
    }

    /// Notes anew where they are, if that was noted before.
    pub fn update_start(&mut self, world: &impl Surroundings) {
        if self.start.is_some() && self.running().is_some() {
            self.note_start(world);
        }
    }

    /// The original never changes where they looked, once they have such a place.
    fn note_start(&mut self, world: &impl Surroundings) {
        let now = world.spot();
        let heading = self.start.as_ref().map_or(now.heading, |start| start.heading);
        self.start = Some(Spot { heading, ..now });
    }

    pub(super) fn note_done(&mut self, package: &Chosen, flags: Flags, day: u8) {
        if flags.contains(Flags::ONCE_PER_DAY) {
            self.done_today.add(package.id(), day);
        }
    }

    fn has_flag(&self, flag: Flags) -> bool {
        self.current.as_ref().is_some_and(|errand| errand.manner.flags.contains(flag))
    }

    fn is_alarmed(&self, forms: &Forms) -> bool {
        self.current.as_ref().and_then(|errand| kind_of(&errand.package, forms)) == Some(Kind::Alarm)
    }
}

/// Whether a package may end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// It may.
    Ends,
    /// Not by itself, but if somebody has to look for another one.
    GoesOn,
    /// It has to be done first in any case.
    CannotEnd,
}

/// Whether the time of a package is over that people began at an hour of the day.
///
/// The original takes 23 hours off an end after 23, and not 24. Then one that ends at midnight is over at one.
fn is_over(package: &Package, since: f32, hour: f32) -> bool {
    const ANY: i8 = -1;
    const LAST_HOUR: f32 = 23.0;
    let start = schedule::start_hour(&package.schedule);
    let from = if package.schedule.hour == ANY { since } else { start };
    let end = from + package.schedule.minutes as f32 * (1.0 / 60.0);
    if end > LAST_HOUR { hour >= end - LAST_HOUR } else { start > hour || hour >= end }
}

fn whole_hour(world: &impl Surroundings) -> i32 {
    world.now().hour as i32
}

pub(super) fn kind_of(package: &Chosen, forms: &Forms) -> Option<Kind> {
    Terms::of(package, forms)?.kind
}

pub(super) fn flags_of(package: &Chosen, forms: &Forms) -> Flags {
    Terms::of(package, forms).map_or(Flags::empty(), |terms| terms.flags)
}
