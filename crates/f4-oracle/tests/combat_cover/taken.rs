//! Who has which cover in both programs.

use std::collections::BTreeMap;

use f4_ai::combat::cover::{Claim, CoverPlace, PlaceKey, Reservations};
use f4_oracle::{game::Game, records::GameForm};
use glam::Vec3;

use crate::{
    room,
    seekers::{GameEdge, GameStretch, MANY_USERS, is_same_edge, is_same_stretch},
};

/// `CombatCoverLocation`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GamePlace {
    pub functions: usize,
    pub users: u32,
    _a: u32,
    pub edge: GameEdge,
    pub stretch: GameStretch,
    pub hides_at: [f32; 3],
    pub attacks_from: [f32; 3],
    pub threat: [f32; 3],
    pub actor: u32,
    pub stance: u32,
    pub flags: u32,
    pub offset: f32,
    pub attack_offset: f32,
    pub heights: [u8; 2],
}

const _: () =
    assert!(std::mem::offset_of!(GamePlace, flags) == 0xac && std::mem::offset_of!(GamePlace, heights) == 0xb8);

/// Gives the game an empty `CombatCoverMap`.
pub fn new_map(game: &Game) {
    /// Where the game has its only one.
    const MAP: usize = 0x1_45ad_73f0;
    const CREATE: usize = 0x1_4100_4e60;
    let map = Box::leak(room(0x80)).as_mut_ptr();
    // SAFETY: the signature is that of the constructor, and the game has a pointer there.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut u128) -> usize>(CREATE)(map);
        *game.global::<usize>(MAP) = map.expose_provenance();
    }
}

/// The places that somebody has found in both programs.
#[derive(Default)]
pub struct Found {
    pub ours: Reservations,
    pub places: Vec<(PlaceKey, usize)>,
}

fn is_same_vector(ours: Vec3, theirs: [f32; 3]) -> bool {
    ours.to_array().map(f32::to_bits) == theirs.map(f32::to_bits)
}

/// A place in the game.
pub fn place_at(address: usize) -> GamePlace {
    // SAFETY: the game has made a place there, and nobody frees it.
    unsafe { GameForm { address }.get(0) }
}

/// Holds two places against each other.
pub fn is_same_place(ours: &CoverPlace, theirs: &GamePlace) -> bool {
    is_same_edge(&ours.edge, &theirs.edge)
        && is_same_stretch(&ours.stretch, &theirs.stretch)
        && is_same_vector(ours.hides_at, theirs.hides_at)
        && is_same_vector(ours.attacks_from, theirs.attacks_from)
        && is_same_vector(ours.threat, theirs.threat)
        && ours.stance as u32 == theirs.stance
        && ours.flags.bits() == theirs.flags
        && ours.offset.along().to_bits() == theirs.offset.to_bits()
        && ours.attack_offset.to_bits() == theirs.attack_offset.to_bits()
        && ours.heights == theirs.heights
}

impl Found {
    /// Adds a place that both programs have found, if they have, and compares.
    pub fn add(&mut self, ours: Option<PlaceKey>, theirs: usize) {
        assert_eq!(ours.is_some(), theirs != 0, "{:#?}", ours.and_then(|ours| self.ours.place(ours)));
        let Some(key) = ours else { return };
        // SAFETY: the game has made a place there. It counts its users at 8.
        unsafe { std::ptr::with_exposed_provenance_mut::<u32>(theirs + 8).write(MANY_USERS) };
        let (ours, theirs_now) = (self.ours.place(key).unwrap(), place_at(theirs));
        assert!(is_same_place(ours, &theirs_now), "{ours:#?} and not {theirs_now:#?}");
        self.places.push((key, theirs));
    }

    /// Frees a place for others.
    pub fn release(&mut self, game: &Game, number: usize) {
        const RELEASE: usize = 0x1_4100_be50;
        let (key, theirs) = self.places[number];
        // SAFETY: the signature is that of the original, and the place is still there.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(RELEASE)(theirs) };
        self.ours.release(key);
    }

    /// All claims in the game, by edge.
    fn claims_in_game(&self, game: &Game) -> BTreeMap<u32, Vec<Claim>> {
        const MAP: usize = 0x1_45ad_73f0;
        const ENTRY: usize = 0x18;
        let holder = |address: usize| {
            let place = self.places.iter().rev().find(|(_, theirs)| *theirs == address);
            (address != 0).then(|| place.unwrap().0)
        };
        // SAFETY: the map has the number of its entries and their address there. Each entry has a key, a value, and the next
        // one of a chain, which is not 0 if the entry is used. The list of claims is behind the edge.
        unsafe {
            let map = GameForm { address: *game.global::<usize>(MAP) };
            let (count, entries) = (map.get::<u32>(0x14) as usize, map.get::<usize>(0x30));
            (0..if entries == 0 { 0 } else { count })
                .map(|number| GameForm { address: entries + number * ENTRY })
                .filter(|entry| entry.get::<usize>(0x10) != 0)
                .map(|entry| {
                    let claims = GameForm { address: entry.get::<usize>(8) }.array::<(usize, [f32; 2])>(0x58);
                    let claims = claims.into_iter().map(|(place, ends)| Claim { ends, holder: holder(place) });
                    (entry.get::<u32>(0), claims.collect())
                })
                .collect()
        }
    }

    /// Makes sure that the same people have the same cover.
    pub fn check(&self, game: &Game) {
        let theirs = self.claims_in_game(game);
        for (&edge, theirs) in &theirs {
            assert_eq!(self.ours.claims(edge), theirs, "edge {edge:x}");
        }
        for (key, _) in &self.places {
            let edge = self.ours.place(*key).unwrap().edge.key();
            assert!(theirs.contains_key(&edge) || self.ours.claims(edge).is_empty());
        }
    }
}
