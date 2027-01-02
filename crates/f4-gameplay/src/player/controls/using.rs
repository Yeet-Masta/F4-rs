//! What the player uses when they press the key for it.
//!
//! What using a thing does is in [`activate`](crate::activate). This is what comes before and after that: which thing it
//! is, what the player hears if it does not work, and that power armor can be in the way.

use f4_core::settings::settings;
use f4_world::ReferenceKey;

settings! {
    /// What follows from using things.
    pub struct UseSettings {
        /// For how long the player can do nothing after they used a door to a place that is not there yet, in seconds.
        wait_at_door: f32 = Game("fTeleportDoorActivatePlayerBusyTimer", 7.0),
    }
}

/// The player, as far as it matters for using things.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct User {
    /// What they look at and can use.
    pub picked: Option<ReferenceKey>,
    /// What they do something with already, such as furniture.
    pub busy_with: Option<ReferenceKey>,
    /// What they use for as long as they hold the key.
    pub held: Option<ReferenceKey>,
    /// The furniture that they use.
    pub seat: Option<ReferenceKey>,
    /// Whether a companion waits for a command.
    pub commands: bool,
    /// Whether they wear power armor.
    pub has_power_armor: bool,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether they begin to do something with a thing, do it, or stop it.
    pub is_busy: bool,
    /// Whether the game moves them. They can then only get up.
    pub is_led: bool,
    /// Whether nothing can move them at the moment.
    pub is_held_still: bool,
    /// Whether the controls for using things are off for a while.
    pub is_blocked: bool,
    /// Whether a menu is open that stops the game.
    pub has_menu: bool,
    /// Whether they may use things.
    pub may_use: bool,
    /// Whether the camera is on its way from one view to another.
    pub changes_view: bool,
}

/// Something that the player uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Used {
    /// Whether scripts keep it from being used.
    pub is_blocked: bool,
    /// Whether it is furniture or a mount, for which animations are needed.
    pub needs_animation: bool,
    /// Whether the player has such an animation the way they are.
    pub has_animation: bool,
    /// Whether they would have one with power armor, or without if they wear it.
    pub has_other_animation: bool,
    /// Whether it is meant not to work, so that nobody has to be told.
    pub is_meant_to_fail: bool,
    /// Whether something else opens it.
    pub opens_elsewhere: bool,
    /// Whether it is being used already.
    pub is_in_use: bool,
    /// Whether the player could reach it themselves.
    pub is_close: bool,
    /// How many of it there are.
    pub count: i16,
    /// Where it leads to, if it is a door to another place.
    pub way: Option<Way>,
    /// Whether the scene that it is in lets the camera show people who talk.
    pub shows_dialogue: bool,
}

/// Where a door leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// To a door that is there.
    Loaded,
    /// To one that has to be loaded first.
    Unloaded,
    /// Nowhere.
    Nowhere,
}

/// Something that happens when the player uses things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UseDeed {
    /// The place that a companion is sent to belongs to the player.
    Own(ReferenceKey),
    /// Marks a thing as one that cannot be used the way the player is, or takes the mark away.
    Mark(ReferenceKey, bool),
    /// Tells the player why it does not work.
    Tell(Refusal),
    /// Uses it, which can fail.
    Use {
        /// The thing.
        thing: ReferenceKey,
        /// How many of it.
        count: i16,
        /// Whether the key is held.
        is_held: bool,
    },
    /// Lets the player do nothing for so many seconds, as they go through a door.
    Wait(f32),
    /// The camera can show this, as somebody talks in its scene.
    Show(ReferenceKey),
    /// Others can hear it: whether only as well as somebody who sneaks.
    MakeNoise {
        /// Whether the player sneaks.
        is_quiet: bool,
    },
    /// Plays the sound for something that does not work.
    SoundRefused,
    /// Plays it unless it is still heard.
    SoundRefusedOnce,
    /// Plays the sound for nothing being there.
    SoundNothing,
}

/// Why something does not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It never does, or not now.
    Fails,
    /// It is only for who wears power armor.
    NeedsPowerArmor,
    /// It is only for who does not.
    NotInPowerArmor,
}

/// The things around the player.
pub trait Uses {
    /// What a thing is like.
    fn used(&self, thing: ReferenceKey) -> Used;

    /// Makes a mark where a companion is sent to, if they can get there.
    fn mark_place(&mut self) -> Option<ReferenceKey>;

    /// Does something, and says whether it worked.
    fn act(&mut self, deed: UseDeed) -> bool;
}

impl User {
    /// Uses what the player looks at. If that is nothing, they send a companion there, or go on with what they do.
    pub fn use_picked(&self, things: &mut impl Uses, settings: &UseSettings) -> bool {
        let sends_there = self.picked.is_none() && self.commands;
        let other = || if sends_there { things.mark_place() } else { self.busy_with };
        let Some(thing) = self.picked.or_else(other) else {
            things.act(UseDeed::SoundNothing);
            return false;
        };
        if sends_there {
            things.act(UseDeed::Own(thing));
        }
        self.use_thing(thing, things, settings)
    }

    /// Goes on with using something while the key is held.
    pub fn go_on(&self, things: &mut impl Uses) {
        if let Some(thing) = self.held.or(self.busy_with).or(self.picked) {
            things.act(UseDeed::Use { thing, count: 1, is_held: true });
        }
    }

    /// Uses a thing, and says whether it worked.
    pub fn use_thing(&self, thing: ReferenceKey, things: &mut impl Uses, settings: &UseSettings) -> bool {
        let used = things.used(thing);
        let is_marked = !self.is_busy && used.needs_animation && !used.is_blocked && !used.has_animation;
        if is_marked {
            things.act(UseDeed::Mark(thing, true));
            if let Some(refusal) = self.refusal(&used) {
                things.act(UseDeed::Tell(refusal));
            }
        }
        let is_used = if self.is_led {
            self.get_up(things);
            false
        } else {
            !self.is_blocked && self.use_now(thing, &used, things, settings)
        };
        if is_marked {
            things.act(UseDeed::Mark(thing, false));
        }
        is_used
    }

    /// What the player is told about something for which they have no animation.
    fn refusal(&self, used: &Used) -> Option<Refusal> {
        if used.is_meant_to_fail {
            None
        } else if !used.has_other_animation {
            Some(Refusal::Fails)
        } else if self.commands {
            None
        } else if self.has_power_armor {
            Some(Refusal::NotInPowerArmor)
        } else {
            Some(Refusal::NeedsPowerArmor)
        }
    }

    fn use_now(&self, thing: ReferenceKey, used: &Used, things: &mut impl Uses, settings: &UseSettings) -> bool {
        let mut is_used = false;
        if !used.opens_elsewhere && !used.is_in_use {
            is_used = things.act(UseDeed::Use { thing, count: used.count, is_held: false });
            let goes_there = !self.commands || used.is_close;
            if is_used && goes_there && used.way == Some(Way::Unloaded) {
                things.act(UseDeed::Wait(settings.wait_at_door));
            }
            if used.shows_dialogue {
                things.act(UseDeed::Show(thing));
            }
        }
        if !is_used {
            things.act(UseDeed::SoundRefused);
        } else if used.way.is_none() {
            things.act(UseDeed::MakeNoise { is_quiet: self.is_sneaking });
        }
        is_used
    }

    /// Lets a player whom the game moves get up from what they sit on. Gives back whether nothing was in the way.
    pub fn get_up(&self, things: &mut impl Uses) -> bool {
        if self.has_menu || self.is_held_still {
            return true;
        }
        let gets_up = self.may_use
            && !self.changes_view
            && self.seat.is_some_and(|thing| things.act(UseDeed::Use { thing, count: 1, is_held: false }));
        if !gets_up {
            things.act(UseDeed::SoundRefusedOnce);
        }
        gets_up
    }
}
