//! Factions.

use f4_forms::{
    Form,
    faction::Faction,
    location::{Location, Place},
};
use f4_oracle::records::GameForm;

use crate::{
    Special,
    conditions::{conditions, same_conditions},
    linked, list, raw, shown, text,
};

pub const SPECIAL: Special = Special::NONE;

pub fn same_faction(ours: &Form<Faction>, theirs: &GameForm) {
    let Faction { title, flags, reactions, ranks, crime, vendor } = &ours.data;
    assert_eq!(shown(title), text(theirs, 0x28));

    let their_reactions = list(theirs, 0x38);
    assert_eq!(reactions.len(), their_reactions.len());
    for (ours, theirs) in reactions.iter().zip(&their_reactions) {
        // SAFETY: the places and types are those of `GROUP_REACTION`.
        let theirs = unsafe { (theirs.get::<u64>(0), theirs.get::<[i32; 2]>(8)) };
        assert_eq!((raw(ours.to), [ours.reaction, ours.in_fight]), theirs);
    }
    let their_ranks = list(theirs, 0xe0);
    assert_eq!(ranks.len(), their_ranks.len());
    for (ours, theirs) in ranks.iter().zip(&their_ranks) {
        let ours = [shown(&ours.titles[0]), shown(&ours.titles[1]), shown(&ours.insignia)];
        assert_eq!(ours, [0, 8, 0x18].map(|at| text(theirs, at)));
    }

    // SAFETY: the places and types are those of `TESFaction`.
    unsafe {
        assert_eq!(*flags, theirs.get::<u32>(0x58));
        let links = [crime.jail, crime.waiting_place, crime.stolen_things, crime.prisoners_things].map(raw);
        assert_eq!(links, theirs.get::<[u64; 4]>(0x60));
        assert_eq!([raw(crime.group), raw(crime.jail_outfit)], theirs.get::<[u64; 2]>(0x80));
        // The game replaces these values at once, and the port where it asks for them (`Fines::of`).
        let has_own = !linked::is_linked() || *flags & Faction::USES_DEFAULT_FINES == 0;
        let values = &crime.values;
        assert_eq!([values.arrests, values.attacks_on_sight], theirs.get::<[u8; 2]>(0x90).map(|value| value != 0));
        let fines = [values.murder, values.assault, values.trespass, values.pickpocket];
        if has_own {
            assert_eq!((fines, values.escape), (theirs.get::<[u16; 4]>(0x92), theirs.get::<u16>(0xa0)));
            assert_eq!(values.steal_factor.to_bits(), theirs.get::<u32>(0x9c));
        }

        assert_eq!((vendor.hours, vendor.radius), (theirs.get::<[u16; 2]>(0xa8), theirs.get::<u32>(0xac)));
        let flags = [vendor.buys_stolen, vendor.list_is_exceptions, vendor.buys_owned];
        assert_eq!(flags, theirs.get::<[u8; 3]>(0xb0).map(|value| value != 0));
        assert_eq!([raw(vendor.list), raw(vendor.container)], theirs.get::<[u64; 2]>(0xc8));
        match (&vendor.location, theirs.get::<usize>(0xb8)) {
            (None, 0) => {}
            (Some(ours), address) if address != 0 => same_location(ours, &GameForm { address }),
            (ours, theirs) => panic!("{ours:?} is not {theirs:x}"),
        }
        let address = theirs.get::<usize>(0xc0);
        let conditions = if address == 0 { Vec::new() } else { conditions(&GameForm { address }, 0) };
        same_conditions(&vendor.conditions, &conditions);
    }
}

/// Compares a place with a `PackageLocation`.
fn same_location(ours: &Location, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original.
    let (kind, numbers, object) =
        unsafe { (theirs.get::<u8>(8), theirs.get::<[u32; 2]>(0xc), theirs.get::<u64>(0x18)) };
    assert_eq!([ours.radius, ours.collection_index], numbers);
    let object = object as u32;
    let (our_kind, our_object) = match ours.place {
        Place::Reference(link) => (0, raw(link) as u32),
        Place::Cell(link) => (1, raw(link) as u32),
        Place::Current => (2, 0),
        Place::Editor => (3, 0),
        Place::Object(link) => (4, raw(link) as u32),
        Place::ObjectType(number) => (5, number),
        Place::Linked(link) => (6, raw(link) as u32),
        Place::ReferenceAlias(number) => (8, number),
        Place::LocationAlias(number) => (9, number),
        Place::Interrupt(number) => (10, number),
        Place::PackageData(number) => (11, number.into()),
        Place::Itself => (12, 0),
        Place::EditorCell => (13, 0),
        Place::Collection(number) => (14, number),
        Place::None => {
            assert!(!matches!(kind, 0..=6 | 8..=14), "{kind}");
            return;
        }
    };
    let object = if kind == 11 { object & 0xff } else { object };
    assert_eq!((our_kind, our_object), (kind, object));
}
