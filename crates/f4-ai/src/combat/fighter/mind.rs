//! What goes on in the head of somebody who fights: one [`Mind`] for the trees, with the tasks of all modules.
//!
//! [Attacks](crate::combat::attacks) and [magic](crate::combat::magic) have tasks and questions of their own. Whoever
//! is a [`Thinker`] has a mind that passes each of them on to where it belongs, and lets them share what they remember:
//! the item that magic uses is the one in the hand that attacks look after.
//!
//! Everything about legs belongs to a [`Steps`], as do all other tasks that attacks and magic do not know.

use std::sync::Arc;

use f4_core::{name::Name, random::Random};
use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::time::Clock;

use crate::combat::{
    attacks::{self, Combatant, Remembers},
    controller::{AimKey, KeptKey},
    events::Event,
    magic::{self, Mage, Turn},
    tree::{
        Forest, Here, Holds, Mind, Mistake, Next, NodeId,
        outline::{Outline, Words},
    },
};

/// The question of the trees for how many places the hands have.
const PLACE_COUNT: &str = "CombatInventory::GetEquipSlotCount";

/// Something that a tree lets somebody do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task<S> {
    /// With weapons.
    Attack(attacks::Task),
    /// With magic.
    Magic(magic::Task),
    /// With their legs, or whatever else there is.
    Step(S),
}

/// Something that a tree asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question<S> {
    /// About weapons.
    Attack(attacks::Question),
    /// About magic.
    Magic(magic::Question),
    /// How many places the hands have. Each has a thread of its own.
    PlaceCount,
    /// About ways, or whatever else there is.
    Step(S),
}

/// What a [`Task`] remembers.
#[derive(Clone, Debug, PartialEq)]
pub enum Memory<S> {
    /// With weapons.
    Attack(attacks::Memory),
    /// With magic.
    Magic(magic::Memory),
    /// With their legs, or whatever else there is.
    Step(S),
}

impl<S> Remembers for Memory<S> {
    fn of_attack(&mut self) -> Option<&mut attacks::Memory> {
        match self {
            Self::Attack(memory) => Some(memory),
            Self::Magic(_) | Self::Step(_) => None,
        }
    }
}

/// The tasks and questions that attacks and magic do not know. Each method does what the one of [`Mind`] with the same
/// name does.
///
/// Only the methods say that `W` is a [`Thinker`]. Whoever thinks has steps, so that each would wait for the other if the
/// trait itself said it.
pub trait Steps<W>: Sized {
    /// Something that a tree lets somebody do.
    type Task;
    /// Something that a tree asks.
    type Question;
    /// What a task remembers.
    type Memory;

    /// The task that the original's name stands for, if there is one.
    fn task(words: &Words) -> Option<Self::Task>
    where
        W: Thinker<Steps = Self>;
    /// The question that the original's name stands for, if there is one.
    fn question(words: &Words) -> Option<Self::Question>
    where
        W: Thinker<Steps = Self>;

    /// Answers yes or no.
    fn test(question: &Self::Question, who: &mut W, here: &mut Here<'_, W>) -> bool
    where
        W: Thinker<Steps = Self>;
    /// Answers with a whole number.
    fn choice(question: &Self::Question, who: &mut W, here: &mut Here<'_, W>) -> u32
    where
        W: Thinker<Steps = Self>;
    /// Answers with a number.
    fn amount(question: &Self::Question, who: &mut W, here: &mut Here<'_, W>) -> f32
    where
        W: Thinker<Steps = Self>;
    /// Starts a task.
    fn enter(task: &Self::Task, who: &mut W, here: &mut Here<'_, W>) -> (Self::Memory, Next)
    where
        W: Thinker<Steps = Self>;
    /// Goes on with a task.
    fn update(task: &Self::Task, memory: &mut Self::Memory, who: &mut W, here: &mut Here<'_, W>) -> Next
    where
        W: Thinker<Steps = Self>;
    /// Breaks a task off.
    fn abort(_task: &Self::Task, _memory: &mut Self::Memory, _who: &mut W, _here: &mut Here<'_, W>) -> Next
    where
        W: Thinker<Steps = Self>,
    {
        Next::Ascend
    }
    /// Cleans up after a task or a context.
    fn exit(task: &Self::Task, memory: Self::Memory, who: &mut W, here: &mut Here<'_, W>)
    where
        W: Thinker<Steps = Self>;
    /// Starts a context.
    fn enter_context(task: &Self::Task, who: &mut W, here: &mut Here<'_, W>) -> (Self::Memory, Holds)
    where
        W: Thinker<Steps = Self>;
    /// Brings a context up to date.
    fn update_context(task: &Self::Task, memory: &mut Self::Memory, who: &mut W, here: &mut Here<'_, W>) -> Holds
    where
        W: Thinker<Steps = Self>;
    /// Tells a task or a context what has happened.
    fn hear(task: &Self::Task, memory: &mut Self::Memory, event: &Event, who: &mut W, here: &mut Here<'_, W>)
    where
        W: Thinker<Steps = Self>;
    /// Whether an event is the one that a task waits for.
    fn is_awaited(task: &Self::Task, event: &Event, who: &mut W, here: &mut Here<'_, W>) -> bool
    where
        W: Thinker<Steps = Self>;
    /// Writes what a task or a context remembers.
    fn save(task: &Self::Task, memory: &Self::Memory, who: &W, clock: Clock, writer: &mut Writer<'_>)
    where
        W: Thinker<Steps = Self>;
    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load(task: &Self::Task, who: &mut W, reader: &mut Reader<'_>, here: &mut Here<'_, W>) -> Result<Self::Memory>
    where
        W: Thinker<Steps = Self>;
}

/// Somebody who never moves: they stand where they are and say no to every question. It is for those who cannot walk,
/// and holds the place of everything that is not there yet.
#[derive(Clone, Copy, Debug)]
pub struct Standing;

impl<W> Steps<W> for Standing {
    /// The name that the original has for it.
    type Task = &'static str;
    /// The same for a question.
    type Question = &'static str;
    type Memory = ();

    fn task(words: &Words) -> Option<&'static str>
    where
        W: Thinker<Steps = Self>,
    {
        Some(words.name)
    }
    fn question(words: &Words) -> Option<&'static str>
    where
        W: Thinker<Steps = Self>,
    {
        Some(words.name)
    }
    fn test(_: &&'static str, _: &mut W, _: &mut Here<'_, W>) -> bool
    where
        W: Thinker<Steps = Self>,
    {
        false
    }
    fn choice(_: &&'static str, _: &mut W, _: &mut Here<'_, W>) -> u32
    where
        W: Thinker<Steps = Self>,
    {
        0
    }
    fn amount(_: &&'static str, _: &mut W, _: &mut Here<'_, W>) -> f32
    where
        W: Thinker<Steps = Self>,
    {
        0.0
    }
    fn enter(_: &&'static str, _: &mut W, _: &mut Here<'_, W>) -> ((), Next)
    where
        W: Thinker<Steps = Self>,
    {
        ((), Next::Stay)
    }
    fn update(_: &&'static str, _: &mut (), _: &mut W, _: &mut Here<'_, W>) -> Next
    where
        W: Thinker<Steps = Self>,
    {
        Next::Stay
    }
    fn exit(_: &&'static str, _: (), _: &mut W, _: &mut Here<'_, W>)
    where
        W: Thinker<Steps = Self>,
    {
    }
    fn enter_context(_: &&'static str, _: &mut W, _: &mut Here<'_, W>) -> ((), Holds)
    where
        W: Thinker<Steps = Self>,
    {
        ((), Holds::Still)
    }
    fn update_context(_: &&'static str, _: &mut (), _: &mut W, _: &mut Here<'_, W>) -> Holds
    where
        W: Thinker<Steps = Self>,
    {
        Holds::Still
    }
    fn hear(_: &&'static str, _: &mut (), _: &Event, _: &mut W, _: &mut Here<'_, W>)
    where
        W: Thinker<Steps = Self>,
    {
    }
    fn is_awaited(_: &&'static str, _: &Event, _: &mut W, _: &mut Here<'_, W>) -> bool
    where
        W: Thinker<Steps = Self>,
    {
        false
    }
    fn save(_: &&'static str, (): &(), _: &W, _: Clock, _: &mut Writer<'_>)
    where
        W: Thinker<Steps = Self>,
    {
    }
    fn load(_: &&'static str, _: &mut W, _: &mut Reader<'_>, _: &mut Here<'_, W>) -> Result<()>
    where
        W: Thinker<Steps = Self>,
    {
        Ok(())
    }
}

/// Somebody with all that the trees need. Everybody who is one has a [`Mind`].
pub trait Thinker: Sized {
    /// Asks and does things for attacks.
    type Body: Combatant;
    /// Asks and does things for magic.
    type Mage: Mage;
    /// Moves the legs, and does everything else that is not about weapons and magic.
    type Steps: Steps<Self>;

    /// What attacks go through.
    fn body(&mut self) -> &mut Self::Body;
    /// The settings of attacks.
    fn attack_rules(&self) -> Arc<attacks::Rules>;
    /// How many places their hands have.
    fn place_count(&self) -> u32;
    /// The top of a tree that they have instead of the one with a name.
    fn own_root(&self, tree: Name) -> Option<NodeId>;

    /// What magic needs at this moment. Nothing if they cannot do anything with magic.
    fn casting<'a>(&'a mut self, random: &'a mut Random, clock: Clock) -> Option<Turn<'a, Self::Mage>>;
    /// Takes in that magic aims somewhere from now on.
    fn add_magic_aim(&mut self, aim: AimKey);
    /// Takes in that magic does not aim there any more.
    fn forget_magic_aim(&mut self, aim: AimKey, clock: Clock);

    /// Writes what an attack remembers.
    fn save_attack(&self, memory: &attacks::Memory, clock: Clock, writer: &mut Writer<'_>);
    /// Reads it. `context` is what the attack is a part of.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_attack(
        &mut self,
        task: attacks::Task,
        context: Option<&attacks::Memory>,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<attacks::Memory>;
    /// Writes what magic remembers.
    fn save_magic(&self, memory: &magic::Memory, clock: Clock, writer: &mut Writer<'_>);
    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_magic(&mut self, task: magic::Task, clock: Clock, reader: &mut Reader<'_>) -> Result<magic::Memory>;
}

type TaskOf<W> = Task<<<W as Thinker>::Steps as Steps<W>>::Task>;
type QuestionOf<W> = Question<<<W as Thinker>::Steps as Steps<W>>::Question>;
type MemoryOf<W> = Memory<<<W as Thinker>::Steps as Steps<W>>::Memory>;

/// All trees, for somebody who can walk through them.
pub type Trees<W> = Forest<TaskOf<W>, QuestionOf<W>>;

/// Why trees cannot be made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unfinished {
    /// A tree has something that nobody knows.
    #[error("the tree {tree} needs {what}, which nobody knows")]
    Unknown {
        /// The tree.
        tree: Name,
        /// The name that the original has for what it needs.
        what: &'static str,
    },
    /// The trees do not fit together.
    #[error(transparent)]
    Trees(#[from] Mistake),
}

/// Makes the trees that fighters walk through, of those of the [game](crate::combat::tree::outline::all) or of others.
///
/// # Errors
///
/// If a tree has a task or a question that nobody knows, or if the trees do not fit together.
pub fn plant<W: Thinker>(trees: impl IntoIterator<Item = (Name, Outline)>) -> Result<Trees<W>, Unfinished> {
    let task = |words: &Words| {
        (attacks::Task::from_words(words).map(Task::Attack))
            .or_else(|| magic::Task::named(words).map(Task::Magic))
            .or_else(|| W::Steps::task(words).map(Task::Step))
    };
    let question = |words: &Words| match words.name {
        PLACE_COUNT => Some(Question::PlaceCount),
        _ => (attacks::Question::from_words(words).map(Question::Attack))
            .or_else(|| magic::Question::named(words).map(Question::Magic))
            .or_else(|| W::Steps::question(words).map(Question::Step)),
    };
    let trees = trees.into_iter().map(|(name, tree)| {
        let unknown = |words: &Words| Unfinished::Unknown { tree: name, what: words.name };
        let tree = tree.try_map(&mut |_, words| task(&words).ok_or_else(|| unknown(&words)), &mut |_, words| {
            question(&words).ok_or_else(|| unknown(&words))
        })?;
        Ok((name, tree))
    });
    Ok(Forest::new(trees.collect::<Result<Vec<_>, Unfinished>>()?)?)
}

/// What the magic in the hands is, for the tasks that use it.
fn spell_around<W: Thinker>(here: &mut Here<'_, W>) -> magic::Memory {
    match here.context() {
        Some(Memory::Magic(memory)) => *memory,
        Some(Memory::Attack(_) | Memory::Step(_)) | None => magic::Memory::Nothing,
    }
}

/// The item that belongs into the hand that a thread looks after.
fn item_around<W: Thinker>(here: &mut Here<'_, W>) -> Option<KeptKey> {
    match here.context().and_then(Remembers::of_attack) {
        Some(attacks::Memory::Hand(hand)) => hand.item,
        _ => None,
    }
}

impl<W: Thinker> Mind for W {
    type Task = TaskOf<W>;
    type Question = QuestionOf<W>;
    type Memory = MemoryOf<W>;
    type Event = Event;

    fn test(&mut self, question: &Self::Question, here: &mut Here<'_, Self>) -> bool {
        match question {
            Question::Attack(question) => question.test(&self.attack_rules(), self.body(), here),
            Question::Step(question) => W::Steps::test(question, self, here),
            Question::Magic(_) | Question::PlaceCount => false,
        }
    }

    fn choice(&mut self, question: &Self::Question, here: &mut Here<'_, Self>) -> u32 {
        match question {
            Question::Attack(question) => question.choice(&self.attack_rules(), self.body(), here),
            Question::Magic(question) => {
                let memory = spell_around(here);
                let turn = self.casting(here.random, here.clock);
                turn.zip(memory.spell()).and_then(|(turn, spell)| question.choice(spell, &turn)).unwrap_or(0)
            }
            Question::PlaceCount => self.place_count(),
            Question::Step(question) => W::Steps::choice(question, self, here),
        }
    }

    fn amount(&mut self, question: &Self::Question, here: &mut Here<'_, Self>) -> f32 {
        match question {
            Question::Attack(question) => question.amount(&self.attack_rules(), self.body(), here),
            Question::Magic(question) => {
                let memory = spell_around(here);
                let turn = self.casting(here.random, here.clock);
                turn.zip(memory.spell()).and_then(|(mut turn, spell)| question.amount(spell, &mut turn)).unwrap_or(0.0)
            }
            Question::PlaceCount => 0.0,
            Question::Step(question) => W::Steps::amount(question, self, here),
        }
    }

    fn enter(&mut self, task: &Self::Task, here: &mut Here<'_, Self>) -> (Self::Memory, Next) {
        match task {
            Task::Attack(task) => {
                let (memory, next) = task.enter(&self.attack_rules(), self.body(), here);
                (Memory::Attack(memory), next)
            }
            Task::Magic(task) => {
                let context = spell_around(here);
                let begun = self.casting(here.random, here.clock).map(|mut turn| task.enter(&context, &mut turn));
                let (memory, next) = begun.unwrap_or((magic::Memory::Nothing, Next::Fail));
                (Memory::Magic(memory), next)
            }
            Task::Step(task) => {
                let (memory, next) = W::Steps::enter(task, self, here);
                (Memory::Step(memory), next)
            }
        }
    }

    fn update(&mut self, task: &Self::Task, memory: &mut Self::Memory, here: &mut Here<'_, Self>) -> Next {
        match (task, memory) {
            (Task::Attack(task), Memory::Attack(memory)) => {
                task.update(memory, &self.attack_rules(), self.body(), here)
            }
            (Task::Magic(task), Memory::Magic(memory)) => {
                let (context, is_after_child) = (spell_around(here), here.is_after_child());
                let turn = self.casting(here.random, here.clock);
                turn.map_or(Next::Fail, |mut turn| task.update(memory, &context, is_after_child, &mut turn))
            }
            (Task::Step(task), Memory::Step(memory)) => W::Steps::update(task, memory, self, here),
            // Each task has the memory that it began with.
            _ => Next::Fail,
        }
    }

    fn abort(&mut self, task: &Self::Task, memory: &mut Self::Memory, here: &mut Here<'_, Self>) -> Next {
        match (task, memory) {
            (Task::Step(task), Memory::Step(memory)) => W::Steps::abort(task, memory, self, here),
            // Attacks and magic end at once.
            _ => Next::Ascend,
        }
    }

    fn exit(&mut self, task: &Self::Task, memory: Self::Memory, here: &mut Here<'_, Self>) {
        match (task, memory) {
            (Task::Attack(task), Memory::Attack(memory)) => task.exit(memory, &self.attack_rules(), self.body(), here),
            (Task::Magic(magic::Task::Prepare | magic::Task::PrepareToDrink), Memory::Magic(memory)) => {
                if let Some(mut turn) = self.casting(here.random, here.clock) {
                    magic::Task::exit_context(memory, &mut turn);
                }
                if let Some(aim) = memory.spell().and_then(magic::Spell::aim) {
                    self.forget_magic_aim(aim, here.clock);
                }
            }
            (Task::Magic(task), Memory::Magic(_)) => {
                let context = spell_around(here);
                if let Some(mut turn) = self.casting(here.random, here.clock) {
                    task.exit(&context, &mut turn);
                }
            }
            (Task::Step(task), Memory::Step(memory)) => W::Steps::exit(task, memory, self, here),
            _ => {}
        }
    }

    fn enter_context(&mut self, task: &Self::Task, here: &mut Here<'_, Self>) -> (Self::Memory, Holds) {
        match task {
            Task::Attack(task) => {
                let (memory, holds) = task.enter_context(&self.attack_rules(), self.body(), here);
                (Memory::Attack(memory), holds)
            }
            Task::Magic(task) => {
                let item = item_around(here);
                let begun = item
                    .zip(self.casting(here.random, here.clock))
                    .and_then(|(item, mut turn)| task.enter_context(item, &mut turn));
                let Some(memory) = begun else { return (Memory::Magic(magic::Memory::Nothing), Holds::NoLonger) };
                if let Some(aim) = memory.spell().and_then(magic::Spell::aim) {
                    self.add_magic_aim(aim);
                }
                (Memory::Magic(memory), Holds::Still)
            }
            Task::Step(task) => {
                let (memory, holds) = W::Steps::enter_context(task, self, here);
                (Memory::Step(memory), holds)
            }
        }
    }

    fn update_context(&mut self, task: &Self::Task, memory: &mut Self::Memory, here: &mut Here<'_, Self>) -> Holds {
        match (task, memory) {
            (Task::Attack(task), Memory::Attack(memory)) => {
                task.update_context(memory, &self.attack_rules(), self.body(), here)
            }
            (Task::Step(task), Memory::Step(memory)) => W::Steps::update_context(task, memory, self, here),
            _ => Holds::Still,
        }
    }

    fn hear(&mut self, task: &Self::Task, memory: &mut Self::Memory, event: &Event, here: &mut Here<'_, Self>) {
        match (task, memory) {
            (Task::Attack(task), Memory::Attack(memory)) => {
                task.hear(memory, event, &self.attack_rules(), self.body(), here);
            }
            (Task::Step(task), Memory::Step(memory)) => W::Steps::hear(task, memory, event, self, here),
            _ => {}
        }
    }

    fn is_awaited(&mut self, task: &Self::Task, event: &Event, here: &mut Here<'_, Self>) -> bool {
        match task {
            Task::Step(task) => W::Steps::is_awaited(task, event, self, here),
            Task::Attack(_) | Task::Magic(_) => false,
        }
    }

    fn own_tree(&self, name: Name) -> Option<NodeId> {
        self.own_root(name)
    }

    fn save(&self, task: &Self::Task, memory: &Self::Memory, clock: Clock, writer: &mut Writer<'_>) {
        match (task, memory) {
            (_, Memory::Attack(memory)) => self.save_attack(memory, clock, writer),
            (_, Memory::Magic(memory)) => self.save_magic(memory, clock, writer),
            (Task::Step(task), Memory::Step(memory)) => W::Steps::save(task, memory, self, clock, writer),
            _ => {}
        }
    }

    fn load(&mut self, task: &Self::Task, reader: &mut Reader<'_>, here: &mut Here<'_, Self>) -> Result<Self::Memory> {
        match task {
            Task::Attack(task) => {
                // Nobody else changes what is around it in the meantime.
                let mut context = here.context().and_then(Remembers::of_attack).map(std::mem::take);
                let memory = self.load_attack(*task, context.as_ref(), here.clock, reader);
                if let Some(place) = here.context().and_then(Remembers::of_attack) {
                    *place = context.take().unwrap_or_default();
                }
                Ok(Memory::Attack(memory?))
            }
            Task::Magic(task) => Ok(Memory::Magic(self.load_magic(*task, here.clock, reader)?)),
            Task::Step(task) => Ok(Memory::Step(W::Steps::load(task, self, reader, here)?)),
        }
    }
}
