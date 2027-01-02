//! `f4_ai::faces::lips` against the game: lines that move faces, and things that talk.

use std::{
    env,
    ffi::c_void,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use f4_ai::faces::{
    BlinkSettings, EXPRESSIONS, Emotions, Expressions, Face, FaceFrame, FaceRules, FaceSettings, Speech,
    lips::{Line, LipSettings, Playback, Pronunciation, Swing, opening},
};
use f4_core::random::Random;
use f4_formats::{
    archive::Archive,
    face::{Emotion, read_emotions},
    sound::{Coding, Sound},
    voice::{Lips, Voice},
};
use f4_oracle::{
    data::{check_archived, each, folder, path_of},
    game::{Game, game},
};
use proptest::{collection::vec, prelude::*};

/// Memory that the game takes for one of its objects. All of it is zero at first.
struct Object(Box<[u128]>);

impl Object {
    fn new(size: usize) -> Self {
        Self(vec![0; size.div_ceil(16)].into())
    }

    fn address(&self) -> usize {
        self.0.as_ptr().expose_provenance()
    }

    fn place<T>(&self, offset: usize) -> *mut T {
        assert!(offset + size_of::<T>() <= size_of_val(&*self.0));
        // The game changes the memory behind Rust's back, so that all goes through the exposed address.
        std::ptr::with_exposed_provenance_mut(self.address() + offset)
    }

    fn set<T: Copy>(&self, offset: usize, value: T) {
        // SAFETY: `place` has checked that it lies within the object, which only this thread uses.
        unsafe { self.place::<T>(offset).write_unaligned(value) };
    }

    fn get<T: Copy>(&self, offset: usize) -> T {
        // SAFETY: as in `set`. Tests only ask for numbers and arrays of them.
        unsafe { self.place::<T>(offset).read_unaligned() }
    }
}

/// Changes a global variable of the game.
fn set_global<T>(game: &Game, address: usize, value: T) {
    // SAFETY: the tests give the address and type of a variable, and nothing else runs in the game.
    unsafe { *game.global::<T>(address) = value };
}

/// What the stand-ins for the game's functions know.
struct Around {
    playback: Playback,
    /// The file that the game reads, and how far it got.
    file: (Vec<u8>, usize),
    /// Where the game has put the animation of a thing.
    thing: f32,
}

static AROUND: Mutex<Around> = Mutex::new(Around { playback: Playback::Missing, file: (Vec::new(), 0), thing: 0.0 });

fn around<R>(action: impl FnOnce(&mut Around) -> R) -> R {
    action(&mut AROUND.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Stands in for `BSSoundHandle::IsValid`.
extern "win64" fn has_sound(_sound: usize) -> bool {
    around(|around| around.playback != Playback::Missing)
}

/// Stands in for `BSSoundHandle::IsPlaying`.
extern "win64" fn is_playing(_sound: usize) -> bool {
    around(|around| matches!(around.playback, Playback::At(_)))
}

/// Stands in for `BSSoundHandle::GetPlaybackPosition`.
extern "win64" fn milliseconds(_sound: usize) -> u32 {
    around(|around| if let Playback::At(position) = around.playback { position.as_millis() as u32 } else { 0 })
}

/// Stands in for `BSIOStreamTraits::Read`.
extern "win64" fn read(_stream: usize, to: *mut u8, count: u32) -> u32 {
    around(|around| {
        let (bytes, position) = &mut around.file;
        let count = (count as usize).min(bytes.len() - *position);
        // SAFETY: the game has room for as many bytes as it asks for.
        unsafe { to.copy_from_nonoverlapping(bytes[*position..].as_ptr(), count) };
        *position += count;
        count as u32
    })
}

/// Stands in for `BSIOStreamTraits::Seek`. The reader of lines only goes to places that it counts from the start.
extern "win64" fn seek(_stream: usize, position: i32, from: u32) -> u32 {
    assert_eq!(from, 0);
    around(|around| around.file.1 = position as usize);
    0
}

/// A sound system that does not say that faces go on without their lines.
extern "win64" fn sound_system() -> *const u32 {
    static SYSTEM: [u32; 0x100] = [0; 0x100];
    SYSTEM.as_ptr()
}

/// Stands in for the function that finds what a thing says.
extern "win64" fn what_it_says(thing: usize) -> usize {
    thing
}

/// Stands in for `NiControllerSequence::Update`.
extern "win64" fn move_thing(_animation: usize, time: f32, _always: bool) -> bool {
    around(|around| around.thing = time);
    true
}

extern "win64" fn nothing() {}

/// The game, without the parts that lines need and that do not run here.
fn prepare(game: &mut Game) {
    // SAFETY: the signatures of the originals. Nobody looks at what `nothing` gives: it takes the variables of graphs.
    unsafe {
        game.replace(0x141ac81f0, has_sound as *const c_void);
        game.replace(0x141ac8150, is_playing as *const c_void);
        game.replace(0x141ac87e0, milliseconds as *const c_void);
        game.replace(0x141cc5a20, read as *const c_void);
        game.replace(0x141cc5ae0, seek as *const c_void);
        game.replace(0x141ac9a70, sound_system as *const c_void);
        game.replace(0x14008f5c0, what_it_says as *const c_void);
        game.replace(0x141c14c80, move_thing as *const c_void);
        game.replace(0x14081edf0, nothing as *const c_void);
        game.replace(0x1409c5010, nothing as *const c_void);
    }
}

/// A line as the game has it in memory. It is never freed.
struct TheirLips {
    /// What handles of lines point to.
    entry: Object,
    lips: usize,
}

impl TheirLips {
    const STATE: usize = 0xc;
    const LIPS: usize = 0x20;

    /// Lets the game read a `.fuz` or `.lip` file.
    fn read(game: &Game, bytes: Vec<u8>) -> Self {
        const SIZE: usize = 8;
        /// Loaded, and with enough users that the game does not take it down.
        const LOADED: u32 = 0x3000_1000;

        let source = Object::new(0x20);
        source.set(SIZE, bytes.len() as u32);
        let stream = Object::new(0x20);
        stream.set(8, source.address());
        around(|around| around.file = (bytes, 0));
        // SAFETY: the signature of `LipSynchAnim::LoadFromStream`.
        let lips = unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1401d5600)(stream.address()) };
        assert_ne!(lips, 0, "the game cannot read the line");
        let entry = Object::new(0x40);
        entry.set(Self::STATE, LOADED);
        entry.set(Self::LIPS, lips);
        Self { entry, lips }
    }
}

/// What lines look like on faces, for both sides.
struct Table {
    emotions: Vec<Emotion>,
    men: Pronunciation,
    women: Pronunciation,
}

impl Table {
    /// Gives both sides the bytes of a `FaceEmotions.bin`, which the game keeps for as long as it runs.
    fn load(game: &Game, bytes: Vec<u8>) -> Self {
        const SOUNDS: usize = 0x1458d5640;
        const GESTURES: usize = 0x1458d9ed0;

        let emotions = read_emotions(&bytes).unwrap();
        let bytes: &'static mut [u8] = bytes.leak();
        // The game begins like this. Here it has read another table before.
        set_global(game, SOUNDS, [[[0.0f32; EXPRESSIONS]; 43]; 2]);
        set_global(game, GESTURES, [[[0.0f32; EXPRESSIONS]; 17]; 2]);
        // SAFETY: the signatures of `SetupStateMachineData`, which takes the bytes of the file, and of
        // `FillPhonemesAndModifiersFromStates`.
        unsafe {
            let load: unsafe extern "win64" fn(*mut u8, usize) -> i32 = game.function(0x1409c25f0);
            assert_eq!(load(bytes.as_mut_ptr(), bytes.len()), 0);
            game.function::<unsafe extern "win64" fn()>(0x1409c2a40)();
        }
        let [men, women] = [false, true].map(|is_female| Pronunciation::new(&emotions, is_female));
        Self { emotions, men, women }
    }

    /// The owner's table.
    fn of_the_game(game: &Game) -> Self {
        let bytes = Mutex::new(Vec::new());
        check_archived("faceemotions.bin", |_, contents| {
            *bytes.lock().unwrap() = contents;
            Ok(())
        });
        Self::load(game, bytes.into_inner().unwrap())
    }

    /// A made-up table with looks for most sounds and gestures, some of them twice, that are also below 0 and above 1.
    fn made_up(game: &Game, random: &mut Random) -> Self {
        /// The game's names of sounds and gestures, first those for men.
        const NAMES: [(usize, usize); 2] = [(0x1436d9c90, 2 * 43), (0x1436d9f60, 2 * 17)];

        let mut names = vec!["AnimFaceArchetypeNeutral".to_owned()];
        for (address, count) in NAMES {
            for index in 0..count {
                // SAFETY: the list has as many pointers to text that ends with a zero byte.
                let name = unsafe { f4_oracle::game::text(*game.global::<*const u8>(address + 8 * index)) };
                let times = [0, 1, 1, 1, 1, 1, 1, 2][random.below(8) as usize];
                names.extend(std::iter::repeat_n(name, times));
            }
        }
        let text: Vec<u8> = names.iter().flat_map(|name| name.bytes().chain([0])).collect();
        let start = (20 + text.len()).next_multiple_of(4);
        let count = names.len() as u32;
        let mut bytes: Vec<u8> =
            [0x57a7_face, 2, 24, count, start as u32].into_iter().flat_map(u32::to_le_bytes).collect();
        bytes.extend(text);
        bytes.resize(start, 0);
        for _ in 0..names.len() * EXPRESSIONS {
            let strength = if random.below(2) == 0 { 0.0 } else { random.between(-0.2, 1.2) };
            bytes.extend(strength.to_le_bytes());
        }
        // No emotion follows another.
        bytes.resize(bytes.len() + 4 * (names.len() + 1), 0);
        Self::load(game, bytes)
    }

    fn of(&self, is_female: bool) -> &Pronunciation {
        if is_female { &self.women } else { &self.men }
    }
}

/// What kind of movement a made-up file has.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// The expressions of an actor, and sometimes more.
    Performed(u32),
    /// Sounds of speech, with or without gestures.
    Sounds(bool),
    /// Variables of graphs, with or without gestures.
    Variables(u32, bool),
}

/// A made-up file: its kind, how many frames it has, the number of the first one, and a seed for the rest.
type File = (Kind, u32, i32, u32);

fn file() -> impl Strategy<Value = File> {
    let performed = (54u32..60).prop_map(Kind::Performed);
    prop_oneof![1 => file_of(performed), 2 => computed_file()]
}

/// One with movement that was computed from a sound.
fn computed_file() -> impl Strategy<Value = File> {
    file_of(prop_oneof![
        any::<bool>().prop_map(Kind::Sounds),
        (1u32..43, any::<bool>()).prop_map(|(count, gestures)| Kind::Variables(count, gestures)),
    ])
}

fn file_of(kind: impl Strategy<Value = Kind>) -> impl Strategy<Value = File> {
    (kind, 1u32..90, -16i32..4, any::<u32>())
}

/// The bytes of a `.fuz` file without a sound.
fn bytes(&(kind, frames, start, seed): &File) -> Vec<u8> {
    const GESTURES: u32 = 4;
    const COUNTED: u32 = 8;

    let (version, flags, shapes) = match kind {
        Kind::Performed(shapes) => (*b"TOM3", 0, shapes),
        Kind::Sounds(gestures) => ([1, 0, 0, 0], COUNTED | if gestures { GESTURES } else { 0 }, 43),
        Kind::Variables(count, gestures) => ([1, 0, 0, 0], COUNTED | if gestures { GESTURES } else { 0 }, count),
    };
    let numbers = frames * (shapes + if flags & GESTURES != 0 { 17 } else { 0 });
    let size = 12 + 4 * numbers;
    let mut bytes = b"FUZE".to_vec();
    bytes.extend([1, 12 + size].into_iter().flat_map(u32::to_le_bytes));
    bytes.extend(version);
    bytes.extend([size, flags, frames, start.cast_unsigned(), shapes].into_iter().flat_map(u32::to_le_bytes));
    let mut random = Random::new(seed);
    // Lines rest now and then, for some frames.
    let mut rests = false;
    for index in 0..numbers {
        if index % 200 == 0 {
            rests = random.below(4) == 0;
        }
        let number = if rests || random.below(3) == 0 { 0.0 } else { random.between(-0.3, 1.2) };
        bytes.extend(number.to_le_bytes());
    }
    bytes
}

/// A `.lip` file with the strength of each shape in each of 90 frames, which are three seconds.
fn three_seconds(version: [u8; 4], shapes: u32, strength: impl Fn(u32, u32) -> f32) -> Vec<u8> {
    const COUNTED: u32 = 8;
    const FRAMES: u32 = 90;

    let mut bytes = version.to_vec();
    bytes.extend([12 + 4 * FRAMES * shapes, COUNTED, FRAMES, 0, shapes].into_iter().flat_map(u32::to_le_bytes));
    for frame in 0..FRAMES {
        (0..shapes).for_each(|shape| bytes.extend(strength(frame, shape).to_le_bytes()));
    }
    bytes
}

/// What the sound of a line does in a frame.
#[derive(Clone, Copy, Debug)]
enum Turn {
    Waits,
    /// It plays on by so many milliseconds. That does not depend on the time of the frame.
    Plays(u64),
    Ends,
}

/// The seconds of each frame, and what the sound does.
fn turns() -> impl Strategy<Value = Vec<(f32, Turn)>> {
    let turn = prop_oneof![
        1 => Just(Turn::Waits),
        12 => (0u64..120).prop_map(Turn::Plays),
        2 => Just(Turn::Ends),
    ];
    vec((prop_oneof![9 => 0.0f32..0.2, 1 => Just(0.0)], turn), 1..60)
}

/// How far a sound is.
#[derive(Default)]
struct Position(u64);

impl Position {
    fn after(&mut self, turn: Turn) -> Playback {
        let playback = match turn {
            Turn::Waits => Playback::Waiting,
            Turn::Ends => Playback::Missing,
            Turn::Plays(milliseconds) => {
                self.0 += milliseconds;
                Playback::At(Duration::from_millis(self.0))
            }
        };
        around(|around| around.playback = playback);
        playback
    }
}

/// The game's reader of lines, `UpdateChannelsFromLip`, and what it changes.
struct Reader<'a> {
    game: &'a Game,
    lips: TheirLips,
    line: Object,
    shape: Object,
    felt: Object,
    /// Of an emotion, or none.
    handle: u32,
}

impl<'a> Reader<'a> {
    const HANDLE: usize = 0;
    const SHAPE: usize = 0x10;
    const FELT: usize = 0x18;
    const COUNT: usize = 0x20;
    const TIME: usize = 0x24;
    const BEGIN: usize = 0x28;
    const END: usize = 0x2c;
    const SEX: usize = 0x30;
    const PLAYING: i32 = 0;
    const FINISHED: i32 = 1;

    fn new(game: &'a Game, lips: TheirLips, handle: u32, is_female: bool, settings: &LipSettings) -> Self {
        let [line, shape, felt] = [0x38, 0x100, 0x100].map(Object::new);
        // The first field is the place of a handle, which has nothing but the address of the entry.
        lips.entry.set(0x30, lips.entry.address());
        line.set(Self::HANDLE, lips.entry.address() + 0x30);
        line.set(Self::SHAPE, shape.address());
        line.set(Self::COUNT, EXPRESSIONS as u32);
        line.set(Self::BEGIN, settings.begin);
        line.set(Self::END, settings.end);
        line.set(Self::SEX, u32::from(is_female));
        Self { game, lips, line, shape, felt, handle }
    }

    /// Goes on by some seconds, and says whether the face moves.
    fn update(&mut self, seconds: f32, felt: &Expressions) -> bool {
        // SAFETY: a number of the line in the game's memory.
        let is_performed = unsafe { *((self.lips.lips + 0x2c) as *const [u8; 4]) } == *b"TOM3";
        self.felt.set(0, *felt);
        // `UpdateMorphsFromLip` gives the emotion only for these.
        self.line.set(Self::FELT, if is_performed { self.felt.address() } else { 0 });
        let time: f32 = self.line.get(Self::TIME);
        // SAFETY: the signature of the function.
        let result = unsafe {
            let update: unsafe extern "win64" fn(usize, f32, &u32) -> i32 = self.game.function(0x140669050);
            update(self.line.address(), seconds, &self.handle)
        };
        assert!([Self::PLAYING, Self::FINISHED].contains(&result));
        if result == Self::FINISHED && around(|around| around.playback) != Playback::Missing {
            // `UpdateMorphsFromLip` never keeps the time if the face rests, so that lines without a sound may not end.
            // `the_game_can_freeze_without_a_sound` shows that, and here they go on.
            self.line.set(Self::TIME, time);
        }
        result == Self::PLAYING
    }
}

fn shape_of<'a>(speech: Speech<'a>) -> (&'a Expressions, bool) {
    match speech {
        Speech::Line(shape) => (shape, true),
        Speech::Ended(shape) => (shape, false),
        Speech::Silence => panic!("a line is no silence"),
    }
}

/// Compares bit for bit, but for the two zeros.
fn compare(ours: &[f32], theirs: &[f32]) -> Result<(), String> {
    assert_eq!(ours.len(), theirs.len());
    let different = ours.iter().zip(theirs).position(|(ours, theirs)| ours != theirs);
    different.map_or(Ok(()), |index| Err(format!("expression {index}: {} here, {} there", ours[index], theirs[index])))
}

/// The game's `BSFaceGenAnimationData`, and what it needs around it.
struct TheirFace<'a> {
    game: &'a Game,
    face: Object,
    _around: [Object; 2],
}

impl<'a> TheirFace<'a> {
    const SHOWN: usize = 0x18;
    const FEELING: usize = 0x2a4;
    const LINE: usize = 0x2c0;
    /// What the last line has left.
    const SPOKEN: usize = 0xf0;

    fn new(game: &'a Game) -> Self {
        let faces = Object::new(0x3500);
        faces.set(0x34f0, true);
        set_global(game, 0x1458d0880, faces.address());
        let vats = Object::new(0x100);
        set_global(game, 0x1458e2a30, vats.address());
        let face = Object::new(0x2e8);
        // SAFETY: the signatures of `FaceEmotionalIdles::InitSDM`, of the functions that the game calls when a setting
        // of blinking changes, and of the constructor.
        unsafe {
            game.function::<unsafe extern "win64" fn()>(0x1409c1640)();
            let changed: unsafe extern "win64" fn(usize) = game.function(0x140669560);
            changed(0x143733360);
            let changed: unsafe extern "win64" fn(usize) = game.function(0x1406695e0);
            changed(0x143733378);
            game.function::<unsafe extern "win64" fn(usize)>(0x140668430)(face.address());
        }
        Self { game, face, _around: [faces, vats] }
    }

    /// Begins a line, or breaks off the last one.
    fn say(&self, lips: Option<&TheirLips>) {
        let mut handle = lips.map_or(0, |lips| lips.entry.address());
        // SAFETY: the signature of `SetLipSynchAnimResource`.
        unsafe {
            let set: unsafe extern "win64" fn(usize, &mut usize) = self.game.function(0x140668e70);
            set(self.face.address(), &mut handle);
        }
    }

    fn update(&self, seconds: f32) -> bool {
        // SAFETY: the signature of `BSFaceGenAnimationData::Update`.
        unsafe {
            let update: unsafe extern "win64" fn(usize, f32, bool) -> bool = self.game.function(0x1406689d0);
            update(self.face.address(), seconds, true)
        }
    }

    fn speaks(&self) -> bool {
        self.face.get::<usize>(Self::LINE) != 0
    }
}

/// A face in the game that variables of a graph move.
struct TheirGraph<'a> {
    game: &'a Game,
    variables: Object,
    _around: [Object; 2],
}

impl<'a> TheirGraph<'a> {
    /// Where the game has the first of them.
    const FIRST: usize = 0x145a5e410;

    fn new(game: &'a Game, lips: &TheirLips, count: usize) -> Self {
        let [face, variables, names] = [0x38, 0x100, 0x200].map(Object::new);
        face.set(0x10, variables.address());
        face.set(0x18, names.address());
        face.set(0x20, lips.entry.address());
        face.set(0x30, count as u32);
        set_global(game, Self::FIRST, face.address());
        Self { game, variables, _around: [face, names] }
    }

    /// Goes on by some seconds, and gives the variables.
    fn update(&self, seconds: f32) -> Expressions {
        // SAFETY: the signature of `NonMorphFaceManagement::Update`.
        unsafe { self.game.function::<unsafe extern "win64" fn(f32)>(0x1409c4630)(seconds) };
        self.variables.get(0)
    }
}

impl Drop for TheirGraph<'_> {
    fn drop(&mut self) {
        set_global(self.game, Self::FIRST, 0usize);
    }
}

/// A line that a face says.
#[derive(Debug)]
struct Said {
    bytes: Vec<u8>,
    turns: Vec<(f32, Turn)>,
    is_female: bool,
}

/// Plays lines one after the other on a face of each side.
fn say(game: &Game, table: &Table, lines: &[Said], seed: u32, settings_seed: u32) -> Result<u32, String> {
    const SEX: usize = 0x2dc;

    let settings: LipSettings = LipSettings { weakens_emotions: false, ..game.settings(settings_seed) };
    // `Face` does not weaken emotions yet.
    set_global(game, 0x143733338, false);
    let (face_settings, blinking): (FaceSettings, BlinkSettings) = (game.settings(0), game.settings(0));
    let emotions = Emotions::new(&table.emotions).unwrap();
    let rules = FaceRules { emotions: &emotions, settings: &face_settings, blinking: &blinking };
    let mut random = game.random(seed);
    let theirs = TheirFace::new(game);
    let mut ours = Face::new(rules, &mut random);
    let mut finished = 0;
    for Said { bytes, turns, is_female } in lines {
        let their_lips = TheirLips::read(game, bytes.clone());
        let mut line = Some(Line::new(Voice::read(bytes).unwrap().lips));
        theirs.face.set(SEX, u32::from(*is_female));
        theirs.say(Some(&their_lips));
        // Files for graphs do not have all expressions. In the game the others stay as the last line has left them.
        theirs.face.set(TheirFace::SPOKEN, [0.0f32; EXPRESSIONS]);
        ours.begin_line(rules, &mut random);
        let mut position = Position::default();
        for &(seconds, turn) in turns {
            let playback = position.after(turn);
            let changed = theirs.update(seconds);
            // `Face` takes the line of a frame without time for what it was.
            if seconds > 0.0
                && let Some(line) = &mut line
            {
                line.update(seconds, playback, table.of(*is_female), &settings);
            }
            let speech = line.as_ref().map_or(Speech::Silence, Line::speech);
            let changes = ours.update(FaceFrame { seconds, blinks: true, speech }, rules, &mut random);
            let rests = matches!(line.as_ref().map(Line::speech), Some(Speech::Ended(_)));
            if rests && seconds > 0.0 && playback == Playback::Missing {
                // From here on, time stands still in the game.
                break;
            }
            if seconds > 0.0 && line.as_ref().is_some_and(|line| line.is_over(playback)) {
                line = None;
                ours.finish_line(rules, &mut random);
                finished += 1;
            }
            compare(ours.shown(), &theirs.face.get::<Expressions>(TheirFace::SHOWN))?;
            if (changes, line.is_some()) != (changed, theirs.speaks()) {
                return Err(format!("{changes} here, {changed} there; speaks there: {}", theirs.speaks()));
            }
        }
        if line.is_some() {
            theirs.say(None);
            ours.finish_line(rules, &mut random);
        }
    }
    Ok(finished)
}

/// Files of the owner from the archive that every copy of the game has in English: each one of `step`, or all if
/// `F4_ALL_LIPS` is set.
fn spoken(step: usize) -> (Archive, Vec<usize>) {
    let archive = Archive::open(folder().join("Fallout4 - Voices.ba2")).unwrap();
    let step = if env::var_os("F4_ALL_LIPS").is_some() { 1 } else { step };
    let is_line = |index: &usize| path_of(&archive.entries()[*index]).to_ascii_lowercase().ends_with(".fuz");
    let lines = (0..archive.entries().len()).filter(is_line).step_by(step).collect();
    (archive, lines)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn made_up_lines_have_the_same_strengths(
        file in file(), turns in turns(), is_female: bool, feels: bool, seed in 0u32..,
    ) {
        let mut game = game();
        prepare(&mut game);
        let mut random = Random::new(seed);
        let table = Table::made_up(&game, &mut random);
        let settings: LipSettings = game.settings(seed % 8);
        let face = TheirFace::new(&game);
        // So long that the neutral emotion is there.
        for _ in 0..3 {
            face.update(0.2);
        }
        let handle = if feels { face.face.get(TheirFace::FEELING) } else { u32::MAX };
        let emotion = feels.then(|| &table.emotions[0].expressions);
        let bytes = bytes(&file);
        let mut theirs = Reader::new(&game, TheirLips::read(&game, bytes.clone()), handle, is_female, &settings);
        let mut ours = Line::new(Voice::read(&bytes).unwrap().lips);
        let mut position = Position::default();
        for (seconds, turn) in turns {
            let playback = position.after(turn);
            let mut felt: Expressions = std::array::from_fn(|_| random.unit());
            let moves = theirs.update(seconds, &felt);
            ours.update(seconds, playback, table.of(is_female), &settings);
            ours.weaken_emotion(&mut felt, emotion, &settings);
            let (shape, moving) = shape_of(ours.speech());
            let result = compare(shape, &theirs.shape.get::<Expressions>(0));
            prop_assert!(result.is_ok(), "{:?}", result);
            prop_assert_eq!(moving, moves);
            if matches!(file.0, Kind::Performed(_)) {
                let result = compare(&felt, &theirs.felt.get::<Expressions>(0));
                prop_assert!(result.is_ok(), "emotion: {:?}", result);
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn whole_faces_say_made_up_lines(
        lines in vec((file(), turns(), any::<bool>()), 1..4), seed in 0u32..,
    ) {
        let mut game = game();
        prepare(&mut game);
        let table = Table::made_up(&game, &mut Random::new(seed));
        let lines: Vec<_> = lines.into_iter().map(|(file, turns, is_female)| Said { bytes: bytes(&file), turns, is_female }).collect();
        let result = say(&game, &table, &lines, seed, seed % 8);
        prop_assert!(result.is_ok(), "{:?}", result);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn graphs_get_the_same_variables(file in computed_file(), turns in vec(1u64..120, 1..60)) {
        let mut game = game();
        prepare(&mut game);
        let table = Table::made_up(&game, &mut Random::new(file.3));
        let settings: LipSettings = game.settings(0);
        let bytes = bytes(&file);
        let lips = TheirLips::read(&game, bytes.clone());
        let count = Voice::read(&bytes).unwrap().lips.unwrap().mouth_shapes;
        let graph = TheirGraph::new(&game, &lips, count);
        let mut ours = Line::new(Voice::read(&bytes).unwrap().lips);
        let mut position = Position::default();
        for milliseconds in turns {
            let playback = position.after(Turn::Plays(milliseconds));
            let theirs = graph.update(0.02);
            ours.update(0.02, playback, &table.men, &settings);
            let result = compare(ours.variables().unwrap_or(&[0.0; EXPRESSIONS][..count]), &theirs[..count]);
            prop_assert!(result.is_ok(), "{:?}", result);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_talk_the_same(
        // For performed ones, the game does not have enough room.
        file in computed_file(), has_file: bool, times in vec((0.0f32..0.5, 0u64..120), 1..40),
        begin in 0.0f32..1.0, end in 1.5f32..4.0, speed in 0.5f32..2.0,
    ) {
        const SHUTS_NOT: usize = 0x1436ea482;
        const SECONDS: usize = 0x145b5b6d0;

        let mut game = game();
        prepare(&mut game);
        let table = Table::made_up(&game, &mut Random::new(file.3));
        let bytes = bytes(&file);
        let their_lips = TheirLips::read(&game, bytes.clone());
        let lips = Voice::read(&bytes).unwrap().lips.unwrap();
        // What the thing says, and the animation.
        let [thing, says, animation] = [0x110, 0x70, 0x100].map(Object::new);
        thing.set(0x100, says.address());
        says.set(0x58, animation.address());
        says.set(0x60, if has_file { their_lips.entry.address() } else { 0 });
        animation.set(0x44, speed);
        animation.set(0x48, begin);
        animation.set(0x4c, end);
        animation.set(0x68, 1u32);
        set_global(&game, SHUTS_NOT, true);
        let length = (end - begin) / speed;
        let (mut swing, mut time, mut position) = (Swing::default(), 0.0, Position::default());
        for (seconds, milliseconds) in times {
            position.after(Turn::Plays(milliseconds));
            set_global(&game, SECONDS, seconds);
            animation.set(0x50, time);
            // SAFETY: the signature of `TESObjectREFR::TalkingSequenceUpdate`.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1404095a0)(thing.address()) };
            time = if has_file {
                opening(&lips, Duration::from_millis(position.0), &table.men) * length
            } else {
                swing.update(time, length, seconds)
            };
            prop_assert_eq!(time, around(|around| around.thing));
        }
    }
}

/// The strength of each expression at random times of the owner's lines, spoken by men and by women.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_owners_lines_have_the_same_strengths() {
    let mut game = game();
    prepare(&mut game);
    let table = Table::of_the_game(&game);
    let settings: LipSettings = game.settings(0);
    let mut random = Random::new(1);
    let (archive, lines) = spoken(40);
    // Performed, with sounds of speech, for graphs, and without movement.
    let mut kinds = [0; 4];
    for index in lines {
        let entry = &archive.entries()[index];
        let bytes = archive.read(entry).unwrap();
        let lips = Voice::read(&bytes).unwrap().lips;
        let shapes = lips.as_ref().map(|lips| lips.mouth_shapes);
        kinds[match shapes {
            Some(44..) => 0,
            Some(43) => 1,
            Some(_) => 2,
            None => 3,
        }] += 1;
        let is_female = random.below(2) == 1;
        let their_lips = TheirLips::read(&game, bytes);
        let mut theirs = Reader::new(&game, their_lips, u32::MAX, is_female, &settings);
        let mut ours = Line::new(lips);
        let length = (ours.length() * 1000.0) as u32 + 300;
        for _ in 0..8 {
            let playback = Position(random.below(length).into()).after(Turn::Plays(0));
            let seconds = random.between(0.001, 0.1);
            let moves = theirs.update(seconds, &[0.0; EXPRESSIONS]);
            ours.update(seconds, playback, table.of(is_female), &settings);
            let (shape, moving) = shape_of(ours.speech());
            let theirs: Expressions = theirs.shape.get(0);
            // Some performed lines have one expression less. There the game takes a number of the next frame.
            let count = if shapes == Some(EXPRESSIONS - 1) { EXPRESSIONS - 1 } else { EXPRESSIONS };
            let result = compare(&shape[..count], &theirs[..count]);
            assert!(result.is_ok() && moves == moving, "{}: {result:?}, {moves} {moving}", path_of(entry));
        }
    }
    println!("{kinds:?}");
    assert!(kinds.iter().all(|&count| count >= 20), "{kinds:?}");
}

/// The face of this line rests in its middle. The game does not go on from there if there is no sound.
#[test]
#[ignore = "needs the game's executable"]
fn the_game_can_freeze_without_a_sound() {
    const TIME: usize = 0x2a0;

    let mut game = game();
    prepare(&mut game);
    let table = Table::made_up(&game, &mut Random::new(1));
    let strength = |frame, _| if (30..60).contains(&frame) { 0.0 } else { 0.5 };
    let bytes = three_seconds(*b"TOM3", EXPRESSIONS as u32, strength);
    let theirs = TheirFace::new(&game);
    let their_lips = TheirLips::read(&game, bytes.clone());
    theirs.say(Some(&their_lips));
    let mut ours = Line::new(Some(Lips::read(&bytes).unwrap()));
    around(|around| around.playback = Playback::Missing);
    for _ in 0..100 {
        theirs.update(0.04);
        ours.update(0.04, Playback::Missing, &table.men, &LipSettings::default());
    }
    assert!(theirs.speaks() && (0.9..1.1).contains(&theirs.face.get::<f32>(TIME)));
    assert!(ours.is_over(Playback::Missing));
}

/// The game does not keep the time of faces that graphs move, so that it is lost with the sound. Here they go on.
#[test]
#[ignore = "needs the game's executable"]
fn the_game_sends_robots_back_to_the_start() {
    let mut game = game();
    prepare(&mut game);
    let table = Table::made_up(&game, &mut Random::new(1));
    let bytes = three_seconds([1, 0, 0, 0], 2, |frame, _| frame as f32);
    let their_lips = TheirLips::read(&game, bytes.clone());
    let theirs = TheirGraph::new(&game, &their_lips, 2);
    let mut ours = Line::new(Some(Lips::read(&bytes).unwrap()));
    let mut update = |turn| {
        let playback = Position(1500).after(turn);
        ours.update(0.02, playback, &table.men, &LipSettings::default());
        [theirs.update(0.02)[0], ours.variables().unwrap()[0]]
    };
    assert!(update(Turn::Plays(0)).iter().all(|frame| (47.0..49.0).contains(frame)));
    let [theirs, ours] = update(Turn::Ends);
    assert!(theirs < 1.0 && (48.0..50.0).contains(&ours), "{theirs} {ours}");
}

/// The last of 54 expressions is missing in some performed lines. The game takes what follows it in the file, which is
/// the first one of the next frame. Here it rests.
#[test]
#[ignore = "needs the game's executable"]
fn the_game_makes_up_a_missing_expression() {
    const LAST: usize = EXPRESSIONS - 1;

    let mut game = game();
    prepare(&mut game);
    let table = Table::made_up(&game, &mut Random::new(1));
    let settings: LipSettings = game.settings(0);
    let bytes = three_seconds(*b"TOM3", LAST as u32, |_, shape| if shape == 0 { 0.75 } else { 0.25 });
    let mut theirs = Reader::new(&game, TheirLips::read(&game, bytes.clone()), u32::MAX, false, &settings);
    let mut ours = Line::new(Some(Lips::read(&bytes).unwrap()));
    let playback = Position(1500).after(Turn::Plays(0));
    theirs.update(0.02, &[0.0; EXPRESSIONS]);
    ours.update(0.02, playback, &table.men, &settings);
    let (shape, _) = shape_of(ours.speech());
    let theirs: Expressions = theirs.shape.get(0);
    assert_eq!((theirs[LAST], shape[LAST]), (0.75, 0.0));
    assert_eq!(theirs[..LAST], shape[..LAST]);
}

/// Whole faces that say the owner's lines from the start to the end, 30 times a second.
#[test]
#[ignore = "needs the game's executable and files"]
fn whole_faces_say_the_owners_lines() {
    let mut game = game();
    prepare(&mut game);
    let table = Table::of_the_game(&game);
    let (archive, lines) = spoken(800);
    let mut finished = 0;
    for (seed, chunk) in (1..).zip(lines.chunks(3)) {
        let mut random = Random::new(seed);
        let lines = chunk.iter().filter_map(|&index| {
            let bytes = archive.read(&archive.entries()[index]).unwrap();
            let voice = Voice::read(&bytes).unwrap();
            let shapes = voice.lips.as_ref().map(|lips| lips.mouth_shapes);
            let sound = (seconds(&voice) * 30.0) as usize;
            let turns = (0..sound + 60).map(|frame| match frame {
                0 => (1.0 / 30.0, Turn::Waits),
                _ if frame < sound => (random.between(0.02, 0.05), Turn::Plays(random.below(67).into())),
                _ => (1.0 / 30.0, Turn::Ends),
            });
            let turns = turns.collect();
            (shapes != Some(EXPRESSIONS - 1)).then(|| Said { bytes, turns, is_female: random.below(2) == 1 })
        });
        let lines: Vec<_> = lines.collect();
        finished += say(&game, &table, &lines, seed, 0).unwrap();
    }
    println!("{finished} lines finished");
    assert!(finished > 50, "{finished}");
}

/// How long the sound of a line is.
fn seconds(voice: &Voice) -> f32 {
    let sound = Sound::read(voice.sound).unwrap();
    let Coding::Packed(packets) = &sound.coding else { panic!("lines are packed") };
    // Two bytes for each sample.
    packets.last().map_or(0.0, |&bytes| bytes as f32 / f32::from(2 * sound.channels) / sound.rate as f32)
}

/// Every line of the owner moves a face from its start to its end, with its sound and then without it.
#[test]
#[ignore = "needs the game's files"]
fn every_line_can_be_said_to_its_end() {
    let bytes = Mutex::new(Vec::new());
    check_archived("faceemotions.bin", |_, contents| {
        *bytes.lock().unwrap() = contents;
        Ok(())
    });
    let pronunciation = Pronunciation::new(&read_emotions(&bytes.into_inner().unwrap()).unwrap(), true);
    let check = |bytes: &[u8]| say_to_the_end(bytes, &pronunciation);
    if env::var_os("F4_ALL_LIPS").is_some() {
        let count = check_archived(".fuz", |_, bytes| check(&bytes));
        assert!(count >= 158_065, "only {count}");
    } else {
        let (archive, lines) = spoken(40);
        each(&lines, |&index| {
            let entry = &archive.entries()[index];
            check(&archive.read(entry).unwrap()).map_err(|error| format!("{}: {error}", path_of(entry)))
        });
    }
}

fn say_to_the_end(bytes: &[u8], pronunciation: &Pronunciation) -> Result<(), String> {
    const FRAMES_PER_SECOND: u32 = 30;
    /// The number of the first silence among the sounds. Files for graphs have fewer variables.
    const SILENCE: usize = 40;

    let voice = Voice::read(bytes).map_err(|error| error.to_string())?;
    let settings = LipSettings::default();
    let sound = Duration::from_secs_f32(seconds(&voice));
    // Some lines are only silence, which does not move the face.
    let moves = voice
        .lips
        .as_ref()
        .is_some_and(|lips| lips.frames().any(|(mouth, _)| mouth.iter().take(SILENCE).any(|&strength| strength > 0.0)));
    let mut line = Line::new(voice.lips);
    // A second more than both take.
    let frames = ((line.length().max(sound.as_secs_f32()) + 1.0) * FRAMES_PER_SECOND as f32) as u32;
    let mut moved = false;
    for frame in 0..frames {
        let position = Duration::from_secs(1) * frame / FRAMES_PER_SECOND;
        let playback = if position < sound { Playback::At(position) } else { Playback::Missing };
        line.update(1.0 / FRAMES_PER_SECOND as f32, playback, pronunciation, &settings);
        let (shape, _) = shape_of(line.speech());
        // Several sounds at once add up, and variables of graphs have other ranges.
        if let Some(strength) = shape.iter().find(|strength| strength.abs() > 200.0 || !strength.is_finite()) {
            return Err(format!("frame {frame} has the strength {strength}"));
        }
        moved |= shape.iter().any(|&strength| strength != 0.0);
        if line.is_over(playback) {
            // Gestures can move it too.
            return if moved || !moves { Ok(()) } else { Err(format!("moved: {moved}, should: {moves}")) };
        }
    }
    Err(format!("does not end: {} seconds, and {sound:?} of sound", line.length()))
}
