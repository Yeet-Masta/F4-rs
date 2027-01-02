//! The map of places that people have.

use std::{ffi::c_void, ptr};

use f4_ai::combat::{
    area::{Crowd, LineOfFire, PlaceKeeper, Places, PlacesSettings, Purpose, Way},
    controller::{Class, Entry, FightSettings, Fighter, GroupId, Stance},
    events::{EventKind, Listener, PathState},
    shapes::{Body, CapsuleSizes},
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_world::{ActorKey, time::Clock};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    buffers::{Loading, Saving, prepare},
    names::{NEWEST, Names, actor, bits, cases, handle, position, read, written},
    stage::{Actor, Object, replaced, set_player},
};

const PEOPLE: u32 = 6;
const PLAYER: u32 = 1;

/// Somebody, as both sides know them.
#[derive(Clone, Debug)]
pub struct Person {
    pub is_there: bool,
    pub position: Vec3,
    pub radius: f32,
    pub width: f32,
    pub height: f32,
    pub float_height: f32,
    pub looking: f32,
    pub heading: f32,
    pub aim_heading: f32,
    pub eye_height: f32,
    /// How far they can strike anybody, and how far their weapons reach without and with their own size.
    pub attack_range: f32,
    pub weapon_range: f32,
    pub extents: f32,
    /// Whom they fight, by handles.
    pub enemies: u32,
    /// Whether they fight, and where they saw their target last. Nothing if they have no fighter.
    pub fight: Option<(bool, Option<Vec3>)>,
    /// What the gun does. From 3 on it is drawn.
    pub weapon_state: u32,
}

impl Person {
    pub fn new(random: &mut Random) -> Self {
        let mut size = |most: f32| random.between(0.0, most);
        let (radius, width, height) = (size(60.0), size(80.0), size(150.0));
        let (eye_height, attack_range, weapon_range, extents) = (size(140.0), size(1200.0), size(1200.0), size(60.0));
        Self {
            is_there: random.below(8) != 0,
            position: position(random, 500.0),
            radius,
            width,
            height,
            float_height: if random.below(4) == 0 { 30.0 } else { 0.0 },
            looking: random.between(-1.0, 1.0),
            heading: random.angle(),
            aim_heading: random.angle(),
            eye_height,
            attack_range,
            weapon_range,
            extents,
            enemies: 0,
            fight: (random.below(5) != 0).then(|| {
                let target = (random.below(5) != 0).then(|| position(random, 700.0));
                (random.below(5) != 0, target)
            }),
            weapon_state: random.below(6),
        }
    }
}

/// Where the test keeps what its stand-ins say, behind all that the game looks at.
mod note {
    pub const NUMBERS: usize = 0xd00;
    pub const ENEMIES: usize = 0xd40;
    pub const AIM: usize = 0x80;
}

mod stand_ins {
    use super::{Actor, note};

    /// What the test noted about somebody.
    ///
    /// # Safety
    ///
    /// `person` was made by [`super::Original::person`].
    unsafe fn number(person: usize, index: usize) -> f32 {
        // SAFETY: the caller vouches for it.
        unsafe { *at::<f32>(person + note::NUMBERS + index * 4) }
    }

    fn at<T>(address: usize) -> *mut T {
        std::ptr::with_exposed_provenance_mut(address)
    }

    macro_rules! numbers {
        ($($name:ident: $index:literal)*) => {$(
            pub unsafe extern "win64" fn $name(person: usize) -> f32 {
                // SAFETY: the game passes somebody of the test.
                unsafe { number(person, $index) }
            }
        )*};
    }
    numbers!(radius: 0 width: 1 height: 2 float_height: 3 looking: 4 heading: 5 aim_heading: 6 attack_range: 8);

    /// The game asks the part of somebody that has their state.
    pub unsafe extern "win64" fn eye_height(state: usize) -> f32 {
        // SAFETY: as above.
        unsafe { number(state - 0x128, 7) }
    }
    pub unsafe extern "win64" fn are_fighting(person: usize, other: usize) -> bool {
        // SAFETY: as above, and everybody has a handle.
        unsafe { *at::<u32>(person + note::ENEMIES) >> (*at::<u32>(other + 0x28) >> 11) & 1 != 0 }
    }
    pub unsafe extern "win64" fn is_fighting(controller: usize) -> bool {
        // SAFETY: a controller of the test.
        unsafe { *at::<bool>(controller + note::AIM + 0x10) }
    }
    pub unsafe extern "win64" fn visible_place(state: usize, place: *mut [f32; 3]) -> bool {
        // SAFETY: as above. What the controller has as its state is the controller.
        unsafe {
            let is_known = *at::<bool>(state + note::AIM + 0x11);
            if is_known {
                *place = *at::<[f32; 3]>(state + note::AIM);
            }
            is_known
        }
    }
    pub extern "win64" fn form_by_id(id: u32) -> usize {
        let _ = size_of::<Actor>();
        super::form_by_id(id)
    }
    pub extern "win64" fn cast(object: usize) -> usize {
        object
    }
}

/// The form with a number, which the game asks for when it reads a save.
fn form_by_id(id: u32) -> usize {
    const HANDLES: usize = 0x1_438c_d030;
    let Some(handle @ 1..0x40) = id.checked_sub(super::names::FORMS) else { return 0 };
    // SAFETY: the game's list of handles, where everybody of a test has an entry.
    let (flags, object) = unsafe { *ptr::with_exposed_provenance::<(u32, usize)>(HANDLES + handle as usize * 16) };
    if flags >> 26 & 1 != 0 { object - 0x20 } else { 0 }
}

/// Lets the game work with people of the test.
///
/// # Safety
///
/// As for [`Game::with_replaced`]. Everybody was made by [`Original::person`].
pub unsafe fn with_people<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    let functions: [(usize, *const c_void); 13] = [
        (0x1_411f_8e20, theirs::child as _),
        (0x1_40d8_64d0, stand_ins::radius as _),
        (0x1_40d8_6590, stand_ins::width as _),
        (0x1_40d8_6a10, stand_ins::height as _),
        (0x1_40d8_6820, stand_ins::float_height as _),
        (0x1_40d9_8240, stand_ins::looking as _),
        (0x1_40db_6ec0, stand_ins::aim_heading as _),
        (0x1_40df_f960, stand_ins::are_fighting as _),
        (0x1_410b_82a0, stand_ins::attack_range as _),
        (0x1_4089_e230, stand_ins::is_fighting as _),
        (0x1_4108_d250, stand_ins::visible_place as _),
        (0x1_4015_2c90, stand_ins::form_by_id as _),
        (0x1_4293_6c62, stand_ins::cast as _),
    ];
    let pointer = ptr::from_ref(&*game);
    // SAFETY: the signatures are those of what each replaces. Nobody changes the game while it runs.
    unsafe { replaced(game, &functions, || action(&*pointer)) }
}

/// The game's map, and people for it.
pub struct Original {
    map: Object,
    people: Vec<Somebody>,
}

/// Somebody of the game with what the game looks at.
pub struct Somebody {
    actor: Actor,
    _others: [Object; 2],
    _table: Box<[*const c_void; 0x20]>,
}

impl Somebody {
    pub fn address(&self) -> usize {
        self.actor.address()
    }
}

impl Original {
    pub fn person(game: &Game, handle: u32, person: &Person) -> Somebody {
        let mut actor = Actor::new(game, handle);
        actor.place(person.position);
        actor.functions[0x638 / 8] = stand_ins::heading as *const c_void;
        let mut table = Box::new([ptr::null(); 0x20]);
        table[0x80 / 8] = stand_ins::eye_height as *const c_void;
        actor.actor.set(0x128, table.as_ptr());
        actor.actor.set(0x134, person.weapon_state << 1);
        let Person {
            radius, width, height, float_height, looking, heading, aim_heading, eye_height, attack_range, ..
        } = *person;
        let numbers = [radius, width, height, float_height, looking, heading, aim_heading, eye_height, attack_range];
        actor.actor.set(note::NUMBERS, numbers);
        actor.actor.set(note::ENEMIES, person.enemies);
        let (mut controller, mut weapons) = (Object::new(0x190), Object::new(0x200));
        if let Some((is_fighting, target)) = person.fight {
            weapons.set(0x1b0, person.weapon_range);
            weapons.set(0x1bc, person.extents);
            controller.set(0x48, controller.address());
            controller.set(0x50, weapons.address());
            controller.set(note::AIM, target.unwrap_or_default().to_array());
            controller.set(note::AIM + 0x10, [is_fighting, target.is_some()]);
            actor.actor.set(0x328, controller.address());
        }
        if !person.is_there {
            actor.vanish(game);
        }
        Somebody { actor, _others: [controller, weapons], _table: table }
    }

    fn new(game: &Game, people: &[Person]) -> Self {
        let map = Object::new(0x40);
        // SAFETY: the constructor of `CombatPositionMap`, which also notes where the map is.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_408b_f9a0)(map.address()) };
        let people: Vec<_> = (1..).zip(people).map(|(handle, person)| Self::person(game, handle, person)).collect();
        set_player(game, people[PLAYER as usize - 1].address());
        Self { map, people }
    }

    fn address(&self, handle: u32) -> usize {
        self.people[handle as usize - 1].address()
    }

    fn take(&self, game: &Game, who: u32, purpose: Purpose, at: Vec3) {
        type Take = unsafe extern "win64" fn(usize, usize, &[f32; 3], u32);
        // SAFETY: `ReservePosition`.
        unsafe {
            game.function::<Take>(0x1_408c_0760)(self.map.address(), self.address(who), &at.to_array(), purpose as u32);
        }
    }

    fn of(&self, game: &Game, who: u32, purpose: Purpose) -> Option<[f32; 3]> {
        type Of = unsafe extern "win64" fn(usize, usize, &mut [f32; 3], u32) -> bool;
        let mut place = [0.0; 3];
        // SAFETY: `GetReservedPosition`.
        unsafe { game.function::<Of>(0x1_408c_0660)(self.map.address(), self.address(who), &mut place, purpose as u32) }
            .then_some(place)
    }
}

/// People and the settings of the capsules around them.
pub struct World {
    pub people: Vec<Person>,
}

impl World {
    pub fn new(random: &mut Random) -> Self {
        let mut people: Vec<_> = (0..PEOPLE).map(|_| Person::new(random)).collect();
        for who in 1..=PEOPLE {
            for other in who + 1..=PEOPLE {
                if random.below(4) == 0 {
                    people[who as usize - 1].enemies |= 1 << other;
                    people[other as usize - 1].enemies |= 1 << who;
                }
            }
        }
        Self { people }
    }

    fn person(&self, actor: ActorKey) -> &Person {
        &self.people[handle(actor) as usize - 1]
    }
}

impl Crowd for World {
    fn is_there(&self, actor: ActorKey) -> bool {
        self.person(actor).is_there
    }
    fn are_fighting(&self, actor: ActorKey, other: ActorKey) -> bool {
        self.person(actor).enemies >> handle(other) & 1 != 0
    }
    fn body(&self, actor: ActorKey) -> Body {
        let person = self.person(actor);
        let mut facing = Vec3::ZERO;
        // SAFETY: `CombatUtilities::CalculateHeadingVector`, which only works with numbers. The game is loaded.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(f32, f32, &mut Vec3)>(0x1_410b_7880)(
                person.heading,
                person.looking,
                &mut facing,
            );
        }
        Body {
            feet: person.position,
            // Nobody leans out at a place where they are not.
            leaning_head: Some(Vec3::splat(1.0e6)),
            facing,
            radius: person.radius,
            height: person.height,
            is_floating: person.float_height > 0.0,
        }
    }
    fn width(&self, actor: ActorKey) -> f32 {
        self.person(actor).width
    }
    fn line_of_fire(&self, actor: ActorKey) -> LineOfFire {
        let person = self.person(actor);
        let is_player = handle(actor) == PLAYER;
        let weapons = match person.fight {
            Some((true, _)) => person.weapon_range - person.extents,
            _ => 0.0,
        };
        let crosshair = (is_player && person.weapon_state >= 3).then_some(CROSSHAIR);
        LineOfFire {
            range: if is_player { person.attack_range } else { weapons },
            eye_height: person.eye_height,
            target: crosshair.or(person.fight.and_then(|(_, target)| target)),
        }
    }
    fn aim_heading(&self, actor: ActorKey) -> f32 {
        self.person(actor).aim_heading
    }
}

/// Where the player aims.
const CROSSHAIR: Vec3 = Vec3::new(40.0, -260.0, 30.0);

const PURPOSES: [Purpose; 2] = [Purpose::Main, Purpose::PartOfWay];

/// Somebody takes places, or gives them up.
fn fill(
    ours: &mut Places,
    theirs: &mut Original,
    world: &World,
    settings: &PlacesSettings,
    game: &Game,
    random: &mut Random,
) {
    type LeaveOne = unsafe extern "win64" fn(usize, usize, u32);
    type Leave = unsafe extern "win64" fn(usize, &u32, u32);
    /// Means all purposes.
    const ALL: u32 = 2;

    theirs.people[PLAYER as usize - 1].actor.actor.set(0x720, CROSSHAIR.to_array());
    for _ in 0..random.below(14) {
        let who = 1 + random.below(PEOPLE);
        let purpose = PURPOSES[random.below(2) as usize];
        let at = position(random, 500.0);
        let map = theirs.map.address();
        match random.below(6) {
            0 => {
                ours.leave(actor(who), purpose);
                // SAFETY: `UnreservePosition` for somebody. Who is gone has no handle there.
                unsafe {
                    if world.people[who as usize - 1].is_there {
                        game.function::<LeaveOne>(0x1_408c_0890)(map, theirs.address(who), purpose as u32);
                    } else {
                        game.function::<Leave>(0x1_408c_08d0)(map, &who, purpose as u32);
                    }
                }
            }
            1 => {
                ours.leave_all(actor(who));
                // SAFETY: the same for a handle.
                unsafe { game.function::<Leave>(0x1_408c_08d0)(map, &who, ALL) };
            }
            _ => {
                ours.take(actor(who), purpose, at, world.people[who as usize - 1].radius, settings);
                theirs.take(game, who, purpose, at);
            }
        }
    }
}

proptest! {
    #![proptest_config(cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn nobody_goes_where_somebody_is(seed: u32) {
        type CheckHandle = unsafe extern "win64" fn(usize, &u32, f32, &[f32; 3]) -> bool;
        type Check = unsafe extern "win64" fn(usize, usize, &[f32; 3]) -> bool;
        type Arc = unsafe extern "win64" fn(usize, usize, &[f32; 3], f32, &mut f32, &mut f32);

        let mut game = game();
        let mut random = Random::new(seed);
        let (settings, sizes): (PlacesSettings, CapsuleSizes) = (game.settings(0), game.settings(0));
        let world = World::new(&mut random);
        let (mut ours, mut theirs) = (Places::default(), Original::new(&game, &world.people));
        // SAFETY: what the test does in there, it does with its own people.
        unsafe { with_people(&mut game, |game| fill(&mut ours, &mut theirs, &world, &settings, game, &mut random)) };

        let who = 1 + random.below(PEOPLE);
        let (at, radius) = (position(&mut random, 500.0), random.between(0.0, 60.0));
        let target = position(&mut random, 500.0);
        let distance = random.between(20.0, 600.0);
        let (map, person) = (theirs.map.address(), theirs.address(who));
        // SAFETY: CheckPosition for a handle, and for somebody; CheckAllyLOF, CheckLOF and CalculateUnreservedArc.
        let (facts, arc, places) = unsafe {
            with_people(&mut game, |game| {
                let (mut left, mut right) = (0.0, 0.0);
                game.function::<Arc>(0x1_408c_0ab0)(map, person, &target.to_array(), distance, &mut left, &mut right);
                let places = (1..=PEOPLE).flat_map(|who| PURPOSES.map(|purpose| theirs.of(game, who, purpose)));
                (
                    [
                        game.function::<CheckHandle>(0x1_408b_fc40)(map, &who, radius, &at.to_array()),
                        game.function::<Check>(0x1_408b_fa20)(map, person, &at.to_array()),
                        game.function::<Check>(0x1_408c_0200)(map, person, &at.to_array()),
                        game.function::<Check>(0x1_408b_fe00)(map, person, &at.to_array()),
                    ],
                    [left, right],
                    places.collect::<Vec<_>>(),
                )
            })
        };
        let me = actor(who);
        prop_assert_eq!(facts, [
            ours.is_empty(me, radius, at, &settings),
            ours.is_free(me, at, &world, &settings),
            ours.is_out_of_fire(me, at, &world, &settings, &sizes),
            ours.is_good_to_shoot(me, at, &world, &settings, &sizes),
        ]);
        let free = ours.free_arc(me, target, distance, &world, &settings);
        prop_assert_eq!(bits([free.left, free.right]), bits(arc), "{:?} {:?}", free, arc);
        for (who, place) in (1..=PEOPLE).flat_map(|who| PURPOSES.map(|purpose| (who, purpose))).zip(places) {
            // Who is gone has no handle, so the game does not find what they had.
            if world.people[who.0 as usize - 1].is_there {
                prop_assert_eq!(ours.of(actor(who.0), who.1).map(|it| it.to_array()), place);
            }
        }
    }
}

proptest! {
    #![proptest_config(cases(300))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_in_saves(seed: u32) {
        type Move = unsafe extern "win64" fn(usize, &mut c_void);

        let mut game = game();
        prepare(&mut game);
        let mut random = Random::new(seed);
        let settings: PlacesSettings = game.settings(0);
        let world = World::new(&mut random);
        let (mut ours, mut theirs) = (Places::default(), Original::new(&game, &world.people));
        // SAFETY: as above.
        unsafe { with_people(&mut game, |game| fill(&mut ours, &mut theirs, &world, &settings, game, &mut random)) };
        let gone = (1..).zip(&world.people).filter(|(_, person)| !person.is_there).map(|(handle, _)| handle).collect();
        let names = Names { gone };

        let (mut saving, mut again) = (Saving::new(), Saving::new());
        let data = written(|writer| ours.save(&names, writer));
        let mut loading = Loading::new(&data, NEWEST);
        let other = Object::new(0x40);
        // SAFETY: SaveGame for the map of the game; then LoadGame for an empty one, which reads ours, and SaveGame.
        unsafe {
            with_people(&mut game, |game| {
                game.function::<Move>(0x1_408c_1650)(theirs.map.address(), &mut *(&raw mut saving).cast());
                game.function::<unsafe extern "win64" fn(usize)>(0x1_408b_f9a0)(other.address());
                game.function::<Move>(0x1_408c_1790)(other.address(), &mut *(&raw mut loading).cast());
                game.function::<Move>(0x1_408c_1650)(other.address(), &mut *(&raw mut again).cast());
            });
        }
        prop_assert_eq!(loading.position as usize, data.len());
        let from_game = read(saving.written(), |reader| Places::load(&names, reader));
        let back = read(&data, |reader| Places::load(&names, reader));
        let from_ours = read(again.written(), |reader| Places::load(&names, reader));
        prop_assert_eq!(&from_game, &back);
        prop_assert_eq!(&from_ours, &back);
        prop_assert_eq!(saving.written().len(), data.len());
    }

    /// Somebody takes a way, which the map hears of.
    #[test]
    #[ignore = "needs the game's executable"]
    fn places_follow_ways(seed: u32) {
        use PathState::{Building, Built, Completed, Failed, Following, None, Paused, Queued, Requeuing, Retrying};
        const STATES: [PathState; 10] =
            [None, Building, Following, Retrying, Paused, Completed, Failed, Queued, Built, Requeuing];

        let mut game = game();
        let mut random = Random::new(seed);
        let settings: PlacesSettings = game.settings(0);
        let world = World { people: (0..PEOPLE).map(|_| Person { is_there: true, ..Person::new(&mut random) }).collect() };
        let (mut ours, mut theirs) = (Places::default(), Original::new(&game, &world.people));
        let who = 1 + random.below(PEOPLE);
        let [from, to] = [(); 2].map(|()| random.below(STATES.len() as u32) as usize);
        let way = Way {
            from: STATES[from],
            to: STATES[to],
            destination: (random.below(4) != 0).then(|| position(&mut random, 500.0)),
            is_part: random.below(2) == 0,
            lacks_part: random.below(2) == 0,
            is_animated: random.below(3) == 0,
        };
        let path = theirs::Path::new(&game, &way, random.below(4) == 0);
        let event = [theirs.address(who), path.object.address(), from | to << 32];
        // SAFETY: as above, and `ProcessEvent` for a way of the test. It asks the tracker for nothing.
        let places = unsafe {
            with_people(&mut game, |game| {
                fill(&mut ours, &mut theirs, &world, &settings, game, &mut random);
                theirs::hear(game, &event);
                PURPOSES.map(|purpose| theirs.of(game, who, purpose))
            })
        };
        let person = &world.people[who as usize - 1];
        let way = Way { is_part: way.is_part && path.has_request, ..way };
        ours.follow_way(actor(who), &way, person.position, person.radius, &settings);
        prop_assert_eq!(PURPOSES.map(|purpose| ours.of(actor(who), purpose).map(|it| it.to_array())), places);
    }
}

proptest! {
    #![proptest_config(cases(300))]

    /// What somebody has from the beginning of a fight to its end.
    #[test]
    #[ignore = "needs the game's executable"]
    fn fighters_have_a_place_while_they_fight(seed: u32, rounds in 0_usize..3) {
        type Begin = unsafe extern "win64" fn(usize, usize);
        type Move = unsafe extern "win64" fn(usize, &mut c_void);
        type Hear = unsafe extern "win64" fn(&[usize; 2], *const u8);

        /// Somebody moves to a place.
        #[repr(C)]
        struct Moved(usize, [f32; 3]);

        let mut game = game();
        prepare(&mut game);
        let mut random = Random::new(seed);
        let settings: PlacesSettings = game.settings(0);
        let mut world = World::new(&mut random);
        let who = 1 + random.below(PEOPLE);
        let me = &mut world.people[who as usize - 1];
        me.is_there = true;
        me.fight.get_or_insert((true, None));
        let (here, radius) = (me.position, me.radius);
        let (mut ours, mut theirs) = (Places::default(), Original::new(&game, &world.people));
        let mut fighter = Fighter::new(
            actor(who), GroupId(1), Entry { stance: Stance::Normal, is_ignoring_combat: false, can_tunnel: false },
            &FightSettings::default(), &mut Random::new(1), Clock::default(),
        );
        let tracker = Object::new(0x18);
        let functions: [(usize, *const c_void); 2] =
            [(0x1_4087_a350, theirs::listen as _), (0x1_4087_ecd0, theirs::leave as _)];
        let names = Names { gone: vec![] };
        let pointer = ptr::from_mut(&mut *game);

        let keeper = PlaceKeeper::begin(&mut fighter, here, radius, &mut ours, &settings);
        // SAFETY: the signatures are those of what both replace. Then the constructor of `CombatPositionTracker`, what hears
        // of a movement, `SaveGame`, `LoadGame` and the destructor.
        unsafe {
            let same = |ours: &Places, theirs: &Original, game: &Game| {
                (1..=PEOPLE).flat_map(|who| PURPOSES.map(|purpose| (who, purpose))).all(|(who, purpose)| {
                    !world.people[who as usize - 1].is_there
                        || ours.of(actor(who), purpose).map(|it| it.to_array()) == theirs.of(game, who, purpose)
                })
            };
            with_people(&mut *pointer, |_| replaced(&mut *pointer, &functions, || {
                let game = &*pointer;
                theirs::HEARD.set(0);
                let controller = *ptr::with_exposed_provenance_mut::<usize>(theirs.address(who) + 0x328);
                *ptr::with_exposed_provenance_mut::<u32>(controller + 0x68) = who;
                game.function::<Begin>(0x1_408c_1d10)(tracker.address(), controller);
                prop_assert!(same(&ours, &theirs, game));
                prop_assert_eq!(theirs::HEARD.get(), 2);

                fill(&mut ours, &mut theirs, &world, &settings, game, &mut random);
                for _ in 0..rounds {
                    let to = position(&mut random, 500.0);
                    ours.take(actor(who), Purpose::Main, to, radius, &settings);
                    let event = Moved(theirs.address(who), to.to_array());
                    let delegate = [tracker.address(), u32::MAX as usize];
                    game.function::<Hear>(0x1_408c_28b0)(&delegate, ptr::from_ref(&event).cast());
                    prop_assert!(same(&ours, &theirs, game));
                }

                let data = written(|writer| keeper.save(&names, writer));
                let (mut saving, mut loading) = (Saving::new(), Loading::new(&data, NEWEST));
                game.function::<Move>(0x1_408c_2090)(tracker.address(), &mut *(&raw mut saving).cast());
                prop_assert_eq!(saving.written(), &*data);
                prop_assert_eq!(read(&data, |reader| PlaceKeeper::load(&names, reader)), keeper);
                let other = Object::new(0x18);
                theirs::HEARD.set(0);
                game.function::<Move>(0x1_408c_2110)(other.address(), &mut *(&raw mut loading).cast());
                prop_assert_eq!((other.get::<u32>(0x10), theirs::HEARD.get()), (who, 2));
                let class = game.function::<unsafe extern "win64" fn() -> u32>(0x1_408c_2210)();
                prop_assert_eq!(PlaceKeeper::class(), Class(class));

                let is_heard = |fighter: &Fighter| {
                    [EventKind::PathChanged, EventKind::Moved].map(|kind| fighter.listeners.listens(kind, Listener::Places))
                };
                prop_assert_eq!(is_heard(&fighter), [true; 2]);
                keeper.end(&mut fighter, &mut ours);
                prop_assert_eq!(is_heard(&fighter), [false; 2]);
                theirs::HEARD.set(2);
                game.function::<unsafe extern "win64" fn(usize)>(0x1_408c_1e20)(tracker.address());
                prop_assert!(same(&ours, &theirs, game));
                prop_assert_eq!(theirs::HEARD.get(), 0);
                Ok(())
            }))
        }?;
    }
}

/// A way as the game has it.
mod theirs {
    use super::{Game, Object, Way, c_void};

    pub struct Path {
        pub object: Object,
        pub has_request: bool,
        _request: Object,
        _table: Box<[*const c_void; 0x20]>,
    }

    /// Where the test notes what its stand-ins say.
    const NOTES: usize = 0x80;

    fn at<T>(address: usize) -> *mut T {
        std::ptr::with_exposed_provenance_mut(address)
    }

    unsafe extern "win64" fn class(path: usize) -> u32 {
        // SAFETY: a way of the test.
        unsafe { *at::<u32>(path + NOTES) }
    }
    unsafe extern "win64" fn request(path: usize) -> usize {
        // SAFETY: as above.
        unsafe { *at::<usize>(path + NOTES + 8) }
    }
    /// The part of a way that is a way of its own.
    pub unsafe extern "win64" fn child(path: usize) -> usize {
        // SAFETY: as above.
        unsafe { *at::<usize>(path + NOTES + 0x20) }
    }
    unsafe extern "win64" fn destination(path: usize, place: *mut [f32; 3]) -> bool {
        // SAFETY: as above, and the game gives room for a place.
        unsafe {
            *place = *at::<[f32; 3]>(path + NOTES + 0x10);
            *at::<bool>(path + NOTES + 0x1c)
        }
    }

    impl Path {
        pub fn new(game: &Game, way: &Way, lacks_request: bool) -> Self {
            const HAS_CHILD: u32 = 2;
            const IS_CHILD: u32 = 1 << 21;

            let mut table = Box::new([std::ptr::null(); 0x20]);
            table[0x10 / 8] = class as *const c_void;
            table[0x48 / 8] = destination as *const c_void;
            table[0x88 / 8] = request as *const c_void;
            let (mut object, mut request) = (Object::new(0x100), Object::new(0x168));
            object.set(0, table.as_ptr());
            // Either it should have no part, or it has it already.
            let has_part = !way.lacks_part && way.is_part;
            object.set(0x38, if way.lacks_part || has_part { HAS_CHILD } else { 0 });
            object.set(NOTES + 0x20, usize::from(has_part));
            request.set(0x144, if way.is_part { IS_CHILD } else { 0 });
            // SAFETY: `CombatAnimatedPath::GetClassType`.
            let animated = unsafe { game.function::<unsafe extern "win64" fn() -> u32>(0x1_4089_7fe0)() };
            object.set(NOTES, if way.is_animated { animated } else { 1 });
            object.set(NOTES + 8, if lacks_request { 0 } else { request.address() });
            object.set(NOTES + 0x10, way.destination.unwrap_or_default().to_array());
            object.set(NOTES + 0x1c, way.destination.is_some());
            Self { object, has_request: !lacks_request, _request: request, _table: table }
        }
    }

    thread_local! {
        /// To how many kinds of events the game's map listens.
        pub static HEARD: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    }

    pub extern "win64" fn listen(_: usize, _: u32, _: usize) {
        HEARD.set(HEARD.get() + 1);
    }
    pub extern "win64" fn leave(_: usize, _: u32, _: usize) {
        HEARD.set(HEARD.get() - 1);
    }

    /// Tells the game's map what happened to a way.
    ///
    /// # Safety
    ///
    /// `event` has somebody, a way, and its states.
    pub unsafe fn hear(game: &Game, event: &[usize; 3]) {
        let tracker = Object::new(0x18);
        // SAFETY: the caller vouches for the event.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, &[usize; 3])>(0x1_408c_1f10)(tracker.address(), event)
        };
    }
}
