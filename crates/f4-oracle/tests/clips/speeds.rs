//! How fast the legs go.

use std::f32::consts::{FRAC_PI_4, PI};

use f4_animation::speeds::{Answer, Change, Contour, Reached, SpeedLimits, Speeds};
use f4_core::{name::Name, random::Random};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
    shading::Memory,
};

use crate::{
    original::{Address, Arena, Scrap, Text, field, with_reader},
    world::{graph_files, some},
};

/// An `AnimationSpeedInformation`.
struct Original<'a> {
    game: &'a Game,
    speeds: Box<Memory>,
}

/// An `AnimationStateAdjustment`: a name, a number, whether that has a fraction, and whether it is for a variable.
#[derive(Clone, Copy)]
#[repr(C)]
struct Adjustment<'a> {
    name: Text<'a>,
    number: u32,
    is_real: bool,
    is_variable: bool,
}

impl<'a> Adjustment<'a> {
    fn of(game: &'a Game, change: Change) -> Self {
        let (name, number, is_real, is_variable) = match change {
            Change::Event(name) => (name, 0, false, false),
            Change::State(name, state) => (name, state.cast_unsigned(), false, true),
            Change::Playback(name, rate) => (name, rate.to_bits(), true, true),
        };
        Self { name: Text::new(game, &name), number, is_real, is_variable }
    }

    fn change(self, game: &Game) -> Change {
        let name = Name::new(&self.name.read(game));
        match (self.is_variable, self.is_real) {
            (false, _) => Change::Event(name),
            (true, false) => Change::State(name, self.number.cast_signed()),
            (true, true) => Change::Playback(name, f32::from_bits(self.number)),
        }
    }
}

impl<'a> Original<'a> {
    fn read(game: &'a Game, data: &[u8]) -> Self {
        let speeds = Memory::new();
        // SAFETY: the signatures of the constructor and of `LoadBinary`. The object is smaller than its place.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_416e_bab0)(&raw const *speeds);
            with_reader(game, data, |reader| {
                let read: unsafe extern "win64" fn(*const Memory, Address) -> bool = game.function(0x1_416e_bb00);
                read(&raw const *speeds, reader);
            });
        }
        Self { game, speeds }
    }

    fn contour(&self, machine: Name) -> Option<Address> {
        type Find = unsafe extern "win64" fn(*const Memory, *const Text, *mut Address) -> bool;
        let mut contour = 0;
        // SAFETY: the signature of `GetContourForStateMachine`.
        let is_found = unsafe {
            let find: Find = self.game.function(0x1_416e_bd40);
            find(&raw const *self.speeds, &Text::new(self.game, &machine), &raw mut contour)
        };
        is_found.then_some(contour)
    }

    fn answer(&self, contour: Address, wanted: f32, direction: f32, last: &[Change]) -> Answer {
        type Ask = unsafe extern "win64" fn(Address, *const f32, f32, Address, *mut f32, Address) -> i32;
        let (before, after) = (Arena::new(self.game), Arena::new(self.game));
        last.iter().for_each(|&change| before.add(self.game, Adjustment::of(self.game, change)));
        let mut speed = 0.0;
        // SAFETY: the signature of `GetGraphSpeedForRequestedSpeedAndDirection`, whose lists have adjustments.
        unsafe {
            let ask: Ask = self.game.function(0x1_416e_b7d0);
            let response = ask(contour, &wanted, direction, before.address(), &raw mut speed, after.address());
            let speed = match response {
                0 => None,
                1 => Some(Reached::Exactly(speed)),
                2 => Some(Reached::Nearly(speed)),
                other => panic!("response {other}"),
            };
            let changes = after.items::<Adjustment>().into_iter().map(|change| change.change(self.game)).collect();
            Answer { speed, changes }
        }
    }

    fn best_speeds(&self, contour: Address, direction: f32) -> Vec<f32> {
        /// The place of `GetOptimalSpeedsForDirectionImpl` in the table of a contour.
        const BEST: usize = 0x10;
        let mut speeds = Scrap::<f32>::empty();
        // SAFETY: the signature of the function, which each contour has.
        unsafe {
            let function = field(field(contour, 0), BEST);
            let ask: unsafe extern "win64" fn(Address, f32, *mut Scrap<f32>) -> bool = self.game.function(function);
            let is_found = ask(contour, direction, &raw mut speeds);
            assert_eq!(is_found, !speeds.items().is_empty());
        }
        speeds.items().to_vec()
    }
}

fn assert_same(ours: &Answer, theirs: &Answer, about: std::fmt::Arguments) {
    let same_change = |one: &Change, other: &Change| match (one, other) {
        (Change::Playback(name, rate), Change::Playback(their_name, their_rate)) => {
            name == their_name && same(*rate, *their_rate)
        }
        _ => one == other,
    };
    let is_same = match (ours.speed, theirs.speed) {
        (Some(Reached::Exactly(one)), Some(Reached::Exactly(other)))
        | (Some(Reached::Nearly(one)), Some(Reached::Nearly(other))) => same(one, other),
        (one, other) => one.is_none() && other.is_none(),
    } && ours.changes.len() == theirs.changes.len()
        && ours.changes.iter().zip(&theirs.changes).all(|(one, other)| same_change(one, other));
    assert!(is_same, "{about}: {ours:?}, {theirs:?}");
}

/// Directions that are likely to be at a border of something.
fn any_direction(random: &mut Random) -> f32 {
    let eighth = random.integer_between(-4, 5) as f32 * FRAC_PI_4;
    match random.below(6) {
        0 => eighth,
        1 => eighth + random.signed_unit() * 0.04,
        // What counts as the same, and as near enough to use.
        2 => eighth + [-15_f32, -1.0, 1.0, 15.0][random.below(4) as usize].to_radians(),
        _ => random.signed_unit() * PI,
    }
}

/// Asks both the same for a contour, and counts the kinds of answers.
fn compare(
    original: &Original,
    limits: &SpeedLimits,
    contour: &Contour,
    theirs: Address,
    random: &mut Random,
    machine: Name,
    counts: &mut [usize; 3],
) {
    let mut last = Vec::new();
    for _ in 0..12 {
        let direction = any_direction(random);
        let best = contour.best_speeds(direction);
        assert_eq!(best, original.best_speeds(theirs, direction), "{machine} {direction}");
        let wanted = match (random.below(4), best.first()) {
            (0, Some(&speed)) => speed,
            (1, _) => 0.0,
            _ => random.between(0.0, 600.0),
        };
        let ours = contour.answer(limits, wanted, direction, &last);
        let their = original.answer(theirs, wanted, direction, &last);
        assert_same(&ours, &their, format_args!("{machine} {wanted} {direction} {last:?}"));
        counts[match ours.speed {
            None => 0,
            Some(Reached::Exactly(_)) => 1,
            Some(Reached::Nearly(_)) => 2,
        }] += 1;
        if random.below(3) != 0 {
            last = ours.changes;
        }
    }
}

#[test]
#[ignore = "needs the game and its files"]
fn legs_go_as_fast_as_in_the_game() {
    let game = &mut *game();
    let files = graph_files(game.behaviors(), "AnimationSpeedInfo");
    assert!(files.len() > 3000);
    let mut random = Random::new(23);
    let mut counts = [0; 3];
    let mut machines = 0;
    for (number, path) in some(files.values(), 150).into_iter().enumerate() {
        let data = game.behaviors().file(path).unwrap();
        // The limits count while a file is read, too.
        let limits: SpeedLimits = game.settings(if number % 3 == 0 { number as u32 } else { 0 });
        let speeds = Speeds::read(&data, &limits).unwrap();
        let original = Original::read(game, &data);
        let mut names: Vec<_> = speeds.machines().collect();
        names.sort_by_key(|name| name.to_ascii_lowercase());
        for machine in names {
            let theirs = original.contour(machine).unwrap();
            compare(&original, &limits, speeds.contour(machine).unwrap(), theirs, &mut random, machine, &mut counts);
            machines += 1;
        }
    }
    game.settings::<SpeedLimits>(0);
    println!("{machines} state machines; answers that there are none, are exact, and are near: {counts:?}");
    assert!(machines > 3000 && counts.iter().all(|&count| count > 500), "{counts:?}");
}

/// Contours that are made up, in any version.
struct Writer<'a> {
    version: u32,
    random: &'a mut Random,
    data: Vec<u8>,
}

impl Writer<'_> {
    fn whole(&mut self, number: u32) {
        self.data.extend(number.to_le_bytes());
    }

    fn reals<const N: usize>(&mut self, numbers: [f32; N]) {
        self.data.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
    }

    /// One of some names, or none.
    fn name(&mut self, names: &[&str]) {
        let index = self.random.below(names.len() as u32 + 1) as usize;
        self.text(names.get(index).copied().unwrap_or_default());
    }

    fn text(&mut self, text: &str) {
        self.data.push(text.len() as u8 + 1);
        self.data.extend(text.bytes().chain([0]));
    }

    fn speed(&mut self) -> f32 {
        self.random.below(5) as f32 * 100.0 + 50.0
    }

    fn contour(&mut self, depth: u32) {
        match self.random.below(if depth < 3 { 5 } else { 2 }) {
            0 => self.clip(),
            1 => self.samples(),
            _ => self.choice(depth),
        }
        if self.version >= 4 {
            self.name(&["Start", "Turn"]);
            self.name(&["iState", "iOther"]);
            let state = self.random.integer_between(-1, 3);
            self.whole(state.cast_unsigned());
        }
        if self.version >= 5 {
            self.reals([1.0]);
        }
    }

    fn clip(&mut self) {
        self.text("IndividualClipAnimationSpeedContour");
        let direction = any_direction(self.random);
        // Something that stays where it is has no direction.
        let length = if self.random.below(6) == 0 { 0.0 } else { 100.0 };
        let up = self.random.unit();
        self.reals([direction.sin() * length, direction.cos() * length, up]);
        self.name(&["Rate", "Rate"]);
        let speed = self.speed();
        self.reals([speed]);
    }

    fn samples(&mut self) {
        self.text("SpeedSampledAnimationSpeedContour");
        self.whole(0);
        self.reals([0.0; 4]);
        let is_signed = self.random.below(2) == 0;
        let mut directions: Vec<_> = (0..self.random.below(6)).map(|_| any_direction(self.random)).collect();
        if !is_signed {
            directions.iter_mut().filter(|angle| **angle < 0.0).for_each(|angle| *angle += 2.0 * PI);
        }
        directions.sort_by(f32::total_cmp);
        self.whole(directions.len() as u32);
        for &direction in &directions {
            self.reals([direction]);
            // Without any, the original reads what is in front of a list.
            let count = self.random.below(4) + 1;
            self.whole(count);
            let mut speed = 0.0;
            for _ in 0..count {
                // Two can have the same speed.
                speed += self.random.below(3) as f32 * 50.0;
                let input = self.random.unit();
                self.reals([input, speed]);
            }
        }
        if self.version >= 3 {
            self.whole(directions.len() as u32);
            for direction in directions {
                let speed = self.speed();
                self.reals([direction, speed]);
            }
        }
        if self.version >= 6 {
            self.data.push(is_signed.into());
        }
    }

    fn choice(&mut self, depth: u32) {
        self.text("CollectionAnimationSpeedContourName");
        let count = self.random.below(5);
        self.whole(count);
        (0..count).for_each(|_| self.contour(depth + 1));
        if self.version >= 2 {
            self.data.push(self.random.below(2) as u8);
        }
    }
}

/// Files of all versions, with states and directions in any order, which the editor does not write.
#[test]
#[ignore = "needs the game and its files"]
fn made_up_contours_are_the_same() {
    let game = &mut *game();
    game.behaviors();
    let mut random = Random::new(41);
    let mut counts = [0; 3];
    for round in 0..4000 {
        let version = random.below(6) + 1;
        let mut file = Writer { version, random: &mut random, data: Vec::new() };
        file.whole(version);
        file.whole(1);
        file.text("Machine");
        file.contour(0);
        let data = file.data;
        let limits: SpeedLimits = game.settings(if round % 2 == 0 { round } else { 0 });
        let speeds = Speeds::read(&data, &limits).unwrap();
        let original = Original::read(game, &data);
        let machine = Name::new("Machine");
        let (contour, theirs) = (speeds.contour(machine).unwrap(), original.contour(machine).unwrap());
        compare(&original, &limits, contour, theirs, &mut random, machine, &mut counts);
    }
    game.settings::<SpeedLimits>(0);
    println!("made up: none, exact, near: {counts:?}");
    assert!(counts.iter().all(|&count| count > 1000), "{counts:?}");
}
