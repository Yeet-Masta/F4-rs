//! Where somebody is in the trees, in saves.
//!
//! Nodes are saved by their names, and threads by numbers. If the trees have changed since, a thread goes on as far as
//! its nodes are still there, and what was below counts as a failure.

use f4_core::name::Name;
use f4_formats::{Error, Result};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::time::{Clock, TimeStamp, Timer};

use super::{
    After, By, Claiming, Forest, Here, Kind, Machine, Mind, Moment, NodeId, Status, Then, Together,
    resource::Resource,
    thread::{Choice, Course, Marks, State, ThreadKey},
};

/// What files have for no thread, or for no child.
const NONE: u32 = u32::MAX;

/// What the writers need beside the machine.
struct Saving<'a, M: Mind> {
    mind: &'a M,
    forest: &'a Forest<M::Task, M::Question>,
    clock: Clock,
}

impl<M: Mind> Machine<M> {
    /// Writes where each thread is, and who has which resource.
    pub fn save(&self, mind: &M, forest: &Forest<M::Task, M::Question>, clock: Clock, writer: &mut Writer<'_>) {
        let saving = Saving { mind, forest, clock };
        write_number(writer, self.next_number);
        writer.bytes([u8::from(self.main.is_some())]);
        if let Some(main) = self.main {
            self.save_sized(main, &saving, writer);
        }
        write_length(writer, self.order.len());
        for &thread in &self.order {
            write_number(writer, self.number(Some(thread)));
        }

        write_length(writer, self.resources.len());
        for resource in &self.resources {
            write_name(writer, resource.name);
            write_number(writer, self.number(resource.owner));
            write_length(writer, resource.interrupted.len());
            for &thread in &resource.interrupted {
                write_number(writer, self.number(Some(thread)));
            }
            write_length(writer, resource.claims.len());
            for &(priority, thread) in &resource.claims {
                write_number(writer, priority);
                write_number(writer, self.number(Some(thread)));
            }
        }
    }

    /// What saves call a thread.
    fn number(&self, thread: Option<ThreadKey>) -> u32 {
        thread.and_then(|thread| self.threads.get(thread)).map_or(NONE, |thread| thread.number)
    }

    /// Writes a thread with its length in front.
    fn save_sized(&self, key: ThreadKey, saving: &Saving<'_, M>, writer: &mut Writer<'_>) {
        // The length comes first and depends on all the rest, so everything is written twice. Which numbers forms get
        // does not change it, as each takes three bytes.
        let mut forms = FormNumbers::default();
        let mut trial = Writer::new(&mut forms);
        self.save_thread(key, saving, &mut trial);
        write_length(writer, trial.finish().len());
        self.save_thread(key, saving, writer);
    }

    fn save_thread(&self, key: ThreadKey, saving: &Saving<'_, M>, writer: &mut Writer<'_>) {
        let thread = &self.threads[key];
        write_number(writer, thread.number);
        write_number(
            writer,
            match thread.status {
                Status::Normal => 0,
                Status::Failed => 1,
                Status::Aborted => 2,
            },
        );
        write_number(
            writer,
            match thread.course {
                Course::Ascending => 0,
                Course::Updating => 1,
                Course::Descending => 2,
                Course::Restarting => 3,
            },
        );
        write_number(writer, thread.marks.bits());
        write_length(writer, thread.frames.len());
        for frame in &thread.frames {
            write_name(writer, saving.forest.node(frame.node).name);
            self.save_state(frame.node, &frame.state, saving, writer);
        }
        if thread.course == Course::Descending {
            match thread.node {
                Some(node) => write_name(writer, saving.forest.node(node).name),
                None => writer.text(b""),
            }
        }
    }

    fn save_state(&self, node: NodeId, state: &State<M::Memory>, saving: &Saving<'_, M>, writer: &mut Writer<'_>) {
        let Saving { mind, forest, clock } = *saving;
        let node = forest.node(node);
        match state {
            State::Nothing | State::Root { .. } => {}
            State::Child(child) => match child.and_then(|child| node.children.get(child)) {
                Some(&child) => write_name(writer, forest.node(child).name),
                None => writer.text(b""),
            },
            State::Choice(choice) => {
                let Kind::Choose { by, then } = node.kind else { return };
                if matches!(by, By::Chance | By::Weight) {
                    write_number(writer, choice.used);
                }
                if then != Then::End {
                    write_place(writer, choice.chosen);
                }
                if then == Then::TryOthersAtOnce {
                    // The original has a timer here, of no seconds.
                    write_seconds(writer, choice.began.saved(clock));
                    write_seconds(writer, 0.0);
                }
            }
            State::Together { threads, flags, count } => {
                write_number(writer, flags.bits());
                write_length(writer, threads.len());
                threads.iter().for_each(|&thread| self.save_sized(thread, saving, writer));
                if let Some(count) = count {
                    write_number(writer, *count);
                }
            }
            State::Watch { child, chosen, interval, timer } => {
                write_place(writer, *chosen);
                write_seconds(writer, *interval);
                write_timer(writer, *timer, clock);
                self.save_child(*child, saving, writer);
            }
            State::While { child, asked } => {
                // The original has a timer here, of no seconds.
                write_seconds(writer, asked.saved(clock));
                write_seconds(writer, 0.0);
                self.save_child(*child, saving, writer);
            }
            State::Repeat { after, pause, timer } => {
                write_number(writer, after.bits());
                write_seconds(writer, *pause);
                write_timer(writer, *timer, clock);
            }
            State::Idle(timer) => write_timer(writer, *timer, clock),
            State::Await { after, waiting } => {
                write_number(writer, after.bits() | if *waiting { AWAITING } else { 0 });
            }
            State::Claim { resource, priority, manner, child } => {
                write_name(writer, *resource);
                write_number(writer, *priority);
                write_number(writer, manner.bits());
                if manner.contains(Claiming::ACTIVE) {
                    self.save_child(*child, saving, writer);
                }
            }
            State::Reset(resource) => write_name(writer, *resource),
            State::Reprioritize { resource, priority, previous } => {
                write_name(writer, *resource);
                write_number(writer, *priority);
                write_number(writer, *previous);
            }
            State::Context { memory, .. } | State::Do(memory) => {
                if let Kind::Context(task) | Kind::Do(task) = &node.kind {
                    mind.save(task, memory, clock, writer);
                }
            }
        }
    }

    fn save_child(&self, child: Option<ThreadKey>, saving: &Saving<'_, M>, writer: &mut Writer<'_>) {
        if let Some(child) = child {
            self.save_sized(child, saving, writer);
        }
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(reader: &mut Reader<'_>, moment: &mut Moment<'_, M>) -> Result<Self> {
        let mut machine = Self { next_number: reader.read()?, ..Self::default() };
        if reader.read::<u8>()? != 0 {
            let main = machine.add_thread_below(None);
            machine.main = Some(main);
            machine.load_sized(main, reader, moment)?;
        }
        for _ in 0..reader.count()? {
            let number: u32 = reader.read()?;
            let found = machine.threads.iter().find(|(_, thread)| thread.number == number && !thread.has_ended());
            if let Some((key, _)) = found
                && !machine.order.contains(&key)
            {
                machine.order.push(key);
            }
        }
        for _ in 0..reader.count()? {
            machine.load_resource(reader)?;
        }
        machine.queue.clear();
        Ok(machine)
    }

    /// Finds a thread that has not ended by what saves call it.
    fn running(&self, number: u32) -> Option<ThreadKey> {
        self.order.iter().copied().find(|&key| self.threads[key].number == number)
    }

    fn load_resource(&mut self, reader: &mut Reader<'_>) -> Result<()> {
        let name = read_name(reader)?;
        let owner = self.running(reader.read()?);
        let mut interrupted = Vec::new();
        for _ in 0..reader.count()? {
            interrupted.extend(self.running(reader.read()?));
        }
        let mut claims = Vec::new();
        for _ in 0..reader.count()? {
            let [priority, thread] = reader.read()?;
            claims.extend(self.running(thread).map(|thread| (priority, thread)));
        }
        let first = claims.last().map(|&(_, thread)| thread);
        let resource: &mut Resource = self.resource_mut(name);
        resource.owner = owner;
        resource.interrupted = interrupted;
        resource.claims = claims;
        if let (None, Some(first)) = (owner, first) {
            self.resume(first);
        }
        Ok(())
    }

    /// Reads a thread with its length in front. The rest is skipped if the thread has nodes that are not there any more.
    fn load_sized(&mut self, key: ThreadKey, reader: &mut Reader<'_>, moment: &mut Moment<'_, M>) -> Result<()> {
        let length = reader.count()? as usize;
        let mut inner = reader.clone();
        reader.bytes(length)?;
        self.load_thread(key, &mut inner, moment)
    }

    fn load_thread(&mut self, key: ThreadKey, reader: &mut Reader<'_>, moment: &mut Moment<'_, M>) -> Result<()> {
        let forest = moment.forest;
        let [number, status, course, marks] = reader.read()?;
        let count = reader.count()? as usize;
        let course = match course {
            0 => Course::Ascending,
            1 => Course::Updating,
            2 => Course::Descending,
            3 => Course::Restarting,
            _ => return Err(invalid("a thread goes a way that does not exist")),
        };
        let thread = &mut self.threads[key];
        thread.number = number;
        thread.status = match status {
            0 => Status::Normal,
            1 => Status::Failed,
            2 => Status::Aborted,
            _ => return Err(invalid("a thread has a status that does not exist")),
        };
        thread.course = course;
        thread.marks = Marks::from_bits_retain(marks);

        for _ in 0..count {
            let above = self.threads[key].node;
            let Some(node) = find(forest, above, reader.text()?) else { break };
            self.threads[key].previous = above;
            self.threads[key].node = Some(node);
            self.add_frame(key, node);
            let state = self.load_state(key, node, reader, moment)?;
            if let Some(frame) = self.threads[key].frames.last_mut() {
                frame.state = state;
            }
        }

        let is_complete = self.threads[key].frames.len() == count;
        let goes_to = if course == Course::Descending && is_complete { Some(reader.text()?) } else { None };
        let thread = &mut self.threads[key];
        thread.previous = thread.node;
        match course {
            Course::Descending => {
                if let Some(name) = goes_to {
                    thread.node = find(forest, thread.node, name);
                }
            }
            Course::Ascending | Course::Restarting => {
                thread.node = thread.node.and_then(|node| forest.node(node).parent);
            }
            Course::Updating => {}
        }
        if thread.frames.is_empty() && course != Course::Descending {
            // It had ended, and whoever has started it has not noticed yet.
            thread.node = None;
        }
        if !is_complete {
            self.end_incomplete(key);
        }
        Ok(())
    }

    /// Lets a thread fail whose nodes are not all there any more.
    fn end_incomplete(&mut self, key: ThreadKey) {
        let thread = &mut self.threads[key];
        thread.set_failed(true);
        let (is_paused, is_empty, parent) =
            (thread.marks.contains(Marks::PAUSED), thread.frames.is_empty(), thread.parent);
        if is_paused {
            self.resume(key);
        }
        if is_empty {
            self.threads[key].node = None;
            if let Some(parent) = parent {
                self.resume(parent);
            }
        }
    }

    fn load_state(
        &mut self,
        key: ThreadKey,
        node: NodeId,
        reader: &mut Reader<'_>,
        moment: &mut Moment<'_, M>,
    ) -> Result<State<M::Memory>> {
        let forest = moment.forest;
        let clock = moment.clock;
        Ok(match &forest.node(node).kind {
            Kind::Root => State::Root { caller: self.threads[key].previous },
            Kind::Sequence | Kind::Loop => State::Child(forest.place_of_child(node, reader.text()?)),
            Kind::Choose { by, then } => {
                let used = if matches!(by, By::Chance | By::Weight) { reader.read()? } else { 0 };
                let chosen = if *then == Then::End { None } else { read_place(reader)? };
                let mut began = TimeStamp::now(clock);
                if *then == Then::TryOthersAtOnce {
                    began = read_time(reader, clock)?;
                    let _seconds: f32 = reader.read()?;
                }
                State::Choice(Choice { chosen, used, began })
            }
            Kind::Watch(_) => {
                let (chosen, interval) = (read_place(reader)?, reader.read()?);
                let timer = read_timer(reader, clock)?;
                let child = Some(self.load_child(key, reader, moment)?);
                State::Watch { child, chosen, interval, timer }
            }
            Kind::While => {
                let asked = read_time(reader, clock)?;
                let _seconds: f32 = reader.read()?;
                State::While { child: Some(self.load_child(key, reader, moment)?), asked }
            }
            kind @ (Kind::Parallel(_) | Kind::Spawn { .. }) => {
                let flags = Together::from_bits_retain(reader.read()?);
                let mut threads = Vec::new();
                for _ in 0..reader.count()? {
                    threads.push(self.load_child(key, reader, moment)?);
                }
                let count = if matches!(kind, Kind::Spawn { .. }) { Some(reader.read()?) } else { None };
                State::Together { threads, flags, count }
            }
            Kind::Repeat { .. } => State::Repeat {
                after: After::from_bits_retain(reader.read()?),
                pause: reader.read()?,
                timer: read_timer(reader, clock)?,
            },
            Kind::Idle(_) => State::Idle(read_timer(reader, clock)?),
            Kind::Await(_) => {
                let bits: u32 = reader.read()?;
                State::Await { after: After::from_bits_retain(bits & !AWAITING), waiting: bits & AWAITING != 0 }
            }
            Kind::Claim { .. } => {
                let resource = read_name(reader)?;
                let (priority, manner) = (reader.read()?, Claiming::from_bits_retain(reader.read()?));
                self.use_resource(resource);
                let is_active = manner.contains(Claiming::ACTIVE);
                let child = if is_active { Some(self.load_child(key, reader, moment)?) } else { None };
                State::Claim { resource, priority, manner, child }
            }
            Kind::Reset(_) => {
                let resource = read_name(reader)?;
                self.use_resource(resource);
                State::Reset(resource)
            }
            Kind::Reprioritize { .. } => {
                let resource = read_name(reader)?;
                self.use_resource(resource);
                let [priority, previous] = reader.read()?;
                State::Reprioritize { resource, priority, previous }
            }
            Kind::Context(task) => {
                let memory = self.load_task(key, task, reader, moment)?;
                State::Context { memory, outer: self.surround_with_context(key) }
            }
            Kind::Do(task) => State::Do(self.load_task(key, task, reader, moment)?),
            Kind::Link(_)
            | Kind::If { .. }
            | Kind::Wait
            | Kind::Pause
            | Kind::Check(_)
            | Kind::Tell(_)
            | Kind::WaitWhile(_) => State::Nothing,
        })
    }

    fn load_task(
        &mut self,
        key: ThreadKey,
        task: &M::Task,
        reader: &mut Reader<'_>,
        moment: &mut Moment<'_, M>,
    ) -> Result<M::Memory> {
        let (mind, mut here): (_, Here<'_, M>) = self.at(key, moment);
        mind.load(task, reader, &mut here)
    }

    /// Reads a thread that a node has started.
    fn load_child(&mut self, key: ThreadKey, reader: &mut Reader<'_>, moment: &mut Moment<'_, M>) -> Result<ThreadKey> {
        /// Far more threads below each other than any tree has. A broken file could otherwise use up the stack.
        const DEEPEST: usize = 64;

        let child = self.add_thread_below(Some(key));
        if std::iter::successors(Some(child), |&thread| self.threads[thread].parent).count() > DEEPEST {
            return Err(invalid("threads are too deep below each other"));
        }
        let node = self.threads[key].node;
        self.threads[child].descend_to(node);
        self.load_sized(child, reader, moment)?;
        Ok(child)
    }
}

/// The bit of a node that waits for an event, beside those of [`After`].
const AWAITING: u32 = 4;

/// Finds the node that a thread goes to from another one: a child of that, or the top of a tree.
fn find<T, Q>(forest: &Forest<T, Q>, above: Option<NodeId>, name: &[u8]) -> Option<NodeId> {
    let child = above.and_then(|above| Some(forest.node(above).children[forest.place_of_child(above, name)?]));
    child.or_else(|| forest.root_named(name))
}

fn write_number(writer: &mut Writer<'_>, number: u32) {
    writer.bytes(number.to_le_bytes());
}

fn write_seconds(writer: &mut Writer<'_>, seconds: f32) {
    writer.bytes(seconds.to_le_bytes());
}

fn write_timer(writer: &mut Writer<'_>, timer: Timer, clock: Clock) {
    for seconds in timer.saved(clock) {
        write_seconds(writer, seconds);
    }
}

fn write_length(writer: &mut Writer<'_>, length: usize) {
    // Nobody has that many of anything.
    writer.count(u32::try_from(length).unwrap_or(u32::MAX));
}

fn write_name(writer: &mut Writer<'_>, name: Name) {
    writer.text(name.as_bytes());
}

/// Writes the place of a child.
fn write_place(writer: &mut Writer<'_>, place: Option<usize>) {
    write_number(writer, place.and_then(|place| u32::try_from(place).ok()).unwrap_or(NONE));
}

fn read_time(reader: &mut Reader<'_>, clock: Clock) -> Result<TimeStamp> {
    Ok(TimeStamp::from_saved(reader.read()?, clock))
}

fn read_timer(reader: &mut Reader<'_>, clock: Clock) -> Result<Timer> {
    Ok(Timer::from_saved([reader.read()?, reader.read()?], clock))
}

fn read_place(reader: &mut Reader<'_>) -> Result<Option<usize>> {
    let place: u32 = reader.read()?;
    Ok((place != NONE).then_some(place as usize))
}

fn read_name(reader: &mut Reader<'_>) -> Result<Name> {
    Ok(Name::new(&String::from_utf8_lossy(reader.text()?)))
}

fn invalid(problem: &str) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.into() }
}
