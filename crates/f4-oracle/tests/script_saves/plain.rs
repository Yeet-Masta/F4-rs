//! What a saved machine says, without what two machines can have differently: the order of lists that are hash tables, the
//! numbers of objects, structs and arrays, and the places of texts.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fmt::Write,
};

use f4_save::scripts::{
    Argument, ArrayNumber, Call, CustomEvents, ElementType, EventTargets, Function, Machine, ObjectNumber, Scripts,
    StructNumber, TextId, Unbinding, Value,
};

use f4_script::Handle;

/// Everything that a machine has, by what it is.
pub type Plain = BTreeMap<String, String>;

/// Something that values can name, by its place in the lists of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Shared {
    Object(usize),
    Struct(usize),
    Array(usize),
}

struct Describer<'a> {
    machine: &'a Machine,
    objects: HashMap<ObjectNumber, usize>,
    structs: HashMap<StructNumber, usize>,
    arrays: HashMap<ArrayNumber, usize>,
    /// The names that things got when they were met first.
    names: HashMap<Shared, String>,
    /// Those whose contents have not been described.
    open: VecDeque<Shared>,
    /// The names and types of the variables of classes and structs.
    members: HashMap<String, Vec<(String, String)>>,
    plain: Plain,
}

/// Describes a machine, with the events that scripts make up.
pub fn describe(Scripts { machine, waiting }: &Scripts) -> Plain {
    let mut describer = Describer {
        machine,
        objects: machine.objects.iter().enumerate().map(|(index, object)| (object.number, index)).collect(),
        structs: machine.structs.iter().enumerate().map(|(index, one)| (one.number, index)).collect(),
        arrays: machine.arrays.iter().enumerate().map(|(index, array)| (array.number, index)).collect(),
        names: HashMap::new(),
        open: VecDeque::new(),
        members: HashMap::new(),
        plain: Plain::new(),
    };
    describer.describe(&waiting.custom_events.0);
    describer.plain
}

impl Describer<'_> {
    fn text(&self, id: TextId) -> String {
        self.machine.texts.get(id).to_lowercase()
    }

    fn add(&mut self, key: String, value: String) {
        let old = self.plain.insert(key.clone(), value);
        assert!(old.is_none(), "{key} is there twice");
    }

    fn describe(&mut self, custom_events: &[CustomEvents]) {
        let machine = self.machine;
        self.describe_types();

        // Objects on things have names that both machines know. Everything else is met on the way from them.
        let mut count = HashMap::<_, usize>::new();
        for (index, object) in machine.objects.iter().enumerate() {
            let Some(attached) = &object.attached else { continue };
            let place = count.entry(attached.thing).or_default();
            let name = format!("{:x} script {place} {}", attached.thing.0, self.text(object.class));
            *place += 1;
            self.names.insert(Shared::Object(index), name);
        }
        let mut attached: Vec<_> = self.names.iter().map(|(&shared, name)| (name.clone(), shared)).collect();
        attached.sort_by(|(left, _), (right, _)| left.cmp(right));
        self.open.extend(attached.into_iter().map(|(_, shared)| shared));
        self.describe_open();
        self.describe_stacks();
        self.describe_wishes(custom_events);
        self.describe_open();

        let described = self.names.len();
        let all = machine.objects.len() + machine.structs.len() + machine.arrays.len();
        self.add("what nothing leads to".into(), (all - described).to_string());
    }

    fn describe_types(&mut self) {
        let machine = self.machine;
        let classes = machine.classes.iter().map(|class| (class.name, class.parent, &class.variables));
        let structs = machine.struct_types.iter().map(|kind| (kind.name, TextId(u32::MAX), &kind.members));
        let mut own = HashMap::new();
        for (name, parent, members) in classes.chain(structs) {
            let members: Vec<_> =
                members.0.iter().map(|member| (self.text(member.name), self.text(member.kind))).collect();
            let mut sorted = members.clone();
            sorted.sort();
            let (name, parent) = (self.text(name), self.text(parent));
            self.add(format!("type {name}"), format!("extends {parent} with {sorted:?}"));
            own.insert(name, (parent, members));
        }
        for name in own.keys() {
            let mut family: Vec<_> = std::iter::successors(own.get(name), |(parent, _)| own.get(parent)).collect();
            family.reverse();
            let members = family.into_iter().flat_map(|(_, members)| members).cloned().collect();
            self.members.insert(name.clone(), members);
        }
    }

    /// The name of something, which is described later if it is new.
    fn name(&mut self, shared: Shared) -> String {
        let count = self.names.len();
        let open = &mut self.open;
        let name = self.names.entry(shared).or_insert_with(|| {
            open.push_back(shared);
            let kind = match shared {
                Shared::Object(_) => "object",
                Shared::Struct(_) => "struct",
                Shared::Array(_) => "array",
            };
            format!("{kind} met as number {count}")
        });
        name.clone()
    }

    fn element(&self, element: ElementType) -> String {
        match element {
            ElementType::Object(name) | ElementType::Struct(name) => self.text(name),
            other => format!("{other:?}"),
        }
    }

    fn value(&mut self, value: &Value) -> String {
        match *value {
            Value::Object { class, object } => {
                let found = self.objects.get(&object).copied().map(|index| self.name(Shared::Object(index)));
                format!("{} {found:?}", self.text(class))
            }
            Value::Text(text) => format!("{:?}", self.text(text)),
            Value::Any(ref value) => format!("any {}", self.value(value)),
            Value::Struct { kind, record } => {
                let found = self.structs.get(&record).copied().map(|index| self.name(Shared::Struct(index)));
                format!("{} {found:?}", self.text(kind))
            }
            Value::Array { of, array } => {
                let found = self.arrays.get(&array).copied().map(|index| self.name(Shared::Array(index)));
                format!("{}[] {found:?}", self.element(of))
            }
            Value::None | Value::Integer(_) | Value::Number(_) | Value::Bool(_) => format!("{value:?}"),
        }
    }

    fn values(&mut self, values: &[Value]) -> Vec<String> {
        values.iter().map(|value| self.value(value)).collect()
    }

    /// Values of a class or struct with their names, sorted by these.
    fn named_values(&mut self, kind: &str, values: &[Value]) -> String {
        let members = self.members.get(kind).cloned().unwrap_or_default();
        assert_eq!(members.len(), values.len(), "the variables of {kind}");
        let mut order: Vec<_> = (0..values.len()).collect();
        order.sort_by_key(|&index| &members[index].0);
        let values = order.into_iter().map(|index| format!("{} = {}", members[index].0, self.value(&values[index])));
        values.collect::<Vec<_>>().join(", ")
    }

    fn describe_open(&mut self) {
        let machine = self.machine;
        while let Some(shared) = self.open.pop_front() {
            let text = match shared {
                Shared::Object(index) => {
                    let object = &machine.objects[index];
                    let class = self.text(object.class);
                    let from_plugin = object.attached.as_ref().map(|attached| attached.is_from_plugin);
                    format!(
                        "{class}, from plugin {from_plugin:?}, {:?}, in state {:?}, {} properties left, with stack {:?} \
                         in it: {}",
                        object.flags,
                        self.text(object.state),
                        object.properties_left,
                        object.inside,
                        self.named_values(&class, &object.variables.0),
                    )
                }
                Shared::Struct(index) => {
                    let structure = &machine.structs[index];
                    let kind = self.text(structure.kind);
                    format!("{kind}, {:?}: {}", structure.flags, self.named_values(&kind, &structure.members.0))
                }
                Shared::Array(index) => {
                    let array = &machine.arrays[index];
                    format!("{}: {:?}", self.element(array.element), self.values(&array.items))
                }
            };
            let name = self.names[&shared].clone();
            self.add(name, text);
        }
    }

    fn call(&mut self, call: Option<&Call>) -> String {
        let Some(call) = call else { return "nothing".into() };
        let (class, name) = (self.text(call.class), self.text(call.name));
        let (receiver, arguments) = (self.value(&call.receiver), self.values(&call.arguments.0));
        format!("{:?} {class}.{name} on {receiver} with {arguments:?}", call.kind)
    }

    fn function(&self, function: &Function) -> String {
        let locals = |locals: &[f4_save::scripts::Local]| {
            locals.iter().map(|one| format!("{} {}", self.text(one.kind), self.text(one.name))).collect::<Vec<_>>()
        };
        let mut text = format!(
            "{} ({:?}) {:?}, global {}, native {}, {} {:?}",
            self.text(function.returns),
            locals(&function.parameters),
            locals(&function.locals),
            function.is_global,
            function.is_native,
            function.user_flags,
            self.text(function.documentation),
        );
        for instruction in &function.code {
            let arguments = instruction.arguments.iter().map(|argument| match *argument {
                Argument::Name(name) | Argument::Type(name) => self.text(name),
                Argument::Text(text) => format!("{:?}", self.text(text)),
                other => format!("{other:?}"),
            });
            let arguments = arguments.collect::<Vec<_>>().join(" ");
            write!(text, "\n        {:?} {arguments}", instruction.operation).unwrap();
        }
        text
    }

    fn describe_stacks(&mut self) {
        let machine = self.machine;
        let mut stacks: Vec<_> = machine.stacks.iter().collect();
        stacks.sort_by_key(|stack| stack.id);
        for stack in stacks {
            let unbinds = self.object(stack.unbinds);
            let mut text = format!(
                "{:?}, waits for game {}, {:?}, returned {}, {:?}, {:?}, unbinds {unbinds:?}, {:?}",
                stack.state,
                stack.waits_for_game,
                stack.freezing,
                self.value(&stack.returned),
                stack.kind,
                stack.callback,
                stack.resumption,
            );
            for frame in &stack.frames.0 {
                let (receiver, variables) = (self.value(&frame.receiver), self.values(&frame.variables));
                write!(
                    text,
                    "\n    {} on {}: {:?} {} in state {:?}, valid {}, at {} on {receiver} with {variables:?}: {}",
                    self.text(frame.owner),
                    self.text(frame.class),
                    frame.kind,
                    self.text(frame.name),
                    frame.state.map(|state| self.text(state)),
                    frame.is_valid,
                    frame.step,
                    self.function(&frame.function),
                )
                .unwrap();
            }
            self.add(format!("stack {}", stack.id), text);
        }
        self.add("next stack".into(), machine.next_stack.to_string());

        let errands = machine.errands.0.iter();
        let errands: Vec<_> = errands
            .map(|errand| format!("{:?} {}: {}", errand.kind, errand.stack, self.call(errand.call.as_ref())))
            .collect();
        self.add("errands".into(), format!("{errands:#?}"));
        for (name, line) in [("waiting", &machine.waiting), ("left over", &machine.left_over)] {
            let line = line.0.iter();
            let line: Vec<_> = line.map(|one| format!("{}: {}", one.stack, self.call(one.call.as_ref()))).collect();
            self.add(name.into(), format!("{line:#?}"));
        }
        // The original keeps the links to stacks that it lost, and counts them.
        // What is behind one is only known in the machine, so that what both do next has to show it.
        let next = |id: u32| machine.stacks.iter().find(|stack| stack.id == id).ok_or(());
        let first = machine.frozen.map(|(_, first)| next(first));
        let frozen = std::iter::successors(first, |stack| stack.ok()?.next_frozen.map(next));
        let frozen: Result<Vec<_>, ()> = frozen.map(|stack| Ok(stack?.id)).collect();
        if let Ok(frozen) = frozen {
            self.add(FROZEN.into(), format!("{frozen:?}"));
        }
        let returns = machine.returns.0.iter();
        let returns: Vec<_> = returns.map(|one| (one.stack, self.value(&one.value))).collect();
        self.add("returns".into(), format!("{returns:?}"));
    }

    fn object(&mut self, number: ObjectNumber) -> Option<String> {
        self.objects.get(&number).copied().map(|index| self.name(Shared::Object(index)))
    }

    /// What is to happen to objects, and who listens to what.
    fn describe_wishes(&mut self, custom_events: &[CustomEvents]) {
        let machine = self.machine;
        let resets: Vec<_> = machine.resets.0.iter().map(|&number| self.object(number)).collect();
        self.add("those that begin anew".into(), format!("{resets:?}"));
        for &Unbinding { object, stacks } in &machine.unbindings.0 {
            let object = self.object(object);
            self.add(format!("who takes {object:?} off"), format!("{stacks} stacks"));
        }
        // The original keeps those who listen to no thing, which nobody ever tells anything.
        let relays = machine.relays.0.iter().filter(|relay| relay.thing.0 != Handle::NONE);
        let mut relays: Vec<_> = relays.collect();
        relays.sort_by_key(|relay| relay.thing.0);
        for relay in relays {
            self.describe_listeners(&format!("{:x}", relay.thing.0), &relay.events.0);
        }
        // Whoever makes events up is on a thing in these tests, and so has a name.
        for CustomEvents { sender, events } in custom_events {
            let sender = self.object(*sender);
            self.describe_listeners(&format!("{sender:?}"), &events.0);
        }
    }

    fn describe_listeners(&mut self, source: &str, events: &[EventTargets]) {
        for EventTargets { event, objects } in events {
            let mut listeners: Vec<_> = objects.0.iter().map(|&number| self.object(number)).collect();
            listeners.sort();
            self.add(format!("who listens to {} of {source}", self.text(*event)), format!("{listeners:?}"));
        }
    }
}

/// The line with the stopped stacks.
const FROZEN: &str = "frozen";

/// Says where two machines differ, and panics if they do.
pub fn compare(ours: &Plain, theirs: &Plain, what: &str) {
    let mut keys: Vec<_> = ours.keys().chain(theirs.keys()).collect();
    if !theirs.contains_key(FROZEN) {
        keys.retain(|key| *key != FROZEN);
    }
    keys.sort();
    keys.dedup();
    let different: Vec<_> = keys.into_iter().filter(|key| ours.get(*key) != theirs.get(*key)).collect();
    let mut text = String::new();
    for key in different.iter().take(4) {
        let side = |plain: &Plain| {
            plain.get(*key).map_or("(not there)".into(), |value| value[..value.len().min(3000)].to_owned())
        };
        write!(text, "\n{key}\n  ours:   {}\n  theirs: {}", side(ours), side(theirs)).unwrap();
    }
    assert!(different.is_empty(), "{what}: {} things differ{text}", different.len());
}
