//! Turns what a save has into a machine, with the scripts of today.

use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    mem,
    sync::Arc,
};

use f4_core::name::Name;
use f4_save::{
    LongList,
    scripts::{
        self, ArrayNumber, Call, CallKind, CustomEvents, ElementType, ErrandKind, EventTargets, ObjectFlags,
        ObjectNumber, Relay, Scripts, Stack, StackKind, StackState, Struct, StructNumber, TextId, Unbinding, Value,
    },
};

use super::{
    super::{
        Loan, Machine,
        calls::{Arguments, Called},
        queue::Queue,
        stack::{self, Asker, Errand, Frame, Purpose, State},
    },
    Keeper, LoadProblem,
    function::from_saved,
};
use crate::{
    Handle, Natives, StackId, Surroundings,
    class::{Body, ClassId, Element, Field, Function, LooseFunction, StructId, Type, class_of_struct},
    heap::{Array, ArrayId, ObjectId, RecordId, Variable},
    report::Report,
};

/// What became of a save.
#[derive(Debug, Default)]
pub struct Loaded {
    /// The objects by their numbers in the save, which other parts of it use too. Those of classes that do not exist any
    /// more are missing.
    pub objects: HashMap<ObjectNumber, ObjectId>,
    /// What does not fit the scripts of today, in order.
    pub problems: Vec<LoadProblem>,
}

impl Machine {
    /// Puts into the machine what a save says about it.
    ///
    /// Objects that are already on the same things get the variables of the save, and all others are made. What belongs to
    /// scripts that are gone is left out, as in the original: a variable that a script does not have any more, an object of
    /// a class that does not exist, and a stack in a function of such a class. A function that only has changed goes on as
    /// it was when the game was saved.
    ///
    /// Stacks go on with the next [`update`](Self::update). Of all that [waits](Scripts::waiting), the machine only takes
    /// [`custom_events`](scripts::Waiting::custom_events). The rest is left to the caller, with the objects from
    /// [`Loaded::objects`].
    pub fn load<E: Surroundings>(
        &mut self,
        natives: &Natives<E>,
        engine: &mut E,
        keeper: &mut impl Keeper,
        saved: &Scripts,
    ) -> Loaded {
        self.freeze(natives, engine);
        let mut loader = Loader {
            machine: self,
            engine,
            keeper,
            saved: &saved.machine,
            names: HashMap::new(),
            classes: HashMap::new(),
            struct_types: HashMap::new(),
            places: HashMap::new(),
            gone: HashMap::new(),
            structs: HashMap::new(),
            arrays: HashMap::new(),
            fresh: Vec::new(),
            hasty: HashSet::new(),
            loaded: Loaded::default(),
        };
        loader.find_places();
        let taken_over = loader.make_objects();
        loader.machine.drop_errands(natives, loader.engine, &taken_over);
        loader.make_structs();
        loader.make_arrays();
        loader.make_stacks();

        loader.fill_objects();
        loader.fill_structs();
        loader.fill_arrays();
        loader.fill_stacks();
        loader.refresh();
        loader.fill_queues();
        loader.fill_frozen();
        loader.fill_resets();
        loader.fill_loans();
        loader.fill_listeners(&saved.waiting.custom_events.0);
        loader.hurry();
        let loaded = loader.loaded;
        self.free_everything_unneeded(engine);
        loaded
    }

    /// Forgets calls and returns that were asked for before loading, but for calls of objects that the save says nothing
    /// about. Their stacks go away too.
    fn drop_errands<E: Surroundings>(&mut self, natives: &Natives<E>, engine: &mut E, taken_over: &HashSet<ObjectId>) {
        let mut staying = Vec::new();
        while let Some((id, errand)) = self.queue.pop() {
            let wanted = self.wanted_call(natives, engine, id, errand);
            let object = wanted.and_then(|wanted| wanted.called.object());
            if object.is_some_and(|object| !taken_over.contains(&object)) {
                staying.push((id, errand));
            } else {
                self.remove_stack(id);
            }
        }
        staying.into_iter().for_each(|errand| self.queue.push(errand));
    }

    /// Takes a stack away, and out of all objects that it is in.
    fn remove_stack(&mut self, id: StackId) {
        let Some(mut stack) = self.stacks.remove(&id) else { return };
        if let Some(first) = stack.frames.first() {
            self.memory.release(&mut stack.pages, first.mark);
        }
        // Not only those of its functions, as some of these may have been lost.
        self.heap.objects.values_mut().for_each(|object| _ = object.inside.take_if(|inside| *inside == id));
    }

    /// Gives a stack another number, as one of the save has the old one.
    fn renumber_stack(&mut self, old: StackId, new: StackId) {
        if let Some(stack) = self.stacks.remove(&old) {
            self.stacks.insert(new, stack);
        }
        let queues = [&mut self.queue, &mut self.waiting, &mut self.left_over];
        let queued = queues.into_iter().flat_map(Queue::iter_mut).map(|(id, _)| id);
        let inside = self.heap.objects.values_mut().filter_map(|object| object.inside.as_mut());
        for id in queued.chain(&mut self.ready).chain(self.frozen.stack_ids()).chain(inside) {
            if *id == old {
                *id = new;
            }
        }
    }
}

/// The places that saved variables have in an object or struct of today. Those that are not there have none.
type Places = Vec<Option<usize>>;

/// Something of the save, and whether all of it could be used.
struct Partly<T> {
    value: T,
    is_whole: bool,
}

struct Loader<'a, E, K> {
    machine: &'a mut Machine,
    engine: &'a mut E,
    keeper: &'a mut K,
    saved: &'a scripts::Machine,
    /// What texts are as names, for those that were needed.
    names: HashMap<TextId, Name>,
    /// The same for classes and structs. Nothing stands for one that does not exist.
    classes: HashMap<TextId, Option<ClassId>>,
    struct_types: HashMap<TextId, Option<StructId>>,
    /// For each class and struct of the save.
    places: HashMap<Name, Places>,
    /// What objects were on whose class is gone.
    gone: HashMap<ObjectNumber, Handle>,
    structs: HashMap<StructNumber, (StructId, RecordId)>,
    arrays: HashMap<ArrayNumber, ArrayId>,
    /// Things with objects that were not there before.
    fresh: Vec<Handle>,
    /// Stacks in objects that are to begin anew. Nobody else gets in before these have left.
    hasty: HashSet<StackId>,
    loaded: Loaded,
}

impl<E: Surroundings, K: Keeper> Loader<'_, E, K> {
    fn problem(&mut self, problem: LoadProblem) {
        self.loaded.problems.push(problem);
    }

    fn name(&mut self, id: TextId) -> Name {
        *self.names.entry(id).or_insert_with(|| Name::new(&self.saved.texts.get(id)))
    }

    fn class(&mut self, id: TextId) -> Option<ClassId> {
        if let Some(&class) = self.classes.get(&id) {
            return class;
        }
        let name = self.name(id);
        let class = self.machine.find_class(self.engine, name);
        self.classes.insert(id, class);
        class
    }

    fn struct_type(&mut self, id: TextId) -> Option<StructId> {
        if let Some(&kind) = self.struct_types.get(&id) {
            return kind;
        }
        let name = self.name(id);
        if let Some(class) = class_of_struct(&name) {
            // The struct can be there even if something else is wrong with the class.
            self.machine.find_class(self.engine, Name::new(class));
        }
        let classes = &self.machine.classes;
        let kind = classes.find_struct(name).filter(|&kind| classes.is_struct_linked(kind));
        self.struct_types.insert(id, kind);
        kind
    }

    /// Whether a type exists that the save calls like this.
    fn is_type(&mut self, id: TextId) -> bool {
        let name = self.name(id);
        let (element, is_array) = crate::class::element_name(&name);
        if crate::class::plain_type(element, is_array).is_some() {
            return true;
        }
        let element = Name::new(element);
        match class_of_struct(&element) {
            Some(class) => {
                self.machine.find_class(self.engine, Name::new(class));
                self.machine.classes.find_struct(element).is_some()
            }
            None => self.machine.find_class(self.engine, element).is_some(),
        }
    }

    /// Finds out where the variables of the save are in the classes and structs of today.
    fn find_places(&mut self) {
        let saved = self.saved;
        let mut own = HashMap::new();
        for class in &saved.classes {
            let name = self.name(class.name);
            let Some(id) = self.class(class.name) else {
                self.problem(LoadProblem::Type { what: "Objects", name });
                continue;
            };
            let places = class.variables.0.iter().map(|member| {
                let variable = self.name(member.name);
                let classes = &self.machine.classes;
                // Those of parents have classes of their own in the save.
                let parent = classes.class(id).parent;
                let inherited = parent.map_or(0, |parent| classes.variables(parent).len());
                let place = classes.variable(id, variable).filter(|&place| place >= inherited);
                let kind = place.and_then(|place| classes.variable_at(id, place)).map(|field| field.kind);
                self.check_member(member, "script", name, kind).then_some(place).flatten()
            });
            let places: Places = places.collect();
            own.insert(name, (self.name(class.parent), places));
        }
        for &name in own.keys() {
            // Those of parents come first, and whoever extends whom is as it was in the save.
            let parents = std::iter::successors(own.get(&name), |(parent, _)| own.get(parent));
            // No class is its own parent but in a broken save.
            let mut family: Vec<_> = parents.take(own.len()).map(|(_, places)| places).collect();
            family.reverse();
            self.places.insert(name, family.into_iter().flatten().copied().collect());
        }
        for kind in &saved.struct_types {
            let name = self.name(kind.name);
            let Some(id) = self.struct_type(kind.name) else {
                self.problem(LoadProblem::Type { what: "Structs", name });
                continue;
            };
            let places = kind.members.0.iter().map(|member| {
                let member_name = self.name(member.name);
                let members = &self.machine.classes.structure(id).members;
                let place = members.iter().position(|field| field.name == member_name);
                let kind = place.and_then(|place| members.get(place)).map(|field| field.kind);
                self.check_member(member, "struct", name, kind).then_some(place).flatten()
            });
            let places = places.collect();
            self.places.insert(name, places);
        }
    }

    /// Whether a variable of the save still has the type that it had. `kind` is the one of today, if it is there.
    fn check_member(&mut self, member: &scripts::Member, what: &'static str, owner: Name, kind: Option<Type>) -> bool {
        let [name, saved_kind] = [member.name, member.kind].map(|id| self.name(id));
        let Some(kind) = kind else {
            self.problem(LoadProblem::Variable { name, what, owner });
            return false;
        };
        if !self.is_type(member.kind) {
            self.problem(LoadProblem::VariableType { name, what, owner, kind: saved_kind });
            return false;
        }
        let is_same = Name::new(&self.machine.classes.type_name(kind)) == saved_kind;
        if !is_same {
            self.problem(LoadProblem::OtherType { name, what, owner, kind: saved_kind });
        }
        is_same
    }

    /// Finds or makes all objects. Returns those that were there before.
    fn make_objects(&mut self) -> HashSet<ObjectId> {
        let saved = self.saved;
        let mut taken_over = HashSet::new();
        // Things that are gone are one and the same for the original, which has only one object of each class on it.
        let objects = &self.machine.heap.objects;
        let staying = objects.iter().filter(|(_, object)| object.handle.is_none() && !object.is_dropped);
        let classes = &self.machine.classes;
        let mut on_nothing: HashMap<_, _> =
            staying.map(|(id, object)| (classes.class(object.class).name, id)).collect();
        for object in &saved.objects {
            let class = self.name(object.class);
            let Some(attached) = &object.attached else {
                self.make_detached(object.number, class);
                continue;
            };
            let before = Handle::from_bits(attached.thing.0);
            let now = self.keeper.handle(attached.thing);
            let existing = match before {
                Some(handle) => {
                    let find = |handle| {
                        let mut others = self.machine.objects_on(handle).iter().copied();
                        others.find(|&id| self.machine.class_of(id) == Some(class))
                    };
                    find(handle).or_else(|| find(self.keeper.moved_from(handle)?))
                }
                None => on_nothing.get(&class).copied(),
            };
            let id = if let Some(id) = existing {
                taken_over.insert(id);
                id
            } else if let Some(id) = self.machine.create(self.engine, class) {
                self.fresh.extend(now);
                if before.is_none() {
                    on_nothing.insert(class, id);
                }
                id
            } else {
                self.lose(object.number, class, now);
                continue;
            };
            // One that is there already stays where it is among the others, unless it moves to another thing.
            if now != self.machine.handle(id) || existing.is_none() {
                if let Some(object) = self.machine.heap.objects.get_mut(id) {
                    object.is_from_plugin = attached.is_from_plugin;
                }
                if let Some(handle) = now {
                    self.machine.bind(id, handle);
                }
            }
            match self.loaded.objects.entry(object.number) {
                Entry::Vacant(entry) => _ = entry.insert(id),
                Entry::Occupied(_) => {
                    let (what, number) = ("object", object.number.0);
                    self.problem(LoadProblem::Duplicate { what, section: "", number });
                }
            }
        }
        taken_over
    }

    /// An object that is on nothing. It stays as long as something else of the save has it.
    fn make_detached(&mut self, number: ObjectNumber, class: Name) {
        let Some(id) = self.machine.create(self.engine, class) else {
            self.problem(LoadProblem::DetachedObject(class));
            return;
        };
        if let Some(object) = self.machine.heap.objects.get_mut(id) {
            object.is_dropped = true;
        }
        match self.loaded.objects.insert(number, id) {
            None => {}
            Some(attached) if self.take_off(attached) => self.problem(LoadProblem::Detached(number)),
            Some(other) => {
                self.loaded.objects.insert(number, other);
                let (what, section) = ("object", " (detached section)");
                self.problem(LoadProblem::Duplicate { what, section, number: number.0 });
            }
        }
    }

    /// Takes an object off its thing and out of the lists, as another one is meant. Returns whether it was on something.
    fn take_off(&mut self, id: ObjectId) -> bool {
        let is_attached = self.machine.handle(id).is_some();
        if is_attached {
            self.machine.unbind(id);
        }
        is_attached
    }

    /// An object whose class does not exist. Variables that had it can get another script on the same thing, so the game's
    /// own class is put there if it has none.
    fn lose(&mut self, number: ObjectNumber, class: Name, handle: Option<Handle>) {
        if let Some(handle) = handle {
            self.gone.insert(number, handle);
            let native = self.keeper.class_of(handle);
            let native = native.and_then(|name| self.machine.find_class(self.engine, name).map(|class| (name, class)));
            if let Some((name, class)) = native
                && self.machine.attached(handle, class, false).is_none()
                && let Some(id) = self.machine.create(self.engine, name)
            {
                self.machine.bind(id, handle);
            }
        }
        let thing = self.engine.describe(handle);
        self.problem(LoadProblem::Object { number, class, thing });
    }

    fn make_structs(&mut self) {
        let saved = self.saved;
        for &Struct { number, kind, .. } in &saved.structs {
            let Some(kind) = self.struct_type(kind) else {
                self.problem(LoadProblem::Struct(number));
                continue;
            };
            let record = self.machine.heap.add_record(&self.machine.classes, kind);
            match self.structs.entry(number) {
                Entry::Vacant(entry) => _ = entry.insert((kind, record)),
                Entry::Occupied(_) => {
                    self.problem(LoadProblem::Duplicate { what: "struct", section: "", number: number.0 });
                }
            }
        }
    }

    fn make_arrays(&mut self) {
        let saved = self.saved;
        for &scripts::Array { number, element, .. } in &saved.arrays {
            let Some(element) = self.element(element) else {
                self.problem(LoadProblem::Array(number));
                continue;
            };
            let array = self.machine.heap.arrays.insert(Array { element, items: Vec::new() });
            match self.arrays.entry(number) {
                Entry::Vacant(entry) => _ = entry.insert(array),
                Entry::Occupied(_) => {
                    self.problem(LoadProblem::Duplicate { what: "array", section: "", number: number.0 });
                }
            }
        }
    }

    fn element(&mut self, element: ElementType) -> Option<Element> {
        Some(match element {
            ElementType::None => return None,
            ElementType::Object(class) => Element::Object(self.class(class)?),
            ElementType::Text => Element::Text,
            ElementType::Integer => Element::Integer,
            ElementType::Number => Element::Number,
            ElementType::Bool => Element::Bool,
            ElementType::Any => Element::Any,
            ElementType::Struct(kind) => Element::Struct(self.struct_type(kind)?),
        })
    }

    /// Makes room for the stacks of the save. Those that run already get other numbers if they have to.
    fn make_stacks(&mut self) {
        let saved: HashSet<_> = self.saved.stacks.iter().map(|stack| StackId(stack.id)).collect();
        self.machine.next_stack = StackId(self.saved.next_stack);
        let old: Vec<_> = self.machine.stacks.keys().copied().collect();
        for id in old.into_iter().filter(|id| saved.contains(id)) {
            let machine = &mut *self.machine;
            let mut used = Vec::new();
            let mut next_free = |mut id: StackId| {
                while saved.contains(&id) || machine.stacks.contains_key(&id) {
                    used.push(Report::Used(id));
                    id = StackId(id.0.wrapping_add(1));
                }
                id
            };
            let new = next_free(machine.next_stack);
            let next = next_free(StackId(new.0.wrapping_add(1)));
            machine.log.extend(used);
            machine.renumber_stack(id, new);
            machine.next_stack = next;
        }
    }

    /// The value of a variable. A type that does not exist leaves nothing of it.
    fn variable(&mut self, value: &Value) -> Partly<Variable> {
        let whole = |value| Partly { value, is_whole: true };
        match *value {
            Value::None => whole(Variable::None),
            Value::Object { class, object } => {
                let kind = self.class(class);
                if kind.is_none() {
                    self.unknown("object", class);
                }
                let Partly { value: object, is_whole } = self.object(object, kind);
                let Some(kind) = kind else { return Partly { value: Variable::None, is_whole: false } };
                Partly { value: Variable::Object(kind, object), is_whole }
            }
            Value::Text(text) => whole(Variable::Text(self.saved.texts.get(text).into())),
            Value::Integer(number) => whole(Variable::Integer(number)),
            Value::Number(number) => whole(Variable::Number(number)),
            Value::Bool(yes) => whole(Variable::Bool(yes)),
            Value::Any(ref value) => {
                let Partly { value, is_whole } = self.variable(value);
                Partly { value: if is_whole { value.into_any() } else { Variable::Any(None) }, is_whole }
            }
            Value::Struct { kind, record } => {
                let id = self.struct_type(kind);
                if id.is_none() {
                    self.unknown("struct", kind);
                }
                let found = self.structs.get(&record).map(|&(_, record)| record);
                let is_whole = found.is_some() || record == StructNumber::default();
                if !is_whole {
                    self.problem(LoadProblem::NoStruct(record));
                }
                let Some(id) = id else { return Partly { value: Variable::None, is_whole: false } };
                Partly { value: Variable::Struct(id, found), is_whole }
            }
            Value::Array { of, array } => {
                let element = self.element(of);
                match of {
                    _ if element.is_some() => {}
                    ElementType::Struct(kind) => self.unknown("struct", kind),
                    ElementType::Object(class) => self.unknown("object", class),
                    _ => {}
                }
                let found = self.arrays.get(&array).copied();
                let is_whole = found.is_some() || array == ArrayNumber::default();
                if !is_whole {
                    self.problem(LoadProblem::NoArray(array));
                }
                let Some(element) = element else { return Partly { value: Variable::None, is_whole: false } };
                Partly { value: Variable::Array(element, found), is_whole }
            }
        }
    }

    fn unknown(&mut self, what: &'static str, name: TextId) {
        let name = self.name(name);
        self.problem(LoadProblem::UnknownType { what, name });
    }

    /// The object with a number, for a variable of a class. If its own class is gone, another script on the same thing
    /// takes its place that fits the variable.
    fn object(&mut self, number: ObjectNumber, class: Option<ClassId>) -> Partly<Option<ObjectId>> {
        let found = self.loaded.objects.get(&number).copied();
        if found.is_some() || number == ObjectNumber::default() {
            return Partly { value: found, is_whole: true };
        }
        let handle = self.gone.get(&number).copied();
        let other = handle.zip(class).and_then(|(handle, class)| self.machine.attached(handle, class, false));
        if let (Some(_), Some(class)) = (other, class) {
            let (class, thing) = (self.machine.classes.class(class).name, self.engine.describe(handle));
            self.problem(LoadProblem::Substituted { number, class, thing });
        } else {
            self.problem(LoadProblem::NoObject(number));
        }
        Partly { value: other, is_whole: other.is_some() }
    }

    /// All values, and whether each could be used.
    fn variables(&mut self, values: &[Value]) -> Partly<Vec<Variable>> {
        let mut is_whole = true;
        let variables = values.iter().map(|value| {
            let variable = self.variable(value);
            is_whole &= variable.is_whole;
            variable.value
        });
        let value = variables.collect();
        Partly { value, is_whole }
    }

    fn fill_objects(&mut self) {
        let saved = self.saved;
        let stacks: HashSet<_> = saved.stacks.iter().map(|stack| stack.id).collect();
        for object in &saved.objects {
            let Partly { value: variables, mut is_whole } = self.variables(&object.variables.0);
            let Some(&id) = self.loaded.objects.get(&object.number) else {
                self.problem(LoadProblem::NotFound { what: "Object", number: object.number.0 });
                continue;
            };
            let inside = object.inside.filter(|stack| stacks.contains(stack)).map(StackId);
            if inside.is_some() != object.inside.is_some() {
                let (class, thing) = (self.name(object.class), self.engine.describe(self.machine.handle(id)));
                self.problem(LoadProblem::Inside { class, thing });
                is_whole = false;
            }
            let (state, name) = (self.name(object.state), self.name(object.class));
            let places = self.places.get(&name).map_or(&[][..], Vec::as_slice);

            let classes = &self.machine.classes;
            let Some(found) = self.machine.heap.objects.get_mut(id) else { continue };
            found.is_valid &= object.flags.contains(ObjectFlags::VALID);
            found.is_ready = object.flags.contains(ObjectFlags::INITIALIZED);
            found.unset_properties = object.properties_left;
            // One that was to begin anew before loading still is.
            found.awaits_reset |= object.flags.contains(ObjectFlags::RESETTING);
            found.state = state;
            found.inside = inside.or(found.inside);
            // The variables of an object that cannot do anything stay as they were.
            let variables = if found.is_valid { variables } else { Vec::new() };
            for (variable, &place) in variables.into_iter().zip(places) {
                let is_const = |place| classes.variable_at(found.class, place).is_some_and(|field| field.is_const);
                if let Some(place) = place.filter(|&place| !is_const(place))
                    && let Some(own) = found.variables.get_mut(place)
                {
                    *own = variable;
                }
            }
            let is_hasty = is_whole && found.awaits_reset && found.inside.is_some();
            if is_hasty {
                self.hasty.insert(StackId(object.inside.unwrap_or_default()));
            }
            if !is_whole {
                self.problem(LoadProblem::Contents { what: "object", number: object.number.0 });
            }
        }
    }

    fn fill_structs(&mut self) {
        let saved = self.saved;
        for structure in &saved.structs {
            let Partly { value: variables, is_whole } = self.variables(&structure.members.0);
            let Some(&(kind, record)) = self.structs.get(&structure.number) else {
                self.problem(LoadProblem::NotFound { what: "Struct", number: structure.number.0 });
                continue;
            };
            let name = self.name(structure.kind);
            let places = self.places.get(&name).map_or(&[][..], Vec::as_slice);
            let members: &[Field] = &self.machine.classes.structure(kind).members;
            let Some(found) = self.machine.heap.records.get_mut(record) else { continue };
            for (variable, &place) in variables.into_iter().zip(places) {
                let is_const = |place: usize| members.get(place).is_some_and(|field| field.is_const);
                if let Some(place) = place.filter(|&place| !is_const(place))
                    && let Some(own) = found.get_mut(place)
                {
                    *own = variable;
                }
            }
            if !is_whole {
                self.problem(LoadProblem::Contents { what: "struct", number: structure.number.0 });
            }
        }
    }

    fn fill_arrays(&mut self) {
        let saved = self.saved;
        for array in &saved.arrays {
            let Partly { value: items, is_whole } = self.variables(&array.items);
            let Some(&id) = self.arrays.get(&array.number) else {
                self.problem(LoadProblem::NotFound { what: "Array", number: array.number.0 });
                continue;
            };
            if let Some(found) = self.machine.heap.arrays.get_mut(id) {
                found.items = items;
            }
            if !is_whole {
                self.problem(LoadProblem::Contents { what: "array", number: array.number.0 });
            }
        }
    }

    fn fill_stacks(&mut self) {
        let saved = self.saved;
        // There was room for all of them when the game was saved.
        let was_unlimited = mem::replace(&mut self.machine.memory.is_unlimited, true);
        let mut lost = Vec::new();
        for stack in &saved.stacks {
            let id = StackId(stack.id);
            let Partly { value, is_whole } = self.stack(id, stack);
            self.machine.stacks.insert(id, value);
            if !is_whole {
                self.problem(LoadProblem::Stack(id));
                lost.push(id);
            }
        }
        self.machine.memory.is_unlimited = was_unlimited;
        if !lost.is_empty() {
            // The original then also takes away all stacks that are only in functions of the game.
            let is_in_script = |frame: &Frame| matches!(frame.function.body, Body::Script(_));
            let stacks = self.machine.stacks.iter();
            let others = stacks.filter(|(_, stack)| !stack.frames.is_empty() && !stack.frames.iter().any(is_in_script));
            lost.extend(others.map(|(&id, _)| id).collect::<Vec<_>>());
            lost.into_iter().for_each(|id| self.machine.remove_stack(id));
        }
    }

    fn stack(&mut self, id: StackId, saved: &Stack) -> Partly<stack::Stack> {
        let returned = self.variable(&saved.returned);
        let mut is_whole = returned.is_whole;
        let asker = saved.callback.as_ref().and_then(|callback| self.keeper.ticket(callback)).map(Asker::Game);
        let mut stack = stack::Stack {
            request: None,
            frames: Vec::new(),
            variables: Vec::new(),
            returned: returned.value,
            state: match saved.state {
                StackState::Running => State::Running,
                StackState::Finished => State::Finished,
                StackState::Memory => State::Memory,
                StackState::Latent => State::Latent,
                StackState::ShutForCall | StackState::RetryCall => State::Shut(Errand::Call),
                StackState::ShutForReturn => State::Shut(Errand::Return),
                StackState::ShutForGivingUp | StackState::RetryGivingUp => State::Shut(Errand::GiveUp),
            },
            has_result: false,
            pages: Default::default(),
            asker,
            freezing: saved.freezing,
            purpose: match saved.kind {
                StackKind::Normal => Purpose::Ordinary,
                StackKind::Property => Purpose::Property,
                StackKind::Init => Purpose::Init,
            },
            unbinds: self.loaded.objects.get(&saved.unbinds).copied(),
        };
        is_whole &= stack.unbinds.is_some() || saved.unbinds == ObjectNumber::default();
        for (index, frame) in saved.frames.0.iter().enumerate() {
            if !self.frame(id, index, frame, &mut stack) {
                self.problem(LoadProblem::Frame { frame: index, stack: id });
                is_whole = false;
            }
        }
        Partly { value: stack, is_whole }
    }

    /// Puts a function onto a stack. Returns whether it can go on.
    fn frame(&mut self, id: StackId, index: usize, saved: &scripts::Frame, stack: &mut stack::Stack) -> bool {
        let (class, owner) = (self.class(saved.class), self.class(saved.owner));
        let receiver = self.variable(&saved.receiver);
        let Partly { value: variables, is_whole } = self.variables(&saved.variables);
        let Partly { value: function, is_whole: is_function } = self.function(id, index, saved);
        if !self.has_variables(function.as_deref(), &variables, index, id) {
            let [owner, name] = [saved.owner, saved.name].map(|id| self.name(id));
            let state = self.name(saved.state.unwrap_or_default());
            let state = if state.is_empty() { "the empty state".into() } else { format!("the \"{state}\" state") };
            self.problem(LoadProblem::FunctionStopped { function: format!("{owner}.{name}"), state });
            return false;
        }

        // If only the class of the object is gone, another script can have taken its place.
        let (Some(class), Some(function)) = (class.or(owner), function) else { return false };
        let Some(mark) = self.machine.memory.reserve(&mut stack.pages, variables.len()) else { return false };
        let first = stack.variables.len();
        stack.variables.extend(variables);
        let step = saved.step as usize;
        stack.frames.push(Frame { function, receiver: receiver.value, class, first, step, mark });
        is_function && is_whole && receiver.is_whole
    }

    /// Whether variables have the types that a function wants. If there is none, it can only be that they have no type.
    fn has_variables(
        &mut self,
        function: Option<&Function>,
        variables: &[Variable],
        frame: usize,
        stack: StackId,
    ) -> bool {
        let kinds = function.map(|function| function.parameters.iter().chain(function.locals()).map(|&(_, kind)| kind));
        let kinds: Vec<_> = kinds.map_or_else(|| vec![Type::None; variables.len()], Iterator::collect);
        if kinds.len() != variables.len() {
            return false;
        }
        let other = variables.iter().zip(kinds).position(|(variable, kind)| variable.kind() != kind);
        if let Some(variable) = other {
            self.problem(LoadProblem::FunctionVariable { variable, frame, stack });
        }
        other.is_none()
    }

    /// The function that a stack goes on with: that of today, if it is still the same, or the one of the save.
    fn function(&mut self, stack: StackId, frame: usize, saved: &scripts::Frame) -> Partly<Option<Arc<Function>>> {
        let whole = |function| Partly { value: Some(function), is_whole: true };
        let lost = Partly { value: None, is_whole: false };
        let Some(owner) = self.class(saved.owner) else { return lost };
        let name = self.name(saved.name);
        let state = self.name(saved.state.unwrap_or_default());
        let classes = &self.machine.classes;
        let today = match saved.kind {
            scripts::FunctionKind::Normal if saved.function.is_global => classes.global(owner, name),
            scripts::FunctionKind::Normal => {
                // Not one of a parent, and not one that stands in for it in another state.
                let found = classes.method(owner, state, name).map(|(_, function)| function);
                found.filter(|function| function.class == owner && function.state == state)
            }
            scripts::FunctionKind::Getter => {
                classes.property(owner, name).and_then(|(_, property)| property.get.as_ref())
            }
            scripts::FunctionKind::Setter => {
                classes.property(owner, name).and_then(|(_, property)| property.set.as_ref())
            }
        };
        let today = today.cloned();

        let function = from_saved(&self.saved.texts, &saved.function);
        let loose = LooseFunction { class: owner, state, name, function: &function, source: "<savegame>" };
        let (mut problems, engine) = (Vec::new(), &mut *self.engine);
        let before = self.machine.classes.link_function(&loose, &mut |class| engine.script(class), &mut problems);
        self.machine.log.extend(problems.into_iter().map(Report::Link));

        let function = || format!("{}.{state}.{name}", self.machine.classes.class(owner).name);
        let problem = match (today, before) {
            (today, None) => return Partly { value: today, is_whole: false },
            (None, Some(before)) => {
                let problem = LoadProblem::FunctionGone { function: function(), frame, stack };
                self.problem(problem);
                return whole(before);
            }
            (Some(today), Some(before)) if today.is_same_as(&before) => return whole(today),
            (Some(today), Some(before)) => {
                let is_native = |function: &Function| !matches!(function.body, Body::Script(_));
                if is_native(&before) && !is_native(&today) {
                    LoadProblem::FunctionNotNative { function: function(), frame, stack }
                } else {
                    let problem = LoadProblem::FunctionDiffers { function: function(), frame, stack };
                    self.problem(problem);
                    return whole(before);
                }
            }
        };
        self.problem(problem);
        lost
    }

    /// Gives new objects what never changes in them, as a save does not count for that. If forms say that there are more
    /// scripts on the same things, these come there too.
    fn refresh(&mut self) {
        let mut met = HashSet::new();
        for handle in mem::take(&mut self.fresh) {
            if met.insert(handle) {
                self.machine.attach(self.engine, handle, self.keeper.given(handle));
            }
        }
    }

    fn fill_queues(&mut self) {
        let saved = self.saved;
        let mut lost = Vec::new();
        for errand in &saved.errands.0 {
            let id = StackId(errand.stack);
            let kind = match errand.kind {
                // The original only says that it does not know it.
                ErrandKind::Nothing => continue,
                ErrandKind::Call => Errand::Call,
                ErrandKind::Return => Errand::Return,
            };
            if self.request(id, errand.call.as_ref()) {
                self.machine.queue.push((id, kind));
            } else {
                self.problem(LoadProblem::Errand);
                // Nothing would ever let it go on. The original then refuses to load the save.
                lost.push(id);
            }
        }
        for (line, is_left_over) in [(&saved.waiting, false), (&saved.left_over, true)] {
            for suspended in &line.0 {
                let id = StackId(suspended.stack);
                if !self.request(id, suspended.call.as_ref()) {
                    self.problem(LoadProblem::Suspended);
                    lost.push(id);
                    continue;
                }
                let errand = match self.machine.stacks.get(&id).map(|stack| stack.state) {
                    Some(State::Memory) => Errand::Call,
                    Some(State::Shut(errand)) => errand,
                    // It does not wait, so nobody looks at it.
                    _ => continue,
                };
                let machine = &mut *self.machine;
                let queue = if is_left_over { &mut machine.left_over } else { &mut machine.waiting };
                queue.push((id, errand));
            }
        }
        lost.into_iter().for_each(|id| self.machine.remove_stack(id));
    }

    /// Tells a stack what to call, if it is to call something. Returns whether both are there.
    fn request(&mut self, id: StackId, call: Option<&Call>) -> bool {
        let is_there = self.machine.stacks.contains_key(&id);
        let Some(call) = call else { return is_there };
        let (class_name, class) = (self.name(call.class), self.class(call.class));
        // All problems are told, also if the first one is enough.
        let receiver = self.variable(&call.receiver);
        let arguments = self.variables(&call.arguments.0);
        let is_class = class.is_some() || class_name.is_empty();
        if !is_there || !is_class || !receiver.is_whole || !arguments.is_whole {
            return false;
        }
        let (receiver, object) = match receiver.value {
            Variable::Object(class, object) => (Some(class), object),
            _ => (None, None),
        };
        let name = self.name(call.name);
        let own = object.and_then(|object| self.machine.heap.objects.get(object)).map(|object| object.class);
        let called = match call.kind {
            CallKind::Global => Called::Global { class: class_name, name },
            CallKind::Get => Called::Get { object, property: name },
            CallKind::Set => Called::Set { object, property: name },
            CallKind::Method => match class {
                // The search begins there, and not at the class of the object.
                Some(class) if own.is_some_and(|own| own != class) => Called::Parent { object, class, name },
                _ => Called::Method { object, name },
            },
        };
        if let Some(stack) = self.machine.stacks.get_mut(&id) {
            let arguments = Arguments::Inside(arguments.value);
            stack.request = Some(stack::Request { called, receiver, arguments });
        }
        true
    }

    fn fill_frozen(&mut self) {
        let saved = self.saved;
        let next: HashMap<_, _> = saved.stacks.iter().map(|stack| (stack.id, stack.next_frozen)).collect();
        let first = saved.frozen.map(|(_, last)| last);
        let order = std::iter::successors(first, |id| next.get(id).copied().flatten());
        // In a broken save, they could go round in a circle.
        let mut met = HashSet::new();
        let order = order.take_while(|&id| met.insert(id)).map(StackId);
        let order: Vec<_> = order.filter(|id| self.machine.stacks.contains_key(id)).collect();
        self.machine.frozen.stacks.extend(order);

        for one in &saved.returns.0 {
            let id = StackId(one.stack);
            let Partly { value, is_whole } = self.variable(&one.value);
            if !is_whole {
                self.problem(LoadProblem::Return(id));
            }
            self.machine.frozen.returns.push((id, value));
        }
    }

    /// Lets objects begin anew that were to do so. Those that are not there any more are left out.
    fn fill_resets(&mut self) {
        for number in &self.saved.resets.0 {
            let Some(&id) = self.loaded.objects.get(number) else { continue };
            let given = self.machine.handle(id).map(|handle| self.keeper.given(handle));
            self.machine.add_reset(id, given.unwrap_or_default());
        }
    }

    fn fill_loans(&mut self) {
        let loans = self.saved.unbindings.0.iter();
        let loans = loans.filter_map(|&Unbinding { object, stacks }| {
            self.loaded.objects.get(&object).map(|&object| Loan { object, stacks })
        });
        self.machine.loans.extend(loans);
    }

    /// Who listens to what. If somebody listened to the same things before, the save counts.
    fn fill_listeners(&mut self, custom_events: &[CustomEvents]) {
        for Relay { thing, events } in &self.saved.relays.0 {
            let events = self.listeners(events, LoadProblem::NoListener);
            if let Some(handle) = self.keeper.handle(*thing) {
                self.machine.listeners.events.replace(handle, events);
            }
        }
        for CustomEvents { sender, events } in custom_events {
            let events = self.listeners(events, LoadProblem::NoCustomListener);
            match self.loaded.objects.get(sender) {
                Some(&sender) => self.machine.listeners.custom.replace(sender, events),
                None => self.problem(LoadProblem::NoSender(*sender)),
            }
        }
    }

    /// Those who listen to events of one source, without those that are not there any more.
    fn listeners(
        &mut self,
        events: &LongList<EventTargets>,
        missing: fn(ObjectNumber) -> LoadProblem,
    ) -> HashMap<Name, Vec<ObjectId>> {
        let mut listeners = HashMap::new();
        for EventTargets { event, objects } in &events.0 {
            let mut found = Vec::new();
            for &number in &objects.0 {
                match self.loaded.objects.get(&number) {
                    Some(id) if found.contains(id) => {}
                    Some(&id) => found.push(id),
                    None => self.problem(missing(number)),
                }
            }
            if !found.is_empty() {
                listeners.insert(self.name(*event), found);
            }
        }
        listeners
    }

    /// Lets stacks come sooner that came when the queues were full, if they are in objects that are to begin anew. To
    /// make room for them, others that were in time have to come later.
    fn hurry(&mut self) {
        if self.hasty.is_empty() {
            return;
        }
        let Self { machine, hasty, .. } = self;
        let Machine { waiting, left_over, stacks, .. } = &mut **machine;
        let is_hasty = |&(id, _): &(StackId, Errand)| {
            hasty.contains(&id) && stacks.get(&id).is_some_and(|stack| stack.state != State::Running)
        };
        let mut hasty = waiting.take_late(is_hasty);
        hasty.extend(left_over.take_late(is_hasty));
        for _ in 0..=hasty.len() / 2 {
            left_over.send_to_end();
            waiting.send_to_end();
        }
        for one in hasty {
            waiting.push(one);
            // So they get turns in both. If their number is odd, the queues stay the other way round.
            mem::swap(waiting, left_over);
        }
    }
}

impl Function {
    /// The names in functions of the game do not count, as a save does not have them.
    fn has_same_parameters(&self, other: &Self) -> bool {
        if matches!(self.body, Body::Script(_)) {
            return self.parameters == other.parameters;
        }
        let kinds = |function: &Self| function.parameters.iter().map(|&(_, kind)| kind).collect::<Vec<_>>();
        kinds(self) == kinds(other)
    }

    /// Whether a stack in the one can go on in the other: everything about it is the same but where it comes from.
    fn is_same_as(&self, other: &Self) -> bool {
        let has_same_code = match (&self.body, &other.body) {
            (Body::Script(own), Body::Script(other)) => own.locals == other.locals && own.steps == other.steps,
            (Body::Script(_), _) | (_, Body::Script(_)) => false,
            (Body::Native | Body::Get(_) | Body::Set(_), Body::Native | Body::Get(_) | Body::Set(_)) => true,
        };
        has_same_code
            && self.returns == other.returns
            && self.is_global == other.is_global
            && self.has_same_parameters(other)
    }
}
