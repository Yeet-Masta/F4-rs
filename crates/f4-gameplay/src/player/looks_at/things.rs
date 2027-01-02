//! Things that the player can look at, and whether they can use them.

use std::f32::consts::PI;

use f4_ai::combat::questions::directions::aim_at;
use f4_core::maths::{direction, raw_heading};
use glam::{Vec2, Vec3};

use super::{ReachSettings, Viewer};
use crate::player::controls::course::wrap;

/// Something that the player looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thing {
    /// Where it is.
    pub position: Vec3,
    /// What kind of thing it is.
    pub kind: Kind,
    /// Who it is, if it is somebody.
    pub person: Option<Person>,
    /// Whether it has a name that can be shown.
    pub has_name: bool,
    /// Whether it is water to drink.
    pub is_water: bool,
    /// Whether a perk lets the player look through it.
    pub is_looked_through: bool,
    /// Whether it takes passengers, by the keyword for that.
    pub carries_passengers: bool,
    /// Whether it can be pulled with the mind.
    pub can_be_pulled: bool,
    /// Whether it can be in a container, as things that one takes can.
    pub fits_in_container: bool,
    /// Whether it belongs to a settlement: its people, and what was built.
    pub is_for_building: bool,
}

/// Kinds of things, by how one uses them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    /// None of the others.
    #[default]
    Other,
    /// A light, which can only be used if one can carry it.
    Light {
        /// Whether one can.
        is_carried: bool,
    },
    /// Something that never does anything.
    Scenery,
    /// A container, a door, a tree or a plant.
    Fixed,
    /// Something to sit on or to stand at.
    Furniture(Upright),
    /// A terminal.
    Terminal {
        /// Whether one can get at it.
        upright: Upright,
        /// Where its screen looks to.
        front: Vec3,
        /// Whether it needs power of a settlement and has none.
        lacks_power: bool,
    },
}

/// Whether one can get at furniture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upright {
    /// Ordinary furniture: whether it stands upright.
    Stands(bool),
    /// Power armor: whether nobody else uses it.
    IsFree(bool),
}

impl Kind {
    /// Whether nobody is helped to aim at it.
    pub(super) fn is_bad_target(&self) -> bool {
        matches!(self, Self::Fixed | Self::Furniture(_) | Self::Terminal { .. })
    }
}

/// Somebody at whom the player looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Person {
    /// Whether they sit.
    pub seat: Seat,
    /// Whether they are dead.
    pub is_dead: bool,
    /// Whether they are with the player.
    pub is_teammate: bool,
    /// Whether they do what the player asks for.
    pub does_favors: bool,
    /// Whether they would, if it was not too late or too early for that now.
    pub may_do_favors: bool,
    /// Whether a perk gives the player something to do with them, such as calming an animal.
    pub has_choices: bool,
    /// Whether they follow a command.
    pub is_commanded: bool,
    /// Whether the player could tell somebody to heal them.
    pub needs_healing: bool,
    /// Whether their race is of the largest size.
    pub is_very_large: bool,
    /// Whether they are a robot.
    pub is_robot: bool,
    /// Where the middle of their head is.
    pub head: Option<Vec3>,
    /// Where the middle of their body is.
    pub torso: Option<Vec3>,
    /// How tall they are.
    pub height: f32,
    /// Whether the player can [reach](super::Viewer::is_close) them.
    pub is_close: bool,
}

/// How somebody uses furniture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seat {
    /// Not at all.
    #[default]
    None,
    /// They sit down or get up, or lie down or wake up.
    Changing {
        /// Whether the furniture keeps them from being used.
        forbids_use: bool,
    },
    /// They sit or sleep.
    Taken {
        /// As above.
        forbids_use: bool,
    },
}

impl Seat {
    pub(super) fn is_taken(self) -> bool {
        matches!(self, Self::Taken { .. })
    }

    fn forbids_use(self) -> bool {
        matches!(self, Self::Changing { forbids_use: true } | Self::Taken { forbids_use: true })
    }
}

impl Viewer {
    /// Whether the player can use something that is in reach.
    pub fn can_use(&self, thing: &Thing, settings: &ReachSettings) -> bool {
        if !thing.has_name || thing.person.is_some_and(|person| !self.can_talk_to(&person)) {
            return false;
        }
        if thing.is_water {
            if self.commands || self.is_commanded {
                return false;
            }
        } else if !self.is_before(thing.position, settings) {
            return false;
        }
        match thing.kind {
            Kind::Light { is_carried } => is_carried,
            Kind::Scenery => false,
            Kind::Furniture(upright) => upright.is_usable(),
            Kind::Terminal { upright, front, lacks_power } => {
                upright.is_usable() && !lacks_power && self.stands_before(thing.position, front, settings)
            }
            Kind::Other | Kind::Fixed => true,
        }
    }

    /// Companions in the middle of a command only listen if they can be healed.
    fn can_talk_to(&self, person: &Person) -> bool {
        let follows = (person.is_teammate || person.does_favors) && person.is_commanded;
        let is_busy = (self.is_commanded || follows) && person.is_teammate;
        !person.seat.forbids_use() && (!is_busy || person.needs_healing)
    }

    /// Whether something is not too far to the side of where the camera looks.
    fn is_before(&self, position: Vec3, settings: &ReachSettings) -> bool {
        let Some(heading) = raw_heading(position - self.position) else { return true };
        let [_, camera] = self.camera;
        wrap(heading - camera).abs() <= settings.aside
    }

    fn stands_before(&self, position: Vec3, front: Vec3, settings: &ReachSettings) -> bool {
        let way = direction(self.eyes - position);
        // Only what is level counts, and the screen looks against its own axis.
        let cosine = -(way.x * front.x + way.y * front.y);
        (settings.before_terminal..=1.0).contains(&cosine)
    }

    /// Whether the camera looks at somebody. That only matters for companions: nobody gives a command by accident.
    pub(super) fn faces(&self, thing: &Thing, settings: &ReachSettings) -> bool {
        /// Where somebody is looked at without bones, as part of their height.
        const MIDDLE: f32 = 0.75;

        let Some(person) = thing.person.filter(|person| person.may_do_favors) else { return true };
        let is_in_cone = |place| self.is_in_cone(place, settings);
        // The head of a robot can be anywhere, so its body counts too if they are close.
        let torso = person.torso.filter(|_| person.is_robot && (person.head.is_none() || person.is_close));
        if person.head.is_none() && torso.is_none() {
            return is_in_cone(thing.position + Vec3::Z * (person.height * MIDDLE));
        }
        person.head.is_none_or(is_in_cone) || torso.is_some_and(is_in_cone)
    }

    fn is_in_cone(&self, place: Vec3, settings: &ReachSettings) -> bool {
        let Vec2 { x: heading, y: pitch } = aim_at(self.lens, place);
        let [down, camera] = self.camera;
        let aside = heading - camera;
        let aside = if aside > PI {
            aside - 2.0 * PI
        } else if aside < -PI {
            aside + 2.0 * PI
        } else {
            aside
        };
        let cone = settings.cone_of_companions.to_radians();
        aside.abs() <= cone && (pitch - down).abs() <= cone
    }

    /// Whether somebody can be used who is [far away](Self::aimed_at): companions, and with a gun whom a perk is for.
    pub(super) fn can_use_from_afar(&self, person: &Person) -> bool {
        person.may_do_favors || (!person.is_dead && self.is_aiming && person.has_choices)
    }

    /// Whether something is so close that the player can use it themselves, without telling a companion to.
    pub fn is_close(&self, position: Vec3, settings: &ReachSettings) -> bool {
        let reach = settings.length.max(self.pull);
        self.position.distance_squared(position) <= reach * reach
    }

    /// Whether the HUD says that something is close: people, and things while a companion is told to fetch one.
    pub fn is_close_enough_to_pick_up(&self, thing: &Thing, sends_for_it: bool, settings: &ReachSettings) -> bool {
        (thing.person.is_some() || (self.commands && sends_for_it)) && self.is_close(thing.position, settings)
    }
}

impl Upright {
    fn is_usable(self) -> bool {
        let (Self::Stands(is_usable) | Self::IsFree(is_usable)) = self;
        is_usable
    }
}
