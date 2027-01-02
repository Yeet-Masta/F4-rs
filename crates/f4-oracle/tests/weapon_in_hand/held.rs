//! What is kept of a weapon that somebody holds.

use std::cell::{Cell, RefCell};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_gameplay::{
    armed::{
        loading::{Magazine, rounds_of_things},
        stances::pose_heights,
    },
    inventory::{Inventory, Particulars, Stack},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    forms::loaded,
    scene::{Person, chance, pick},
    stage::{Object, replaced},
};

const AMMO: usize = 0x10;
const ROUNDS: usize = 0x18;
const HELD_FUNCTIONS: usize = 0x1_42d4_2758;

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn ammunition_is_held_the_same() {
    /// `AIProcess::SetCurrentAmmo`.
    const HOLD: usize = 0x1_40e7_05d0;

    let mut game = game();
    let forms = loaded(&mut game);
    let mut random = Random::new(1);
    // Ammunition without a projectile, whose model the game would load.
    let kinds = [Object::new(0x200), Object::new(0x200)];
    let mut person = Person::new(forms, &game, 2, &mut random);
    let mut player = Person::new(forms, &game, 0, &mut random);
    player.become_player(&game);
    let mut magazine = Magazine::default();
    for held in &mut person.held {
        held.data.set(0, HELD_FUNCTIONS);
    }
    let id = |place: usize| FormId(0x600 + place as u32);
    for _ in 0..200 {
        if chance(&mut random, 3) {
            magazine.rounds = random.below(9);
            person.held[1].data.set(ROUNDS, magazine.rounds);
        }
        let new = pick(&[None, Some(0), Some(1)], &mut random);
        // SAFETY: the signature of the original.
        unsafe {
            let hold = game.function::<unsafe extern "win64" fn(usize, u32, usize)>(HOLD);
            hold(person.body.process.address(), 1, new.map_or(0, |place: usize| kinds[place].address()));
        }
        let before = magazine.ammo;
        assert_eq!(magazine.hold(new.map(id)), before != new.map(id));
        let data = &person.held[1].data;
        let held: usize = data.get(AMMO);
        assert_eq!(magazine.ammo, kinds.iter().position(|kind| kind.address() == held).map(id));
        assert_eq!(magazine.rounds, data.get::<u32>(ROUNDS));
        assert_eq!(person.held[0].data.get::<usize>(AMMO), 0, "the other weapon changes too");
    }
}

thread_local! {
    /// Whether the two nodes of a weapon are hidden: that of the round, and that of a light.
    static HIDDEN: Cell<[Option<bool>; 2]> = const { Cell::new([None; 2]) };
    static NODES: RefCell<Vec<Object>> = const { RefCell::new(Vec::new()) };
}

fn node(place: usize) -> usize {
    NODES.with_borrow(|nodes| nodes[place].address())
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn the_round_is_seen_the_same() {
    /// `AIProcess::ForceWeaponDrawnSheathed`, and the names of the two nodes.
    const UPDATE: usize = 0x1_40e7_2a50;
    const ROUND: usize = 0x1_458d_4fa8;
    const LIGHT: usize = 0x1_458d_4fa0;
    extern "win64" fn find(_root: usize, name: usize, _: bool, _: bool) -> usize {
        match name {
            ROUND => node(0),
            LIGHT => node(1),
            _ => node(2),
        }
    }
    extern "win64" fn hide(which: usize, is_hidden: bool) {
        let mut hidden = HIDDEN.get();
        hidden[usize::from(which != node(0))] = Some(is_hidden);
        HIDDEN.set(hidden);
    }
    extern "win64" fn index(to: &mut u32, _actor: usize, _part: u32) -> usize {
        *to = 0;
        std::ptr::from_mut(to) as usize
    }
    extern "win64" fn bone(_race: usize, _index: u32) -> usize {
        0x10
    }

    let mut game = game();
    let forms = loaded(&mut game);
    let functions: *const Game = &raw const *game;
    let mut random = Random::new(1);
    let mut person = Person::new(forms, &game, 1, &mut random);
    let table = [hide as *const () as usize; 0x40];
    let nodes = [0; 3].map(|_| {
        let mut node = Object::new(0x40);
        node.set(0, table.as_ptr());
        node
    });
    let mut body = Object::new(0x40);
    body.set(8, nodes[2].address());
    let body_of = [body.address()];
    NODES.set(nodes.into());
    person.held[0].data.set(0, HELD_FUNCTIONS);
    let answers = [
        (0x1_41c9_3980, find as *const std::ffi::c_void),
        (0x1_401c_2e20, index as *const _),
        (0x1_401e_6c30, bone as *const _),
    ];
    for (ammo, rounds) in [(None, 0), (None, 3), (Some(FormId(1)), 0), (Some(FormId(1)), 3)] {
        person.held[0].data.set(AMMO, if ammo.is_some() { 0x10_usize } else { 0 });
        person.held[0].data.set(ROUNDS, rounds);
        HIDDEN.set([None; 2]);
        // SAFETY: as above.
        unsafe {
            replaced(&mut game, &answers, || {
                let update = (*functions).function::<unsafe extern "win64" fn(usize, usize, usize)>(UPDATE);
                update(person.body.process.address(), body_of.as_ptr() as usize, person.body.address());
            });
        }
        let magazine = Magazine { ammo, rounds };
        assert_eq!(HIDDEN.get(), [Some(!magazine.shows_round()), Some(true)], "{magazine:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and the owner's plugins"]
fn poses_are_as_high_as_in_the_game() {
    /// `AIProcess::GenerateStanceData`, and the two numbers that it asks for.
    const UPDATE: usize = 0x1_40e7_25c0;
    const PROVIDER: usize = 0x350;
    const PLACES: usize = 0x358;
    const COUNT: usize = 0x368;
    const HEIGHTS: usize = 0x370;
    /// How large what the animations say about a pose is.
    const PLACE: usize = 0x28;
    const RACE_HEIGHT: usize = 0x278;
    thread_local! {
        static HEIGHT: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
        static RACE: Cell<usize> = const { Cell::new(0) };
    }
    extern "win64" fn height(_: usize) -> f32 {
        HEIGHT.get()[0]
    }
    extern "win64" fn scale(_: usize) -> f32 {
        HEIGHT.get()[1]
    }
    extern "win64" fn race(_: usize) -> usize {
        RACE.get()
    }
    extern "win64" fn graph(_: usize, _: bool) -> usize {
        0x10
    }
    extern "win64" fn provide(_: usize, _: usize, _: usize) {}

    let mut game = game();
    let forms = loaded(&mut game);
    let functions: *const Game = &raw const *game;
    let mut random = Random::new(30);
    let mut person = Person::new(forms, &game, 0, &mut random);
    person.body.functions[0x458 / 8] = graph as *const _;
    person.body.functions[0x488 / 8] = race as *const _;
    let table = [provide as *const () as usize; 8];
    let provider = [table.as_ptr() as usize];
    let answers = [(0x1_40d8_66a0, height as *const std::ffi::c_void), (0x1_403f_8540, scale as *const _)];
    let mut about_race = Object::new(0x300);
    RACE.set(about_race.address());
    // SAFETY: as above.
    unsafe {
        replaced(&mut game, &answers, || {
            let update = (*functions).function::<unsafe extern "win64" fn(usize, usize)>(UPDATE);
            for _ in 0..1000 {
                let (height, scale) = (random.between(60.0, 200.0), pick(&[0.0, 0.9, 1.0, 1.3], &mut random));
                let of_race = random.between(60.0, 200.0);
                HEIGHT.set([height, scale]);
                about_race.set(RACE_HEIGHT, of_race);
                let mut places = [[Vec3::ZERO; 2]; 6];
                let mut theirs = Object::new(PLACE * 12);
                let mut count = 0_u32;
                for (stance, poses) in places.iter_mut().enumerate() {
                    for (aims, to) in poses.iter_mut().enumerate() {
                        if chance(&mut random, 4) {
                            continue;
                        }
                        let place = if chance(&mut random, 6) {
                            Vec3::ZERO
                        } else {
                            Vec3::new(random.between(-9.0, 9.0), 0.0, random.between(20.0, 190.0))
                        };
                        *to = place;
                        let at = count as usize * PLACE;
                        theirs.set(at, stance as u32 | (aims as u32) << 8);
                        theirs.set(at + 4, place.to_array());
                        count += 1;
                    }
                }
                let near = &mut person.body.middle_high;
                near.set(PROVIDER, provider.as_ptr());
                near.set(PLACES, theirs.address());
                near.set(COUNT, count);
                update(person.body.process.address(), person.body.address());
                let heights: [[f32; 2]; 6] = person.body.middle_high.get(HEIGHTS);
                let ours = pose_heights(&places, height, scale * of_race);
                assert_eq!(ours.0.map(|pose| pose.map(f32::to_bits)), heights.map(|pose| pose.map(f32::to_bits)));
            }
        });
    }
}

#[test]
fn only_what_a_weapon_takes_counts_as_its_rounds() {
    let forms = f4_forms::Forms::default();
    let mut store = Inventory::default();
    for (object, count) in [(1, 3), (2, 5), (1, 4)] {
        let particulars = Particulars { origin: Some(FormId(count)), ..Particulars::default() };
        store.add(FormId(object), Stack::new(count, particulars), &forms);
    }
    assert_eq!(rounds_of_things(&store, |object| object == FormId(1)), 7);
    assert_eq!(rounds_of_things(&store, |_| false), 0);
}
