//! The trees that cast spells and take potions: the game's own, walked by its own machine, against ours.

use std::{
    cell::RefCell,
    ffi::{CString, c_void},
    sync::{Mutex, Once, PoisonError},
};

use f4_ai::combat::{
    aim::AimSettings,
    controller::{Fighter, Saved},
    magic::{Memory, Plans, Question, Rules, Spell, Task, Turn},
    tree::{Forest, Here, Holds, Kind, Machine, Mind, Moment, Next, Node, outline},
    weapons::magic::Vessel,
};
use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::time::Clock;
use proptest::prelude::*;

use super::{
    buffers::{NEWEST, numbers},
    fighter::fighter,
    original::{SeenAim, Theirs, aim_of, call, copy_aim, kept_aim, our_timers, read, replace_keywords},
    ours::{Ours, look_around, moment, seen},
    plans::{case, item, start_timers},
    rules::rules,
    saves,
    scene::{Book, ME, Scene, cases, person, scene, take_log},
    stage::{Object, set_time},
};

/// The functions of the game's machine.
mod machine {
    pub const CONSTRUCT: usize = 0x1_410b_f5b0;
    pub const START: usize = 0x1_410b_f710;
    pub const UPDATE: usize = 0x1_410b_f7e0;
    pub const STOP: usize = 0x1_410b_fa50;
    pub const SAVE: usize = 0x1_410c_03c0;
    pub const LOAD: usize = 0x1_410c_0570;
}

/// The tree of a test: what takes something into the hands, around the tree with magic. All of the first part is
/// made up, as it belongs to weapons.
const AROUND: &str = "Around";

/// The tops of the trees, by the texts that the game has for their names.
static ROOTS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// `CombatBehaviorTreeManager::QInstance`.
fn manager() -> usize {
    call!(0x1_408a_95c0, fn() -> usize,)
}

/// A text of the game, which stays.
fn text(text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut name = 0_usize;
    call!(0x1_41b4_1d40, fn(&mut usize, *const i8), &mut name, text.as_ptr());
    name
}

/// Stands in for `CombatController::GetBehaviorTree`, which first asks whether somebody has trees of their own.
extern "win64" fn find_tree(_: usize, name: &usize) -> usize {
    call!(0x1_410c_a080, fn(usize, &usize) -> usize, manager(), name)
}

/// Finds the top of a tree by its own name, for `CombatBehaviorTreeManager::FindRootNode`.
extern "win64" fn find_root(_: usize, name: &usize) -> usize {
    let roots = ROOTS.lock().unwrap_or_else(PoisonError::into_inner);
    roots.iter().find(|(other, _)| other == name).expect("a tree of the test").1
}

extern "win64" fn construct_context(context: usize) -> usize {
    context
}

extern "win64" fn nothing() {}

/// Lets the game build its trees, and puts the made-up part around one of them. Gives the top of that.
fn around(game: &mut Game, tree: &str) -> usize {
    const BUILD: usize = 0x1_410c_a240;
    /// Where the game has the address of `type_info::name`, and where the manager of saves.
    const NAME: usize = 0x1_42c1_7ef0;
    const SAVES: usize = 0x1_45a7_35c8;
    /// Where a tree has its first node.
    const ROOT: usize = 0x10;
    /// The functions of a root, of `CombatBehaviorContextChargingMovement` and of a link.
    const CLASSES: [usize; 3] = [0x1_42d6_62d8, 0x1_42d0_ab58, 0x1_42d6_6338];
    static BUILT: Once = Once::new();

    /// Any name does, as long as no two classes have the same.
    extern "win64" fn name(class: usize) -> usize {
        class + 0x10
    }

    BUILT.call_once(|| {
        let saves = Object::new(0x200);
        // SAFETY: two pointers in the image that nobody else needs here, and functions of which all signatures were
        // compared. The last ones are those of the context, which has nothing in it.
        unsafe {
            *game.global::<*const c_void>(NAME) = name as *const c_void;
            *game.global::<usize>(SAVES) = saves.address();
            game.replace(0x1_408a_2410, find_tree as *const c_void);
            game.replace(0x1_410c_a1b0, find_root as *const c_void);
            game.replace(0x1_4084_6430, construct_context as *const c_void);
            for function in [0x1_4084_6590, 0x1_410f_7360, 0x1_4084_67a0, 0x1_4084_83a0, 0x1_4084_8570] {
                game.replace(function, nothing as *const c_void);
            }
        }
        std::mem::forget(saves);
        call!(BUILD, fn(usize), manager());
    });

    let inner: usize = read(find_tree(0, &text(tree)), ROOT);
    let nodes = CLASSES.map(|class| {
        /// The constructor of all nodes.
        const CONSTRUCT: usize = 0x1_410c_b900;
        let mut node = Object::new(0x70);
        call!(CONSTRUCT, fn(usize), node.address());
        node.set(0, class);
        node.set(8, text(AROUND));
        node
    });
    let addresses = nodes.each_ref().map(Object::address);
    for (mut node, place) in nodes.into_iter().zip(0..) {
        let child = Box::leak(Box::new(addresses.get(place + 1).copied().unwrap_or(0)));
        node.set(0x10, if place == 0 { 0 } else { addresses[place - 1] });
        node.set(0x18, (&raw const *child).expose_provenance());
        node.set(0x20, u32::from(place < 2));
        if place == 2 {
            node.set(0x28, text(tree));
        }
        std::mem::forget(node);
    }
    let name_of = |node: usize| (read(node, 8), node);
    *ROOTS.lock().unwrap_or_else(PoisonError::into_inner) = vec![name_of(addresses[0]), name_of(inner)];
    addresses[0]
}

/// Somebody of ours in the trees.
struct Caster {
    who: Fighter,
    ours: Ours,
    plans: Plans,
    rules: Rules,
    aim_settings: AimSettings,
    /// What the save has already that is written now.
    saved: RefCell<Saved>,
    loaded: f4_ai::combat::controller::Loaded,
    /// How often each task began, and how often it went on for more than a frame.
    counts: [[u32; 2]; 5],
}

/// What happens at a node.
#[derive(Clone, Copy, Debug)]
enum Part {
    /// Something has the item.
    Around,
    Magic(Task),
}

impl Part {
    fn task(self) -> Task {
        let Self::Magic(task) = self else { unreachable!("it is a context") };
        task
    }
}

/// The place of a task in the counts.
fn place(task: Task) -> usize {
    match task {
        Task::CastOnce { with_both_hands } => usize::from(with_both_hands),
        Task::CastHeld { with_both_hands } => 2 + usize::from(with_both_hands),
        Task::WaitForBothHands | Task::Drink => 4,
        Task::Prepare | Task::PrepareToDrink => unreachable!("they are contexts"),
    }
}

impl Caster {
    fn with<R>(&mut self, here: &mut Here<'_, Self>, action: impl FnOnce(&mut Turn<'_, Ours>) -> R) -> R {
        let now = moment(&mut self.who, &mut self.ours, &self.rules, here.random, here.clock);
        action(&mut Turn { plans: &mut self.plans, moment: now, aim_settings: &self.aim_settings })
    }
}

fn context(here: &mut Here<'_, Caster>) -> Memory {
    *here.context().expect("these trees begin with a context")
}

fn spell(here: &mut Here<'_, Caster>) -> Spell {
    *context(here).spell().expect("a spell")
}

impl Mind for Caster {
    type Task = Part;
    type Question = Question;
    type Memory = Memory;
    type Event = ();

    fn test(&mut self, _: &Question, _: &mut Here<'_, Self>) -> bool {
        unreachable!("these trees ask for numbers only")
    }
    fn choice(&mut self, question: &Question, here: &mut Here<'_, Self>) -> u32 {
        let spell = spell(here);
        self.with(here, |turn| question.choice(&spell, turn)).unwrap()
    }
    fn amount(&mut self, question: &Question, here: &mut Here<'_, Self>) -> f32 {
        let spell = spell(here);
        self.with(here, |turn| question.amount(&spell, turn)).unwrap()
    }
    fn enter(&mut self, task: &Part, here: &mut Here<'_, Self>) -> (Memory, Next) {
        let (context, task) = (context(here), task.task());
        let (memory, next) = self.with(here, |turn| task.enter(&context, turn));
        self.counts[place(task)][0] += u32::from(next != Next::Fail);
        (memory, next)
    }
    fn update(&mut self, task: &Part, memory: &mut Memory, here: &mut Here<'_, Self>) -> Next {
        let (context, is_after_child, task) = (context(here), here.is_after_child(), task.task());
        let next = self.with(here, |turn| task.update(memory, &context, is_after_child, turn));
        self.counts[place(task)][1] += u32::from(next == Next::Stay);
        next
    }
    fn exit(&mut self, task: &Part, memory: Memory, here: &mut Here<'_, Self>) {
        match *task {
            Part::Around => {}
            Part::Magic(Task::Prepare | Task::PrepareToDrink) => {
                self.with(here, |turn| Task::exit_context(memory, turn));
            }
            Part::Magic(task) => {
                let context = context(here);
                self.with(here, |turn| task.exit(&context, turn));
            }
        }
    }
    fn enter_context(&mut self, task: &Part, here: &mut Here<'_, Self>) -> (Memory, Holds) {
        let Part::Magic(task) = *task else {
            // The context of the game that stands for this one throws the dice twice here.
            here.random.unit();
            here.random.unit();
            return (Memory::Nothing, Holds::Still);
        };
        let item = self.ours.item;
        let memory = self.with(here, |turn| task.enter_context(item, turn));
        (memory.expect("an item with magic"), Holds::Still)
    }
    fn save(&self, _: &Part, memory: &Memory, clock: Clock, writer: &mut Writer<'_>) {
        memory.save(&mut self.saved.borrow_mut(), &self.ours, clock, writer);
    }
    fn load(&mut self, task: &Part, reader: &mut Reader<'_>, here: &mut Here<'_, Self>) -> Result<Memory> {
        let Part::Magic(task) = task else { return Ok(Memory::Nothing) };
        task.load(&mut self.loaded, &mut self.ours, here.clock, reader)
    }
}

/// The trees with magic, in our words.
fn forest(tree: &str) -> Forest<Part, Question> {
    let node = |kind, children| Node { name: Name::new(AROUND), value: None, kind, children };
    let link = node(Kind::Link(Name::new(tree)), vec![]);
    let around = node(Kind::Root, vec![node(Kind::Context(Part::Around), vec![link])]);
    let trees =
        outline::all().into_iter().filter(|(name, _)| [Name::new("Magic"), Name::new("UsePotion")].contains(name));
    let trees = trees.map(|(name, tree)| {
        let tree = tree.try_map(
            &mut |node, words| {
                Task::named(&words).map(Part::Magic).ok_or_else(|| format!("{node:?} has an unknown task {words:?}"))
            },
            &mut |node, words| Question::named(&words).ok_or_else(|| format!("{node:?} asks an unknown {words:?}")),
        );
        (name, tree.unwrap())
    });
    Forest::new(trees.chain([(Name::new(AROUND), around)])).unwrap()
}

/// What our machine writes.
fn save(machine: &Machine<Caster>, caster: &mut Caster, forest: &Forest<Part, Question>, clock: Clock) -> Vec<u8> {
    caster.saved.take();
    std::mem::swap(&mut caster.plans, &mut caster.ours.plans);
    let data = numbers(|numbers| {
        let mut writer = Writer::new(numbers);
        machine.save(caster, forest, clock, &mut writer);
        writer.finish()
    });
    std::mem::swap(&mut caster.plans, &mut caster.ours.plans);
    data
}

/// Goes through some seconds of a fight. Counts which tasks did something.
fn walk(game: &mut Game, book: &'static Book, tree: &str, vessel: Vessel, seed: u32) -> [[u32; 2]; 5] {
    let mut random = Random::new(seed);
    let (rules, durations, aim_settings) = rules(game, if seed.is_multiple_of(2) { 0 } else { seed });
    Scene::begin(book, seed);
    let case = case(book, &mut random, vessel, None, &(rules, durations));
    let magic = book.address(case.magic);
    let mut theirs = Theirs::new(game);
    let their_item = item(&mut theirs, &case, magic);
    let mut seconds = random.between(20.0, 50.0);
    let mut clock = set_time(game, seconds);
    let mut who = fighter(person(ME), clock);
    start_timers(&mut who.board, &mut random, clock);
    theirs.set_timers(&who.board);
    let forest = forest(tree);
    let mut caster = Caster {
        who,
        ours: Ours::new(&case, &durations),
        plans: Plans::new(),
        rules,
        aim_settings,
        saved: RefCell::default(),
        loaded: Default::default(),
        counts: [[0; 2]; 5],
    };
    let mut dice = game.random(seed);

    if vessel == Vessel::Potion {
        replace_keywords(game, magic);
    }

    let (their_root, our_root) = (around(game, tree), forest.root(Name::new(AROUND)).unwrap());
    let mut their_machine = Object::new(0x80);
    let controller = theirs.controller.address();
    call!(machine::CONSTRUCT, fn(usize, usize) -> usize, their_machine.address(), controller);
    call!(machine::START, fn(usize, usize), their_machine.address(), their_root);
    let mut our_machine = Machine::default();
    our_machine.start(our_root, &mut Moment { forest: &forest, clock, random: &mut dice, mind: &mut caster });

    for frame in 0..40 {
        let most = if random.below(8) == 0 { 8.0 } else { 0.5 };
        seconds += random.between(0.0, most);
        clock = set_time(game, seconds);
        if random.below(3) != 0 {
            scene(|scene| scene.turn(frame));
        }
        theirs.look_around(game, magic);
        theirs.hold(their_item);
        theirs.choose_right(scene(|scene| if scene.yes("right hand", 0.7, ()) { magic } else { 0 }));
        look_around(&mut caster.who, clock);
        let is_over = frame == 39 || random.below(25) == 0;
        let about = || format!("in frame {frame} of {case:?} with the seed {seed}");

        let begun_before = scene(|scene| scene.begun);
        let mut now = Moment { forest: &forest, clock, random: &mut dice, mind: &mut caster };
        if is_over {
            our_machine.stop(&mut now);
        } else {
            our_machine.update(&mut now);
        }
        let our_log = take_log();
        let begun = scene(|scene| std::mem::replace(&mut scene.begun, begun_before));
        let step = if is_over { machine::STOP } else { machine::UPDATE };
        call!(step, fn(usize), their_machine.address());
        let their_log = take_log();
        assert_eq!(begun, scene(|scene| scene.begun), "what is cast {}", about());
        assert_eq!(our_log, their_log, "what was done {}", about());
        if is_over {
            assert!(caster.ours.aims.is_empty() && caster.plans.is_empty(), "something is left {}", about());
            break;
        }

        assert_eq!(our_timers(&caster.who.board), theirs.timers(), "the pauses {}", about());
        let aims: Vec<SeenAim> = caster.ours.aims.values().map(seen).collect();
        let their_aim = (!aims.is_empty()).then(|| aim_of(kept_aim()));
        assert_eq!(aims, Vec::from_iter(their_aim), "the aim {}", about());
        let ours_written = save(&our_machine, &mut caster, &forest, clock);
        let theirs_written = saves::theirs(game, machine::SAVE, their_machine.address());
        assert_eq!(ours_written, theirs_written, "where somebody is in the tree {}", about());

        // Now and then, both go on from the save.
        if random.below(10) == 0 {
            their_machine = Object::new(0x80);
            call!(machine::CONSTRUCT, fn(usize, usize) -> usize, their_machine.address(), controller);
            copy_aim();
            saves::load_theirs(game, machine::LOAD, their_machine.address(), &ours_written);
            caster.loaded = Default::default();
            caster.ours.plans = Plans::new();
            let numbers: FormNumbers = numbers(|numbers| numbers.clone());
            let mut reader = Reader::new(&ours_written, &numbers, NEWEST);
            let mut now = Moment { forest: &forest, clock, random: &mut dice, mind: &mut caster };
            our_machine = Machine::load(&mut reader, &mut now).unwrap();
            reader.finish().unwrap();
            caster.plans = std::mem::take(&mut caster.ours.plans);
            let ours_written = save(&our_machine, &mut caster, &forest, clock);
            let theirs_written = saves::theirs(game, machine::SAVE, their_machine.address());
            assert_eq!(ours_written, theirs_written, "after loading {}", about());
            take_log();
        }
    }
    caster.counts
}

proptest! {
    #![proptest_config(cases(16))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn spells_are_cast_the_same(seed: u32) {
        let book = Book::made_up();
        let mut game = book.world.game();
        for count in 0..48 {
            let vessel = [Vessel::Spell, Vessel::Staff, Vessel::Scroll][count as usize % 3];
            walk(&mut game, book, "Magic", vessel, seed.wrapping_add(count));
        }
    }

    #[test]
    #[ignore = "needs the game's executable and plugins"]
    fn magic_of_the_game_is_cast_the_same(seed: u32) {
        let book = Book::real();
        let mut game = book.world.game();
        for count in 0..24 {
            let vessel = [Vessel::Spell, Vessel::Staff][count as usize % 2];
            walk(&mut game, book, "Magic", vessel, seed.wrapping_add(count));
            walk(&mut game, book, "UsePotion", Vessel::Potion, seed.wrapping_add(count));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn potions_are_taken_the_same(seed: u32) {
        let book = Book::made_up();
        let mut game = book.world.game();
        for count in 0..32 {
            walk(&mut game, book, "UsePotion", Vessel::Potion, seed.wrapping_add(count));
        }
    }
}

/// Everything that the trees can do has to happen now and then.
#[test]
#[ignore = "needs the game's executable"]
fn all_tasks_do_something() {
    let book = Book::made_up();
    let mut game = book.world.game();
    let mut counts = [[0; 2]; 5];
    for seed in 0..600 {
        for (sums, found) in counts.iter_mut().zip(walk(&mut game, book, "Magic", Vessel::Spell, seed)) {
            sums[0] += found[0];
            sums[1] += found[1];
        }
    }
    assert!(counts.as_flattened().iter().all(|&count| count >= 5), "{counts:?}");
}
