//! Several people who walk across a square, each to another side of it. In each frame, the game and we say for everybody
//! how they go on, and then they do.

use f4_navigation::{
    avoid::{
        Verdict,
        choice::{ChoiceSettings, Evasion, Goal, Obstacles, Wanted},
        others::{Courtesy, Errand, Going, Neighbor, Others, OthersSettings, Standing},
        outline::Outline,
    },
    walk::{Motion, angles::direction},
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    choice::{Arbiter, motion_bits},
    follower::{self, Street},
    original::{Choices, begin, is_complete},
    others::{Original, Town, ball_bits, show, verdict_number},
    people::{ME, Person},
};

/// Half of the width of the square, in game units.
const HALF: f32 = 400.0;

/// Somebody who walks, with their helpers in both programs.
struct Walker<'a> {
    person: Person,
    street: Street,
    speed: f32,
    others: Others<u32>,
    evasion: Evasion,
    original: Original<'a>,
    arbiter: Arbiter,
}

impl<'a> Walker<'a> {
    /// One of so many people who start around the square, and go straight through its middle.
    fn new(game: &'a Game, choices: &mut Choices, [number, count]: [u32; 2]) -> Self {
        let heading = (number as f32 + choices.between(-0.2, 0.2)) / count as f32 * std::f32::consts::TAU;
        let from = Vec3::new(heading.sin(), heading.cos(), 0.0) * HALF;
        let mut person = Person::any(choices);
        (person.size.radius, person.size.width, person.size.length) = (20.0, 40.0, 40.0);
        person.body.position = from;
        person.body.angles = Vec3::ZERO;
        person.dodges = true;
        let mut others = Others::new(ME);
        let errand = Errand { courtesy: Courtesy::Usual, pace: Some(1.0) };
        let original = Original::new(game);
        original.set_path(&errand);
        others.set_path(errand);
        let street = Street { from, to: -from, is_walked: true, ..Street::default() };
        let speed = choices.between(70.0, 160.0);
        let (evasion, arbiter) = (Evasion::default(), Arbiter::new());
        Self { person, street, speed, others, evasion, original, arbiter }
    }

    fn has_arrived(&self) -> bool {
        self.person.body.position.distance(self.street.to) < 20.0
    }

    /// How the one with a number looks to somebody else.
    fn as_neighbor(&self, number: u32) -> Neighbor<u32> {
        Neighbor {
            who: number,
            position: self.person.body.position,
            direction: self.person.direction,
            speed: self.person.body.motion.speed,
            radius: self.person.size.radius,
            standing: Standing { rank: 100 + number, tie: number },
        }
    }
}

/// How many frames somebody overlapped with others, and how many of them went another way than they wanted.
struct Counts {
    bumps: u32,
    turns: u32,
}

/// Lets people walk for a while. Without `dodges`, they just go on.
fn walk(seeds: std::ops::Range<u32>, dodges: bool) -> Counts {
    let game = game();
    let mut counts = Counts { bumps: 0, turns: 0 };
    for seed in seeds {
        begin();
        let choices = &mut Choices::new(seed);
        let (settings, limits): (OthersSettings, ChoiceSettings) = (game.settings(0), game.settings(0));
        let count = choices.0.below(5) + 2;
        let mut walkers: Vec<_> = (0..count).map(|number| Walker::new(&game, choices, [number, count])).collect();
        // A wall in some of the squares, to the right of who goes north.
        let points = [[60.0, -HALF], [60.0, HALF]].map(|[x, y]| Vec3::new(x, y, 0.0)).to_vec();
        let wall = choices.one_in(3).then(|| Outline { points, ..Outline::default() });
        for frame in 0..400 {
            let seconds = 1.0 / 30.0;
            let all: Vec<_> = (0..).zip(&walkers).map(|(number, walker)| walker.as_neighbor(number + 1)).collect();
            for (number, walker) in walkers.iter_mut().enumerate() {
                if walker.has_arrived() {
                    walker.person.body.motion.speed = 0.0;
                    continue;
                }
                let own = Standing { rank: 100 + number as u32 + 1, tie: number as u32 + 1 };
                let town = Town {
                    people: all.iter().filter(|other| other.standing != own).copied().collect(),
                    height: walker.person.size.height,
                    own: Some(own),
                    ..Town::default()
                };
                let to_goal = walker.street.to - walker.person.body.position;
                walker.street.from = walker.person.body.position;
                walker.street.stop = Some((walker.street.to, to_goal.length()));
                walker.street.current_speed = walker.person.body.motion.speed;
                walker.street.blocked = walker.evasion.blocked;
                walker.person.show();
                follower::show(&walker.street);
                show(&game, &town);
                // The registry of the helpers is shared, so each gets its own again.
                walker.original.show();
                let mover = walker.person.mover(seconds);
                let going = Going {
                    path: Some(&walker.street),
                    to_stop: to_goal.length(),
                    current_speed: walker.street.current_speed,
                    dodges: true,
                    blocked: walker.evasion.blocked,
                    is_searching: false,
                };
                let verdict = walker.others.next(&mover, &going, &town, &settings);
                let when = format!("{seed} {frame} {number}");
                assert_eq!(verdict_number(verdict), walker.original.next(seconds), "{when}");
                let balls = walker.others.balls(&mover, &town);
                let bits: Vec<_> = balls.iter().map(ball_bits).collect();
                assert_eq!(bits, walker.original.balls(), "{when}");

                let heading = to_goal.x.atan2(to_goal.y);
                let wanted = Wanted {
                    motion: Motion { direction: Vec3::new(0.0, 0.0, heading), speed: walker.speed },
                    path_heading: heading,
                    deceleration: 300.0,
                    goal: Some(Goal { position: walker.street.to, radius: 20.0 }),
                };
                let outlines: &[Outline] = if heading.abs() < 1.0 { wall.as_slice() } else { &[] };
                let obstacles = Obstacles { balls: if dodges { &balls } else { &[] }, outlines };
                let ours = walker.evasion.next(&wanted, &mover, &obstacles, &limits);
                walker.arbiter.show();
                let (theirs, blocked) = walker.arbiter.next(&game, &wanted, &obstacles, seconds);
                assert_eq!(motion_bits(ours), motion_bits(theirs), "{when}");
                assert_eq!(walker.evasion.blocked.to_bits(), blocked.to_bits(), "{when}");
                counts.turns += u32::from(ours != wanted.motion);
                if verdict == Verdict::Repath {
                    // There is no other way here, but the next path knows who stands there.
                    let errand = Errand { courtesy: Courtesy::Usual, pace: Some(1.0) };
                    // The arbiter has put its own parts into the registry.
                    walker.original.show();
                    walker.original.set_path(&errand);
                    let hazards = walker.others.hazards(&errand, &mover, &going, &town, &settings);
                    assert_eq!(hazards.len(), walker.original.hazards(&errand).len(), "{when}");
                    walker.others.set_path(errand);
                }
                walker.person.direction = direction(ours.direction);
                walker.person.body.motion.speed = ours.speed;
            }
            for walker in &mut walkers {
                let step = walker.person.direction * walker.person.body.motion.speed * seconds;
                walker.person.body.position += step.with_z(0.0);
            }
            for (number, walker) in walkers.iter().enumerate() {
                let is_close =
                    |other: &Walker<'_>| walker.person.body.position.distance(other.person.body.position) < 36.0;
                counts.bumps += u32::from(walkers[..number].iter().any(is_close));
            }
        }
        assert!(is_complete(), "{seed}");
    }
    counts
}

#[test]
#[ignore = "needs the game's executable"]
fn people_cross_a_square_in_the_same_way() {
    let walks = if std::env::var_os("F4_ALL_WALKS").is_some() { 2000 } else { 60 };
    let (careful, careless) = (walk(0..walks, true), walk(0..walks, false));
    println!("{} of {} bumps, {} turns", careful.bumps, careless.bumps, careful.turns);
    assert!(careful.turns > 500 && careless.turns == 0);
    // It is of use, too.
    assert!(careful.bumps * 3 < careless.bumps, "{} {}", careful.bumps, careless.bumps);
}
