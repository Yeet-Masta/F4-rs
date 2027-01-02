//! Groups of actors: whom they like, what they do about crimes and what they sell.

pub mod extra;
mod extra_ranks;

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link,
    cell::Cell,
    condition::Conditions,
    list::{FormList, Outfit},
    location::{Location, Place},
    record::Field,
};

/// A group of actors, such as the inhabitants of a town.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faction {
    /// The name that players see.
    pub title: Option<String>,
    /// Bits such as [`Self::VENDOR`]. Those without a name here are not understood yet.
    pub flags: u32,
    /// What its members think of others.
    pub reactions: Vec<Reaction>,
    /// What it calls its members, from the lowest rank.
    pub ranks: Vec<Rank>,
    /// What it does about crimes.
    pub crime: Crime,
    /// What its members sell.
    pub vendor: Vendor,
}

impl Faction {
    /// It remembers crimes against it.
    pub const TRACKS_CRIME: u32 = 1 << 6;
    /// It does not mind murder.
    pub const IGNORES_MURDER: u32 = 1 << 7;
    /// It does not mind attacks.
    pub const IGNORES_ASSAULT: u32 = 1 << 8;
    /// It does not mind theft.
    pub const IGNORES_STEALING: u32 = 1 << 9;
    /// It does not mind trespassers.
    pub const IGNORES_TRESPASS: u32 = 1 << 10;
    /// Fines are those of the settings, not those of [`CrimeValues`].
    pub const USES_DEFAULT_FINES: u32 = 1 << 12;
    /// It does not mind pickpockets.
    pub const IGNORES_PICKPOCKETS: u32 = 1 << 13;
    /// Its members sell things.
    pub const VENDOR: u32 = 1 << 14;
}

/// What a group thinks of another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reaction {
    /// The other faction or race.
    pub to: Option<Link<Any>>,
    /// How much its members like the others.
    pub reaction: i32,
    /// What it does if there is a fight.
    pub in_fight: i32,
}

/// What a faction calls the members of a rank.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rank {
    /// The title of men and of women.
    pub titles: [Option<String>; 2],
    /// The texture of its sign.
    pub insignia: Option<String>,
}

/// What a faction does about crimes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crime {
    /// The marker of its jail.
    pub jail: Option<Link<Any>>,
    /// The marker where followers wait for prisoners.
    pub waiting_place: Option<Link<Any>>,
    /// Where stolen things go.
    pub stolen_things: Option<Link<Any>>,
    /// Where a prisoner's things are.
    pub prisoners_things: Option<Link<Any>>,
    /// Factions that share its crimes.
    pub group: Option<Link<FormList>>,
    /// What prisoners wear.
    pub jail_outfit: Option<Link<Outfit>>,
    /// Fines and more.
    pub values: CrimeValues,
}

/// Fines, and what guards do.
#[derive(Clone, Debug, PartialEq)]
#[expect(missing_docs, reason = "the names say it")]
pub struct CrimeValues {
    pub arrests: bool,
    pub attacks_on_sight: bool,
    pub murder: u16,
    pub assault: u16,
    pub trespass: u16,
    pub pickpocket: u16,
    /// The part of a stolen thing's value.
    pub steal_factor: f32,
    pub escape: u16,
}

impl Default for CrimeValues {
    fn default() -> Self {
        Self {
            arrests: true,
            attacks_on_sight: true,
            murder: 0,
            assault: 0,
            trespass: 0,
            pickpocket: 0,
            steal_factor: 0.0,
            escape: 0,
        }
    }
}

impl CrimeValues {
    fn read(&mut self, field: &mut Field<'_>) {
        field.set_bool(&mut self.arrests);
        field.set_bool(&mut self.attacks_on_sight);
        for fine in [&mut self.murder, &mut self.assault, &mut self.trespass, &mut self.pickpocket] {
            field.set(fine);
        }
        let _padding: Option<u16> = field.number();
        field.set(&mut self.steal_factor);
        field.set(&mut self.escape);
        let _unused: Option<u16> = field.number();
    }
}

/// What the members of a faction sell.
#[derive(Clone, Debug, PartialEq)]
pub struct Vendor {
    /// The hours of the day at which they start and stop.
    pub hours: [u16; 2],
    /// How far from the place they sell.
    pub radius: u32,
    /// Whether they buy stolen things.
    pub buys_stolen: bool,
    /// Whether the list has what they do not trade, and not what they do.
    pub list_is_exceptions: bool,
    /// Whether they buy things that are not stolen.
    pub buys_owned: bool,
    /// What they trade.
    pub list: Option<Link<FormList>>,
    /// The container with their things.
    pub container: Option<Link<Any>>,
    /// Where they sell.
    pub location: Option<Location>,
    /// When they sell.
    pub conditions: Conditions,
}

impl Default for Vendor {
    fn default() -> Self {
        Self {
            hours: [0, 24],
            radius: 0,
            buys_stolen: true,
            list_is_exceptions: false,
            buys_owned: true,
            list: None,
            container: None,
            location: None,
            conditions: Conditions::default(),
        }
    }
}

impl Vendor {
    fn read_values(&mut self, field: &mut Field<'_>) {
        self.hours.iter_mut().for_each(|hour| field.set(hour));
        field.set(&mut self.radius);
        for flag in [&mut self.buys_stolen, &mut self.list_is_exceptions, &mut self.buys_owned] {
            field.set_bool(flag);
        }
        let _padding: Option<u8> = field.number();
    }
}

impl FormType for Faction {
    const TAG: Tag = Tag(*b"FACT");

    fn read(&mut self, field: &mut Field<'_>) {
        let crime = &mut self.crime;
        let vendor = &mut self.vendor;
        match &field.tag.0 {
            b"FULL" => self.title = Some(field.translated()),
            b"DATA" => field.set(&mut self.flags),
            b"XNAM" => self.reactions.push(Reaction {
                to: field.link(),
                reaction: field.number().unwrap_or(0),
                in_fight: field.number().unwrap_or(0),
            }),

            b"JAIL" => crime.jail = field.link(),
            b"WAIT" => crime.waiting_place = field.link(),
            b"STOL" => crime.stolen_things = field.link(),
            b"PLCN" => crime.prisoners_things = field.link(),
            b"CRGR" => crime.group = field.link(),
            b"JOUT" => crime.jail_outfit = field.link(),
            b"CRVA" => crime.values.read(field),

            b"VENV" => vendor.read_values(field),
            b"VEND" => vendor.list = field.link(),
            b"VENC" => vendor.container = field.link(),
            b"PLVD" => vendor.location = Some(Location::read(field)),
            // How many conditions follow.
            b"CITC" => field.skip(),
            b"CTDA" | b"CIS1" | b"CIS2" => vendor.conditions.read(field),

            b"RNAM" => {
                // Its number, but the original counts itself.
                field.skip();
                self.ranks.push(Rank::default());
            }
            b"MNAM" | b"FNAM" | b"INAM" => {
                let Some(rank) = self.ranks.last_mut() else { return };
                match &field.tag.0 {
                    b"MNAM" => rank.titles[0] = Some(field.translated()),
                    b"FNAM" => rank.titles[1] = Some(field.translated()),
                    _ => rank.insignia = Some(field.text()),
                }
            }
            _ => {}
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.reactions.retain(|reaction| reaction.to.is_some_and(|other| forms.exists(other)));
        if let Some(Location { place: Place::Cell(cell), .. }) = &mut self.vendor.location {
            forms.only(cell, &[Cell::TAG]);
        }
    }
}
