//! What the player looks at, and what of the player matters for it, as plain data.

use std::borrow::Cow;

use f4_world::ReferenceKey;

use super::command::{Command, Errand, Words};

/// In which way the player would use what they look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// By hand.
    Hand,
    /// From afar, by a power that moves things.
    Telekinesis,
    /// By talking.
    Speech,
}

/// What is in front of the player, by what one could do with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// What one can use.
    pub hand: Option<ReferenceKey>,
    /// What one can move from afar.
    pub telekinesis: Option<ReferenceKey>,
    /// Whom one can talk to.
    pub speech: Option<ReferenceKey>,
    /// Whether the key for using things is meant for the player, also while they tell a companion what to do.
    pub is_for_player: bool,
}

impl Found {
    /// What counts as what the player looks at.
    pub fn target(&self) -> Option<ReferenceKey> {
        self.hand.or(self.telekinesis).or(self.speech)
    }

    /// Whether what one looks at could be used in this way, too.
    pub(super) fn is(&self, way: Way) -> bool {
        let found = match way {
            Way::Hand => self.hand,
            Way::Telekinesis => self.telekinesis,
            Way::Speech => self.speech,
        };
        found.is_some() && found == self.target()
    }
}

/// How somebody is, as far as one can do something with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Condition {
    /// Well enough.
    #[default]
    Alive,
    /// Tied up.
    Restrained,
    /// Down, but not to be killed.
    Down,
    /// Anything else, such as dead.
    Other,
}

/// What one looks at, if it is somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Person {
    /// How they are.
    pub condition: Condition,
    /// Whether one can ride on them.
    pub is_mount: bool,
    /// Whether their record says that one cannot use them.
    pub is_inactive: bool,
    /// Whether they have thoughts at the moment. Who is far away has none.
    pub has_mind: bool,
    /// Whether they talk even when they are down.
    pub talks_when_down: bool,
    /// Whether they fight the player.
    pub is_enemy: bool,
    /// Whether they would do the player a favor.
    pub does_favors: bool,
    /// Whether the player can help them up.
    pub needs_help: bool,
    /// Whether they are the one whom the player tells what to do.
    pub is_commanded: bool,
    /// Whether the player commands them by what they know of robots: `KeywordRoboticsExpertCommandMode`.
    pub is_commanded_robot: bool,
    /// Whether they are about to talk to the player.
    pub begins_to_talk: bool,
}

/// What a thing is for the prompt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Nothing special.
    #[default]
    Other,
    /// A tape.
    Holotape,
    /// Something that flies or lies in wait, such as a mine.
    Projectile,
    /// Water.
    Water,
}

/// What the player looks at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target<'a> {
    /// Its name.
    pub name: Cow<'a, str>,
    /// Its name, and on the next lines what using it does. Empty if it says nothing.
    pub text: Cow<'a, str>,
    /// The same, as a perk has it. Empty if no perk changes it.
    pub perk_text: Cow<'a, str>,
    /// What it is.
    pub kind: Kind,
    /// Who it is, if it is somebody.
    pub person: Option<Person>,
    /// What a companion could do with it.
    pub errand: Errand,
    /// Whether perks keep the player from using it.
    pub is_forbidden: bool,
    /// Whether it is destroyed.
    pub is_destroyed: bool,
    /// Whether it says nothing, by itself or by its label.
    pub is_silent: bool,
    /// Whether the player is near enough to use it.
    pub is_near: bool,
    /// Whether it can be used from farther away.
    pub is_usable_from_afar: bool,
    /// Whether it has a legendary part.
    pub is_legendary: bool,
    /// Whether the player looks for it, for something that it is made of, or for what grows on it.
    pub is_tagged: bool,
}

/// What the player has in their hands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weapon {
    /// It is not drawn.
    #[default]
    Holstered,
    /// Their fists.
    Fists,
    /// Something to strike with.
    Melee,
    /// Something that shoots, or that one throws.
    Gun {
        /// Whether it has a scope.
        has_scope: bool,
    },
}

/// The companion whom the player tells what to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commanded<'a> {
    /// Their name.
    pub name: Cow<'a, str>,
    /// Whether they are down.
    pub is_down: bool,
    /// Whether they talk even then.
    pub talks_when_down: bool,
}

/// What the player does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player<'a> {
    /// Whether they look at the Pip-Boy.
    pub is_in_pipboy: bool,
    /// Whether they carry something in front of them.
    pub is_carrying: bool,
    /// Whether they have a power that moves things: the actor value for telekinesis is above 0.
    pub has_telekinesis: bool,
    /// Whether they aim along their weapon, or shoot like that.
    pub is_aiming: bool,
    /// Whether they ride on something.
    pub is_riding: bool,
    /// Whether they are in power armor.
    pub wears_power_armor: bool,
    /// Whether the keys for using things and for menus are allowed.
    pub may_press: bool,
    /// Whether using things is allowed: [`Features::ACTIVATION`](f4_platform::input::layers::Features::ACTIVATION).
    pub may_use: bool,
    /// Whether the menu for answers is open.
    pub is_talking: bool,
    /// What they have in their hands.
    pub weapon: Weapon,
    /// Whom they tell what to do.
    pub commanded: Option<Commanded<'a>>,
    /// What they would tell somebody.
    pub command: Option<Command>,
    /// The robot that they are building, if a workbench for robots is open.
    pub robot: Option<ReferenceKey>,
}

/// Something that a perk, a companion or a script lets the player do with what they look at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice<'a> {
    /// What the button says, with the name on a line before it if that is not the one of the thing.
    pub text: Cow<'a, str>,
    /// Whether it works now.
    pub is_enabled: bool,
}

/// What buttons there are for such things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    /// Only one button, which takes the place of the usual one.
    One,
    /// That one, and a second one.
    Two,
    /// Something else that has no buttons of its own here.
    Other,
}

/// All that decides about what the HUD says.
#[derive(Clone, Debug)]
pub struct Sight<'a> {
    /// What is in front of the player.
    pub found: Found,
    /// What is asked about what counts of it. There is one if [`Found::target`] has one.
    pub target: Option<Target<'a>>,
    /// The player.
    pub player: Player<'a>,
    /// Which buttons take the place of the usual ones, if any do.
    pub buttons: Option<Buttons>,
    /// What they do.
    pub choices: &'a [Choice<'a>],
    /// The name of a door that one passes without using it, as long as its model is there.
    pub door: Option<&'a str>,
    /// Whether the menu for companions is open.
    pub is_companion_menu_open: bool,
    /// Whether another part of the HUD or a menu wants nothing to be said.
    pub is_suppressed: bool,
    /// Whether the small list shows what is in the thing.
    pub shows_contents: bool,
    /// The words.
    pub words: &'a Words,
}
