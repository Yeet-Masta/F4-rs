//! Where hits came from, and which explosives are near.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_oracle::game::game;
use f4_ui::hud::{
    indicators::{Attackers, Blow, Car, Charge, Danger, Stance, Warning, find_explosives},
    modes::Mode,
    values::Fact,
    widgets::{ExplosiveKind, Explosives, Hits},
};
use glam::Vec3;

use super::{
    player::Replaced,
    things::{self, Thing, Things},
    world::{Address, Given, World, call, get, lock, memory, set},
};

extern "win64" fn nothing() {}

/// Where a `TESHitEvent` here has who was hit and who did it, for the functions that ask for them.
const TARGET: usize = 0x180;
const CAUSE: usize = 0x188;

extern "win64" fn part_of<const PLACE: usize>(event: Address) -> Address {
    get(event, PLACE)
}

/// `NiCamera::WorldPtToScreenPt`, for a camera that sees all that is east of the player.
extern "win64" fn is_on_screen(_: Address, place: *const Vec3, _: *mut f32, _: *mut f32, _: f32) -> bool {
    // SAFETY: the game gives a place.
    sees(unsafe { *place })
}

fn sees(place: Vec3) -> bool {
    place.x > 0.0
}

/// Modes in which nothing of this is shown, and those in which it is.
const MODES: [&[Mode]; 2] = [&[Mode::Pipboy], &[Mode::IronSights]];

fn position(random: &mut Random, size: f32) -> Vec3 {
    let mut number = |size: f32| random.signed_unit() * size;
    Vec3::new(number(size), number(size), number(300.0))
}

/// Moves the player in both games.
fn move_player(random: &mut Random, player: Address) -> Stance {
    let stance = Stance { position: position(random, 500.0), heading: random.angle() };
    set(player, 0xd0, stance.position.to_array());
    set(player, 0xc8, stance.heading);
    stance
}

#[test]
#[ignore = "needs the game's executable"]
fn arrows_show_the_same_hits() {
    let mut game = game();
    let _things = things::stand_ins(&mut game);
    // SAFETY: the signatures, as far as arguments are looked at.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4043_4510, part_of::<TARGET> as *const c_void),
                (0x1_4043_4560, part_of::<CAUSE> as *const c_void),
                // `Main::WorldRootCamera`
                (0x1_40d3_c6b0, nothing as *const c_void),
                (0x1_41ba_d780, is_on_screen as *const c_void),
                // Nobody listens to the value.
                (0x1_40a2_9f10, nothing as *const c_void),
            ],
        )
    };
    let world = World::new(Given::default());
    let (mut random, mut counts) = (Random::new(21), [0; 3]);
    for round in 0..400_u32 {
        let warning: Warning = game.settings(0);
        // How long an arrow stays, in the one setting that there is. Often that is just when a frame comes.
        let times = [0, 16, 33, 66, 400, 433, 800];
        let hit_time = if round % 2 == 0 { warning.hit_time } else { times[random.below(7) as usize] };
        // SAFETY: the value of `uDirectionalHitIndicatorLifespan`.
        unsafe { *game.global::<u32>(0x1_4376_0738) = hit_time };
        let warning = Warning { hit_time, ..warning };

        let mut things = Things::new();
        let model = memory(0x80);
        let people: Vec<Thing> = (0..5).map(|_| things.add(position(&mut random, 900.0))).collect();
        people.iter().skip(1).for_each(|person| person.become_actor(false, false, true, false));
        let mut is_there = [true; 5];
        let (mut attackers, mut fact) = (Attackers::default(), Fact::<Hits>::default());
        let mut milliseconds = u64::from(random.below(5_000));
        for _ in 0..60 {
            let modes = MODES[usize::from(random.below(12) > 0)];
            set(model, 0x74, modes == MODES[1]);
            milliseconds += [0, 16, 33, 400][random.below(4) as usize];
            world.set_time(milliseconds, 0.0);
            let stance = move_player(&mut random, world.player);
            for _ in 0..random.below(4).saturating_sub(1) {
                let index = random.below(7) as usize;
                // The first is no actor, and two more numbers are for nobody and for the player.
                let cause = people.get(index);
                let address = match index {
                    5 => std::ptr::null_mut(),
                    6 => world.player,
                    _ => cause.unwrap().address(),
                };
                let is_about_player = random.below(8) > 0;
                let has_data = random.below(8) > 0;
                let damage = [0.0, -3.0, 0.5, 20.0, 7.0, 1.0][random.below(6) as usize];
                let event = memory(0x200);
                set(event, TARGET, if is_about_player { world.player } else { people[0].address() });
                set(event, CAUSE, address);
                set(event, 0x100, has_data);
                set(event, 0x90, damage);
                // `HUDDirectionalHitIndicatorDataModel::ProcessEvent`, whose object begins 8 bytes later.
                call!(0x1_40a2_76b0, (Address, Address, usize) -> u32, model.wrapping_byte_add(8), event, 0);
                if is_about_player && has_data {
                    let attacker = cause.filter(|_| index > 0).map(|person| person.key);
                    let place = cause.map(|person| Vec3::from(get::<[f32; 3]>(person.address(), 0xd0)));
                    let blow = Blow { attacker, damage, is_on_screen: place.is_some_and(sees) };
                    attackers.hit(&blow, modes, milliseconds);
                }
            }
            if random.below(40) == 0 {
                let index = 1 + random.below(4) as usize;
                is_there[index] = false;
                people[index].vanish();
            }
            let person = people[1 + random.below(4) as usize];
            person.move_to(position(&mut random, 900.0));

            attackers.update(&mut fact, modes, &stance, milliseconds, &warning, |key| {
                let index = people.iter().position(|person| person.key == key).unwrap();
                is_there[index].then(|| Vec3::from(get::<[f32; 3]>(people[index].address(), 0xd0)))
            });
            // `HUDDirectionalHitIndicatorDataModel::UpdateHUDModel`
            call!(0x1_40a2_6f60, (Address), model);
            let (data, count) = (get::<Address>(model, 0x18), get::<u32>(model, 0x28));
            let theirs: Option<Vec<_>> = get::<bool>(model, 0x30).then(|| {
                let hit = |index: u32| data.wrapping_byte_add(index as usize * 0x18);
                (0..count).map(hit).map(|hit| (get::<u32>(hit, 0x8), get::<bool>(hit, 0x14))).collect()
            });
            let ours = fact.get().map(|Hits(hits)| hits.iter().map(|hit| (hit.angle.to_bits(), hit.is_new)).collect());
            assert_eq!(ours, theirs, "round {round} at {milliseconds}");
            match &theirs {
                None => counts[0] += 1,
                Some(hits) => hits.iter().for_each(|(_, is_new)| counts[1 + usize::from(*is_new)] += 1),
            }
        }
    }
    assert!(counts.iter().all(|count| *count > 1_000), "{counts:?}");
    let _: Warning = game.settings(0);
}

/// Where a projectile or a car here has its answers.
mod place_of {
    pub const IS_MINE: usize = 0x900;
    pub const HEALTH: usize = 0x904;
    pub const FULL_HEALTH: usize = 0x908;
    /// Seconds until it explodes, and whether it burns.
    pub const SECONDS: usize = 0x90c;
    pub const BURNS: usize = 0x910;
}

extern "win64" fn yes(_: Address) -> bool {
    true
}

extern "win64" fn is_mine(charge: Address) -> bool {
    get(charge, place_of::IS_MINE)
}

/// What the cars here are made of is the car itself. So each of these functions gets it.
extern "win64" fn itself(car: Address) -> Address {
    car
}

/// `ExtraDataList::GetObjectHealth`
extern "win64" fn health(car: Address) -> f32 {
    get(car, place_of::HEALTH)
}

/// `BGSDestructibleObjectForm::GetMaxHealth`
extern "win64" fn full_health(car: Address, _: Address) -> u32 {
    get(car, place_of::FULL_HEALTH)
}

/// What the game asked about cars.
static QUESTIONS: Mutex<Vec<(usize, i32, u32, u32)>> = Mutex::new(Vec::new());

/// `BGSDestructibleObjectForm::CalculateDangerousExplosionTerminalTime`
unsafe extern "win64" fn seconds(
    car: Address,
    health: i32,
    distance: f32,
    least_damage: f32,
    _: Address,
    burns: *mut bool,
) -> f32 {
    lock(&QUESTIONS).push((car as usize, health, distance.to_bits(), least_damage.to_bits()));
    // SAFETY: the game has room for the answer.
    unsafe { burns.write(get(car, place_of::BURNS)) };
    get(car, place_of::SECONDS)
}

/// How often the game said that the explosives are others.
static TOLD: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn tell(_: Address) {
    TOLD.fetch_add(1, Ordering::Relaxed);
}

/// The explosives of a frame, for both.
struct Scene {
    things: Things,
    /// The functions of a projectile.
    charge_table: Address,
    /// A cell that is there, and one that is not.
    cells: [Address; 2],
    keywords: Address,
}

extern "win64" fn is_car(_: Address, _: usize, _: usize) -> bool {
    true
}

impl Scene {
    fn new() -> Self {
        let (charge_table, cells, keywords) = (memory(0x800), [memory(0x80), memory(0x80)], memory(0x20));
        set(charge_table, 0x638, yes as *const c_void);
        set(charge_table, 0x690, is_mine as *const c_void);
        set(cells[0], 0x44, 8_u8);
        set(cells[1], 0x44, 7_u8);
        set(keywords, 0x8, is_car as *const c_void);
        Self { things: Things::new(), charge_table, cells, keywords }
    }

    /// Puts projectiles into the game's list. Ours has only those whose cell is there.
    fn charges(&mut self, random: &mut Random, projectiles: Address) -> Vec<Charge> {
        let (list, count) = (memory(0x80), random.below(6));
        set(projectiles, 0x8, list);
        set(projectiles, 0x18, count);
        (0..count as usize)
            .filter_map(|index| {
                let charge = self.things.add(position(random, 900.0)).address();
                let (is_there, has_explosion) = (random.below(8) > 0, random.below(8) > 0);
                let (base, explosion) = (memory(0x100), memory(0x140));
                let ours = Charge {
                    position: Vec3::from(get::<[f32; 3]>(charge, 0xd0)),
                    is_mine: random.below(2) == 0,
                    reach: has_explosion.then(|| random.unit() * 700.0),
                    seconds_left: [0.0, -1.0, 0.1, 3.0, 9.0, f32::MAX][random.below(6) as usize],
                    is_harmless: random.below(6) == 0,
                };
                set(explosion, 0x128, ours.reach.unwrap_or(0.0));
                set(base, 0xe8, if has_explosion { explosion } else { std::ptr::null_mut() });
                set(charge, 0, self.charge_table);
                set(charge, 0xb8, self.cells[usize::from(!is_there)]);
                set(charge, 0xe0, base);
                set(charge, 0x230, ours.seconds_left);
                // Either of two flags.
                set(charge, 0x260, if ours.is_harmless { 1_u64 << [9, 25][random.below(2) as usize] } else { 0 });
                set(charge, place_of::IS_MINE, ours.is_mine);
                set(list, index * 8, charge);
                is_there.then_some(ours)
            })
            .collect()
    }

    /// Puts cars into the game's table of loaded references. Each has its address and its answer.
    fn cars(&mut self, random: &mut Random, loaded: Address) -> Vec<(Car, usize, Option<f32>)> {
        let table = memory(0x10 * 8);
        set(loaded, 0x2b0 + 0x4, 8_u32);
        set(loaded, 0x2b0 + 0x20, table);
        (0..random.below(7) as usize)
            .map(|index| {
                let thing = self.things.add(position(random, 1_200.0));
                let (address, burns) = (thing.address(), random.below(3) > 0);
                let car = Car {
                    reference: thing.key,
                    position: Vec3::from(get::<[f32; 3]>(address, 0xd0)),
                    health: random.unit() * 120.0,
                    full_health: random.below(200),
                };
                let seconds = [-1.0, 0.0, 1.5, 2.9, 3.0, 60.0][random.below(6) as usize];
                set(address, 0xe0, address);
                set(address, 0x100, address);
                // The form's keywords are 8 bytes into it, where the game has nothing else to look for here.
                set(address, 0x8, self.keywords);
                set(address, place_of::HEALTH, car.health);
                set(address, place_of::FULL_HEALTH, car.full_health);
                set(address, place_of::SECONDS, seconds);
                set(address, place_of::BURNS, burns);
                // An entry of the table: key, handle, and anything that is not nothing for one that is used.
                let entry = table.wrapping_byte_add(index * 0x10);
                set(entry, 0, [thing.handle; 2]);
                set(entry, 0x8, 1_usize);
                (car, address as usize, burns.then_some(seconds))
            })
            .collect()
    }
}

/// What the game's model of explosives says: kinds and angles.
fn explosives_of(model: Address) -> Option<Vec<(u32, u32)>> {
    let (data, count) = (get::<Address>(model, 0x10), get::<u32>(model, 0x20));
    let item = |index: u32| data.wrapping_byte_add(index as usize * 0xc);
    get::<bool>(model, 0x28)
        .then(|| (0..count).map(item).map(|item| (get::<u32>(item, 0), get::<u32>(item, 0x8))).collect())
}

fn numbers(Explosives(all): &Explosives) -> Vec<(u32, u32)> {
    let number = |kind| match kind {
        ExplosiveKind::Grenade => 0,
        ExplosiveKind::Car => 1,
        ExplosiveKind::Mine => 2,
    };
    all.iter().map(|explosive| (number(explosive.kind), explosive.angle.to_bits())).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_explosives_are_near() {
    const PROJECTILES: usize = 0x1_458d_32f0;
    const LOADED: usize = 0x1_459d_64c8;
    const CAR_KEYWORD: usize = 0x1_458e_2f98;
    let mut game = game();
    let _things = things::stand_ins(&mut game);
    // SAFETY: the signatures of the functions.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                // `GetFormAsKeywordForm` and `GetDestructionForm`
                (0x1_4014_14d0, itself as *const c_void),
                (0x1_4013_a360, itself as *const c_void),
                (0x1_4009_6af0, health as *const c_void),
                (0x1_4013_a590, full_health as *const c_void),
                (0x1_4013_cd60, seconds as *const c_void),
                // `BSTValueEventSource::BroadcastEvent`
                (0x1_40a3_3630, tell as *const c_void),
            ],
        )
    };
    let mut world = World::new(Given::default());
    let (projectiles, loaded) = (memory(0x80), memory(0x400));
    world.set_global(PROJECTILES, projectiles as u64);
    world.set_global(LOADED, loaded as u64);
    world.set_global(CAR_KEYWORD, memory(0x40) as u64);
    let (mut random, mut kinds, mut told) = (Random::new(4), [0; 3], 0);
    for round in 0..500_u32 {
        let warning: Warning = game.settings(round * (round % 2));
        let (model, mut scene, mut fact) = (memory(0x80), Scene::new(), Fact::<Explosives>::default());
        for frame in 0..12 {
            // In some frames, nothing is different.
            let modes = MODES[usize::from(random.below(12) > 0)];
            set(model, 0x54, modes == MODES[1]);
            let stance = move_player(&mut random, world.player);
            let repeats = 1 + random.below(2);

            let charges = scene.charges(&mut random, projectiles);
            let cars = scene.cars(&mut random, loaded);
            for _ in 0..repeats {
                lock(&QUESTIONS).clear();
                TOLD.store(0, Ordering::Relaxed);
                let mut questions = Vec::new();
                let mut watch = f4_ui::hud::values::Watch::default();
                watch.news(&fact);
                let answer = |danger: &Danger| {
                    let (_, address, answer) = *cars.iter().find(|(car, ..)| car.reference == danger.car).unwrap();
                    questions.push((address, danger.health, danger.distance.to_bits(), danger.least_damage.to_bits()));
                    answer
                };
                let (charges, cars) = (charges.iter().copied(), cars.iter().map(|(car, ..)| *car));
                find_explosives(&mut fact, modes, &stance, charges, cars, &warning, answer);
                // `HUDExplosivesDataModel::UpdateHUDModel`
                call!(0x1_40a3_0ba0, (Address), model);

                assert_eq!(questions, *lock(&QUESTIONS), "round {round}, frame {frame}");
                let (ours, theirs) = (fact.get().map(numbers), explosives_of(model));
                assert_eq!(ours, theirs, "round {round}, frame {frame}");
                if theirs.is_some() {
                    assert_eq!(watch.news(&fact).is_some(), TOLD.load(Ordering::Relaxed) > 0, "{theirs:?}");
                    told += TOLD.load(Ordering::Relaxed);
                }
                theirs.iter().flatten().for_each(|(kind, _)| kinds[*kind as usize] += 1);
            }
        }
    }
    assert!(kinds.iter().all(|count| *count > 500) && told > 1_000, "{kinds:?} {told}");
    let _: Warning = game.settings(0);
}
