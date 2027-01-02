//! Whole rounds of V.A.T.S., frame by frame: what is ordered, in which order, and what is left to do. The camera goes
//! along the paths of the owner's plugins.

use f4_ai::values::Action as Act;
use f4_core::random::Random;
use f4_forms::{Link, camera::CameraPath};
use f4_gameplay::vats::{
    Vats, VatsSettings,
    command::{Aim, Command, Deed, Hit, State},
    news::Blow,
    playback::Quit,
    stage::{Order, Spot},
};

use super::{
    layout,
    original::{Line, REPLACED, Theirs, state_of},
    owned::owned,
    prepared, with_all,
    world::{LIMBS, Ours, PEOPLE, PLAYER, SHOTS, Said, THING, World, action_number, key, person, shot, shot_key},
};

/// Functions of the game.
const UPDATE: usize = 0x1_40fe_23e0;
const SET_MODE: usize = 0x1_40fe_0780;
const SHOW_DEATH: usize = 0x1_40fe_1e30;
const QUIT: usize = 0x1_40fe_20e0;
const FORCE_PATH: usize = 0x1_40fe_39e0;
const FORCE_FIRST_PERSON: usize = 0x1_40fe_10c0;
const TAKE_BACK: usize = 0x1_40fe_3f00;
const CAN_BE_CRITICAL: usize = 0x1_40fe_3fb0;
const USE_CRITICAL: usize = 0x1_40fe_4080;
const HEAR_SHOT: usize = 0x1_40fe_5290;
const HEAR_MODEL: usize = 0x1_40fe_5510;
const HEAR_BLOW: usize = 0x1_40fe_55d0;
const HEAR_DEATH: usize = 0x1_40fe_5930;

/// Both sides of one round after the other.
struct Both<'g> {
    world: World,
    settings: VatsSettings,
    ours: Vats,
    theirs: Theirs<'g>,
    looked_at: Option<Spot>,
    searches: bool,
    walk: Random,
    /// What was done last, for messages.
    last: &'static str,
    counts: Counts,
}

/// How often what happened, so that a test sees that it was about something.
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    frames: u32,
    rounds: u32,
    orders: u32,
    shots: u32,
    criticals: u32,
    strangers: u32,
    paired: u32,
}

impl Both<'_> {
    /// Does something on both sides and compares what they say and have then.
    fn both<A: PartialEq + std::fmt::Debug>(
        &mut self,
        what: &'static str,
        ours: impl FnOnce(&mut Vats, &VatsSettings, &mut Ours<'_>) -> A,
        theirs: impl FnOnce(&mut Theirs<'_>) -> A,
    ) -> A {
        let seed = self.walk.number();
        let mut stage = Ours::new(&self.world, Random::new(seed), self.looked_at, self.searches);
        let answer = ours(&mut self.ours, &self.settings, &mut stage);
        let Ours { said, center, marks, looked_at, searches, .. } = stage;
        (self.looked_at, self.searches) = (looked_at, searches);
        self.theirs.game.random(seed);
        let their_answer = theirs(&mut self.theirs);
        let (last, frames) = (self.last, self.counts.frames);
        let here = format!("{what} after {last} in frame {frames}");
        let (mut said, mut heard) = (said, self.theirs.hear());
        // The same time twice is the same as once. The original says so again when somebody may not go on.
        for side in [&mut said, &mut heard] {
            side.dedup_by(|a, b| matches!(a, Said::Order(Order::Time(_))) && a == b);
        }
        if said != heard {
            let same = said.iter().zip(&heard).take_while(|(a, b)| a == b).count();
            let queue = self.ours.queue.iter().collect::<Vec<_>>();
            panic!(
                "{here}: after {same} of {:?}\n ours {:?}\n theirs {:?}\n{queue:#?}",
                &said[..same],
                &said[same..],
                &heard[same..]
            );
        }
        assert_eq!(answer, their_answer, "{here}");
        assert_eq!(center, self.theirs.center(), "{here}");
        let mut marks = marks;
        marks.sort_by_key(|&(shot, mark)| (shot, mark as u8));
        marks.dedup();
        assert_eq!(marks, self.theirs.marks(), "{here}");
        self.compare(&here);
        self.counts.orders += said.len() as u32;
        self.last = what;
        answer
    }

    fn compare(&self, here: &str) {
        let ours = &self.ours;
        let on: u32 = self.theirs.vats.get(layout::IS_ON);
        assert_eq!(ours.is_on(), on == 1, "{here}");
        let [first, last] = ours.flying().map(|flying| flying.map(shot));
        let who = [ours.attacker().map(person), ours.target().map(person), first, last];
        assert_eq!(who, self.theirs.who(), "{here}");
        let lines: Vec<Line> = ours.queue.iter().map(line).collect();
        assert_eq!(lines, self.theirs.lines(), "{here}");
        assert_eq!(ours.queue.targets() as u32, self.theirs.count_targets(), "{here}");
        let (left, shot) = self.theirs.shot();
        assert_eq!(ours.director.seconds_left(), left, "{here}");
        assert_eq!(ours.director.shot().map_or(0, |shot| shot.id.0), shot, "{here}");
    }

    fn one_in(&mut self, count: u32) -> bool {
        self.walk.below(count) == 0
    }

    /// Plans some commands, and begins.
    fn begin(&mut self) {
        const DEEDS: [Act; 8] = [
            Act::Shot,
            Act::Shot,
            Act::Shot,
            Act::Unarmed,
            Act::OneHanded,
            Act::TwoHanded,
            Act::DrawWeapon,
            Act::Spell,
        ];
        // Most rounds are about one kind of weapon.
        let usual = DEEDS[self.walk.below(8) as usize];
        for _ in 0..1 + self.walk.below(5) {
            let deed = if self.one_in(8) { DEEDS[self.walk.below(8) as usize] } else { usual };
            let target = 2 + self.walk.below(3) as usize;
            let aim = match self.walk.below(12) {
                0 => None,
                _ if target == THING => Some(Aim { at: key(target), part: None }),
                _ => Some(Aim { at: key(target), part: Some(LIMBS[self.walk.below(3) as usize]) }),
            };
            let deed = if self.one_in(40) { Deed::Nothing } else { Deed::Act(deed) };
            let mut command = Command::new(deed, (!self.one_in(40)).then_some(key(target)));
            command.aim = aim;
            command.shots = 1 + if self.one_in(3) { self.walk.below(10) as u8 } else { 0 };
            command.cost = self.walk.unit() * 50.0;
            command.fake_part = if self.one_in(4) { 0.5 } else { 0.0 };
            command.damage_factor = self.walk.unit() + 1.0;
            command.loaded = self.walk.below(10);
            command.state = State::WAITS | State::MAY_CHAIN;
            command.state.set(State::HITS, !self.one_in(4));
            command.state.set(State::MAY_WARP, command.deed.is_blow());
            if self.one_in(10) {
                command.state.insert(State::CRITICAL | State::CRITICAL_NEXT | State::HITS);
            }
            self.theirs.push(&command);
            self.ours.queue.push(command);
            if self.ours.queue.len() > 1 && self.one_in(10) {
                self.ours.queue.pop();
                self.theirs.call(TAKE_BACK, [0; 3]);
            }
        }
        self.ours.stranger = Some(key(super::world::STRANGER));
        self.both(
            "start",
            |ours, settings, stage| ours.start(settings, stage),
            |theirs| {
                theirs.call(SET_MODE, [1, 0, 0]);
            },
        );
        self.counts.rounds += 1;
    }

    /// Lets something happen that V.A.T.S. hears of.
    fn happen(&mut self) {
        let Some(first) = self.ours.queue.iter().next() else { return };
        let (is_blow, is_attack) = (first.deed.is_blow(), first.deed.is_attack());
        if is_attack && !is_blow && self.one_in(3) {
            self.shoot();
        }
        if (is_blow || self.one_in(30)) && self.one_in(3) {
            self.strike();
        }
        if self.one_in(25) {
            self.die();
        }
        if self.one_in(5) {
            let projectile = self.walk.below(SHOTS as u32) as usize;
            self.both(
                "a model",
                |ours, settings, stage| ours.hear_model(settings, &owned().forms, stage, shot_key(projectile)),
                |theirs| {
                    let projectile = theirs.projectile(projectile);
                    theirs.call_part(layout::SINKS[1], HEAR_MODEL, &projectile);
                },
            );
        }
    }

    fn shoot(&mut self) {
        let shooter = if self.one_in(10) { 2 } else { self.ours.attacker().map_or(PLAYER, person) };
        let weapon = self.world.people[shooter].weapon.map_or(0, |weapon| weapon.flags);
        let count = self.walk.below(4) as usize;
        let first = self.walk.below(SHOTS as u32) as usize;
        let shots: Vec<_> = (0..count).map(|place| (first + place) % SHOTS).collect();
        let keys: Vec<_> = shots.iter().map(|&shot| shot_key(shot)).collect();
        self.both(
            "a shot",
            |ours, settings, stage| ours.hear_shot(settings, &owned().forms, stage, (key(shooter), weapon), &keys),
            |theirs| {
                let shots: Vec<_> = shots.iter().map(|&shot| theirs.projectile(shot)).collect();
                let list = [0, shots.as_ptr().addr(), 0, shots.len()];
                let weapon = [theirs.weapon(shooter), 0];
                let event = [weapon.as_ptr().addr(), theirs.person(Some(shooter)), list.as_ptr().addr()];
                theirs.call_part(layout::SINKS[0], HEAR_SHOT, &event);
            },
        );
        self.counts.shots += 1;
    }

    fn strike(&mut self) {
        let cause = if self.one_in(8) { Some(3) } else { self.ours.attacker().map(person) };
        let target = if self.one_in(8) { Some(1) } else { self.ours.target().map(person) };
        let is_first = !self.one_in(8);
        let command = self.ours.queue.first().filter(|_| is_first);
        let blow = Blow { cause: cause.map(key), target: target.map(key), command, hit: Hit::empty() };
        self.both(
            "a blow",
            |ours, settings, stage| ours.hear_blow(settings, stage, &blow),
            |theirs| {
                let mut event = [0usize; 0x40];
                let [cause, target] = [cause, target].map(|who| theirs.person(who));
                (event[0], event[1]) = (target, cause);
                event[0x78 / 8] = if is_first { theirs.commands()[0] } else { 0 };
                theirs.call_part(layout::SINKS[2], HEAR_BLOW, &event);
            },
        );
    }

    fn die(&mut self) {
        let killer = if self.one_in(8) { None } else { self.ours.attacker().map(person) };
        let victim = if self.one_in(8) { 1 } else { self.ours.target().map_or(3, person) };
        self.both(
            "a death",
            |ours, _, stage| ours.hear_death(stage, key(victim), killer.map(key)),
            |theirs| {
                let event = [theirs.person(Some(victim)), theirs.person(killer), 0];
                theirs.call_part(layout::SINKS[3], HEAR_DEATH, &event);
            },
        );
    }

    /// Keeps the player from going over to a blow whose target is gone, if nothing comes after it. The game then reads
    /// behind the end of its list.
    fn avoid_empty_chain(&mut self) {
        let is_there = |command: &Command| {
            let target = command.target.map(|target| &self.world.people[person(target)]);
            target.is_some_and(|target| !target.is_gone && !target.body.is_dead)
        };
        if !self.ours.queue.iter().skip(1).any(is_there) {
            self.world.people[PLAYER].first_swing = 0;
        }
    }

    /// Keeps those there who are in an animation with the player. The game crashes if they are gone.
    fn keep_partners(&mut self) {
        for command in self.ours.queue.iter().filter(|command| command.is(State::PAIRED)) {
            if let Some(target) = command.target {
                self.world.people[person(target)].is_gone = false;
            }
        }
    }

    fn step(&mut self, paths: &[Link<CameraPath>]) {
        self.world.change(&mut self.walk, paths);
        let seconds = if self.one_in(6) { self.walk.unit() } else { 0.01 + self.walk.unit() * 0.1 };
        self.keep_partners();
        self.avoid_empty_chain();
        self.theirs.show(&self.world, seconds);
        if !self.ours.is_on() {
            self.begin();
        }
        self.happen();
        self.both("asking", |ours, _, _| ours.can_be_critical(), |theirs| theirs.call(CAN_BE_CRITICAL, [0; 3]));
        if self.one_in(12) {
            let is_used = self.both(
                "a wish",
                |ours, _, stage| ours.use_critical(stage),
                |theirs| theirs.call(USE_CRITICAL, [0; 3]),
            );
            self.counts.criticals += u32::from(is_used);
        }
        if self.one_in(150) {
            let [even_in_death, finishes, drops_shots] = [(); 3].map(|()| self.one_in(2));
            let quit = Quit { even_in_death, finishes, drops_shots };
            self.both(
                "quitting",
                |ours, _, stage| ours.quit(quit, stage),
                |theirs| {
                    theirs.call(QUIT, [even_in_death, finishes, drops_shots].map(usize::from));
                },
            );
        }
        if self.one_in(100) {
            let forced = (!self.one_in(3)).then(|| paths[self.walk.below(paths.len() as u32) as usize]);
            let first_person = self.one_in(2);
            self.both(
                "choosing a view",
                |ours, _, _| {
                    ours.director.forced_path = forced;
                    ours.director.first_person = first_person;
                },
                |theirs| {
                    theirs.call(FORCE_PATH, [theirs.path(forced), 0, 0]);
                    theirs.call(FORCE_FIRST_PERSON, [usize::from(first_person), 0, 0]);
                },
            );
        }
        if self.one_in(300) {
            self.both(
                "dying",
                |ours, settings, stage| ours.show_death(settings, stage),
                |theirs| {
                    theirs.call(SHOW_DEATH, [0; 3]);
                },
            );
        }
        self.both(
            "a frame",
            |ours, settings, stage| ours.update(settings, &owned().forms, stage, seconds),
            |theirs| {
                theirs.call(UPDATE, [0; 3]);
            },
        );
        let first = self.ours.queue.iter().next();
        self.counts.paired += u32::from(first.is_some_and(|first| first.is(State::PAIRED)));
        self.counts.strangers += u32::from(first.is_some_and(|first| first.is(State::BY_STRANGER)));
        self.counts.frames += 1;
    }
}

/// A command of ours in numbers.
fn line(command: &Command) -> Line {
    let Command { cost, least_seconds, delay, fake_part, damage_factor, .. } = *command;
    (
        action_number(command.deed),
        command.target.map(person),
        command.aim,
        command.hit.bits(),
        [cost, least_seconds, delay, fake_part, damage_factor].map(f32::to_bits),
        [command.loaded, command.shots.into()],
        state_of(command.state),
        command.effect.map_or(0, |spell| spell.id.0),
    )
}

/// The Mysterious Stranger is known by their record, and forgotten with all others.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_stranger_is_known() {
    const MEET: usize = 0x1_40fe_0690;
    const FORGET: usize = 0x1_40fe_06c0;
    /// Where the game has the record of the Mysterious Stranger, and somebody theirs.
    const RECORD: usize = 0x1_459d_c520;
    const RECORD_OF_PERSON: usize = 0xe0;
    const STRANGER_RECORD: usize = 0x55;

    let mut game = prepared();
    let paths: Vec<_> = owned().forms.camera_paths.iter().map(|path| Link::new(path.id)).collect();
    // SAFETY: as below, and the place of a pointer in the image.
    unsafe {
        with_all(&mut game, REPLACED, |game| {
            let mut walk = Random::new(1);
            let world = World::new(&mut walk, &paths);
            let mut theirs = Theirs::new(game, &world);
            *game.global::<usize>(RECORD) = STRANGER_RECORD;
            let mut ours = Vats::default();
            theirs.call(FORGET, [0; 3]);
            let mut changes = 0;
            for _ in 0..1000 {
                let who = walk.below(PEOPLE as u32) as usize;
                let is_stranger = walk.below(3) == 0;
                let before = ours.stranger;
                if walk.below(4) == 0 {
                    ours.forget_people();
                    theirs.call(FORGET, [0; 3]);
                } else {
                    super::original::change(who, |person| {
                        person.set(RECORD_OF_PERSON, if is_stranger { STRANGER_RECORD } else { 1 });
                    });
                    if is_stranger {
                        ours.meet_stranger(key(who));
                    }
                    theirs.call(MEET, [theirs.person(Some(who)), 0, 0]);
                }
                let stranger: usize = theirs.vats.get(layout::STRANGER);
                assert_eq!(theirs.person(ours.stranger.map(person)), stranger);
                changes += u32::from(before != ours.stranger);
            }
            assert!(changes > 100, "{changes}");
        });
    }
}

/// Compares some walks of so many frames.
fn compare(seeds: std::ops::Range<u32>, frames: u32) {
    let mut game = prepared();
    let forms = &owned().forms;
    let paths: Vec<_> = forms.camera_paths.iter().map(|path| Link::new(path.id)).collect();
    // SAFETY: the stand-ins take the arguments of the originals that they look at.
    unsafe {
        with_all(&mut game, REPLACED, |game| {
            let mut counts = Counts::default();
            for seed in seeds {
                // Every third walk is with the settings of the game.
                let settings = game.settings(if seed % 3 == 0 { 0 } else { seed });
                let mut walk = Random::new(seed + 1);
                let world = World::new(&mut walk, &paths);
                let theirs = Theirs::new(game, &world);
                let ours = Vats::default();
                let mut both = Both {
                    world,
                    settings,
                    ours,
                    theirs,
                    looked_at: None,
                    searches: false,
                    walk,
                    last: "nothing",
                    counts,
                };
                for _ in 0..frames {
                    both.step(&paths);
                }
                counts = both.counts;
            }
            println!("{counts:?}");
            let Counts { criticals, strangers, paired, shots, .. } = counts;
            assert!([criticals, strangers, paired, shots].iter().all(|&count| count > 20), "{counts:?}");
        });
    }
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn whole_rounds() {
    compare(0..400, 600);
}
