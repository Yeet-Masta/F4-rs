//! What an effect remembers that only its kind has, as numbers or their bits.

use f4_forms::{FormId, magic::Archetype};
use f4_gameplay::magic::{
    active::{ActiveEffect, ValueKind, Work},
    effects::{Deed, Grip, Growth, Jetpack},
};

use crate::{
    body::{bits, bits_of},
    original::{id_of, read},
    stage::Stage,
};

/// What an effect of ours remembers.
pub fn ours(active: &ActiveEffect, stage: &Stage) -> Vec<u32> {
    let person = |who: Option<f4_world::ActorKey>| who.map_or(0, |who| stage.index(who.into()) as u32 + 1);
    let hazard = |hazard| stage.around.hazards.iter().position(|&other| other == hazard).unwrap() as u32 + 0x100;
    match &active.work {
        Work::Values(work) => match work.kind {
            ValueKind::Grows(Growth { gathered, most, rest }) => [gathered, most, rest].map(bits).to_vec(),
            ValueKind::Jetpack(Jetpack { climb, pushed, is_on }) => vec![bits(climb), bits(pushed), is_on.into()],
            ValueKind::Enchants { second, .. } => vec![second.map_or(FormId(0), |second| second.id).0],
            _ => Vec::new(),
        },
        Work::Deed(deed) => match deed {
            Deed::Plain => Vec::new(),
            Deed::Light(shines) => vec![(*shines).into()],
            Deed::Cloak(next) => vec![*next as u32, (next >> 32) as u32],
            Deed::Obedience(obedience) => vec![person(obedience.who), obedience.is_rising.into()],
            Deed::Summoning(summoning) => {
                let flags = [summoning.is_placed, summoning.has_appeared, summoning.is_shown, summoning.is_arriving];
                let places = [summoning.place.unwrap_or_default(), summoning.rotation].map(bits_of);
                [&flags.map(u32::from)[..], &places.concat(), &[person(summoning.who)]].concat()
            }
            Deed::Guide(hazards) => hazards.iter().map(|&other| hazard(other)).collect(),
            Deed::SlowTime(slow) => {
                vec![slow.change.map_or(0, |is_aiming| if is_aiming { 1 } else { 2 }), slow.is_aiming.into()]
            }
            Deed::Hazard(placed) => vec![placed.map_or(0, hazard)],
            Deed::Disguise(sight) => vec![*sight as u32],
            Deed::Telekinesis(held) => vec![
                bits(held.speed),
                bits(held.throw),
                held.what.map_or(0, |what| stage.index(what) as u32 + 1),
                u32::from(held.grip == Grip::Holds),
                held.throws.into(),
            ],
        },
    }
}

/// What an effect of the game remembers.
///
/// # Safety
///
/// There must be an effect of this archetype.
pub unsafe fn theirs(effect: usize, archetype: Archetype) -> Vec<u32> {
    // SAFETY: the caller vouches for the effect, whose class has these places.
    unsafe {
        let number = |place: usize| read::<u32>(effect + place);
        let float = |place: usize| bits(read::<f32>(effect + place));
        let flag = |place: usize| u32::from(read::<bool>(effect + place));
        let is_there = |place: usize| u32::from(read::<usize>(effect + place) != 0);
        match archetype {
            Archetype::AccumulatingMagnitude => vec![float(0xa8), float(0xac), float(0xb0)],
            Archetype::Jetpack => vec![float(0xd0), float(0xd4), flag(0xd8)],
            Archetype::EnhanceWeapon => vec![id_of(read(effect + 0xc0)).0],
            Archetype::Light => vec![is_there(0x98)],
            Archetype::Cloak => vec![number(0x98), number(0x9c)],
            Archetype::Reanimate | Archetype::PermanentReanimate => vec![number(0x98), flag(0xa0)],
            Archetype::SummonCreature => {
                let flags = [flag(0xc0), flag(0xc1), flag(0xc2), is_there(0xb8)];
                let places = [0x98, 0x9c, 0xa0, 0xa4, 0xa8, 0xac].map(float);
                [&flags[..], &places, &[number(0xb0)]].concat()
            }
            Archetype::Guide => {
                let handles: usize = read(effect + 0xb0);
                (0..number(0xc0) as usize).map(|at| read(handles + 4 * at)).collect()
            }
            Archetype::SlowTime => vec![number(0xb8), flag(0xbc)],
            Archetype::SpawnHazard => vec![number(0xa0)],
            Archetype::Disguise => vec![number(0x98)],
            Archetype::Telekinesis => vec![float(0x98), float(0x9c), number(0xa0), number(0xa4), flag(0xa8)],
            _ => Vec::new(),
        }
    }
}
