//! When somebody asks for another path because more of the way is loaded.

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_core::maths::Sphere;
use f4_forms::{Any, Link, form::FormId, navigation::Navigation, navmesh::Place};
use f4_navigation::{Gateway, Passage, Path, Presence, Stop, Surroundings, avoid::ahead::look};
use f4_oracle::game::game;
use glam::Vec3;

use super::{
    original::{Address, Choices, MANY_USERS, begin, call, get, is_complete, memory, object, part, put},
    others::verdict_number,
    people::{self, CELL, Person, StandIns},
};

/// The cells that are attached.
#[derive(Debug)]
struct Attached(Vec<Place>);

impl Surroundings for Attached {
    fn presence(&self, place: Place) -> Presence {
        if self.0.contains(&place) { Presence::Attached } else { Presence::Loaded }
    }

    fn gateway(&self, _: Link<Any>) -> Option<Gateway> {
        None
    }

    fn passage(&self, _: Link<Any>) -> Passage {
        Passage::Open
    }

    fn obstacles(&self, _: Link<Navigation>) -> Vec<Sphere> {
        Vec::new()
    }

    fn water_height(&self, _: Vec3, _: Place) -> f32 {
        f32::MIN
    }
}

/// Four cells next to each other, and one inside.
fn place(number: u32) -> Place {
    match number {
        4 => Place::Cell(Some(Link::new(FormId(9)))),
        _ => Place::World { world: Link::new(FormId(1)), x: number as i16, y: 0 },
    }
}

/// Where a cell of this test has its number, and whether it is attached.
const NUMBER: usize = 0x40;
const IS_ATTACHED: usize = 0x48;

unsafe extern "win64" fn is_equal(cell: Address, other: *const Address) -> bool {
    // SAFETY: the game passes a pointer to a cell, here and below.
    get::<u32>(cell, NUMBER) == get::<u32>(unsafe { other.read() }, NUMBER)
}

unsafe extern "win64" fn is_attached(cell: Address) -> bool {
    get(cell, IS_ATTACHED)
}

unsafe extern "win64" fn is_in_same_space(cell: Address, other: *const Address) -> bool {
    // SAFETY: as above.
    let other = get::<u32>(unsafe { other.read() }, NUMBER);
    (get::<u32>(cell, NUMBER) == 4) == (other == 4)
}

thread_local! {
    /// Where somebody is on the path, as the number of the stop before them and the part of the way behind that.
    static MARK: RefCell<Option<f32>> = const { RefCell::new(None) };
}

/// `BSPathingSolution::FindClosestPointOnVirtualPath`.
unsafe extern "win64" fn closest(_: Address, _: Address, _: Address, mark: *mut f32) -> bool {
    // SAFETY: the game passes a place for a number.
    MARK.with_borrow(|there| there.map(|there| unsafe { mark.write(there) })).is_some()
}

#[test]
#[ignore = "needs the game's executable"]
fn people_ask_again_at_the_same_places() {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&[(0x1_4249_e3b0, closest as *const c_void)]]);
    let (mut asked, mut same) = (0, 0);
    for seed in 0..6000 {
        begin();
        let choices = &mut Choices::new(seed);
        let attached: Vec<_> = (0..5).filter(|_| choices.one_in(2)).collect();
        let cells: HashMap<u32, usize> = (0..5)
            .map(|number| {
                let cell = object(&[
                    (5, is_equal as *const c_void),
                    (9, is_attached as *const c_void),
                    (11, is_in_same_space as *const c_void),
                ]);
                put(cell, NUMBER, number);
                put(cell, IS_ATTACHED, attached.contains(&number));
                (number, cell as usize)
            })
            .collect();
        let count = choices.0.below(6) + 2;
        let numbers: Vec<u32> = (0..count).map(|_| if choices.one_in(8) { 4 } else { choices.0.below(4) }).collect();
        let loaded = (!choices.one_in(5)).then(|| {
            let first = choices.0.below(count);
            first as usize..=(first + choices.0.below(count - first)) as usize
        });
        let stop = |&number: &u32| Stop {
            position: Vec3::ZERO,
            place: place(number),
            mesh: None,
            triangle: None,
            is_exact: true,
            door: None,
        };
        let path = Path { stops: numbers.iter().map(stop).collect(), loaded: loaded.clone(), ..Path::default() };

        // A `BSPathingSolution` with its stops.
        const STOP: usize = 0x38;
        let (solution, stops) = (memory(0xb0), memory(STOP * count as usize));
        for (number, cell) in numbers.iter().enumerate() {
            put(stops, STOP * number + CELL, cells[cell]);
        }
        put(solution, 0, MANY_USERS);
        put(solution, 8, count);
        put(solution, 0x10, stops);
        put(solution, 0x80, count);
        put(solution, 0x88, loaded.as_ref().map_or(-1, |loaded| *loaded.start() as i32));
        put(solution, 0x8c, loaded.as_ref().map_or(-1, |loaded| *loaded.end() as i32));
        let request = memory(0x180);
        let helper = memory(0x40);
        let mut person = Person::any(choices);
        let here = if choices.one_in(10) { 4 } else { choices.0.below(4) };
        person.cell = cells[&here];
        person.show();
        put(helper, 0x10, people::state());
        put(helper, 0x28, request);
        put(helper, 0x30, solution);

        let behind = choices.0.below(count - 1);
        let is_lost = choices.one_in(12);
        MARK.replace((!is_lost).then_some(behind as f32 + 0.5));
        let between = (!is_lost).then_some([behind as usize, behind as usize + 1]);
        let (frame, result) = (memory(8), memory(0x40));
        call!(game, 0x1_4253_f360, (Address, Address, Address), part(helper, 0x18), frame, result);
        let surroundings = Attached(attached.iter().map(|&number| place(number)).collect());
        let verdict = verdict_number(look(&path, place(here), between, &surroundings));
        assert_eq!(verdict, get::<u32>(result, 0), "{seed}: {numbers:?} {loaded:?} {between:?} {here} {attached:?}");
        if verdict == 0 {
            same += 1;
        } else {
            asked += 1;
        }
        assert!(is_complete(), "{seed}");
    }
    assert!(asked > 1000 && same > 1000, "{asked} {same}");
}
