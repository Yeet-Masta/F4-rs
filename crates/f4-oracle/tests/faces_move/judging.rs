//! Who is worth looking at.

use std::{ffi::c_void, sync::atomic::Ordering};

use f4_ai::looking::{
    Candidate, FirstPersonPlace, HeadTracking, Interest, Observer, Parts, Person, Sight, best_target,
};
use f4_core::formulas::BodySize;
use f4_oracle::{
    assert_same,
    game::{Game, game},
};
use glam::Vec3;
use proptest::{collection::vec, prelude::*, sample::select};

use crate::{
    Object,
    attention::{HANDLE, REFERENCES, SIZE, USERS, find, nothing},
    game_name, name_at, set_global,
};

/// What stand-ins answer about a reference. It lies in the reference, where the game does not look in these tests.
mod answer {
    pub const DISTANCE: usize = 0x204;
    pub const IN_VIEW: usize = 0x208;
    pub const UNOBSTRUCTED: usize = 0x209;
    pub const LEVEL: usize = 0x20c;
    pub const CAN_BE_SEEN: usize = 0x210;
    pub const IS_DEAD: usize = 0x211;
    pub const MOVES: usize = 0x212;
    pub const IS_USED: usize = 0x214;
    pub const IS_DOG: usize = 0x215;
    /// The handle of whom they fight or follow.
    pub const OWN_TARGET: usize = 0x218;
    /// The object of physics that moves them.
    pub const BODY: usize = 0x220;
    pub const HAS_MODEL: usize = 0x228;
    pub const RESTS: usize = 0x230;
}

/// Where a reference has the part that knows whether it sits or sleeps, and where the one with its keywords.
const STATE: usize = 0x128;
const KEYWORDS: usize = 0x50;
const PROCESS: usize = 0x300;
const SOMEBODY: u8 = 0x41;

/// A function that answers with what lies `AT` a place in its first argument, which is a part of a reference that
/// begins `PART` bytes behind its start.
extern "win64" fn of_first<T: Copy, const AT: usize, const PART: usize>(part: *const u8) -> T {
    // SAFETY: the games gives one of the references below, which have an answer of this type there.
    unsafe { part.sub(PART).add(AT).cast::<T>().read() }
}

/// The same for the second argument.
extern "win64" fn of_second<T: Copy, const AT: usize>(_first: usize, reference: *const u8) -> T {
    of_first::<T, AT, 0>(reference)
}

/// Stands in for the function that gives whom somebody's process is about.
extern "win64" fn own_target(process: *const usize, target: *mut u32) -> *mut u32 {
    // SAFETY: the process of these tests has its actor at the start, and the game gives a place for the handle.
    unsafe { *target = of_first::<u32, { answer::OWN_TARGET }, 0>(process.read() as *const u8) };
    target
}

/// Stands in for the function that gives the body of an actor in the physics, for a process.
extern "win64" fn body(process: *const usize) -> usize {
    // SAFETY: as in `own_target`.
    of_first::<usize, { answer::BODY }, 0>(unsafe { process.read() } as *const u8)
}

extern "win64" fn yes() -> bool {
    true
}

/// An actor that looks around, and references that it can look at.
struct Scene {
    observer: Object,
    things: Object,
    process: Object,
    knowledge: Object,
    race: Object,
    _tables: [Object; 3],
}

impl Scene {
    fn new(game: &mut Game, things: usize) -> Self {
        // SAFETY: the signatures of the originals, or as much of them as the stand-ins use.
        unsafe {
            for address in [0x14000ab60, 0x14000ac90, 0x140023870] {
                game.replace(address, find as *const c_void);
            }
            game.replace(0x140e72d50, body as *const c_void);
            game.replace(0x140023f90, yes as *const c_void);
            game.replace(0x1403f74a0, yes as *const c_void);
            game.replace(0x140f1c740, of_second::<bool, { answer::IS_USED }> as *const c_void);
            game.replace(0x14040f6f0, of_first::<f32, { answer::DISTANCE }, 0> as *const c_void);
            game.replace(0x14040f620, of_first::<f32, { answer::DISTANCE }, 0> as *const c_void);
            game.replace(0x14008a430, nothing as *const c_void);
            game.replace(0x140db86e0, of_first::<bool, { answer::MOVES }, 0> as *const c_void);
            game.replace(0x140daa460, of_second::<bool, { answer::IN_VIEW }> as *const c_void);
            game.replace(0x140daa4c0, of_second::<bool, { answer::UNOBSTRUCTED }> as *const c_void);
            game.replace(0x140daa580, of_second::<i32, { answer::LEVEL }> as *const c_void);
            game.replace(0x140e2a230, own_target as *const c_void);
        }
        let tables = [0x800, 0x200, 0x40].map(Object::new);
        let [functions, state, keywords] = &tables;
        for offset in (0..0x800).step_by(8) {
            functions.set(offset, nothing as *const () as usize);
        }
        // The model itself, of which the game only wants to know whether there is one.
        functions.set(0x460, of_first::<usize, { answer::HAS_MODEL }, 0> as *const () as usize);
        functions.set(0x600, of_first::<bool, { answer::IS_DEAD }, 0> as *const () as usize);
        state.set(0x120, of_first::<u32, { answer::RESTS }, STATE> as *const () as usize);
        keywords.set(8, of_first::<bool, { answer::IS_DOG }, KEYWORDS> as *const () as usize);

        let [observer, race, process, knowledge] = [SIZE, 0x200, 0x100, 0x600].map(Object::new);
        let things = Object::new(SIZE * things);
        let count = size_of_val(&*things.0) / SIZE;
        for (object, start) in (0..count).map(|index| (&things, index * SIZE)).chain([(&observer, 0)]) {
            object.set(start, functions.address());
            object.set(start + 0x20, functions.address());
            object.set(start + USERS, 5u32);
            object.set(start + 0x1a, SOMEBODY);
            object.set(start + HANDLE, (start / SIZE) as u32 + 1);
            object.set(start + STATE, state.address());
            object.set(start + KEYWORDS, keywords.address());
        }
        observer.set(PROCESS, process.address());
        observer.set(0x418, race.address());
        process.set(0, observer.address());
        process.set(0x10, knowledge.address());
        // The keyword of dogs, which nobody looks at.
        set_global(game, 0x145a013e0, race.address());
        REFERENCES.store(things.address(), Ordering::Relaxed);
        Self { observer, things, process, knowledge, race, _tables: tables }
    }

    /// Says who the player is: 0 for the observer, and otherwise the number of one of the references.
    fn set_player(&self, game: &Game, player: Option<usize>) {
        let player = player.map_or(0, |player| {
            player.checked_sub(1).map_or(self.observer.address(), |index| self.things.address() + index * SIZE)
        });
        set_global(game, 0x1459d6fd0, player);
        set_global(game, 0x145aa4388, player);
    }
}

fn sizes() -> impl Strategy<Value = BodySize> {
    select(vec![BodySize::Small, BodySize::Medium, BodySize::Large, BodySize::VeryLarge])
}

prop_compose! {
    fn observer()(
        position in prop::array::uniform3(-500.0f32..500.0),
        heading in 0.0f32..6.3,
        size in sizes(),
        [is_dog, is_moving, rests] in prop::array::uniform3(prop::bool::weighted(0.3)),
        is_player in prop::bool::weighted(0.15),
        talks_with_player in prop::bool::weighted(0.2),
        from_player in prop_oneof![4 => Just(None), 4 => (0.0f32..3000.0).prop_map(Some), 1 => Just(Some(-1.0))],
    ) -> Observer {
        let position = position.into();
        Observer { position, heading, size, is_dog, is_player, is_moving, rests, talks_with_player, from_player }
    }
}

prop_compose! {
    fn candidate(asks_for_sight: bool)(
        way in prop_oneof![9 => prop::array::uniform3(-300.0f32..300.0), 1 => Just([0.0, 0.0, 50.0])],
        distance in prop_oneof![Just(0.0f32), 0.0f32..150.0, 0.0f32..500.0, 0.0f32..4000.0],
        is_visible in prop::bool::weighted(0.95),
        [is_used, is_followed] in prop::array::uniform2(prop::bool::weighted(0.1)),
        is_target in prop::bool::weighted(0.3),
        is_actor in prop::bool::weighted(0.8),
        is_player in prop::bool::weighted(0.3),
        rests in prop::bool::weighted(0.3),
        [in_view, unobstructed, is_detected] in prop::array::uniform3(prop::bool::weighted(0.7)),
    ) -> Candidate {
        let sight = asks_for_sight.then_some(Sight { in_view, unobstructed, is_detected });
        Candidate {
            position: way.into(),
            distance_squared: distance * distance,
            is_visible,
            is_used,
            is_target,
            is_followed,
            actor: is_actor.then_some(Person { is_player, rests, sight }),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_heads_turn(
        seed: u32,
        observer in observer(),
        candidate in any::<bool>().prop_flat_map(candidate),
        is_disabled: bool,
    ) {
        const DISABLED: u32 = 1 << 11;

        let mut game = game();
        let settings: HeadTracking = game.settings(seed);
        let position = observer.position + candidate.position;
        let person = candidate.actor.map(|person| Person { is_player: person.is_player && !observer.is_player, ..person });
        let candidate = Candidate { position, actor: person, ..candidate };

        let scene = Scene::new(&mut game, 1);
        let Scene { observer: theirs, things, knowledge, race, .. } = &scene;
        let player = if observer.is_player { Some(0) } else { person.filter(|person| person.is_player).map(|_| 1) };
        scene.set_player(&game, player);
        let body = Object::new(0x400);
        body.set(0x37c, observer.from_player.unwrap_or_default());
        theirs.set(answer::BODY, if observer.from_player.is_some() { body.address() } else { 0 });
        theirs.set(0xc8, observer.heading);
        theirs.set(0xd0, observer.position);
        theirs.set(0x440, u32::from(observer.talks_with_player) << 3);
        theirs.set(answer::MOVES, observer.is_moving);
        theirs.set(answer::RESTS, u32::from(observer.rests));
        theirs.set(answer::IS_DOG, observer.is_dog);
        race.set(0x1ac, observer.size as u32);

        things.set(0xd0, candidate.position);
        things.set(answer::DISTANCE, candidate.distance_squared);
        things.set(0x10, if !candidate.is_visible && is_disabled { DISABLED } else { 0 });
        things.set(answer::HAS_MODEL, usize::from(candidate.is_visible || is_disabled));
        things.set(answer::IS_USED, candidate.is_used);
        let handle = |is_there: bool| u32::from(is_there);
        knowledge.set(0x234, handle(candidate.is_target));
        knowledge.set(0x24c, candidate.is_target);
        knowledge.set(0x270, handle(candidate.is_followed));
        things.set(0x1a, if person.is_some() { SOMEBODY } else { 0x40 });
        let sight = person.and_then(|person| person.sight);
        if let Some(person) = person {
            things.set(answer::RESTS, u32::from(person.rests));
        }
        if let Some(Sight { in_view, unobstructed, is_detected }) = sight {
            things.set(answer::IN_VIEW, in_view);
            things.set(answer::UNOBSTRUCTED, unobstructed);
            things.set(answer::LEVEL, i32::from(is_detected));
        }

        // SAFETY: the signature of `Actor::CanHeadTrack`.
        let original = unsafe {
            let function: unsafe extern "win64" fn(usize, usize, bool) -> bool = game.function(0x140db62f0);
            function(theirs.address(), things.address(), sight.is_some())
        };
        prop_assert_eq!(settings.can_look_at(&observer, &candidate), original);
    }
}

/// Somebody or something that could be looked at, and whether the observer can turn to it.
type Seen = (bool, Interest);

fn seen(is_actor: bool) -> impl Strategy<Value = Seen> {
    let distance = prop_oneof![0.0f32..1000.0, 0.0f32..3000.0, Just(300.0f32)];
    (prop::bool::weighted(0.8), distance, any::<[bool; 3]>()).prop_map(
        move |(can_turn, distance, [in_view, is_dead, is_own_target])| {
            (can_turn, Interest { distance, is_actor, in_view: in_view || !is_actor, is_dead, is_own_target })
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_one_is_worth_most(
        seed: u32,
        moves: bool,
        player in prop::option::of(seen(true)),
        actors in vec(seen(true), 0..6),
        others in vec(seen(false), 0..6),
        own_target in 0u32..14,
    ) {
        let mut game = game();
        let settings: HeadTracking = game.settings(seed);
        let has_player = player.is_some();
        let mut all: Vec<Seen> = player.into_iter().chain(actors.iter().copied()).chain(others.iter().copied()).collect();
        for (index, (_, interest)) in all.iter_mut().enumerate() {
            interest.is_own_target = own_target == index as u32 + 1;
        }

        let scene = Scene::new(&mut game, all.len().max(1));
        scene.set_player(&game, has_player.then_some(1));
        scene.observer.set(answer::MOVES, moves);
        scene.observer.set(answer::OWN_TARGET, if own_target as usize <= all.len() { own_target } else { 0 });
        for (index, (can_turn, interest)) in all.iter().enumerate() {
            let start = index * SIZE;
            scene.things.set(start + 0x1a, if interest.is_actor { SOMEBODY } else { 0x40 });
            scene.things.set(start + answer::CAN_BE_SEEN, *can_turn);
            scene.things.set(start + answer::DISTANCE, interest.distance);
            scene.things.set(start + answer::IN_VIEW, interest.in_view);
            scene.things.set(start + answer::IS_DEAD, interest.is_dead);
        }
        let worth = |interest: Interest| settings.worth(moves, interest);
        for (index, (_, interest)) in all.iter().enumerate() {
            // SAFETY: the signature of `Actor::ComputeTargetDesirability`.
            let original = unsafe {
                let function: unsafe extern "win64" fn(usize, usize) -> f32 = game.function(0x140dc1460);
                function(scene.observer.address(), scene.things.address() + index * SIZE)
            };
            // The caller doubles it for things.
            assert_same!(worth(*interest), if interest.is_actor { original } else { original * 2.0 });
        }

        let first_actor = usize::from(has_player);
        let first_other = first_actor + actors.len();
        let handles = Object::new(4 * actors.len().max(1));
        for index in 0..actors.len() {
            handles.set(4 * index, (first_actor + index) as u32 + 1);
        }
        let lists = Object::new(0x60);
        lists.set(0x40, handles.address());
        lists.set(0x50, actors.len() as u32);
        set_global(&game, 0x1458cee98, lists.address());
        let table = Object::new(16 * others.len().max(1));
        for index in 0..others.len() {
            table.set(16 * index, [index as u32, (first_other + index) as u32 + 1, 1, 0]);
        }
        let loaded = Object::new(0x300);
        loaded.set(0x230 + 0x14, others.len() as u32);
        loaded.set(0x230 + 0x30, if others.is_empty() { 0 } else { table.address() });
        set_global(&game, 0x1459d64c8, loaded.address());

        let can_look = of_second::<bool, { answer::CAN_BE_SEEN }> as *const c_void;
        let mut best = 0usize;
        // SAFETY: the signatures of `Actor::CanHeadTrack`, without its last argument, and of
        // `GetBestDefaultHeadTrackTarget`.
        unsafe {
            game.with_replaced(0x140db62f0, can_look, |game| {
                let function: unsafe extern "win64" fn(usize, &mut usize) = game.function(0x140dc2180);
                function(scene.observer.address(), &mut best);
            });
        }
        let best = best.checked_sub(scene.things.address()).map(|distance| distance / SIZE);
        let candidates = all.iter().enumerate().filter(|(_, (can_turn, _))| *can_turn);
        prop_assert_eq!(best_target(candidates.map(|(index, (_, interest))| (index, worth(*interest)))), best);
        prop_assert_eq!(scene.process.get::<usize>(0), scene.observer.address());
    }
}

/// The names that the stand-ins below give to parts of a body, in the order of the game's numbers, which begin with 1.
const PART_NAMES: [&str; 3] = ["test torso", "test head", "test eye"];

/// Stands in for `BGSBodyPartData::GetBodyPart`. Here the data is a list of parts of 16 bytes: the name of the part, and
/// the name of the point to aim at.
extern "win64" fn body_part(data: usize, part: usize) -> usize {
    data + (part - 1) * 16
}

/// Stands in for the function that finds a part of a model by its name. Here the model is a list of parts.
extern "win64" fn model_part(model: *const usize, name: *const usize) -> usize {
    // SAFETY: the game gives the name of one of the parts above, and the model of the test.
    unsafe {
        let name = name_at(name);
        let index = PART_NAMES.iter().position(|part| *name == **part).unwrap();
        model.add(index).read()
    }
}

/// Stands in for the function that gives the place of the camera, which here lies in the camera.
extern "win64" fn camera_place(camera: *const Vec3, place: *mut Vec3) -> bool {
    // SAFETY: the camera of the test, and the place for the result.
    unsafe { *place = *camera };
    true
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_point_is_looked_at(
        seed: u32,
        parts in prop::array::uniform3(prop::option::of(prop::array::uniform3(-500.0f32..500.0))),
        position in prop::array::uniform3(-500.0f32..500.0),
        height in 0.0f32..200.0,
        camera in prop::array::uniform3(-500.0f32..500.0),
        is_first_person: bool,
    ) {
        const HEIGHT: usize = answer::DISTANCE;
        const MODEL: usize = answer::HAS_MODEL;

        let mut game = game();
        let settings: FirstPersonPlace = game.settings(seed);
        let scene = Scene::new(&mut game, 1);
        // SAFETY: the signatures of the originals, as far as the stand-ins use them.
        unsafe {
            game.replace(0x14055f600, body_part as *const c_void);
            game.replace(0x141c93980, model_part as *const c_void);
            game.replace(0x140d866a0, of_first::<f32, HEIGHT, 0> as *const c_void);
            game.replace(0x141249d70, camera_place as *const c_void);
        }
        let parts = parts.map(|part| part.map(Vec3::from));
        let nodes = parts.map(|part| {
            let node = Object::new(0x180);
            node.set(0xa0, part.unwrap_or_default());
            node
        });
        let model = Object::new(0x20);
        for (index, (part, node)) in parts.iter().zip(&nodes).enumerate() {
            model.set(8 * index, if part.is_some() { node.address() } else { 0 });
        }
        let data = Object::new(0x40);
        data.set(0, PART_NAMES.map(|name| [game_name(&game, name); 2]));
        set_global(&game, 0x1459da300, data.address());
        scene.set_player(&game, None);
        scene.observer.set(0xd0, position);
        scene.observer.set(HEIGHT, height);
        scene.observer.set(MODEL, model.address());
        scene.observer.set(PROCESS, 0usize);
        let camera_object = Object::new(0x10);
        camera_object.set(0, camera);
        set_global(&game, 0x1458ceb28, camera_object.address());

        let [torso, head, eyes] = parts;
        let parts = Parts { eyes, head, torso, position: position.into(), height };
        // The function for the player asks first whether they are in third person, which `nothing` denies.
        let (address, ours) = if is_first_person {
            (0x140eb5c30, settings.of(camera.into()))
        } else {
            (0x140d97fe0, parts.looked_at())
        };
        let mut original = Vec3::ZERO;
        // SAFETY: the signature of `GetLookingAtLocation`.
        unsafe { game.function::<unsafe extern "win64" fn(usize, &mut Vec3)>(address)(scene.observer.address(), &mut original) };
        prop_assert_eq!(ours, original);
    }
}
