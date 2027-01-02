//! Which impact a blow has, for all ways to hit and to hold it off.

use std::{ffi::c_void, sync::Mutex};

use f4_core::random::Random;
use f4_forms::{Link, impact::ImpactSet, physics::MaterialType};
use f4_gameplay::impact::{
    blow::{Arms, Attack, Attacker, Block, Blow, Defender},
    impact_on, sound_of,
};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};

use crate::{
    forms::Both,
    replace_all,
    sounds::{PLAY_SOUNDS, listen_to, play_sounds},
};

/// A thing and what its parts change, as `BGSObjectInstance` has it. Nothing is changed here.
type Instance = [usize; 2];

/// What the stand-ins for functions of `Actor` say, each as the address of a thing or 0.
#[derive(Clone, Copy, Default)]
struct People {
    /// Who hits, and who is hit.
    addresses: [usize; 2],
    held: [usize; 2],
    shields: [usize; 2],
    fists: usize,
    striking: usize,
    limb: usize,
    limb_of_race: usize,
}

static PEOPLE: Mutex<Option<People>> = Mutex::new(None);

fn people() -> People {
    PEOPLE.lock().unwrap().unwrap()
}

/// The thing of whom the game asks about.
fn of(things: [usize; 2], person: usize) -> usize {
    things[people().addresses.iter().position(|&address| address == person).unwrap()]
}

/// Stands for finding a person by their handle, which is their number here.
unsafe extern "win64" fn person(handle: *const u32, result: *mut usize) -> usize {
    // SAFETY: the game gives places for both, and the person has its number of users here.
    unsafe {
        *result = people().addresses[*handle as usize];
        *((*result + 0x28) as *mut u32) += 1;
    }
    result as usize
}
unsafe extern "win64" fn hand(_: usize, result: *mut u32, _: usize) -> usize {
    // SAFETY: the game gives a place for a number.
    unsafe { *result = 0 };
    result as usize
}
unsafe extern "win64" fn held(person: usize, result: *mut Instance, _: u32) -> usize {
    // SAFETY: the game gives a place for a thing, as in the next ones.
    unsafe { *result = [of(people().held, person), 0] };
    result as usize
}
unsafe extern "win64" fn shield(person: usize, result: *mut Instance) -> usize {
    // SAFETY: as above.
    unsafe { *result = [of(people().shields, person), 0] };
    result as usize
}
unsafe extern "win64" fn fists(_: usize, result: *mut Instance) -> usize {
    // SAFETY: as above.
    unsafe { *result = [people().fists, 0] };
    result as usize
}
unsafe extern "win64" fn striking(_: usize, result: *mut Instance) -> usize {
    // SAFETY: as above.
    unsafe { *result = [people().striking, 0] };
    result as usize
}
unsafe extern "win64" fn limb(_: usize, _: i32) -> usize {
    people().limb
}
unsafe extern "win64" fn limb_of_race(_: usize, _: i32) -> usize {
    people().limb_of_race
}
unsafe extern "win64" fn race(_: usize) -> usize {
    1
}
/// Stands for `BGSBlockBashData::GetBlockBashDataForForm`. The things of this test have it behind everything else.
unsafe extern "win64" fn block_data(thing: usize, _: usize) -> usize {
    if thing == 0 { 0 } else { thing + BLOCK_DATA }
}

const BLOCK_DATA: usize = 0x1000;

/// A weapon or shield of the game with these impacts and this material.
fn thing(arms: &Arms, both: &Both, kind: u8) -> Box<Memory> {
    const IMPACTS: usize = 0x1f0;
    const KIND: usize = 0x2cf;
    let mut thing = Memory::new();
    thing.set(IMPACTS, both.their(arms.impacts));
    thing.set(KIND, kind);
    thing.set(BLOCK_DATA + 8, both.their(arms.bash_impacts));
    thing.set(BLOCK_DATA + 16, both.their(arms.block_material));
    thing
}

/// Puts the functions above in the places of those of the game.
fn stand_in(game: &mut Game) {
    let functions: [(usize, *const c_void); 10] = [
        (0x1_4002_3870, person as _),
        (0x1_40df_fdd0, hand as _),
        (0x1_40df_fd00, held as _),
        (0x1_40e0_0200, shield as _),
        (0x1_40df_fd80, fists as _),
        (0x1_40df_fd20, striking as _),
        (0x1_40d7_16f0, limb as _),
        (0x1_4060_39a0, limb_of_race as _),
        (0x1_4013_8f60, block_data as _),
        (PLAY_SOUNDS, play_sounds as _),
    ];
    // SAFETY: the signatures are the same.
    unsafe { replace_all(game, &functions) };
}

/// What the game gets for a blow, which the first person gives the second.
fn hit_data(attack: Attack, block: Option<Block>, weapon: usize, has_ammo: bool) -> Box<Memory> {
    let blocked = match block {
        None => 0,
        Some(Block::Weapon) => 0b11,
        Some(Block::Shield) => 0b01,
    };
    let bashed = match attack {
        Attack::Ordinary => 0,
        Attack::Bash => 1 << 15,
        Attack::TimedBash => 1 << 15 | 1 << 16,
    };
    let mut hit = Memory::new();
    hit.set(0x40, [0u32, 1]);
    hit.set(0x58, weapon);
    hit.set(0x80, usize::from(has_ammo));
    hit.set(0xc4, blocked | bashed);
    hit
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn blows_match() {
    const PLAYER: usize = 0x1_459d_6fd0;
    const BOW: u8 = 7;
    const GUN: u8 = 9;
    static HEARD: Mutex<Option<(usize, [bool; 2])>> = Mutex::new(None);

    let mut game = game();
    let both = Both::get(&mut game);
    stand_in(&mut game);
    listen_to(|impact, played, _| *HEARD.lock().unwrap() = Some((impact, played)));

    let mut random = Random::new(11);
    let sets: Vec<Link<ImpactSet>> = both.ours.impact_sets.iter().map(|form| Link::new(form.id)).collect();
    let materials: Vec<Link<MaterialType>> = both.ours.material_types.iter().map(|form| Link::new(form.id)).collect();
    let mut functions = [0usize; 0xa0];
    functions[0x488 / 8] = race as *const () as usize;
    let [mut attacker, mut defender] = [(); 2].map(|()| Memory::new());
    for person in [&mut attacker, &mut defender] {
        person.set(0, functions.as_ptr());
        // Another user, so that the game does not delete them.
        person.set(0x28, 1_u32);
        person.set(0x418, 1usize);
    }
    let addresses = [attacker.address(), defender.address()];
    let mut heard = 0;
    for _ in 0..40_000 {
        let mut some = |often: u32| {
            (random.below(8) < often).then(|| {
                let kind = [BOW, GUN, 8, 0, 1, 11][random.below(6) as usize];
                let mut pick = |count: usize| (random.below(6) != 0).then(|| random.below(count as u32) as usize);
                let arms = Arms {
                    impacts: pick(sets.len()).map(|index| sets[index]),
                    bash_impacts: pick(sets.len()).map(|index| sets[index]),
                    block_material: pick(materials.len()).map(|index| materials[index]),
                    needs_ammo: matches!(kind, BOW | GUN),
                };
                (arms, thing(&arms, both, kind))
            })
        };
        // Everybody has fists.
        let [weapon, held, their_held, striking] = [5, 6, 6, 4].map(&mut some);
        let [shield, their_shield] = [3, 4].map(&mut some);
        let fists = some(8);
        let mut material = || (random.below(6) != 0).then(|| materials[random.below(materials.len() as u32) as usize]);
        let [limb, limb_of_race] = [material(), material()];
        let attack = [Attack::Ordinary, Attack::Bash, Attack::TimedBash][random.below(3) as usize];
        let block = [None, Some(Block::Weapon), Some(Block::Shield)][random.below(3) as usize];
        let has_ammo = random.below(2) == 0;
        let is_player = random.below(2) == 0;

        let address = |thing: &Option<(Arms, Box<Memory>)>| thing.as_ref().map_or(0, |(_, thing)| thing.address());
        *PEOPLE.lock().unwrap() = Some(People {
            addresses,
            held: [address(&held), address(&their_held)],
            shields: [address(&shield), address(&their_shield)],
            fists: address(&fists),
            striking: address(&striking),
            limb: both.their(limb),
            limb_of_race: both.their(limb_of_race),
        });
        let hit = hit_data(attack, block, address(&weapon), has_ammo);
        *HEARD.lock().unwrap() = None;
        let event = hit.address();
        let manager = [0usize; 8];
        // SAFETY: the signature of `ProcessEvent` for blows, which gets the manager as the second of its bases. The
        // global is the player.
        unsafe {
            game.global::<usize>(PLAYER).write(if is_player { addresses[1] } else { 0 });
            let process: unsafe extern "win64" fn(*const usize, *const usize, usize) -> u32 =
                game.function(0x1_40d1_9770);
            process(&raw const manager[1], &event, 0);
            game.global::<usize>(PLAYER).write(0);
        }

        let arms = |thing: &Option<(Arms, Box<Memory>)>| thing.as_ref().map(|(arms, _)| *arms);
        let blow = Blow {
            attacker: Attacker { weapon: arms(&weapon), held: arms(&held), fists: arms(&fists), shield: arms(&shield) },
            defender: Defender {
                held: arms(&their_held),
                striking: arms(&striking),
                shield: arms(&their_shield),
                limb,
                limb_of_race,
            },
            attack,
            block,
            has_ammo,
        };
        let ours = blow.impact().and_then(|(set, material)| impact_on(&both.ours, set, material));
        let theirs = *HEARD.lock().unwrap();
        assert_eq!(ours.map(|impact| impact.id), theirs.and_then(|(impact, _)| both.id_of(impact)), "{blow:?}");
        if let (Some(impact), Some((_, [first, second]))) = (ours, theirs) {
            let impact = &both.ours.impacts.get(impact.id).unwrap().data;
            assert_ne!(first, second);
            assert_eq!(sound_of(impact, is_player), impact.sounds[usize::from(second)], "{blow:?}");
            heard += 1;
        }
    }
    println!("{heard} blows with an impact");
    assert!(heard > 10_000);
}
