//! Whole faces: blinking, feeling and speaking together.

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use f4_ai::faces::{
    Blink, BlinkSettings, EXPRESSIONS, Expressions, Face, FaceFrame, FaceRules, FaceSettings, Pace, Speech,
    VariableFace, VatsMoment, archetype_emotions, vats_emotions,
};
use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game};
use proptest::{collection::vec, prelude::*};

use crate::{Object, emotions::Table, game_name, name_at, set_global};

/// What the game's reader of recorded lines gives: its result, and the numbers for the face.
static LINE: Mutex<(i32, Vec<f32>)> = Mutex::new((Line::NONE, Vec::new()));

/// The results of the game's reader of recorded lines.
struct Line;

impl Line {
    const NONE: i32 = -1;
    const GOES_ON: i32 = 0;
    const ENDED: i32 = 1;
}

/// Stands in for `BSFaceGenAnimationUtils::UpdateChannelsFromLip`.
extern "win64" fn read_line(line: *const u8) -> i32 {
    const NUMBERS: usize = 0x10;
    let (result, numbers) = &*LINE.lock().unwrap_or_else(PoisonError::into_inner);
    if *result != Line::NONE {
        // SAFETY: the pointer to the numbers of the face, which has at least as many.
        unsafe {
            let face = line.add(NUMBERS).cast::<*mut f32>().read();
            face.copy_from_nonoverlapping(numbers.as_ptr(), numbers.len());
        }
    }
    result.to_owned()
}

extern "win64" fn nothing() {}

/// A sound system that does not say that faces go on without their lines.
extern "win64" fn sound_system() -> *const u32 {
    static SYSTEM: [u32; 0x100] = [0; 0x100];
    SYSTEM.as_ptr()
}

fn replace_lines(game: &mut Game) {
    // SAFETY: the two that are called for a result have the arguments and results of the originals, and nobody looks
    // at what `nothing` gives. The last one lets go of a line whose sound is over, which a caller does here.
    unsafe {
        game.replace(0x140669050, read_line as *const c_void);
        game.replace(0x141ac9a70, sound_system as *const c_void);
        game.replace(0x140668040, nothing as *const c_void);
    }
}

fn set_line(result: i32, numbers: &[f32]) {
    *LINE.lock().unwrap_or_else(PoisonError::into_inner) = (result, numbers.to_vec());
}

/// The game's `BSFaceGenAnimationData`, and what it needs around it.
struct Original<'a> {
    game: &'a Game,
    face: Object,
    vats: Object,
    /// A line that is loaded.
    line: Object,
    _line_data: Object,
    _faces: Object,
}

impl<'a> Original<'a> {
    const SHOWN: usize = 0x18;
    const FEELING: usize = 0x2a4;
    const BLINK: usize = 0x2a8;
    const BLINK_TIME: usize = 0x2ac;
    const LINE: usize = 0x2c0;
    const EMOTION: usize = 0x2d0;
    const LINE_STATE: usize = 0x2e0;

    fn new(game: &'a Game) -> Self {
        let faces = Object::new(0x3500);
        faces.set(0x34f0, true);
        set_global(game, 0x1458d0880, faces.address());
        let vats = Object::new(0x100);
        set_global(game, 0x1458e2a30, vats.address());
        let line_data = Object::new(0x40);
        let line = Object::new(0x40);
        line.set(0xc, 0x3000_0000u32);
        line.set(0x20, line_data.address());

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
        Self { game, face, vats, line, _line_data: line_data, _faces: faces }
    }

    fn change_feeling(&self, address: usize, seconds: f32) {
        // SAFETY: the signature of `TransitionToState` and `TransitionForDialogue`, with fields of the face.
        unsafe {
            let function: unsafe extern "win64" fn(*const usize, *const u32, f32) -> i32 = self.game.function(address);
            function(self.face.place(Self::EMOTION), self.face.place(Self::FEELING), seconds);
        }
    }

    fn blink(&self) -> Blink {
        let left = self.face.get(Self::BLINK_TIME);
        match self.face.get::<u32>(Self::BLINK) {
            0 => Blink::Waiting(left),
            1 => Blink::Closing(left),
            2 => Blink::Opening(left),
            4 => Blink::Closed(left),
            5 => Blink::Failing(left),
            other => panic!("the game does not use state {other}"),
        }
    }
}

/// Something that happens to a face.
#[derive(Clone, Debug)]
enum Event {
    Feel(usize, bool),
    CloseEyes(bool),
    OpenEyes,
    LookUp(f32),
    HurryBlink,
    BeginLine,
    FinishLine,
    ForgetLine,
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![
        3 => (any::<usize>(), any::<bool>()).prop_map(|(emotion, in_vats)| Event::Feel(emotion, in_vats)),
        1 => any::<bool>().prop_map(Event::CloseEyes),
        2 => Just(Event::OpenEyes),
        2 => (-0.5f32..0.5).prop_map(Event::LookUp),
        2 => Just(Event::HurryBlink),
        2 => Just(Event::BeginLine),
        2 => Just(Event::FinishLine),
        1 => Just(Event::ForgetLine),
    ]
}

/// The seconds of a frame, whether the eyes may blink, whether the movement of a line has ended, and a seed for it.
type Frame = (f32, bool, bool, u32);

fn frames() -> impl Strategy<Value = Vec<Frame>> {
    let seconds = prop_oneof![9 => 0.0f32..0.3, 1 => Just(0.0)];
    vec((seconds, prop::bool::weighted(0.9), prop::bool::weighted(0.2), any::<u32>()), 0..30)
}

struct Both<'a> {
    table: &'a Table,
    settings: FaceSettings,
    blinking: BlinkSettings,
    random: Random,
    ours: Face,
    theirs: Original<'a>,
    speaks: bool,
}

impl Both<'_> {
    fn happen(&mut self, event: &Event) {
        let Self { table, settings, blinking, random, ours, theirs, .. } = self;
        let rules = FaceRules { emotions: &table.emotions, settings, blinking };
        match *event {
            Event::Feel(emotion, in_vats) => {
                let name = table.names.get(emotion % (table.names.len() + 1)).map_or("Nothing", String::as_str);
                theirs.vats.set(0x40, u32::from(in_vats));
                // SAFETY: the signature of `TransitionToExpression`.
                let known = unsafe {
                    let function: unsafe extern "win64" fn(usize, &usize) -> bool = theirs.game.function(0x140668900);
                    function(theirs.face.address(), &game_name(theirs.game, name))
                };
                let feels =
                    ours.feel(Name::new(name), if in_vats { Pace::Vats } else { Pace::Ordinary }, rules, random);
                assert_eq!(feels.is_ok(), known);
            }
            Event::CloseEyes(at_once) => {
                // SAFETY: the signature of `SetDead`, as in the next case.
                unsafe {
                    let function: unsafe extern "win64" fn(usize, bool, bool) = theirs.game.function(0x140668840);
                    function(theirs.face.address(), true, at_once);
                }
                if at_once {
                    ours.close_eyes_at_once();
                } else {
                    ours.close_eyes();
                }
            }
            Event::OpenEyes => {
                // SAFETY: see above.
                unsafe {
                    let function: unsafe extern "win64" fn(usize, bool, bool) = theirs.game.function(0x140668840);
                    function(theirs.face.address(), false, false);
                }
                ours.open_eyes();
            }
            Event::LookUp(height) => {
                // SAFETY: the signature of `SetLidsToFollowEyes`.
                unsafe {
                    let function: unsafe extern "win64" fn(usize, f32) = theirs.game.function(0x1406689a0);
                    function(theirs.face.address(), height);
                }
                ours.follow_eyes(height, blinking);
            }
            Event::HurryBlink => {
                // The eyes do this to the face. The test of the eyes shows when.
                if let Blink::Waiting(left) = theirs.blink()
                    && left <= blinking.early
                {
                    theirs.face.set(Original::BLINK_TIME, 0.0f32);
                }
                ours.hurry_blink(blinking);
            }
            // The two things that `SetLipSynchAnimResource` does after it has counted who uses the line.
            Event::BeginLine => {
                theirs.face.set(Original::LINE, theirs.line.address());
                theirs.change_feeling(0x1409c1400, settings.speech_change_time);
                theirs.face.set(Original::LINE_STATE, 1u32);
                self.speaks = true;
                ours.begin_line(rules, random);
            }
            Event::FinishLine => {
                theirs.face.set(Original::LINE, 0usize);
                theirs.change_feeling(0x1409c10e0, settings.change_time);
                theirs.face.set(Original::LINE_STATE, 2u32);
                self.speaks = false;
                ours.finish_line(rules, random);
            }
            Event::ForgetLine => {
                // SAFETY: the signature of `ResetCurrentMorphs`.
                unsafe {
                    let function: unsafe extern "win64" fn(usize, f32) = theirs.game.function(0x140668780);
                    function(theirs.face.address(), 0.0);
                }
                ours.forget_line();
            }
        }
    }

    fn update(&mut self, &(seconds, blinks, ended, seed): &Frame) -> Result<(), TestCaseError> {
        let mut numbers = Random::new(seed);
        let shape: Expressions = std::array::from_fn(|_| numbers.signed_unit().max(-0.2) * 1.2);
        let (result, speech) = match (self.speaks, ended) {
            (false, _) => (Line::NONE, Speech::Silence),
            (true, false) => (Line::GOES_ON, Speech::Line(&shape)),
            (true, true) => (Line::ENDED, Speech::Ended(&shape)),
        };
        set_line(result, &shape);
        // SAFETY: the signature of `BSFaceGenAnimationData::Update`.
        let changed = unsafe {
            let function: unsafe extern "win64" fn(usize, f32, bool) -> bool = self.theirs.game.function(0x1406689d0);
            function(self.theirs.face.address(), seconds, blinks)
        };
        let rules = FaceRules { emotions: &self.table.emotions, settings: &self.settings, blinking: &self.blinking };
        let changes = self.ours.update(FaceFrame { seconds, blinks, speech }, rules, &mut self.random);
        let shown: Expressions = self.theirs.face.get(Original::SHOWN);
        for (index, (ours, theirs)) in self.ours.shown().iter().zip(&shown).enumerate() {
            prop_assert!(ours == theirs, "expression {}: {} here, {} in the game", index, ours, theirs);
        }
        prop_assert_eq!(self.ours.blink(), self.theirs.blink());
        prop_assert_eq!(changes, changed);
        Ok(())
    }
}

/// The variables that the game has set in graphs.
static VARIABLES: Mutex<Vec<(Name, f32)>> = Mutex::new(Vec::new());

/// Stands in for `BSAnimationGraphManager::ForEachAnimationGraph`, which gets a name and a value here.
extern "win64" fn set_variable(_manager: usize, variable: *const usize) {
    // SAFETY: the name, and behind it the value.
    let variable = unsafe { (name_at(variable), variable.add(1).cast::<f32>().read()) };
    VARIABLES.lock().unwrap_or_else(PoisonError::into_inner).push(variable);
}

/// Names of keywords for how somebody looks on the whole.
const ARCHETYPES: [&str; 4] =
    ["AnimFaceArchetypeAngry", "AnimFaceArchetypeTired", "AnimFaceArchetypeNeutral", "AnimFaceArchetypeHappy"];

/// Whom the game asks about, and what it did.
struct People {
    /// The keywords in the game's order, and whether the actor has each.
    archetypes: Vec<(bool, usize)>,
    /// Whether there are emotions with the names of [`Self::index`].
    known: Vec<bool>,
    is_female: bool,
    tried: Vec<Name>,
}

impl People {
    const NONE: Self = Self { archetypes: Vec::new(), known: Vec::new(), is_female: false, tried: Vec::new() };

    /// Whether an emotion exists.
    fn knows(&self, emotion: Name) -> bool {
        let names = ARCHETYPES.into_iter().chain(["CombatSighting"]);
        let mut names = names.flat_map(|name| [Name::new(name), Name::new(&format!("Female{name}"))]);
        names.position(|name| name == emotion).is_some_and(|index| self.known[index])
    }

    /// The emotions that are tried until one exists.
    fn until_known(&self, emotions: impl Iterator<Item = Name>) -> Vec<Name> {
        let mut found = false;
        emotions.take_while(|&emotion| !std::mem::replace(&mut found, self.knows(emotion))).collect()
    }
}

static PEOPLE: Mutex<People> = Mutex::new(People::NONE);

/// Stands in for both functions that give the sex of somebody.
extern "win64" fn sex(_person: usize) -> u32 {
    u32::from(PEOPLE.lock().unwrap_or_else(PoisonError::into_inner).is_female)
}

/// Stands in for `AIProcess::TransitionToExpression`.
extern "win64" fn try_emotion(_process: usize, _actor: usize, emotion: *const usize) -> bool {
    // SAFETY: the game gives the name of the emotion.
    let emotion = unsafe { name_at(emotion) };
    let mut people = PEOPLE.lock().unwrap_or_else(PoisonError::into_inner);
    people.tried.push(emotion);
    people.knows(emotion)
}

/// A keyword, which is only asked for its name.
#[repr(C)]
struct Keyword {
    functions: [usize; 0x40],
    table: usize,
}

/// Stands in for `BGSKeyword::GetTypedKeywordByIndex`. The keywords are never freed.
extern "win64" fn keyword(_kind: u32, index: u8) -> usize {
    static KEYWORDS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    let mut keywords = KEYWORDS.lock().unwrap_or_else(PoisonError::into_inner);
    while keywords.len() <= usize::from(index) {
        let keyword = Box::leak(Box::new(Keyword { functions: [keyword_name as *const () as usize; 0x40], table: 0 }));
        keyword.table = keyword.functions.as_ptr().expose_provenance();
        keywords.push((&raw const keyword.table).expose_provenance());
    }
    keywords[usize::from(index)]
}

extern "win64" fn keyword_name(this: usize) -> *const u8 {
    const NAMES: [&std::ffi::CStr; 4] =
        [c"AnimFaceArchetypeAngry", c"AnimFaceArchetypeTired", c"AnimFaceArchetypeNeutral", c"AnimFaceArchetypeHappy"];
    let people = PEOPLE.lock().unwrap_or_else(PoisonError::into_inner);
    let index = (0..people.archetypes.len()).position(|index| keyword(0, index as u8) == this);
    NAMES[people.archetypes[index.unwrap_or_default()].1].as_ptr().cast()
}

/// Stands in for the function that collects the keywords of an actor in a list, which has room for 16 already.
extern "win64" fn collect_keywords(_owner: usize, list: *mut usize) {
    let people = PEOPLE.lock().unwrap_or_else(PoisonError::into_inner);
    let theirs = people.archetypes.iter().enumerate().filter(|(_, (is_theirs, _))| *is_theirs);
    let theirs: Vec<_> = theirs.map(|(index, _)| keyword(0, index as u8)).collect();
    // SAFETY: the list has its items behind the first pointer, and their count behind that and its size.
    unsafe {
        let items = list.add(1).read() as *mut usize;
        items.copy_from_nonoverlapping(theirs.as_ptr(), theirs.len());
        list.add(3).cast::<u32>().write(theirs.len() as u32);
    }
}

fn replace_people(game: &mut Game) {
    // SAFETY: the signatures of the originals.
    unsafe {
        game.replace(0x140d74610, sex as *const c_void);
        game.replace(0x1405a2560, sex as *const c_void);
        game.replace(0x140569070, keyword as *const c_void);
        game.replace(0x140e78cc0, try_emotion as *const c_void);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn faces_blink_feel_and_speak(seed in 0u32.., life in vec((event(), frames()), 1..12)) {
        let mut game = game();
        replace_lines(&mut game);
        set_line(Line::NONE, &[]);
        // Not with parts of curves that do not begin at their beginning, where the game has a tiny tension and
        // `Face::update` would sometimes see another change.
        let table = Table::made_up(&game, 6, 6, &mut Random::new(seed));
        let settings: FaceSettings = game.settings(seed);
        let mut blinking: BlinkSettings = game.settings(seed);
        // With more, the game would write behind the face.
        blinking.right = blinking.right.min(EXPRESSIONS as u32 - 1);
        set_global(&game, 0x143733410, blinking.right);
        let mut random = game.random(seed);
        let theirs = Original::new(&game);
        let rules = FaceRules { emotions: &table.emotions, settings: &settings, blinking: &blinking };
        let ours = Face::new(rules, &mut random);
        // SAFETY: the name in the face.
        prop_assert_eq!(ours.emotion(), Some(unsafe { name_at(theirs.face.place(Original::EMOTION)) }));
        let mut both = Both { table: &table, settings, blinking, random, ours, theirs, speaks: false };
        for (event, frames) in &life {
            both.happen(event);
            frames.iter().try_for_each(|frame| both.update(frame))?;
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn emotions_of_the_moment_end(seconds in -1.0f32..3.0, frames in vec(0.0f32..1.0, 1..10)) {
        static RETURNS: Mutex<u32> = Mutex::new(0);

        /// Stands in for the function that gives the face the emotion that fits the actor.
        extern "win64" fn return_to_emotion(_actor: usize) {
            *RETURNS.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        }

        let mut game = game();
        let table = Table::made_up(&game, 1, 1, &mut Random::new(1));
        let (settings, blinking) = Default::default();
        let rules = FaceRules { emotions: &table.emotions, settings: &settings, blinking: &blinking };
        let mut ours = Face::new(rules, &mut Random::new(1));
        let [process, nearer] = [0x40, 0x600].map(Object::new);
        process.set(0x10, nearer.address());
        // SAFETY: the signature of the original, and below those of `SetReturnFaceTimer` and `UpdateHoldFaceTimer`.
        let returns = unsafe {
            game.with_replaced(0x140db94f0, return_to_emotion as *const c_void, |game| {
                game.function::<unsafe extern "win64" fn(usize, f32)>(0x140e35eb0)(process.address(), seconds);
                let update: unsafe extern "win64" fn(usize, usize) = game.function(0x140e35ef0);
                let mut before = *RETURNS.lock().unwrap_or_else(PoisonError::into_inner);
                let returns = frames.iter().map(|&frame| {
                    set_global(game, 0x145b5b6d0, frame);
                    update(process.address(), nearer.address());
                    let now = *RETURNS.lock().unwrap_or_else(PoisonError::into_inner);
                    std::mem::replace(&mut before, now) != now
                });
                returns.collect::<Vec<_>>()
            })
        };
        ours.return_in(seconds);
        prop_assert_eq!(frames.iter().map(|&frame| ours.returns_now(frame)).collect::<Vec<_>>(), returns);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn graphs_move_other_faces(lines in vec(prop::option::weighted(0.6, (vec(-1.0f32..1.0, 3), any::<bool>())), 1..10)) {
        const NAMES: [&str; 3] = ["Jaw", "BrowLeft", "BrowRight"];

        let mut game = game();
        replace_lines(&mut game);
        // SAFETY: the functions that hand a variable to all graphs of somebody, and to those of their parts. Nobody
        // looks at what they give.
        unsafe {
            game.replace(0x14081edf0, set_variable as *const c_void);
            game.replace(0x1409c5010, nothing as *const c_void);
        }
        let [names, values, line, line_data, theirs] = [0x20, 0x20, 0x40, 0x40, 0x40].map(Object::new);
        names.set(0, NAMES.map(|name| game_name(&game, name)));
        line.set(0xc, 0x3000_0000u32);
        line.set(0x20, line_data.address());
        line_data.set(8, NAMES.len() as u32);
        theirs.set(0x10, [values.address(), names.address(), line.address()]);
        theirs.set(0x30, NAMES.len() as u32);
        set_global(&game, 0x145a5e410, theirs.address());

        let mut ours = VariableFace::new(NAMES.map(Name::new));
        for said in &lines {
            let goes_on = said.as_ref().filter(|(_, ended)| !ended).map(|(values, _)| &values[..]);
            set_line(if goes_on.is_some() { Line::GOES_ON } else { Line::NONE }, goes_on.unwrap_or_default());
            // SAFETY: the signature of `NonMorphFaceManagement::Update`.
            unsafe { game.function::<unsafe extern "win64" fn(f32)>(0x1409c4630)(0.1) };
            let variables = std::mem::take(&mut *VARIABLES.lock().unwrap_or_else(PoisonError::into_inner));
            prop_assert_eq!(ours.update(goes_on), &variables[..]);
        }
        set_global(&game, 0x145a5e410, 0usize);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn emotions_fit_the_archetype(
        archetypes in vec((any::<bool>(), 0usize..4), 0..5),
        known in vec(any::<bool>(), 10),
        is_female: bool,
    ) {
        let mut game = game();
        replace_people(&mut game);
        let people = People { archetypes, known, is_female, tried: Vec::new() };
        let first = people.archetypes.iter().position(|(is_theirs, _)| *is_theirs);
        let first = first.map(|index| ARCHETYPES[people.archetypes[index].1]);
        let wanted = people.until_known(archetype_emotions(first, is_female));
        set_global(&game, 0x1459da538, people.archetypes.len() as u8);
        *PEOPLE.lock().unwrap_or_else(PoisonError::into_inner) = people;

        let [actor, functions] = [0x480, 0x100].map(Object::new);
        functions.set(0x10, collect_keywords as *const () as usize);
        actor.set(0x50, functions.address());
        actor.set(0x300, actor.address());
        // SAFETY: the signature of `Actor::SetFaceToArchetypeExpression`.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x140db94f0)(actor.address()) };
        prop_assert_eq!(&PEOPLE.lock().unwrap_or_else(PoisonError::into_inner).tried, &wanted);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn people_change_their_faces_in_vats(action in 0u32..20, known in vec(any::<bool>(), 10), is_female: bool) {
        const TAKES_AIM: u32 = 11;

        let mut game = game();
        replace_people(&mut game);
        let people = People { known, is_female, ..People::NONE };
        let moment = if action == TAKES_AIM { VatsMoment::Aiming } else { VatsMoment::Attacking };
        let wanted = people.until_known(vats_emotions(moment, is_female));
        *PEOPLE.lock().unwrap_or_else(PoisonError::into_inner) = people;

        let [actor, vats] = [0x480, 0x100].map(Object::new);
        // Enough users that the game does not take it down.
        actor.set(0x28, 5u32);
        actor.set(0x300, actor.address());
        vats.set(0x98, actor.address());
        set_global(&game, 0x1458e2a30, vats.address());
        // SAFETY: the signature of `VATSFaceEmotionManager::ProcessEvent`, which does not use itself or the source.
        unsafe {
            let function: unsafe extern "win64" fn(usize, &[u32; 4], usize) -> i32 = game.function(0x1409dd880);
            function(0, &[0, action, 0, 0], 0);
        }
        prop_assert_eq!(&PEOPLE.lock().unwrap_or_else(PoisonError::into_inner).tried, &wanted);
    }
}
