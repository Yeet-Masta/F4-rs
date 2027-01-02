//! People who look out for others, over many frames.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    Hazard, HazardKind,
    avoid::{
        Verdict,
        others::{Courtesy, Crowd, Errand, Going, Neighbor, Others, OthersSettings, Standing},
        outline::MovingBall,
    },
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    follower::{self, Street},
    memory::{IS_INSIDE, ball_numbers},
    original::{
        Address, Choices, MANY_USERS, begin, bits, call, get, is_complete, memory, object, part, put, registry,
    },
    people::{self, ME, Person, in_arena, names},
    tape::{self, World},
};

/// Everybody who is around, as both programs see them.
#[derive(Clone, Debug, Default)]
pub struct Town {
    pub people: Vec<Neighbor<u32>>,
    pub unnoticed: Vec<u32>,
    /// The height of the one who asks.
    pub height: f32,
    /// Their own standing. Without it, there is one that depends on how fast they go.
    pub own: Option<Standing>,
}

impl Crowd<u32> for Town {
    fn nearest(&self, position: Vec3, within: f32, most: usize) -> Vec<Neighbor<u32>> {
        let near = self.people.iter().filter(|other| other.position.distance(position) < within);
        near.take(most).copied().collect()
    }

    fn standing(&self, speed: f32) -> Standing {
        // Anything will do that depends on all of it.
        let rank = if speed >= 5.0 { self.height as u32 } else { 1000 };
        self.own.unwrap_or(Standing { rank, tie: speed.to_bits() })
    }

    fn has_noticed(&self, other: u32) -> bool {
        !self.unnoticed.contains(&other)
    }
}

thread_local! {
    static TOWN: RefCell<Town> = RefCell::default();
}

/// `IMovementAvoidanceManager::AvoidanceData`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GameNeighbor {
    position: [f32; 3],
    direction: [f32; 3],
    standing: [u32; 2],
    who: u32,
    radius: f32,
    speed: f32,
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn nearest(
        _: Address,
        position: *const Vec3,
        within: f32,
        list: *mut GameNeighbor,
        most: u32,
    ) -> u32 {
        // SAFETY: the game passes a position.
        let near = TOWN.with_borrow(|town| town.nearest(unsafe { position.read() }, within, most as usize));
        for (number, other) in near.iter().enumerate() {
            let &Neighbor { who, position, direction, speed, radius, standing } = other;
            let [position, direction] = [position, direction].map(|vector| vector.to_array());
            let standing = [standing.rank, standing.tie];
            // SAFETY: the list has room for so many.
            unsafe { list.add(number).write(GameNeighbor { position, direction, standing, who, radius, speed }) };
        }
        near.len() as u32
    }

    pub unsafe extern "win64" fn standing(_: Address, who: u32, height: f32, speed: f32, place: *mut [u32; 2]) {
        let Standing { rank, tie } = TOWN.with_borrow(|town| {
            assert_eq!((who, height), (ME, town.height));
            town.standing(speed)
        });
        // SAFETY: the game passes a place for both.
        unsafe { place.write([rank, tie]) };
    }

    pub unsafe extern "win64" fn has_noticed(_: Address, who: u32, other: u32) -> bool {
        who == ME && TOWN.with_borrow(|town| town.has_noticed(other))
    }
}

/// Lets the game ask about these people from now on.
pub fn show(game: &Game, town: &Town) {
    /// The only `IMovementAvoidanceManager`.
    const MANAGER: usize = 0x1_45ad_2fc0;
    TOWN.replace(town.clone());
    let manager = object(&[
        (1, answers::nearest as *const c_void),
        (2, answers::standing as *const c_void),
        (4, answers::has_noticed as *const c_void),
    ]);
    // SAFETY: the game has a pointer to it there.
    unsafe { *game.global::<Address>(MANAGER) = manager };
}

/// A `BSPathingRequest` with as much as the helpers ask for.
pub fn request(errand: &Errand<u32>) -> Address {
    /// Where it has for whom somebody makes way.
    const COURTESY: usize = 0xe0;
    const PARAMETERS: usize = 0x100;
    let request = memory(0x180);
    put(request, 8, MANY_USERS);
    let (kind, list): (u32, &[u32]) = match &errand.courtesy {
        Courtesy::Usual => (0, &[]),
        Courtesy::None => (1, &[]),
        Courtesy::Also(list) => (2, list),
        Courtesy::Except(list) => (3, list),
    };
    let items = memory(4 * list.len().max(1));
    list.iter().enumerate().for_each(|(number, who)| put(items, 4 * number, *who));
    put(request, COURTESY, list.len() as u32);
    put(request, COURTESY + 8, items);
    put(request, COURTESY + 0x10, list.len() as u32);
    put(request, COURTESY + 0x18, 12 | kind);
    if let Some(pace) = errand.pace {
        put(request, PARAMETERS, parameters([pace, 0.0, 0.0]));
    }
    request
}

unsafe extern "win64" fn pace(parameters: Address) -> f32 {
    get(parameters, 0x10)
}

unsafe extern "win64" fn acceleration(parameters: Address) -> f32 {
    get(parameters, 0x14)
}

unsafe extern "win64" fn deceleration(parameters: Address) -> f32 {
    get(parameters, 0x18)
}

/// `IMovementParameters` with a pace, and how quickly that changes.
pub fn parameters(numbers: [f32; 3]) -> Address {
    let parameters =
        object(&[(1, pace as *const c_void), (2, acceleration as *const c_void), (3, deceleration as *const c_void)]);
    put(parameters, 0x10, numbers);
    parameters
}

/// The places around which a request goes, and forgets them.
pub fn take_hazards(request: Address) -> Vec<HazardBits> {
    const HAZARDS: usize = 0x98;
    /// The size of a `BSPathingAvoidNode`.
    const SIZE: usize = 0x24;
    let list = get::<Address>(request, HAZARDS);
    put(request, HAZARDS, 0_usize);
    if list.is_null() {
        return Vec::new();
    }
    let items = get::<Address>(list, 0);
    let hazard = |number: usize| {
        let item = part(items, number * SIZE);
        (bits(get::<[f32; 3]>(item, 0)), get::<[u32; 2]>(item, 0x18), get::<u32>(item, 0x20))
    };
    (0..get::<u32>(list, 0x10) as usize).map(hazard).collect()
}

/// The position, the radius and the cost, and the kind.
pub type HazardBits = ([u32; 3], [u32; 2], u32);

pub fn hazard_bits(hazard: &Hazard) -> HazardBits {
    let kind = match hazard.kind {
        HazardKind::Sphere => 0,
        HazardKind::Line(_) => 1,
        HazardKind::Blocked => 2,
    };
    (bits(hazard.position), [hazard.radius, hazard.cost].map(f32::to_bits), kind)
}

/// `MovementPathManagerAgentReturnData`, which begins with the number of what is to happen. Places come behind that.
pub fn verdict_number(verdict: Verdict) -> u32 {
    match verdict {
        Verdict::Continue => 0,
        Verdict::Stop => 1,
        Verdict::Wait => 2,
        Verdict::Repath => 3,
        Verdict::Fail(_) => 4,
    }
}

/// The game's `MovementAgentActorAvoider`.
pub struct Original<'a> {
    game: &'a Game,
    helper: Address,
}

unsafe extern "win64" fn hazards_only(_: Address, place: Address) {
    put(place, 0, 1_u32);
}

/// The second base of the class, for who looks after paths, and the third, for who asks about others.
const KEEPER: usize = 0x20;
const ANSWERER: usize = 0x28;

impl<'a> Original<'a> {
    pub fn new(game: &'a Game) -> Self {
        let helper = memory(0x70);
        call!(game, 0x1_4254_3b70, (Address) -> Address, helper);
        put(helper, 0x10, people::state());
        let original = Self { game, helper };
        original.show();
        call!(game, 0x1_4254_3db0, (Address), helper);
        original
    }

    /// Lets the helper find the other parts of its controller, as all controllers share one list here.
    pub fn show(&self) {
        put(
            self.helper,
            0x38,
            registry(&[
                (names::PATH, follower::path()),
                (names::PATH_STATE, follower::path_state()),
                (names::MOVEMENT, follower::movement()),
                (names::PLANNER, follower::planner()),
            ]),
        );
    }

    /// Reads from what describes the controller that it only gives hazards.
    fn set_hazards_only(&self) {
        let description = object(&[(4, hazards_only as *const c_void)]);
        call!(self.game, 0x1_4254_3de0, (Address, Address), self.helper, description);
    }

    pub fn set_path(&self, errand: &Errand<u32>) {
        let (request, path) = (request(errand), 0_usize);
        call!(
            self.game,
            0x1_4254_4010,
            (Address, *const Address, *const usize),
            part(self.helper, KEEPER),
            &request,
            &path
        );
    }

    pub fn next(&self, seconds: f32) -> u32 {
        let (frame, result) = (memory(8), memory(0x40));
        put(frame, 0, seconds);
        call!(self.game, 0x1_4254_4060, (Address, Address, Address), part(self.helper, KEEPER), frame, result);
        get(result, 0)
    }

    pub fn hazards(&self, errand: &Errand<u32>) -> Vec<HazardBits> {
        let request = request(errand);
        call!(self.game, 0x1_4254_4200, (Address, *const Address), part(self.helper, KEEPER), &request);
        take_hazards(request)
    }

    /// The balls around which somebody dodges, in an arena that stays.
    pub fn balls(&self) -> Vec<[u32; 7]> {
        let arena = memory(0x40);
        people::arena(arena);
        call!(self.game, 0x1_4254_4920, (Address, Address) -> bool, part(self.helper, ANSWERER), arena);
        in_arena(arena, 0x1c, 0x380).into_iter().map(|ball| number_bits(get(ball, 0))).collect()
    }
}

/// The bits of numbers. 0 has no sign here.
fn number_bits(numbers: [f32; 7]) -> [u32; 7] {
    numbers.map(|number| (number + 0.0).to_bits())
}

pub fn ball_bits(ball: &MovingBall) -> [u32; 7] {
    number_bits(ball_numbers(ball))
}

pub fn any_errand(choices: &mut Choices) -> Errand<u32> {
    let list = |choices: &mut Choices| (0..choices.0.below(4)).map(|_| choices.0.below(12)).collect();
    let courtesy = match choices.0.below(8) {
        0 => Courtesy::None,
        1 | 2 => Courtesy::Also(list(choices)),
        3 | 4 => Courtesy::Except(list(choices)),
        _ => Courtesy::Usual,
    };
    Errand { courtesy, pace: (!choices.one_in(5)).then(|| choices.between(0.0, 3.0)) }
}

/// Somebody around a place. Some have the number of the one who asks.
fn any_neighbor(choices: &mut Choices, who: u32, around: Vec3) -> Neighbor<u32> {
    Neighbor {
        who,
        position: around + choices.vector(300.0) * Vec3::new(1.0, 1.0, 0.3),
        direction: choices.vector(1.0),
        speed: choices.one_of(&[0.0, 4.9, 5.0, 120.0, 300.0]),
        radius: choices.between(8.0, 50.0),
        standing: Standing { rank: choices.one_of(&[0, 90, 130, 1000, u32::MAX]), tie: choices.0.below(3) },
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_look_out_for_others_in_the_same_way() {
    let game = game();
    let walks = if std::env::var_os("F4_ALL_WALKS").is_some() { 20_000 } else { 400 };
    let (mut verdicts, mut hazards, mut dodged, mut close) = ([0; 5], 0, 0, 0);
    for seed in 0..walks {
        begin();
        let choices = &mut Choices::new(seed);
        let settings: OthersSettings = game.settings(if seed % 4 == 0 { seed } else { 0 });
        let original = Original::new(&game);
        let mut ours = Others::new(ME);
        if choices.one_in(10) {
            original.set_hazards_only();
            ours = Others::for_hazards_only(ME);
        }
        let mut person = Person::any(choices);
        let mut town = Town { height: person.size.height, ..Town::default() };
        let mut street = Street::default();
        for frame in 0..80 {
            if frame == 0 || choices.one_in(30) {
                let errand = any_errand(choices);
                original.set_path(&errand);
                ours.set_path(errand);
                let position = person.body.position;
                (street.from, street.to) = (position, position + choices.vector(900.0));
            }
            // Some go away, some come, and some stop or begin to walk.
            town.people.retain(|_| !choices.one_in(40));
            if town.people.len() < 9 && choices.one_in(4) {
                let who = (0..12).find(|who| town.people.iter().all(|other| other.who != *who)).unwrap();
                town.people.push(any_neighbor(choices, who, person.body.position));
            }
            for other in &mut town.people {
                if choices.one_in(12) {
                    *other = any_neighbor(choices, other.who, person.body.position);
                }
            }
            if choices.one_in(10) {
                town.unnoticed = (0..choices.0.below(3)).map(|_| choices.0.below(12)).collect();
            }
            person.body.position += choices.vector(6.0);
            person.dodges ^= choices.one_in(50);
            street.stop = (!choices.one_in(8)).then(|| (street.to, choices.between(0.0, 300.0)));
            street.current_speed = choices.speed();
            street.blocked = choices.between(0.0, 1.4);
            street.request_state = choices.0.below(4);
            let seconds = choices.seconds();
            person.show();
            follower::show(&street);
            show(&game, &town);
            let mover = person.mover(seconds);
            let going = Going {
                path: Some(&street),
                to_stop: street.stop.map_or(0.0, |stop| stop.1),
                current_speed: street.current_speed,
                dodges: person.dodges,
                blocked: street.blocked,
                is_searching: street.request_state == 2,
            };
            let verdict = verdict_number(ours.next(&mover, &going, &town, &settings));
            assert_eq!(verdict, original.next(seconds), "{seed} {frame}");
            verdicts[verdict as usize] += 1;
            if choices.one_in(6) {
                let errand = any_errand(choices);
                let found = ours.hazards(&errand, &mover, &going, &town, &settings);
                let found: Vec<_> = found.iter().map(hazard_bits).collect();
                assert_eq!(found, original.hazards(&errand), "{seed} {frame}");
                hazards += found.len();
            }
            let balls: Vec<_> = ours.balls(&mover, &town).iter().map(ball_bits).collect();
            assert_eq!(balls, original.balls(), "{seed} {frame}");
            dodged += balls.len();
            let distance = choices.between(0.0, 200.0);
            let is_close =
                call!(game, 0x1_4254_4680, (Address, f32) -> bool, part(original.helper, ANSWERER), distance);
            assert_eq!(ours.is_anybody_close(&mover, distance), is_close, "{seed} {frame}");
            close += u32::from(is_close);
            compare_saves(&game, &original, &mut ours, choices, format!("{seed} {frame}"));
            match choices.0.below(60) {
                0 => {
                    call!(game, 0x1_4254_4630, (Address), part(original.helper, KEEPER));
                    ours.clear_path();
                    let errand = any_errand(choices);
                    original.set_path(&errand);
                    ours.set_path(errand);
                }
                1 => {
                    call!(game, 0x1_4254_4610, (Address), part(original.helper, KEEPER));
                    ours.finish_path();
                }
                _ => {}
            }
        }
        assert!(is_complete(), "{seed}");
    }
    println!("verdicts {verdicts:?}, {hazards} hazards, {dodged} dodged, {close} close");
    assert!(
        verdicts[3] > 500 && verdicts[4] > 500 && hazards > 500 && dodged > 5000,
        "{verdicts:?} {hazards} {dodged}"
    );
}

/// Both write the same. Now and then, both read it again into somebody new.
fn compare_saves(game: &Game, original: &Original<'_>, ours: &mut Others<u32>, choices: &mut Choices, when: String) {
    const SAVE: usize = 0x1_4254_4b90;
    const LOAD: usize = 0x1_4254_4c20;
    let values = tape::saved(|tape| ours.visit(tape));
    tape::compare(&values, &tape::save(game, SAVE, original.helper), &when);
    if !choices.one_in(40) {
        return;
    }
    let errand = any_errand(choices);
    let world = World { request: request(&errand) as usize, errand: Some(errand), ..World::default() };
    assert!(tape::load(game, LOAD, original.helper, &values, &world), "{when}");
    *ours = Others::new(ME);
    tape::loaded(&values, &world, |tape| ours.visit(tape));
    tape::compare(&values, &tape::save(game, SAVE, original.helper), &when);
}

#[test]
#[ignore = "needs the game's executable"]
fn courtesy_is_saved_in_the_same_way() {
    let game = game();
    for seed in 0..400 {
        begin();
        let choices = &mut Choices::new(seed);
        let Errand { mut courtesy, .. } = any_errand(choices);
        // The game makes it for itself, and then somebody asks for more.
        let theirs = memory(0x20);
        call!(game, 0x1_4256_2510, (Address) -> Address, theirs);
        assert_eq!(get::<u32>(theirs, 0), IS_INSIDE);
        let (kind, list) = match &mut courtesy {
            Courtesy::Usual => (0, Vec::new()),
            Courtesy::None => (1, Vec::new()),
            Courtesy::Also(list) | Courtesy::Except(list) => {
                // The game adds nobody twice.
                let mut once: Vec<u32> = Vec::new();
                list.retain(|who| {
                    !once.contains(who) && {
                        once.push(*who);
                        true
                    }
                });
                (0, once)
            }
        };
        let kind = match courtesy {
            Courtesy::Also(_) => 2,
            Courtesy::Except(_) => 3,
            Courtesy::Usual | Courtesy::None => kind,
        };
        call!(game, 0x1_4256_27e0, (Address, u32), theirs, kind);
        list.iter().chain(&list).for_each(|who| call!(game, 0x1_4256_2830, (Address, u32), theirs, *who));
        let values = tape::saved(|tape| courtesy.visit(tape));
        assert_eq!(values, tape::save(&game, 0x1_4256_2980, theirs), "{seed}");
        let other = memory(0x20);
        call!(game, 0x1_4256_2510, (Address) -> Address, other);
        assert!(tape::load(&game, 0x1_4256_29c0, other, &values, &World::default()));
        let mut read = Courtesy::Usual;
        tape::loaded(&values, &World::default(), |tape| read.visit(tape));
        assert_eq!(read, courtesy);
        assert_eq!(tape::save(&game, 0x1_4256_2980, other), values, "{seed}");
    }
}
