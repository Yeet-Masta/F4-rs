//! What emotions look like, and how one becomes another.

use f4_ai::faces::{EXPRESSIONS, Emotions, Expressions, Feeling};
use f4_core::{name::Name, random::Random};
use f4_formats::face::read_emotions;
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
};
use proptest::{collection::vec, prelude::*};

use crate::{game_name, name_at};

/// Where the game keeps what the faces with a handle feel.
const FEELINGS: usize = 0x145a5dc80;

/// A table of emotions that both sides have.
pub struct Table {
    pub emotions: Emotions,
    pub names: Vec<String>,
}

impl Table {
    /// Gives both sides the bytes of a `FaceEmotions.bin`. The game keeps them for as long as it runs.
    pub fn load(game: &Game, bytes: Vec<u8>) -> Self {
        let emotions = read_emotions(&bytes).unwrap();
        let bytes: &'static mut [u8] = bytes.leak();
        // SAFETY: the signature of `SetupStateMachineData`, which takes the bytes of the file.
        let result = unsafe {
            game.function::<unsafe extern "win64" fn(*mut u8, usize) -> i32>(0x1409c25f0)(
                bytes.as_mut_ptr(),
                bytes.len(),
            )
        };
        assert_eq!(result, 0);
        Self {
            names: emotions.iter().map(|emotion| emotion.name.to_string()).collect(),
            emotions: Emotions::new(&emotions).unwrap(),
        }
    }

    /// The owner's table.
    pub fn of_the_game(game: &Game) -> Self {
        let bytes = std::sync::Mutex::new(Vec::new());
        check_archived("faceemotions.bin", |_, contents| {
            *bytes.lock().unwrap() = contents;
            Ok(())
        });
        Self::load(game, bytes.into_inner().unwrap())
    }

    /// A made-up table of `count` emotions, the first of which is the neutral one. Each has some that can follow it, in
    /// any of the first `kinds` ways.
    pub fn made_up(game: &Game, count: u32, kinds: u32, random: &mut Random) -> Self {
        let names: Vec<_> = (0..count)
            .map(|index| if index == 0 { "AnimFaceArchetypeNeutral".to_owned() } else { format!("Emotion{index}") })
            .collect();
        let mut bytes = Vec::new();
        let put = |bytes: &mut Vec<u8>, number: u32| bytes.extend(number.to_le_bytes());
        let text: Vec<u8> = names.iter().flat_map(|name| name.bytes().chain([0])).collect();
        let start = (20 + text.len()).next_multiple_of(4);
        for number in [0x57a7_face, 2, 24, count, start as u32] {
            put(&mut bytes, number);
        }
        bytes.extend(text);
        bytes.resize(start, 0);
        for _ in 0..count as usize * EXPRESSIONS {
            put(&mut bytes, if random.below(3) == 0 { 0 } else { random.unit().to_bits() });
        }
        let changes = 4;
        for emotion in 0..=count {
            put(&mut bytes, emotion * changes);
        }
        for _ in 0..count {
            for change in 1..=changes {
                let kind = random.below(kinds);
                put(&mut bytes, random.below(count));
                put(&mut bytes, kind);
                put(&mut bytes, (change as f32 / changes as f32).to_bits());
                let seconds = random.between(0.05, 1.5).to_bits();
                let neighbor = |random: &mut Random| {
                    if random.below(4) == 0 { u32::MAX } else { random.below(count) }
                };
                let values = match kind {
                    0 | 3 => [random.between(0.5, 8.0).to_bits(), 0, 0],
                    1 => [seconds, random.between(0.1, 1.5).to_bits(), 0],
                    2 => [seconds, 0, 0],
                    4 => [seconds, random.between(-0.1, 1.0).to_bits(), 0],
                    // Without one behind it, the game would read far behind the table.
                    5 => [random.unit().to_bits(), seconds, random.below(count)],
                    6 => {
                        // The same goes for one with neither.
                        let before = neighbor(random);
                        [seconds, before, if before == u32::MAX { random.below(count) } else { neighbor(random) }]
                    }
                    _ => [seconds, random.below(count), 0],
                };
                values.into_iter().for_each(|value| put(&mut bytes, value));
            }
        }
        Self::load(game, bytes)
    }
}

/// How many ways there are in which one emotion can follow another.
const KINDS: u32 = 8;

type ChangeTo = unsafe extern "win64" fn(&usize, &u32, f32) -> i32;
type Update = unsafe extern "win64" fn(&mut Expressions, &u32, f32);

/// The same feeling on both sides, under the game's first handle.
struct Both<'a> {
    game: &'a Game,
    table: &'a Table,
    random: Random,
    ours: (Feeling, Expressions),
    theirs: Expressions,
}

impl<'a> Both<'a> {
    const HANDLE: u32 = 0;

    fn new(game: &'a Game, table: &'a Table, seed: u32) -> Self {
        let mut feeling = [0u32; 9];
        feeling[0] = u32::MAX;
        // SAFETY: what a handle stands for has nine numbers.
        unsafe { *game.global(FEELINGS) = feeling };
        let face = [0.0; EXPRESSIONS];
        Self { game, table, random: game.random(seed), ours: (Feeling::default(), face), theirs: face }
    }

    fn change_to(&mut self, name: &str, seconds: f32) -> Result<(), TestCaseError> {
        // SAFETY: the signature of `FaceEmotionalIdles::TransitionToState`.
        let result =
            unsafe { self.game.function::<ChangeTo>(0x1409c10e0)(&game_name(self.game, name), &Self::HANDLE, seconds) };
        let ours = self.ours.0.change_to(Name::new(name), seconds, &self.table.emotions, &mut self.random);
        prop_assert_eq!(ours.is_some(), result == 0);
        Ok(())
    }

    fn prepare_to_speak(&mut self, name: &str, seconds: f32) -> Result<(), TestCaseError> {
        // SAFETY: the signature of `FaceEmotionalIdles::TransitionForDialogue`.
        let result =
            unsafe { self.game.function::<ChangeTo>(0x1409c1400)(&game_name(self.game, name), &Self::HANDLE, seconds) };
        let ours = self.ours.0.prepare_to_speak(Name::new(name), seconds, &self.table.emotions, &mut self.random);
        prop_assert_eq!(ours.is_some(), result == 0);
        Ok(())
    }

    fn update(&mut self, seconds: f32) -> Result<(), TestCaseError> {
        // SAFETY: the signature of `FaceEmotionalIdles::UpdateInstance`.
        unsafe { self.game.function::<Update>(0x1409c15c0)(&mut self.theirs, &Self::HANDLE, seconds) };
        let (feeling, face) = &mut self.ours;
        feeling.update(face, seconds, &self.table.emotions, &mut self.random);
        for (index, (ours, theirs)) in face.iter().zip(&self.theirs).enumerate() {
            // A curve that begins in its middle has no tension here. The game takes the number of an emotion for one,
            // which is a few times the smallest number that there is.
            let is_same = ours == theirs || (ours - theirs).abs() < f32::MIN_POSITIVE;
            prop_assert!(is_same, "expression {}: {} here, {} in the game", index, ours, theirs);
        }
        // SAFETY: the signature of `GetCurrentExpression`, which gives the address of a name.
        let now = unsafe {
            name_at(self.game.function::<unsafe extern "win64" fn(&u32) -> *const usize>(0x1409c1690)(&Self::HANDLE))
        };
        prop_assert_eq!(feeling.emotion(&self.table.emotions).unwrap_or(Name::new("")), now);
        Ok(())
    }

    /// Goes through changes and lets some time pass after each.
    fn live(&mut self, changes: &[(usize, bool, f32, Vec<f32>)]) -> Result<(), TestCaseError> {
        for (emotion, speaks, seconds, steps) in changes {
            let names = &self.table.names;
            // Sometimes one that does not exist.
            let name = names.get(emotion % (names.len() + 1)).map_or("Nothing", String::as_str);
            if *speaks {
                self.prepare_to_speak(name, *seconds)?;
            } else {
                self.change_to(name, *seconds)?;
            }
            steps.iter().try_for_each(|&step| self.update(step))?;
        }
        Ok(())
    }
}

/// An emotion, whether it is for speaking, how long the change takes, and the seconds of the frames after it.
fn changes(frames: usize) -> impl Strategy<Value = Vec<(usize, bool, f32, Vec<f32>)>> {
    vec((any::<usize>(), prop::bool::weighted(0.2), -0.1f32..1.0, vec(0.0f32..0.3, 0..frames)), 1..8)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn made_up_emotions_follow_each_other(seed in 1u32.., changes in changes(40)) {
        let game = game();
        let table = Table::made_up(&game, 7, KINDS, &mut Random::new(seed));
        Both::new(&game, &table, seed).live(&changes)?;
    }
}

#[test]
#[ignore = "needs the game's files"]
fn the_games_emotions_look_the_same() {
    let game = game();
    let table = Table::of_the_game(&game);
    for name in &table.names {
        let mut original = [0.0; EXPRESSIONS];
        // SAFETY: the signature of `GetValuesForState`.
        let is_known = unsafe {
            let function: unsafe extern "win64" fn(&usize, &mut Expressions) -> bool = game.function(0x1409c1330);
            function(&game_name(&game, name), &mut original)
        };
        assert!(is_known);
        assert_eq!(table.emotions.expressions(Name::new(name)), Some(&original), "{name}");
    }
}

#[test]
#[ignore = "needs the game's files"]
fn the_games_emotions_follow_each_other() {
    let game = game();
    let table = Table::of_the_game(&game);
    let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::with_cases(500));
    runner.run(&(1u32.., changes(100)), |(seed, changes)| Both::new(&game, &table, seed).live(&changes)).unwrap();
}
