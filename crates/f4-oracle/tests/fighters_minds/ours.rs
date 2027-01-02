//! Our trees with the mind of a whole fighter, for somebody in a made-up fight.

use std::{convert::Infallible, sync::Arc};

use f4_ai::combat::{
    attacks::{self, Rules},
    controller::AimKey,
    events::Event,
    fighter::mind::{Steps, Thinker, Trees, plant},
    magic,
    tree::{Here, Holds, Machine, Moment, Next, NodeId, Thread, outline, outline::Words},
};
use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::time::{Clock, TimeStamp};

pub use crate::person::{LEGS, TREES, WALKING, aim_numbers, fighter};
use crate::{
    buffers::{our_load, our_save},
    person::{self, ASKED, Numbers, Person},
    scene::Scene,
};
use f4_ai::combat::board::keys;

/// Somebody with the mind of a fighter.
pub struct Thinking {
    pub person: Person,
    rules: Arc<Rules>,
}

/// What is not about weapons. Nobody comes to such a task, as the trees with them only wait here.
pub struct Others;

impl Steps<Thinking> for Others {
    type Task = &'static str;
    type Question = &'static str;
    type Memory = Infallible;

    fn task(words: &Words) -> Option<&'static str> {
        Some(words.name)
    }
    fn question(words: &Words) -> Option<&'static str> {
        Some(words.name)
    }
    fn test(question: &&'static str, who: &mut Thinking, _: &mut Here<'_, Thinking>) -> bool {
        who.person.scene.yes(20, question, &[])
    }
    fn choice(question: &&'static str, _: &mut Thinking, _: &mut Here<'_, Thinking>) -> u32 {
        panic!("nobody asks for {question}")
    }
    fn amount(question: &&'static str, _: &mut Thinking, _: &mut Here<'_, Thinking>) -> f32 {
        panic!("nobody asks for {question}")
    }
    fn enter(task: &&'static str, _: &mut Thinking, _: &mut Here<'_, Thinking>) -> (Infallible, Next) {
        panic!("nobody comes to {task}")
    }
    fn update(_: &&'static str, memory: &mut Infallible, _: &mut Thinking, _: &mut Here<'_, Thinking>) -> Next {
        match *memory {}
    }
    fn exit(_: &&'static str, memory: Infallible, _: &mut Thinking, _: &mut Here<'_, Thinking>) {
        match memory {}
    }
    fn enter_context(task: &&'static str, _: &mut Thinking, _: &mut Here<'_, Thinking>) -> (Infallible, Holds) {
        panic!("nobody comes to {task}")
    }
    fn update_context(
        _: &&'static str,
        memory: &mut Infallible,
        _: &mut Thinking,
        _: &mut Here<'_, Thinking>,
    ) -> Holds {
        match *memory {}
    }
    fn hear(_: &&'static str, memory: &mut Infallible, _: &Event, _: &mut Thinking, _: &mut Here<'_, Thinking>) {
        match *memory {}
    }
    fn is_awaited(_: &&'static str, _: &Event, _: &mut Thinking, _: &mut Here<'_, Thinking>) -> bool {
        false
    }
    fn save(_: &&'static str, memory: &Infallible, _: &Thinking, _: Clock, _: &mut Writer<'_>) {
        match *memory {}
    }
    fn load(
        task: &&'static str,
        _: &mut Thinking,
        _: &mut Reader<'_>,
        _: &mut Here<'_, Thinking>,
    ) -> Result<Infallible> {
        panic!("nobody was at {task}")
    }
}

impl Thinker for Thinking {
    type Body = Person;
    type Mage = Infallible;
    type Steps = Others;

    fn body(&mut self) -> &mut Person {
        &mut self.person
    }
    fn attack_rules(&self) -> Arc<Rules> {
        Arc::clone(&self.rules)
    }
    fn place_count(&self) -> u32 {
        self.person.scene.place_count()
    }
    fn own_root(&self, _: Name) -> Option<NodeId> {
        None
    }
    fn casting<'a>(&'a mut self, _: &'a mut Random, _: Clock) -> Option<magic::Turn<'a, Infallible>> {
        None
    }
    fn add_magic_aim(&mut self, _: AimKey) {}
    fn forget_magic_aim(&mut self, _: AimKey, _: Clock) {}
    fn save_attack(&self, memory: &attacks::Memory, clock: Clock, writer: &mut Writer<'_>) {
        memory.save(&mut Numbers, clock, writer);
    }
    fn load_attack(
        &mut self,
        task: attacks::Task,
        context: Option<&attacks::Memory>,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<attacks::Memory> {
        task.load(context, &self.person, &self.rules, &mut Numbers, clock, reader)
    }
    fn save_magic(&self, _: &magic::Memory, _: Clock, _: &mut Writer<'_>) {}
    fn load_magic(&mut self, task: magic::Task, _: Clock, _: &mut Reader<'_>) -> Result<magic::Memory> {
        panic!("nobody was at {task:?}")
    }
}

/// The trees of the game for everything with weapons, and all others waiting.
fn trees() -> Trees<Thinking> {
    let of_the_game = outline::all().into_iter().map(|(name, tree)| {
        let is_ours = TREES.iter().any(|ours| Name::new(ours) == name);
        (name, if is_ours { tree } else { person::waiting(&name) })
    });
    let made_up = WALKING.map(|(name, priority)| (Name::new(name), person::walking(name, priority)));
    plant::<Thinking>(of_the_game.chain(made_up)).unwrap()
}

/// Everything of a case.
pub struct Ours {
    machine: Machine<Thinking>,
    trees: Trees<Thinking>,
    pub mind: Thinking,
}

impl Ours {
    pub fn new(scene: Scene) -> Self {
        let rules = Arc::new(scene.rules);
        let person = person::Ours::new(scene).mind.person;
        Self { machine: Machine::default(), trees: trees(), mind: Thinking { person, rules } }
    }

    fn with<R>(&mut self, action: impl FnOnce(&mut Machine<Thinking>, &mut Moment<'_, Thinking>) -> R) -> R {
        let Self { machine, trees, mind } = self;
        mind.person.renew();
        let mut random = mind.person.scene.random.clone();
        let clock = mind.person.scene.clock();
        let result = action(machine, &mut Moment { forest: trees, clock, random: &mut random, mind });
        let (scene, group_threw_at, moved_at) = {
            use f4_ai::combat::attacks::Combatant;
            let person = &mut mind.person;
            let group_threw_at = person.group_board().value(keys::GRENADE_THROWN);
            let moved_at = person.board().value(keys::ANIMATED_ATTACK);
            (&mut person.scene, group_threw_at, moved_at)
        };
        scene.random = random;
        scene.asked = ASKED.take();
        let seconds = |at: TimeStamp| -at.elapsed(Clock::default());
        scene.group_threw_at = seconds(group_threw_at);
        scene.moved_at = seconds(moved_at);
        result
    }

    pub fn start(&mut self, tree: &str) {
        let root = self.trees.root(Name::new(tree)).unwrap();
        self.with(|machine, moment| machine.start(root, moment));
    }

    pub fn update(&mut self) {
        self.with(Machine::update);
    }

    pub fn stop(&mut self) {
        self.with(Machine::stop);
    }

    pub fn tell(&mut self, event: &Event) {
        self.with(|machine, moment| machine.tell(event, moment));
    }

    pub fn save(&self) -> Vec<u8> {
        let clock = self.mind.person.scene.clock();
        our_save(|writer| self.machine.save(&self.mind, &self.trees, clock, writer))
    }

    pub fn load(&mut self, data: &[u8]) {
        our_load(data, |reader| {
            self.machine = self.with(|_, moment| Machine::load(reader, moment))?;
            Ok(())
        });
    }

    /// The node that each thread is in, to show where somebody is.
    pub fn place(&self) -> Vec<Name> {
        let node = |thread: &Thread<_>| thread.path().last().map(|id| self.trees.node(id).name);
        self.machine.threads().filter_map(node).collect()
    }
}
