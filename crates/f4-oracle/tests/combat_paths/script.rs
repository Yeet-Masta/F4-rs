//! What happens in a made-up fight, the same for both sides.

use std::sync::Arc;

use f4_ai::combat::events::PathState;
use f4_core::random::Random;
use f4_navigation::{Footing, Outcome, Path, PathPoint, Stop};
use glam::Vec3;

/// The fighter, two who could come along, the target, and a thing.
pub const PEOPLE: usize = 4;
pub const THINGS: usize = 5;
pub const FIGHTER: usize = 0;
pub const TARGET: usize = 3;
pub const THING: usize = 4;
/// How many ways there are to find.
pub const WAYS: usize = 5;

/// Questions whose answers change from frame to frame.
#[derive(Clone, Copy, Debug)]
#[repr(u64)]
pub enum Asked {
    CanSetOut,
    CanRenew,
    IsUnused,
    Progress,
    CanSearch,
    Result,
    Now,
    HasMesh,
    IsAvoided,
    HasDistance,
    Follows,
    PointsLeft,
    IsAnimated,
    PreparesPath,
    PreparesOrder,
    Partners,
    MayGo,
    IsNear,
    Sends,
    IsKnown,
    Chosen,
}

/// Somebody or something, as it is for a whole fight.
#[derive(Clone, Copy, Debug)]
pub struct Person {
    pub place: Vec3,
    pub velocity: Vec3,
    pub space: usize,
    pub radius: f32,
    pub walk_radius: f32,
    pub fly_radius: f32,
    pub height: f32,
    pub float_height: f32,
    pub moves: u8,
    pub fights_in_water: bool,
    pub opens_doors: bool,
    pub is_flying: bool,
    pub is_sprinting: bool,
    pub speed: f32,
    pub heading: f32,
    pub aim: f32,
    pub quickness: [f32; 3],
    pub is_on_ceiling: bool,
    pub is_fighting: bool,
    pub is_there: bool,
    pub sees_target: bool,
}

/// A fight.
#[derive(Clone, Debug)]
pub struct Script {
    pub seed: u64,
    pub frame: u64,
    /// The more, the less goes wrong.
    pub calm: u32,
    pub things: [Person; THINGS],
    pub ways: Vec<Arc<Path>>,
    pub speeds: [[f32; 4]; 7],
}

/// What somebody did.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Told(usize, PathState, PathState),
    Halt(usize, u32),
    Sprint(usize, bool),
    SetOut(usize, Box<Route>),
    Follow(usize, Box<Route>, Vec<[u32; 3]>),
    Search(Box<Route>),
    SearchNow(Box<Route>),
    Guide(u32, &'static str),
    Send(usize),
    Begin,
}

/// The part of an order that all ways need.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    pub start: [u32; 3],
    pub start_space: usize,
    pub start_heading: Option<u32>,
    pub goal: [u32; 3],
    pub goal_space: usize,
    pub goal_radius: u32,
    pub goal_heading: Option<u32>,
    pub has_goal: bool,
    pub hazards: Vec<[u32; 5]>,
    pub is_incomplete: bool,
    pub body: [u32; 3],
    pub moves: u8,
    pub opens_doors: bool,
    pub keys: Option<usize>,
    pub ignores: Option<usize>,
    pub drive: Option<[u32; 4]>,
}

/// An order with what only fights have.
#[derive(Clone, Debug, PartialEq)]
pub struct Asks {
    pub route: Route,
    pub searched: u8,
    pub rules: u32,
    pub target_height: u32,
    pub farthest: u32,
    pub longest: u32,
    pub goals: Vec<([u32; 3], u32, u32)>,
    pub ends_plainly: bool,
}

/// A path with all that is in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub states: [PathState; 2],
    pub pace: u32,
    pub guides: usize,
    pub asks: Option<Asks>,
    pub found: Option<Vec<[u32; 3]>>,
    pub end: Option<[u32; 3]>,
    pub distance: Option<u32>,
    pub after: Option<[u32; 3]>,
    pub is_almost_there: bool,
    pub is_impossible: bool,
    pub target: Option<([u32; 3], usize, u32, Option<usize>)>,
    pub sharing: Option<Box<Shared>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shared {
    pub stage: PathState,
    pub partners: Vec<usize>,
    pub way: Option<Vec<[u32; 3]>>,
    pub lengths: [u32; 2],
    pub parts: [Option<Look>; 3],
    pub request: Option<(u32, usize, u32, bool)>,
}

pub fn bits(vector: Vec3) -> [u32; 3] {
    // Zero can have two signs, which makes no difference to anybody.
    vector.to_array().map(|number| (number + 0.0).to_bits())
}

pub fn points(way: &Path) -> Vec<[u32; 3]> {
    way.points.iter().map(|point| bits(point.position)).collect()
}

impl Script {
    pub fn new(seed: u64) -> Self {
        let mut random = Random::new(seed as u32);
        let place = |random: &mut Random, size: f32| {
            Vec3::new(random.between(-size, size), random.between(-size, size), random.between(-50.0, 50.0))
        };
        let things = std::array::from_fn(|number| Person {
            place: place(&mut random, 600.0),
            velocity: place(&mut random, 30.0) * if random.below(3) == 0 { 0.0 } else { 1.0 },
            space: usize::from(random.below(12) == 0),
            radius: if random.below(12) == 0 { 0.0 } else { random.between(10.0, 60.0) },
            walk_radius: random.between(10.0, 60.0),
            fly_radius: random.between(10.0, 90.0),
            height: random.between(50.0, 200.0),
            float_height: if random.below(4) == 0 { random.between(1.0, 90.0) } else { 0.0 },
            moves: random.below(32) as u8,
            fights_in_water: random.below(2) == 0,
            opens_doors: random.below(3) != 0,
            is_flying: random.below(5) == 0,
            is_sprinting: random.below(3) == 0,
            speed: random.between(0.0, 200.0),
            heading: random.between(0.0, 6.0),
            aim: random.between(0.0, 6.0),
            quickness: [random.between(0.1, 3.0), random.between(0.1, 3.0), random.between(0.1, 3.0)],
            is_on_ceiling: random.below(4) == 0,
            is_fighting: number != THING && random.below(16) != 0,
            is_there: true,
            sees_target: random.below(2) == 0,
        });
        let ways = (0..WAYS).map(|_| Arc::new(way(&mut random))).collect();
        let speeds = std::array::from_fn(|_| {
            let walking = random.between(0.0, 150.0);
            [0.0, walking, walking + random.between(1.0, 300.0), walking + random.between(200.0, 500.0)]
        });
        let calm = [1, 4, 30][random.below(3) as usize];
        Self { seed, frame: 0, calm, things, ways, speeds }
    }

    /// An answer below a number. It stays the same for a frame.
    pub fn answer(&self, asked: Asked, who: usize, below: u32) -> u32 {
        let mut mixed = self.seed ^ self.frame << 20 ^ (asked as u64) << 50 ^ (who as u64) << 44;
        for _ in 0..2 {
            mixed = (mixed ^ mixed >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            mixed ^= mixed >> 31;
        }
        (mixed % u64::from(below)) as u32
    }

    /// Whether something works, which it mostly does.
    pub fn works(&self, asked: Asked, who: usize) -> bool {
        self.answer(asked, who, 4 * self.calm) != 0
    }

    /// Whether a search can begin. Later it always can, as the game would go on with what the last one found otherwise.
    pub fn can_search(&self) -> bool {
        self.frame > 0 || self.works(Asked::CanSearch, 0)
    }

    /// The way that a question has for an answer, if it has one.
    pub fn way(&self, asked: Asked, who: usize) -> Option<usize> {
        let number = self.answer(asked, who, WAYS as u32 + 2) as usize;
        (number < WAYS).then_some(number)
    }

    /// Whether somebody follows a way now, and can say where on it they are.
    pub fn follows(&self, who: usize) -> bool {
        self.answer(Asked::Follows, who, 2) == 0
    }

    /// Everybody moves a little.
    pub fn next_frame(&mut self) {
        self.frame += 1;
        for thing in &mut self.things {
            thing.place += thing.velocity;
            thing.aim = (thing.aim + thing.velocity.x * 0.01).clamp(0.0, 6.0);
        }
    }
}

fn way(random: &mut Random) -> Path {
    let count = 2 + random.below(4) as usize;
    let mut position = Vec3::new(random.between(-200.0, 200.0), random.between(-200.0, 200.0), 0.0);
    let points: Vec<_> = (0..count)
        .map(|_| {
            position +=
                Vec3::new(random.between(-50.0, 250.0), random.between(-150.0, 150.0), random.between(-20.0, 20.0));
            PathPoint {
                footing: Footing::Unknown,
                position,
                tangent: Vec3::new(random.between(20.0, 200.0), random.between(-90.0, 90.0), 0.0),
                is_in_water: false,
                action: None,
                is_not_loaded: false,
            }
        })
        .collect();
    let stop = |point: &PathPoint| Stop::at(point.position, crate::ours::cell(0));
    Path {
        stops: vec![stop(&points[0]), stop(&points[count - 1])],
        loaded: Some(0..=1),
        points,
        outcome: Outcome::Complete,
    }
}
