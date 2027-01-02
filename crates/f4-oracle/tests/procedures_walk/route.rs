//! The points of patrols.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::packages::{
    places::Space,
    tree::walk::route::{Posts, Route},
};
use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    HOLDERS, THINGS, handle, handle_of, handles, key, made_up_world,
    memory::{Address, get, object, put},
};

/// What replaces functions of the game here.
pub const STAND_INS: [(usize, *const c_void); 5] = [
    (0x1_4048_1000, linked as *const c_void),
    (0x1_4009_41b0, set_user as *const c_void),
    (0x1_4009_4320, can_use as *const c_void),
    (0x1_403f_4c10, keep as *const c_void),
    (0x1_4040_f1d0, space_of as *const c_void),
];

const POSITION: usize = 0xd0;
const NUMBER: usize = 0x14;
/// Where a reference has the pointer to what else is known of it. Here it is the handle.
const EXTRA: usize = 0x100;

#[derive(Clone, Debug, PartialEq)]
struct Post {
    is_there: bool,
    next: Option<u32>,
    position: Vec3,
    space: u32,
    user: User,
    is_kept: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum User {
    Nobody,
    /// The one whose patrol it is.
    Person,
    Other,
    /// Somebody who has lost it, but nobody has asked yet.
    Dead,
}

/// All points. The person has the handle after the last one.
#[derive(Clone, Debug, Default, PartialEq)]
struct Made(Vec<Post>);

impl Made {
    fn post(&self, point: ReferenceKey) -> &Post {
        &self.0[handle(Some(point)) as usize - 1]
    }

    fn post_mut(&mut self, point: ReferenceKey) -> &mut Post {
        &mut self.0[handle(Some(point)) as usize - 1]
    }
}

fn space(number: u32) -> Option<Space> {
    Some(Space::World(Link::new(FormId(number))))
}

impl Posts for Made {
    fn is_there(&self, point: ReferenceKey) -> bool {
        self.post(point).is_there
    }

    fn next(&self, point: ReferenceKey) -> Option<ReferenceKey> {
        self.post(point).next.map(key).filter(|&next| self.is_there(next))
    }

    fn space(&self, point: ReferenceKey) -> Option<Space> {
        space(self.post(point).space)
    }

    fn keep(&mut self, point: ReferenceKey) {
        self.post_mut(point).is_kept = true;
    }

    fn is_free(&mut self, point: ReferenceKey) -> bool {
        let post = self.post_mut(point);
        if post.user == User::Dead {
            post.user = User::Nobody;
        }
        post.user != User::Other
    }

    fn take(&mut self, point: ReferenceKey) -> bool {
        let post = self.post_mut(point);
        if post.user == User::Nobody {
            post.user = User::Person;
        }
        post.user == User::Person
    }

    fn give_back(&mut self, point: ReferenceKey) {
        self.post_mut(point).user = User::Nobody;
    }
}

thread_local! {
    static MADE: RefCell<Made> = RefCell::default();
}

fn made<R>(action: impl FnOnce(&mut Made) -> R) -> R {
    MADE.with_borrow_mut(action)
}

unsafe extern "win64" fn linked(point: Address, _: usize) -> Address {
    let next = made(|made| made.0[handle_of(point) as usize - 1].next);
    next.map_or(0, crate::thing)
}

/// Stands for `ExtraDataList::SetPatrolRefInUse`.
unsafe extern "win64" fn set_user(extra: Address, user: Address) -> bool {
    let point = key(extra as u32);
    made(|made| {
        if user == 0 {
            made.give_back(point);
            return true;
        }
        made.take(point)
    })
}

/// Stands for `ExtraDataList::GetPatrolRefCanBeUsedBy`.
unsafe extern "win64" fn can_use(extra: Address, _: Address) -> bool {
    made(|made| made.is_free(key(extra as u32)))
}

/// Stands for `TESObjectREFR::SetTargeted`.
unsafe extern "win64" fn keep(point: Address, _: bool) {
    made(|made| made.keep(key(handle_of(point))));
}

unsafe extern "win64" fn space_of(thing: Address) -> Address {
    get::<u32>(thing, NUMBER) as Address
}

fn made_up(random: &mut Random) -> Made {
    let count = random.below(6) + 1;
    let any = |random: &mut Random| Post {
        is_there: random.below(12) != 0,
        next: None,
        position: Vec3::from_array([(); 3].map(|()| random.between(-500.0, 500.0))),
        space: random.below(4) / 3,
        user: [User::Nobody, User::Nobody, User::Other, User::Dead][random.below(4) as usize],
        is_kept: false,
    };
    let mut posts: Vec<Post> = (0..count).map(|_| any(random)).collect();
    for index in 0..count {
        let next = if index + 1 < count {
            Some(index + 2)
        } else if random.below(3) != 0 {
            Some(random.below(count) + 1)
        } else {
            None
        };
        posts[index as usize].next = next;
    }
    Made(posts)
}

/// Makes the points in the game, and the person, whose handle it gives.
fn build(made: &Made, position: Vec3, space: u32) -> u32 {
    let mut things = Vec::new();
    for (index, post) in made.0.iter().enumerate() {
        let thing = object(0x490);
        put(thing, POSITION, post.position.to_array());
        put(thing, NUMBER, post.space);
        put(thing, EXTRA, index + 1);
        put(thing, HOLDERS, 0x100_u32);
        things.push(post.is_there.then_some(thing));
    }
    let actor = object(0x490);
    put(actor, POSITION, position.to_array());
    put(actor, HOLDERS, 0x100_u32);
    put(actor, NUMBER, space);
    things.push(Some(actor));
    THINGS.set(things);
    made.0.len() as u32 + 1
}

/// A `PatrolActorPackageData`.
struct Theirs<'a> {
    game: &'a Game,
    data: Address,
}

impl Theirs<'_> {
    fn current(&self) -> u32 {
        const CURRENT: usize = 0x1_40f5_7870;
        let mut handle = 0;
        // SAFETY: the signature is that of the original.
        unsafe { self.game.function::<unsafe extern "win64" fn(Address, *mut u32)>(CURRENT)(self.data, &mut handle) };
        handle
    }

    fn ahead(&self, steps: u32, repeats: bool) -> u32 {
        const AHEAD: usize = 0x1_40f5_78b0;
        let mut handle = 0;
        // SAFETY: as above.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(Address, *mut u32, u32, bool)>(AHEAD)(
                self.data,
                &mut handle,
                steps,
                repeats,
            );
        }
        handle
    }

    fn save(&self) -> Vec<u8> {
        const SAVE: usize = 0x1_40f5_79c0;
        // Only the numbers: what comes behind them needs a list of forms.
        assert!(SAVE != 0);
        let number = |offset| get::<u32>(self.data, offset).to_le_bytes();
        let mut bytes = Vec::new();
        bytes.extend([number(8), number(0xc), number(0x38)].concat());
        bytes.extend([get::<u8>(self.data, 0x35), get::<u8>(self.data, 0x34)]);
        bytes.extend(number(0x30));
        bytes
    }
}

fn save(route: &Route) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    route.save(|point| Some(FormId(handle(Some(point)))), &mut writer);
    writer.finish()
}

#[test]
#[ignore = "needs private/kit"]
fn patrols_have_the_same_points() {
    const NEW: usize = 0x1_40f5_7490;
    const BEGIN: usize = 0x1_40f5_7590;
    const ADVANCE: usize = 0x1_40f5_7660;
    type Begin = unsafe extern "win64" fn(Address, Address, *const u32, bool, bool, bool) -> bool;
    let game = made_up_world();
    let (mut rings, mut waits_in_vain, mut started_later) = (0, 0, 0);
    for seed in 1..6000 {
        let mut random = Random::new(seed);
        let mut ours_made = made_up(&mut random);
        let position = Vec3::from_array([(); 3].map(|()| random.between(-500.0, 500.0)));
        let own_space = random.below(4) / 3;
        let handle_of_person = build(&ours_made, position, own_space);
        MADE.set(ours_made.clone());
        let theirs = Theirs { game: &game, data: object(0x40) };
        let mut ours = Route::default();
        let (repeats, starts_near) = (random.below(3) != 0, random.below(2) == 0);
        // SAFETY: the signatures are those of the original.
        unsafe {
            game.function::<unsafe extern "win64" fn(Address)>(NEW)(theirs.data);
            assert_eq!(save(&ours)[..18], theirs.save()[..], "seed {seed}");
            let first = 1;
            game.function::<Begin>(BEGIN)(
                theirs.data,
                crate::thing(handle_of_person),
                &first,
                repeats,
                starts_near,
                false,
            );
        }
        ours.begin(key(1), repeats, starts_near.then(|| space(own_space)), &mut ours_made);
        let same = |ours: &Route, ours_made: &Made, what: &str| {
            assert_eq!(
                ours.points().iter().map(|&point| handle(Some(point))).collect::<Vec<_>>(),
                handles(theirs.data, 0x18),
                "{what}"
            );
            assert_eq!(save(ours)[..18], theirs.save()[..], "{what}");
            assert_eq!(handle(ours.current()), theirs.current(), "{what}");
            MADE.with_borrow(|made| assert_eq!(ours_made, made, "{what}"));
            for steps in 0..9 {
                for repeats in [false, true] {
                    assert_eq!(
                        handle(ours.ahead(steps, repeats)),
                        theirs.ahead(steps, repeats),
                        "{what}, {steps}, {repeats}"
                    );
                }
            }
        };
        same(&ours, &ours_made, &format!("seed {seed} at the start"));
        rings += u32::from(save(&ours)[13]);
        started_later += u32::from(save(&ours)[8] != 0);
        if !ours.has_points() {
            continue;
        }
        for step in 0..14 {
            // Somebody else comes or goes.
            let changed = random.below(ours_made.0.len() as u32) as usize;
            let user = [User::Nobody, User::Other, User::Dead][random.below(3) as usize];
            ours_made.0[changed].user = user;
            made(|made| made.0[changed].user = user);
            let (repeats, waits) = (random.below(5) != 0, random.below(2) == 0);
            let before = ours.current();
            let goes_on = ours.advance(repeats, waits, &mut ours_made);
            // SAFETY: the signature is that of the original.
            let their_goes_on = unsafe {
                game.function::<unsafe extern "win64" fn(Address, bool, bool) -> bool>(ADVANCE)(
                    theirs.data,
                    repeats,
                    waits,
                )
            };
            assert_eq!(goes_on, their_goes_on, "seed {seed}, step {step}");
            same(&ours, &ours_made, &format!("seed {seed}, step {step}"));
            waits_in_vain += u32::from(waits && goes_on && ours.current() == before && ours.points().len() > 1);
        }
    }
    assert!(rings > 1000 && waits_in_vain > 1000 && started_later > 300, "{rings}, {waits_in_vain}, {started_later}");
}
