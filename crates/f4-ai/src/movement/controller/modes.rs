//! Who or what moves somebody at the moment.

use f4_navigation::walk::saved::{Archive, Saved};

use super::sets::{Detail, Set};

/// Who or what moves somebody, as others ask for it, and as saves have it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// An animation, completely.
    Animated = 0,
    /// The hands of the player.
    Played = 1,
    /// They themselves. That is also what a new controller says before it has any parts.
    #[default]
    Walks = 2,
    /// They themselves, in the air.
    Flies = 3,
    /// An animation, but they turn by themselves.
    AnimatedTurning = 4,
    /// An animation, but the hands of the player turn them.
    PlayerAnimatedTurning = 5,
    /// Something that carries them along.
    Attached = 6,
    /// A script, step by step.
    Forced = 7,
    /// A script, by where they are to go.
    Ordered = 8,
    /// Nobody sees them, and they are on a path.
    Travels = 10,
    /// The same in the air.
    FliesFar = 11,
    /// They themselves, along a path that is given.
    FollowsFixedPath = 12,
    /// The hands of the player, while the end of an animation is still corrected.
    PlayedAfterAnimation = 15,
}

impl Mode {
    const ALL: [Self; 13] = [
        Self::Animated,
        Self::Played,
        Self::Walks,
        Self::Flies,
        Self::AnimatedTurning,
        Self::PlayerAnimatedTurning,
        Self::Attached,
        Self::Forced,
        Self::Ordered,
        Self::Travels,
        Self::FliesFar,
        Self::FollowsFixedPath,
        Self::PlayedAfterAnimation,
    ];

    /// The mode with a number in saves.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| *mode as u32 == number)
    }

    /// Whether somebody is moved by who steers them, and not by an animation.
    pub const fn moves_freely(self) -> bool {
        !matches!(self, Self::Animated | Self::AnimatedTurning | Self::PlayerAnimatedTurning | Self::Attached)
    }

    /// Whether an animation moves somebody.
    pub const fn is_animated(self) -> bool {
        matches!(self, Self::Animated | Self::AnimatedTurning | Self::PlayerAnimatedTurning)
    }

    /// Whether somebody is turned by who steers them while an animation moves them.
    pub const fn turns_freely(self) -> bool {
        matches!(self, Self::AnimatedTurning | Self::PlayerAnimatedTurning)
    }
}

/// How an animation may move somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Drive {
    /// Not at all.
    Themselves,
    /// Completely.
    Animation,
    /// It moves them, but they turn by themselves.
    AnimationButTurning,
}

/// Chooses the parts for who or what moves somebody.
///
/// Each change says which set is to run now, if that changes. Until the controller has parts, nothing does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    mode: Mode,
    /// Which parts there are.
    detail: Option<Detail>,
    /// Whether the parts for flying are among them.
    can_fly: bool,
    /// Whether somebody flies now.
    flies: bool,
    /// Whether the hands of the player move them, and not the AI.
    is_played: bool,
    /// Whether a script steps for them.
    is_forced: bool,
    /// Whether a script says where they go.
    is_ordered: bool,
    /// Whether they follow a path that is given.
    has_fixed_path: bool,
    /// Whether their parts run at this moment. What changes then waits until they are done.
    is_running: bool,
    /// The change that waits.
    waiting: Option<Drive>,
}

impl Modes {
    /// Who or what moves somebody.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Which parts somebody has, if they have any.
    pub fn detail(&self) -> Option<Detail> {
        self.detail
    }

    /// Whether they have the parts to fly.
    pub fn can_fly(&self) -> bool {
        self.can_fly
    }

    /// Whether the hands of the player move them.
    pub fn is_played(&self) -> bool {
        self.is_played
    }

    /// Whether they fly now.
    pub fn flies(&self) -> bool {
        self.flies
    }

    /// Gives somebody all parts, as they have come close. Says whether that is new. Which of them run comes with the
    /// next change.
    pub fn come_near(&mut self, can_fly: bool) -> bool {
        self.load(Detail::Near, can_fly)
    }

    /// Takes nearly all parts from somebody who is far away now. Says whether that is new. The one that is left runs
    /// with the next change.
    pub fn go_away(&mut self, can_fly: bool) -> bool {
        self.load(Detail::Far, can_fly)
    }

    fn load(&mut self, detail: Detail, can_fly: bool) -> bool {
        let is_new = self.detail != Some(detail);
        if is_new {
            (self.detail, self.can_fly) = (Some(detail), can_fly);
        }
        is_new
    }

    /// Changes who or what moves somebody. While parts run, that waits for [`Self::end_frame`].
    ///
    /// Gives the set that runs from now on, also if it is the same as before: its parts begin anew then. Nothing changes
    /// if somebody lacks a part for it.
    pub fn drive(&mut self, drive: Drive, now: Now) -> Option<Set> {
        if self.detail != Some(Detail::Near) {
            // Nothing else moves somebody whom nobody sees.
            let (set, mode) = if self.flies { (Set::FliesFar, Mode::FliesFar) } else { (Set::Travels, Mode::Travels) };
            return if drive == Drive::Themselves { self.run(set, mode) } else { None };
        }
        if self.is_running {
            self.waiting = Some(drive);
            return None;
        }
        let (set, mode) = match drive {
            Drive::Themselves => self.by_themselves(now.plays_idle),
            Drive::Animation if self.is_played => (Set::PlayerAnimated, Mode::Animated),
            Drive::Animation => (now.animated, Mode::Animated),
            Drive::AnimationButTurning if self.is_played => (Set::PlayerAnimatedTurning, Mode::PlayerAnimatedTurning),
            // The original has no mode for this, so the last one stays.
            Drive::AnimationButTurning if self.is_forced => (Set::ForcedAnimatedTurning, self.mode),
            Drive::AnimationButTurning => (Set::AnimatedTurning, Mode::AnimatedTurning),
        };
        self.run(set, mode)
    }

    /// Who moves somebody whom no animation moves. The first that applies counts.
    fn by_themselves(&self, plays_idle: bool) -> (Set, Mode) {
        if self.flies {
            (Set::Flies, Mode::Flies)
        } else if self.is_played && plays_idle {
            (Set::PlayedAfterAnimation, Mode::PlayedAfterAnimation)
        } else if self.is_played {
            (Set::Played, Mode::Played)
        } else if self.is_forced {
            (Set::Forced, Mode::Forced)
        } else if self.is_ordered {
            (Set::Ordered, Mode::Ordered)
        } else if self.has_fixed_path {
            (Set::FollowsFixedPath, Mode::FollowsFixedPath)
        } else {
            (Set::Walks, Mode::Walks)
        }
    }

    fn run(&mut self, set: Set, mode: Mode) -> Option<Set> {
        let is_possible = self.detail.is_some_and(|detail| set.is_possible(detail, self.can_fly));
        if is_possible {
            self.mode = mode;
        }
        is_possible.then_some(set)
    }

    /// Lets something carry somebody along, such as the hand of a giant. That does not wait.
    pub fn attach(&mut self) -> Option<Set> {
        self.run(Set::Attached, Mode::Attached)
    }

    /// Chooses the set again, as somebody else decides now.
    ///
    /// As in the original, who turned by themselves while an animation moved them does not do so any more if `turns`
    /// is not given.
    fn choose_again(&mut self, turns: bool, now: Now) -> Option<Set> {
        if self.mode.moves_freely() {
            self.drive(Drive::Themselves, now)
        } else if !turns {
            self.drive(Drive::Animation, now)
        } else if !self.mode.is_animated() {
            None
        } else if self.mode.turns_freely() {
            self.drive(Drive::AnimationButTurning, now)
        } else {
            self.drive(Drive::Animation, now)
        }
    }

    /// Lets the hands of the player move somebody, or the AI. If that changes something, whoever calls this also has to
    /// forget an animation that was to begin. Its correction does not count any more.
    pub fn set_played(&mut self, is_played: bool, now: Now) -> Option<Set> {
        if self.is_played == is_played {
            return None;
        }
        self.is_played = is_played;
        self.choose_again(false, Now { animated: Set::animated(None), ..now })
    }

    /// Lets somebody begin or stop to fly. While an animation moves them, that only counts afterwards.
    pub fn set_flying(&mut self, flies: bool, now: Now) -> Option<Set> {
        if self.flies == flies {
            return None;
        }
        self.flies = flies;
        if self.mode.moves_freely() { self.drive(Drive::Themselves, now) } else { None }
    }

    /// Lets a script step for somebody, or ends that.
    pub fn set_forced(&mut self, is_forced: bool, now: Now) -> Option<Set> {
        if self.is_forced == is_forced {
            return None;
        }
        self.is_forced = is_forced;
        self.choose_again(true, now)
    }

    /// Lets a script say where somebody goes, or ends that.
    pub fn set_ordered(&mut self, is_ordered: bool, now: Now) -> Option<Set> {
        if self.is_ordered == is_ordered {
            return None;
        }
        self.is_ordered = is_ordered;
        self.choose_again(true, now)
    }

    /// Notes that somebody follows a path that is given, or does not any more.
    pub fn set_fixed_path(&mut self, has_fixed_path: bool, now: Now) -> Option<Set> {
        if self.has_fixed_path == has_fixed_path {
            return None;
        }
        self.has_fixed_path = has_fixed_path;
        self.choose_again(true, now)
    }

    /// The parts run from now on.
    pub fn begin_frame(&mut self) {
        self.is_running = true;
    }

    /// The parts are done. What was to change meanwhile changes now.
    pub fn end_frame(&mut self, now: Now) -> Option<Set> {
        self.is_running = false;
        let waiting = self.waiting.take()?;
        self.drive(waiting, now)
    }

    /// Chooses the set for a mode from a save. Without one, somebody has no parts until they come near or go away.
    pub fn restore(&mut self, can_fly: bool, now: Now) -> Option<Set> {
        self.detail = None;
        let set = match self.mode {
            Mode::Animated if self.is_played => Set::PlayerAnimated,
            Mode::Animated => now.animated,
            Mode::Played => Set::Played,
            Mode::Walks => Set::Walks,
            Mode::Flies => Set::Flies,
            Mode::AnimatedTurning => Set::AnimatedTurning,
            Mode::PlayerAnimatedTurning => Set::PlayerAnimatedTurning,
            Mode::Attached => Set::Attached,
            // As in the original, scripts have to begin anew.
            Mode::Forced | Mode::Ordered => return None,
            Mode::Travels => Set::Travels,
            Mode::FliesFar => Set::FliesFar,
            Mode::FollowsFixedPath => Set::FollowsFixedPath,
            Mode::PlayedAfterAnimation => Set::PlayedAfterAnimation,
        };
        self.load(if set.is_far() { Detail::Far } else { Detail::Near }, can_fly);
        self.run(set, self.mode)
    }
}

/// What matters for the choice of a set at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    /// Whether somebody plays an animation that a path can interrupt.
    pub plays_idle: bool,
    /// The set that fits how the animation that moves them is corrected: [`Set::animated`].
    pub animated: Set,
}

impl Default for Now {
    fn default() -> Self {
        Self { plays_idle: false, animated: Set::Animated }
    }
}

impl Saved for Modes {
    fn visit(&mut self, archive: &mut impl Archive) {
        let mut number = self.mode as u32;
        archive.whole(&mut number);
        self.mode = Mode::from_number(number).unwrap_or(self.mode);
        let (mut has_parts, mut is_near) = (self.detail.is_some(), self.detail == Some(Detail::Near));
        let flags = [
            &mut self.flies,
            &mut self.is_played,
            &mut self.is_forced,
            &mut self.is_ordered,
            &mut has_parts,
            &mut is_near,
            &mut self.has_fixed_path,
        ];
        flags.into_iter().for_each(|flag| archive.flag(flag));
        self.detail = has_parts.then_some(if is_near { Detail::Near } else { Detail::Far });
    }
}
