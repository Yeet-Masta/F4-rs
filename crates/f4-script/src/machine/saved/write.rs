//! Turns the machine into what a save has.

use std::collections::BTreeSet;

use f4_core::name::Name;
use f4_save::{
    LongList,
    scripts::{
        self, ArrayNumber, Attached, Call, CallKind, CustomEvents, ElementType, ErrandKind, EventTargets, ObjectFlags,
        ObjectNumber, Relay, Resumption, Scripts, StackKind, StackState, StructFlags, StructNumber, TextId, Texts,
        Thing, Unbinding, Value, Waiting,
    },
};
use slotmap::{Key, SecondaryMap};

use super::{
    super::{
        Machine,
        calls::{Arguments, Called},
        events::Events,
        stack::{Asker, Errand, Frame, Purpose, Stack, State},
    },
    Keeper,
    function::{kind_to_saved, to_saved},
};
use crate::{
    Handle, Natives, StackId, Surroundings,
    class::{BASE, Body, ClassId, Element, Field, StructId},
    heap::{ArrayId, Object, ObjectId, RecordId, Variable},
    report::Report,
};

/// A call that a stack waits for.
pub(super) struct Wanted {
    pub called: Called,
    /// The variable with the object, whose type does not matter for the call.
    receiver: Variable,
    /// What it is given.
    arguments: Vec<Variable>,
}

impl Machine {
    /// What a save says about the machine.
    ///
    /// Stacks that run are stopped for that, as in the original. They go on with the next [`update`](Self::update), in the
    /// reverse order. What nobody needs any more is freed before.
    ///
    /// Of all that [waits](Scripts::waiting), only [`custom_events`](scripts::Waiting::custom_events) is there. Whoever
    /// has the rest adds it, with the [number of each object](Self::number_of) and with [texts](scripts::Machine::texts)
    /// that are added.
    pub fn save<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, keeper: &impl Keeper) -> Scripts {
        self.freeze(natives, engine);
        self.settle_arguments(natives, engine);
        let lines =
            [&self.queue, &self.waiting, &self.left_over].map(|queue| queue.iter().copied().collect::<Vec<_>>());
        let [errands, waiting, left_over] = lines.map(|line: Vec<(StackId, Errand)>| {
            line.into_iter().map(|(id, errand)| (id, errand, self.wanted_call(natives, engine, id, errand))).collect()
        });
        self.free_everything_unneeded(engine);
        Writer { machine: self, texts: Texts::default(), keeper }.write(&errands, &waiting, &left_over)
    }

    /// The number that a save has for an object. It stays the same as long as the object is there.
    pub fn number_of(&self, object: ObjectId) -> ObjectNumber {
        let is_there = self.heap.objects.contains_key(object);
        ObjectNumber(if is_there { object.data().as_ffi() } else { 0 })
    }

    /// Turns what the game gives to functions that have not begun into variables, as a save has nothing else.
    fn settle_arguments<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E) {
        let is_open = |stack: &Stack| {
            stack.request.as_ref().is_some_and(|request| matches!(request.arguments, Arguments::Outside(_)))
        };
        let open: Vec<_> = self.stacks.iter().filter(|(_, stack)| is_open(stack)).map(|(&id, _)| id).collect();
        for id in open {
            self.with_stack(natives, engine, id, |execution| {
                let Some((called, Arguments::Outside(values))) = execution.wanted() else { return };
                // Without the function the call fails, whatever it is given.
                let found = execution.find(called);
                let variables =
                    found.map(|found| execution.machine.arguments_for(execution.engine, &found.function, values));
                if let Some(request) = &mut execution.stack.request {
                    request.arguments = Arguments::Inside(variables.unwrap_or_default());
                }
            });
        }
    }

    /// What a stack wants to call, if that is its errand.
    pub(super) fn wanted_call<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        id: StackId,
        errand: Errand,
    ) -> Option<Wanted> {
        if errand != Errand::Call {
            return None;
        }
        let before = self.log.len();
        let base = self.find_class(engine, Name::new(BASE));
        let mut wanted = None;
        self.with_stack(natives, engine, id, |execution| {
            let Some((called, arguments)) = execution.wanted() else { return };
            let receiver = match &execution.stack.request {
                // What the game calls is a function of any object.
                Some(request) => {
                    request.receiver.or(base).map(|class| Variable::Object(class, request.called.object()))
                }
                None => execution.called_variable(),
            };
            let arguments = match arguments {
                Arguments::Inside(variables) => variables,
                Arguments::Outside(_) => Vec::new(),
            };
            wanted = Some(Wanted { called, receiver: receiver.unwrap_or_default(), arguments });
        });
        // What is wrong with the call is said when it is made.
        let new = self.log.split_off(before);
        self.log.extend(new.into_iter().filter(|report| !matches!(report, Report::Run { .. })));
        wanted
    }

    /// Frees until nothing is left that nobody needs, as one thing can hold another.
    pub(super) fn free_everything_unneeded(&mut self, surroundings: &impl Surroundings) {
        let count = |machine: &Self| {
            let heap = &machine.heap;
            heap.objects.len() + heap.arrays.len() + heap.records.len()
        };
        loop {
            let before = count(self);
            self.free_all_unneeded(surroundings);
            if count(self) == before {
                break;
            }
        }
    }
}

impl Machine {
    /// The objects on things, by the numbers of these and then in the order in which they came there. Behind them are
    /// those that were taken off their things.
    ///
    /// So are those whose things are gone. The original leaves them out, also if a function of them still runs or is to
    /// be called. It then refuses to load the save.
    fn objects_in_order(&self) -> Vec<(ObjectId, &Object)> {
        let mut things: Vec<_> = self.attached.iter().map(|(handle, objects)| (handle.bits(), objects)).collect();
        things.sort_unstable_by_key(|&(number, _)| number);
        let attached = things.into_iter().flat_map(|(_, objects)| objects);
        let attached = attached.filter_map(|&id| Some((id, self.heap.objects.get(id)?)));
        let detached = self.heap.objects.iter().filter(|(_, object)| object.handle.is_none() || object.is_dropped);
        attached.chain(detached).collect()
    }
}

/// Stacks with what they want the machine to do.
type Line = Vec<(StackId, Errand, Option<Wanted>)>;

struct Writer<'a, K> {
    machine: &'a Machine,
    texts: Texts,
    keeper: &'a K,
}

impl<K: Keeper> Writer<'_, K> {
    fn write(mut self, errands: &Line, waiting: &Line, left_over: &Line) -> Scripts {
        let machine = self.machine;
        let given = [errands, waiting, left_over].into_iter().flatten();
        let given = given.filter_map(|(_, _, wanted)| wanted.as_ref()).flat_map(|wanted| &wanted.arguments);
        let kinds = self.kinds_of_structs(given);

        let objects: Vec<_> =
            machine.objects_in_order().into_iter().map(|(id, object)| self.object(id, object)).collect();
        let structs = machine.heap.records.iter().filter_map(|(id, members)| {
            // All that is left was reached by a variable, which knows the type.
            let kind = *kinds.get(id)?;
            Some(scripts::Struct {
                number: struct_number(id),
                kind: self.name(machine.classes.structure(kind).name),
                flags: StructFlags::all(),
                members: self.values(members),
            })
        });
        let structs = structs.collect();
        let arrays = machine.heap.arrays.iter().map(|(id, array)| scripts::Array {
            number: array_number(id),
            element: self.element(array.element),
            items: self.values(&array.items).0,
        });
        let arrays = arrays.collect();
        let used: BTreeSet<_> = kinds.values().copied().collect();
        let struct_types = used.into_iter().map(|kind| {
            let kind = machine.classes.structure(kind);
            scripts::StructType { name: self.name(kind.name), members: self.members(kind.members.iter()) }
        });
        let struct_types = struct_types.collect();

        let returns = machine.frozen.returns.iter();
        let returns = returns.map(|(stack, result)| scripts::Return { stack: stack.0, value: self.value(result) });
        let returns = LongList(returns.collect());

        let resets = LongList(machine.nursery.resets().map(|id| machine.number_of(id)).collect());
        let unbindings = machine.loans.iter();
        let unbindings =
            unbindings.map(|loan| Unbinding { object: machine.number_of(loan.object), stacks: loan.stacks }).collect();
        let relays = machine.listeners.events.in_order(Handle::bits).into_iter();
        let relays = relays.map(|(thing, events)| Relay { thing: Thing(thing.bits()), events: self.targets(events) });
        let relays = LongList(relays.collect());
        let custom_events = machine.listeners.custom.in_order(|sender| machine.number_of(sender).0).into_iter();
        let custom_events = custom_events
            .map(|(sender, events)| CustomEvents { sender: machine.number_of(sender), events: self.targets(events) });
        let waiting_for_events = Waiting { custom_events: LongList(custom_events.collect()), ..Waiting::default() };

        let machine = scripts::Machine {
            classes: self.classes(),
            struct_types,
            objects,
            structs,
            arrays,
            next_stack: machine.next_stack.0,
            stacks: machine.stacks.iter().map(|(&id, stack)| self.stack(id, stack)).collect(),
            errands: LongList(errands.iter().map(|line| self.errand(line)).collect()),
            waiting: self.suspended(waiting),
            left_over: self.suspended(left_over),
            frozen: machine.frozen.stacks.first().map(|first| (machine.frozen.stacks.len() as u32, first.0)),
            returns,
            resets,
            unbindings: LongList(unbindings),
            relays,
            texts: self.texts,
        };
        Scripts { machine, waiting: waiting_for_events }
    }

    fn targets(&mut self, events: Events<'_>) -> LongList<EventTargets> {
        let targets = events.into_iter().map(|(event, listeners)| EventTargets {
            event: self.name(event),
            objects: LongList(listeners.iter().map(|&listener| self.machine.number_of(listener)).collect()),
        });
        LongList(targets.collect())
    }

    fn name(&mut self, name: Name) -> TextId {
        self.texts.add(&name)
    }

    fn class_name(&mut self, class: ClassId) -> TextId {
        self.name(self.machine.classes.class(class).name)
    }

    /// The types of all structs, which only the variables know that have them.
    fn kinds_of_structs<'v>(&self, given: impl Iterator<Item = &'v Variable>) -> SecondaryMap<RecordId, StructId> {
        let machine = self.machine;
        let heap = &machine.heap;
        let mut kinds = SecondaryMap::new();
        let mut look = |mut variable: &Variable| {
            while let Variable::Any(Some(value)) = variable {
                variable = value;
            }
            if let &Variable::Struct(kind, Some(record)) = variable {
                kinds.insert(record, kind);
            }
        };
        heap.objects.values().flat_map(|object| &object.variables).for_each(&mut look);
        heap.arrays.values().flat_map(|array| &array.items).for_each(&mut look);
        heap.records.values().flatten().for_each(&mut look);
        machine.stacks.values().flat_map(Stack::in_use).for_each(&mut look);
        machine.frozen.returns.iter().for_each(|(_, result)| look(result));
        given.for_each(&mut look);
        kinds
    }

    fn object(&mut self, id: ObjectId, object: &Object) -> scripts::Object {
        // One whose thing was already gone in a save stays, and is on the number that stands for no thing.
        let attached = (!object.is_dropped).then(|| Attached {
            thing: Thing(object.handle.map_or(Handle::NONE, Handle::bits)),
            is_from_plugin: object.is_from_plugin,
        });
        let mut flags = ObjectFlags::CONSTRUCTED;
        flags.set(ObjectFlags::VALID, object.is_valid);
        flags.set(ObjectFlags::INITIALIZED, object.is_ready);
        flags.set(ObjectFlags::RESETTING, object.awaits_reset);
        scripts::Object {
            number: self.machine.number_of(id),
            class: self.class_name(object.class),
            attached,
            flags,
            state: self.name(object.state),
            properties_left: object.unset_properties,
            inside: object.inside.map(|stack| stack.0),
            variables: self.values(&object.variables),
        }
    }

    /// The classes of all objects, and those that they extend.
    fn classes(&mut self) -> Vec<scripts::Class> {
        let classes = &self.machine.classes;
        let objects = self.machine.objects_in_order();
        let used = objects.into_iter().flat_map(|(_, object)| classes.family(object.class));
        let used: BTreeSet<_> = used.map(|(id, _)| id).collect();
        let used = used.into_iter().map(|id| {
            let parent = classes.class(id).parent;
            // Those of parents come first.
            let inherited = parent.map_or(0, |parent| classes.variables(parent).len());
            scripts::Class {
                name: self.class_name(id),
                parent: parent.map(|parent| self.class_name(parent)).unwrap_or_default(),
                variables: self.members(classes.variables(id).into_iter().skip(inherited)),
            }
        });
        used.collect()
    }

    fn members<'f>(&mut self, fields: impl Iterator<Item = &'f Field>) -> LongList<scripts::Member> {
        let member = |field: &Field| {
            let kind = self.machine.classes.type_name(field.kind);
            scripts::Member { name: self.texts.add(&field.name), kind: self.texts.add(&kind) }
        };
        LongList(fields.map(member).collect())
    }

    fn element(&mut self, element: Element) -> ElementType {
        match element {
            Element::Object(class) => ElementType::Object(self.class_name(class)),
            Element::Text => ElementType::Text,
            Element::Integer => ElementType::Integer,
            Element::Number => ElementType::Number,
            Element::Bool => ElementType::Bool,
            Element::Any => ElementType::Any,
            Element::Struct(kind) => ElementType::Struct(self.name(self.machine.classes.structure(kind).name)),
        }
    }

    fn values(&mut self, variables: &[Variable]) -> LongList<Value> {
        LongList(variables.iter().map(|variable| self.value(variable)).collect())
    }

    fn value(&mut self, variable: &Variable) -> Value {
        let heap = &self.machine.heap;
        match *variable {
            Variable::None => Value::None,
            Variable::Object(class, object) => {
                let object = object.map(|object| self.machine.number_of(object)).unwrap_or_default();
                Value::Object { class: self.class_name(class), object }
            }
            Variable::Text(ref text) => Value::Text(self.texts.add(text)),
            Variable::Integer(number) => Value::Integer(number),
            Variable::Number(number) => Value::Number(number),
            Variable::Bool(yes) => Value::Bool(yes),
            Variable::Any(ref value) => {
                Value::Any(Box::new(value.as_ref().map(|value| self.value(value)).unwrap_or_default()))
            }
            Variable::Struct(kind, record) => {
                let record = record.filter(|&record| heap.records.contains_key(record));
                let kind = self.name(self.machine.classes.structure(kind).name);
                Value::Struct { kind, record: record.map(struct_number).unwrap_or_default() }
            }
            Variable::Array(element, array) => {
                let array = array.filter(|&array| heap.arrays.contains_key(array));
                Value::Array { of: self.element(element), array: array.map(array_number).unwrap_or_default() }
            }
        }
    }

    fn stack(&mut self, id: StackId, stack: &Stack) -> scripts::Stack {
        let frozen = &self.machine.frozen.stacks;
        let place = frozen.iter().position(|&other| other == id);
        let ends = stack.frames.iter().skip(1).map(|frame| frame.first).chain([stack.variables.len()]);
        let frames = stack.frames.iter().zip(ends);
        let callback = match stack.asker {
            Some(Asker::Game(ticket)) => self.keeper.callback(ticket),
            // Whoever called is gone when the save is loaded.
            Some(Asker::Caller) | None => None,
        };
        let has_begun = stack.frames.iter().any(|frame| matches!(frame.function.body, Body::Script(_)));
        scripts::Stack {
            id: id.0,
            waits_for_game: stack.state == State::Latent,
            state: match stack.state {
                State::Running => StackState::Running,
                State::Finished => StackState::Finished,
                State::Memory => StackState::Memory,
                State::Latent => StackState::Latent,
                State::Shut(Errand::Call) => StackState::ShutForCall,
                State::Shut(Errand::Return) => StackState::ShutForReturn,
                State::Shut(Errand::GiveUp) => StackState::ShutForGivingUp,
            },
            freezing: stack.freezing,
            returned: self.value(&stack.returned),
            kind: match stack.purpose {
                Purpose::Ordinary => StackKind::Normal,
                Purpose::Property => StackKind::Property,
                Purpose::Init => StackKind::Init,
            },
            next_frozen: place.and_then(|place| frozen.get(place + 1)).map(|next| next.0),
            callback,
            unbinds: stack.unbinds.map(|object| self.machine.number_of(object)).unwrap_or_default(),
            frames: LongList(
                frames.map(|(frame, end)| self.frame(frame, stack.variables.get(frame.first..end))).collect(),
            ),
            resumption: has_begun.then_some(Resumption::Running),
        }
    }

    fn frame(&mut self, frame: &Frame, variables: Option<&[Variable]>) -> scripts::Frame {
        let function = &*frame.function;
        let kind = kind_to_saved(function.kind);
        let has_state = !function.is_global && kind == scripts::FunctionKind::Normal;
        scripts::Frame {
            class: self.class_name(frame.class),
            owner: self.class_name(function.class),
            name: self.name(function.name),
            kind,
            state: has_state.then(|| self.name(function.state)),
            is_valid: true,
            function: to_saved(&self.machine.classes, &mut self.texts, function),
            // Files have at most 65,535 instructions in a function.
            step: frame.step as u32,
            receiver: self.value(&frame.receiver),
            variables: self.values(variables.unwrap_or_default()).0,
        }
    }

    fn errand(&mut self, (stack, errand, wanted): &(StackId, Errand, Option<Wanted>)) -> scripts::Errand {
        scripts::Errand {
            kind: match errand {
                Errand::Call => ErrandKind::Call,
                // Giving up never waits in this queue: in its own turn, a stack always gets back into its object.
                Errand::Return | Errand::GiveUp => ErrandKind::Return,
            },
            stack: stack.0,
            call: self.call(*errand, wanted.as_ref()),
        }
    }

    fn suspended(&mut self, line: &Line) -> LongList<scripts::Suspended> {
        let suspended = line.iter().map(|(stack, errand, wanted)| scripts::Suspended {
            stack: stack.0,
            call: self.call(*errand, wanted.as_ref()),
        });
        LongList(suspended.collect())
    }

    /// What to call, for an errand that is a call. One that nobody can make sense of calls nothing, which is an error once
    /// it is made.
    fn call(&mut self, errand: Errand, wanted: Option<&Wanted>) -> Option<Call> {
        if errand != Errand::Call {
            return None;
        }
        let Some(Wanted { called, receiver, arguments }) = wanted else {
            return Some(Call {
                kind: CallKind::Method,
                class: TextId::default(),
                name: TextId::default(),
                receiver: Value::None,
                arguments: LongList::default(),
            });
        };
        let classes = &self.machine.classes;
        let object = called.object().and_then(|id| Some((id, self.machine.heap.objects.get(id)?)));
        let (kind, class) = match *called {
            Called::Method { .. } => (CallKind::Method, None),
            Called::Parent { class, .. } => (CallKind::Method, Some(classes.class(class).name)),
            Called::Global { class, .. } => (CallKind::Global, Some(class)),
            Called::Get { .. } => (CallKind::Get, None),
            Called::Set { .. } => (CallKind::Set, None),
        };
        let class = class.or_else(|| object.map(|(_, object)| classes.class(object.class).name));
        Some(Call {
            kind,
            class: class.map(|class| self.name(class)).unwrap_or_default(),
            name: self.name(called.name()),
            receiver: if let Called::Global { .. } = called { Value::None } else { self.value(receiver) },
            arguments: self.values(arguments),
        })
    }
}

fn struct_number(id: RecordId) -> StructNumber {
    StructNumber(id.data().as_ffi())
}

fn array_number(id: ArrayId) -> ArrayNumber {
    ArrayNumber(id.data().as_ffi())
}
