//! Links classes: gets their scripts, finds what the names in them mean, and checks that everything fits.
//!
//! Whether a class that names a broken one is broken too depends on which of them came first, as in the original.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use f4_core::name::Name;
use f4_formats::script::{self, Access, FunctionKind, Object, Script, Value};

use super::{
    BASE, Body, ClassId, Classes, Code, Element, Field, Flags, Function, LinkProblem, LinkWarning, Operand, Place,
    Progress, Property, Type, class_of_struct, code, element_name, layout::Layout, plain_type, problem::Variable,
};
use crate::NoScript;

impl Classes {
    /// Links a class and everything that it names, and whatever that names. Returns whether it can be used.
    ///
    /// Nothing happens if this was tried before. `load` gives the scripts of classes.
    pub fn link(
        &mut self,
        name: Name,
        load: &mut dyn FnMut(Name) -> Result<Script, NoScript>,
        problems: &mut Vec<LinkProblem>,
    ) -> Option<ClassId> {
        let (id, _) = self.name_class(name);
        if !self.is_settled(id) {
            let mut linker =
                Linker { classes: self, load, problems, queue: vec![id], descendants: Vec::new(), linked: Vec::new() };
            // The last one first, as in the original.
            while let Some(next) = linker.queue.pop() {
                linker.link(next);
            }
            linker.check();
        }
        self.is_linked(id).then_some(id)
    }

    /// Links a function that its class need not have any more, such as one of a save. `source` stands in the place of the
    /// file's name. Returns nothing if its types do not exist.
    pub fn link_function(
        &mut self,
        loose: &LooseFunction<'_>,
        load: &mut dyn FnMut(Name) -> Result<Script, NoScript>,
        problems: &mut Vec<LinkProblem>,
    ) -> Option<Arc<Function>> {
        let &LooseFunction { class, state, name, function, source } = loose;
        // The original does not ask whether it belongs to a property.
        let kind = FunctionKind::Normal;
        // It says only where the function comes from.
        let script = Script {
            compiled: 0,
            source: source.into(),
            user: Box::default(),
            computer: Box::default(),
            debug: None,
            user_flags: Vec::new(),
            objects: Vec::new(),
        };
        let mut linker =
            Linker { classes: self, load, problems, queue: Vec::new(), descendants: Vec::new(), linked: Vec::new() };
        let members = if function.is_global { Members::default() } else { linker.members(class) };
        let linked = linker.convert_function(class, &script, state, name, function, kind, &members);
        while let Some(next) = linker.queue.pop() {
            linker.link(next);
        }
        linker.check();
        linked.ok()
    }
}

/// What linking a class and all that it names needs.
struct Linker<'a> {
    classes: &'a mut Classes,
    load: &'a mut dyn FnMut(Name) -> Result<Script, NoScript>,
    problems: &'a mut Vec<LinkProblem>,
    /// Classes that something named and that are not linked yet.
    queue: Vec<ClassId>,
    /// Those whose parents are being linked now.
    descendants: Vec<Name>,
    /// Those that are linked but not checked.
    linked: Vec<ClassId>,
}

/// A function that is not part of the script of its class.
pub(crate) struct LooseFunction<'a> {
    pub class: ClassId,
    pub state: Name,
    pub name: Name,
    pub function: &'a script::Function,
    /// Stands in the place of the name of its source.
    pub source: &'a str,
}

/// What makes a class or something in it unusable. The problem is already in the list.
struct Broken;

/// The variables that a function can use, by name.
#[derive(Default)]
struct Members(HashMap<Name, usize>);

impl Linker<'_> {
    fn link(&mut self, id: ClassId) {
        let class = &mut self.classes.classes[id.0];
        if class.progress != Progress::Named {
            return;
        }
        class.progress = Progress::Linking;
        let name = class.name;
        let progress = match (self.load)(name) {
            Ok(script) => self.link_script(id, name, &script),
            Err(problem) => {
                self.problem(match problem {
                    NoScript::Missing => LinkProblem::Missing(name),
                    NoScript::Broken(problem) => LinkProblem::Broken { class: name, reason: problem.to_string() },
                });
                Progress::Broken
            }
        };
        self.classes.classes[id.0].progress = progress;
        self.classes.bind_natives(id, self.problems);
        if progress == Progress::Linked {
            self.linked.push(id);
        }
    }

    fn problem(&mut self, problem: LinkProblem) -> Broken {
        self.problems.push(problem);
        Broken
    }

    /// Finds a class in its script, and fills it if nothing there contradicts itself.
    fn link_script(&mut self, id: ClassId, name: Name, script: &Script) -> Progress {
        let layout = Layout::of(script, name, self.problems);
        let Some(object) = script.objects.iter().find(|object| object.name == name) else {
            self.problem(LinkProblem::WrongFile(name));
            return Progress::Broken;
        };
        let before = self.problems.len();
        check_object(object, self.problems);
        if self.problems.len() > before { Progress::Broken } else { self.convert(id, script, object, &layout) }
    }

    /// Fills a class with what its script says. All of it is looked at, also if a part is broken.
    fn convert(&mut self, id: ClassId, script: &Script, object: &Object, layout: &Layout<'_>) -> Progress {
        self.convert_structs(script, object, layout);
        let parent = self.link_parent(object);
        let mut is_broken = parent.is_err();
        let parent = parent.unwrap_or_default();
        // What comes next looks for variables and functions of the parents.
        let inherited = parent.map_or(0, |parent| self.classes.variables(parent).len());
        let class = &mut self.classes.classes[id.0];
        (class.parent, class.inherited) = (parent, inherited);
        class.is_const = object.is_const;
        class.flags = Flags::of(object.user_flags, script);

        is_broken |= self.convert_variables(id, script, object).is_err();
        let members = self.members(id);
        is_broken |= self.convert_properties(id, script, object, &members).is_err();
        is_broken |= self.convert_functions(id, script, object, &members).is_err();
        let class = &mut self.classes.classes[id.0];
        // A state without functions does not exist, so objects begin without one or in that of a parent.
        if class.states.contains_key(&object.start_state) {
            class.start_state = object.start_state;
        }
        class.groups = layout.groups(script, object.name, &class.properties, self.problems);
        if is_broken { Progress::Broken } else { Progress::Linked }
    }

    /// Finds the type with this name. Classes that nothing named before are linked later.
    fn find_type(&mut self, name: Name) -> Result<Type, Broken> {
        let (element, is_array) = element_name(&name);
        if let Some(kind) = plain_type(element, is_array) {
            return Ok(kind);
        }
        let class_name = class_of_struct(element);
        let (class, is_new) = self.classes.name_class(Name::new(class_name.unwrap_or(element)));
        if is_new {
            self.queue.push(class);
        }
        let found = if class_name.is_some() {
            let name = Name::new(element);
            // Once a class is done, no struct can be added to it.
            if !is_new && self.classes.find_struct(name).is_none() && self.classes.is_settled(class) {
                return Err(Broken);
            }
            let id = self.classes.name_struct(name);
            if self.classes.structure(id).progress == Progress::Broken {
                return Err(Broken);
            }
            Element::Struct(id)
        } else {
            if self.classes.class(class).progress == Progress::Broken {
                return Err(Broken);
            }
            Element::Object(class)
        };
        Ok(if is_array { Type::Array(found) } else { found.into() })
    }

    fn convert_structs(&mut self, script: &Script, object: &Object, layout: &Layout<'_>) {
        let full_name = |name: Name| Name::new(&format!("{}#{name}", object.name));
        let ids: Vec<_> = object.structs.iter().map(|one| self.classes.name_struct(full_name(one.name))).collect();
        // They can name each other, so all have to be there first.
        for id in &ids {
            self.classes.structs[id.0].progress = Progress::Linking;
        }
        for (one, id) in object.structs.iter().zip(ids) {
            let name = full_name(one.name);
            let mut progress = Progress::Linked;
            let mut members = Vec::with_capacity(one.members.len());
            for member in &one.members {
                let (field, result) = self.convert_variable(script, member, Variable::Struct(member.name, name));
                members.push(field);
                if result.is_err() {
                    progress = Progress::Broken;
                }
            }
            // The file has them in any order. That of the source shows when a struct becomes text.
            let order = layout.members(one.name);
            for &member in order.iter().filter(|&&name| members.iter().all(|member| member.name != name)) {
                self.problem(LinkWarning::NoMember { member, name }.into());
            }
            members.sort_by_key(|member| order.iter().position(|&name| name == member.name).unwrap_or(usize::MAX));
            let linked = &mut self.classes.structs[id.0];
            (linked.members, linked.progress) = (members, progress);
        }
    }

    fn convert_variable(
        &mut self,
        script: &Script,
        variable: &script::Variable,
        place: Variable,
    ) -> (Field, Result<(), Broken>) {
        let kind = self.find_type(variable.kind);
        let mut result = Ok(());
        if kind.is_err() {
            result = Err(self.problem(LinkProblem::VariableType(place)));
        }
        let kind = kind.unwrap_or(Type::None);
        let (start, start_type) = match variable.value {
            Value::Text(text) | Value::Type(text) => (Some(Operand::Text(Arc::from(&*text))), Type::Text),
            Value::Int(number) => (Some(Operand::Integer(number)), Type::Integer),
            Value::Float(number) => (Some(Operand::Number(number)), Type::Number),
            Value::Bool(yes) => (Some(Operand::Bool(yes)), Type::Bool),
            // `check_object` refuses variables.
            Value::None | Value::Variable(_) => (None, kind),
        };
        if start_type != kind {
            result = Err(self.problem(LinkProblem::StartType(place)));
        }
        let flags = Flags::of(variable.user_flags, script);
        (Field { name: variable.name, kind, is_const: variable.is_const, start, flags }, result)
    }

    /// Links the class that this one extends, if that has not been done.
    fn link_parent(&mut self, object: &Object) -> Result<Option<ClassId>, Broken> {
        let class = object.name;
        let base = Name::new(BASE);
        let parent = if object.parent.is_empty() && class != base { base } else { object.parent };
        if parent.is_empty() {
            return Ok(None);
        }
        self.descendants.push(class);
        let found = if self.descendants.contains(&parent) {
            Err(self.problem(LinkProblem::Circle { parent, class }))
        } else {
            let (id, _) = self.classes.name_class(parent);
            // One that was found to be broken before only breaks the objects of this one.
            if self.classes.is_settled(id) {
                Ok(Some(id))
            } else {
                self.link(id);
                if self.classes.is_linked(id) {
                    Ok(Some(id))
                } else {
                    Err(self.problem(LinkProblem::BrokenParent { parent, class }))
                }
            }
        };
        self.descendants.pop();
        found
    }

    fn convert_variables(&mut self, id: ClassId, script: &Script, object: &Object) -> Result<(), Broken> {
        let class = object.name;
        let mut result = Ok(());
        for variable in &object.variables {
            let (field, converted) = self.convert_variable(script, variable, Variable::Class(variable.name, class));
            if object.is_const && !variable.is_const {
                result = Err(self.problem(LinkProblem::NotConst { name: variable.name, class }));
            }
            if converted.is_err() {
                result = Err(Broken);
            }
            self.classes.classes[id.0].variables.push(field);
        }
        result
    }

    /// The places of all variables that functions of a class can use.
    fn members(&self, id: ClassId) -> Members {
        let variables = self.classes.variables(id);
        // Those of the class itself come last, and so take the place of those of its parents.
        Members(variables.iter().enumerate().map(|(place, variable)| (variable.name, place)).collect())
    }

    fn convert_properties(
        &mut self,
        id: ClassId,
        script: &Script,
        object: &Object,
        members: &Members,
    ) -> Result<(), Broken> {
        let mut result = Ok(());
        for property in &object.properties {
            let (converted, is_usable) = self.convert_property(id, script, object, property, members);
            result = result.and(is_usable);
            // It is there even if it is broken, as the class is then, and groups can name it.
            self.classes.classes[id.0].properties.insert(property.name, converted);
        }
        result
    }

    fn convert_property(
        &mut self,
        id: ClassId,
        script: &Script,
        object: &Object,
        source: &script::Property,
        members: &Members,
    ) -> (Property, Result<(), Broken>) {
        let (property, class) = (source.name, object.name);
        let mut result = Ok(());
        // The rest is looked at all the same.
        let kind = self.find_type(source.kind).unwrap_or_else(|Broken| {
            result = Err(self.problem(LinkProblem::PropertyType { property, class }));
            Type::None
        });
        let function = |kind, parameters, returns, body| {
            let (state, flags) = (Name::new(""), Flags::default());
            Arc::new(Function {
                name: property,
                class: id,
                state,
                kind,
                returns,
                is_global: false,
                parameters,
                flags,
                body,
            })
        };
        let flags = Flags::of(source.user_flags, script);
        let converted = match &source.access {
            &Access::Variable { name: variable, read: can_read, write: can_write } => {
                let own = self.classes.class(id).variables.iter().find(|own| own.name == variable);
                match own.map(|own| own.kind == kind) {
                    Some(true) => {}
                    Some(false) => {
                        result = Err(self.problem(LinkProblem::PropertyVariableType { property, class, variable }));
                    }
                    None => result = Err(self.problem(LinkProblem::NoPropertyVariable { property, class, variable })),
                }
                let place = members.0.get(&variable).copied();
                // Scripts get both, as only the compiler looks at whether they may.
                let get = place.map(|place| function(FunctionKind::Getter, Vec::new(), kind, Body::Get(place)));
                let value = (Name::new("value"), kind);
                let set = place.map(|place| function(FunctionKind::Setter, vec![value], Type::None, Body::Set(place)));
                Property { kind, variable: place, can_read, can_write, get, set, flags }
            }
            Access::Functions { get, set } => {
                let mut convert = |function: &Option<Box<script::Function>>, kind| {
                    let function = function.as_ref()?;
                    let state = Name::new("");
                    let converted = self.convert_function(id, script, state, property, function, kind, members);
                    converted.map_err(|Broken| result = Err(Broken)).ok()
                };
                let (can_read, can_write) = (get.is_some(), set.is_some());
                let (get, set) = (convert(get, FunctionKind::Getter), convert(set, FunctionKind::Setter));
                Property { kind, variable: None, can_read, can_write, get, set, flags }
            }
        };
        (converted, result)
    }

    fn convert_functions(
        &mut self,
        id: ClassId,
        script: &Script,
        object: &Object,
        members: &Members,
    ) -> Result<(), Broken> {
        let class = object.name;
        let mut result = Ok(());
        for state in &object.states {
            if object.is_const && !state.name.is_empty() {
                result = Err(self.problem(LinkProblem::StateOfConst { state: state.name, class }));
            }
            for &(name, ref function) in &state.functions {
                let nothing = Members::default();
                let members = if function.is_global { &nothing } else { members };
                let kind = FunctionKind::Normal;
                let converted = self.convert_function(id, script, state.name, name, function, kind, members);
                let Ok(converted) = converted else {
                    result = Err(self.problem(if function.is_global {
                        LinkProblem::GlobalTypes { function: name, class }
                    } else {
                        LinkProblem::FunctionTypes { function: name, state: state.name, class }
                    }));
                    continue;
                };
                let class = &mut self.classes.classes[id.0];
                let functions =
                    if function.is_global { &mut class.globals } else { class.states.entry(state.name).or_default() };
                functions.insert(name, converted);
            }
        }
        result
    }

    #[expect(clippy::too_many_arguments, reason = "it is what names a function, and where its names are looked up")]
    fn convert_function(
        &mut self,
        id: ClassId,
        script: &Script,
        state: Name,
        name: Name,
        function: &script::Function,
        kind: FunctionKind,
        members: &Members,
    ) -> Result<Arc<Function>, Broken> {
        let class = self.classes.class(id).name;
        let returns = self.find_type(function.returns)?;
        let parameters = self.find_locals(&function.parameters)?;
        let body = if function.is_native {
            if kind != FunctionKind::Normal {
                return Err(self.problem(LinkProblem::NativeProperty { class, function: name }));
            }
            Body::Native
        } else {
            let locals = self.find_locals(&function.locals)?;
            let mut find = |variable: Name| {
                let locals = || parameters.iter().chain(&locals);
                if variable == Name::new("self") {
                    Place::Receiver
                } else if variable == Name::new("::State") {
                    Place::State
                } else if let Some(place) = locals().position(|&(name, _)| name == variable) {
                    Place::Local(place)
                } else if let Some(&place) = members.0.get(&variable) {
                    Place::Member(place)
                } else {
                    self.problems.push(LinkProblem::NoVariable { variable, class, function: name });
                    Place::Unknown(variable)
                }
            };
            let steps = code::steps(&function.code, &mut find);
            let lines = script.debug.as_ref().and_then(|debug| {
                let key = (class, state, name, kind);
                let found =
                    debug.functions.iter().find(|lines| (lines.object, lines.state, lines.function, lines.kind) == key);
                Some(found?.lines.clone())
            });
            Body::Script(Code { locals, steps, lines: lines.unwrap_or_default(), source: Arc::from(&*script.source) })
        };
        let (is_global, flags) = (function.is_global, Flags::of(function.user_flags, script));
        Ok(Arc::new(Function { name, class: id, state, kind, returns, is_global, parameters, flags, body }))
    }

    fn find_locals(&mut self, locals: &[script::Local]) -> Result<Vec<(Name, Type)>, Broken> {
        locals.iter().map(|local| Ok((local.name, self.find_type(local.kind)?))).collect()
    }

    /// Checks that all classes that were linked now fit their parents and themselves.
    fn check(&mut self) {
        for id in std::mem::take(&mut self.linked) {
            let before = self.problems.len();
            for check in [Self::check_properties, Self::check_parent, Self::check_states] {
                // After the first thing that does not fit, nothing else is looked at.
                if self.problems.len() == before {
                    check(self, id);
                }
            }
            if self.problems.len() > before {
                // Maps give them in another order each time.
                self.problems[before..].sort_by_cached_key(ToString::to_string);
                self.classes.classes[id.0].progress = Progress::Broken;
            }
        }
    }

    /// Functions of properties must take and give what the property has.
    fn check_properties(&mut self, id: ClassId) {
        let class = self.classes.class(id).name;
        let family = self.classes.family(id).filter(|(_, class)| class.progress == Progress::Linked);
        for (&property, found) in family.flat_map(|(_, class)| &class.properties) {
            if found.variable.is_some() {
                continue;
            }
            let fits = |function: &Arc<Function>, returns, parameters: &[Type]| {
                let types = function.parameters.iter().map(|&(_, kind)| kind);
                !function.is_global && function.returns == returns && types.eq(parameters.iter().copied())
            };
            if found.get.as_ref().is_some_and(|get| !fits(get, found.kind, &[])) {
                self.problems.push(LinkProblem::PropertyFunction { access: "get", property, class });
            }
            if found.set.as_ref().is_some_and(|set| !fits(set, Type::None, &[found.kind])) {
                self.problems.push(LinkProblem::PropertyFunction { access: "set", property, class });
            }
        }
    }

    /// Functions must take and give the same as those of the parent that they take the place of.
    ///
    /// This does not look at what the parent has from its own parents. [`check_states`](Self::check_states) does, and
    /// says something else about it.
    fn check_parent(&mut self, id: ClassId) {
        let plain = Name::new("");
        let class = self.classes.class(id);
        let Some(parent) = class.parent.map(|parent| self.classes.class(parent)) else { return };
        let (Some(own), Some(inherited)) = (class.states.get(&plain), parent.states.get(&plain)) else { return };
        for (&function, own) in own {
            if inherited.get(&function).is_some_and(|inherited| !inherited.has_signature_of(own)) {
                self.problems.push(LinkProblem::ParentDiffers { function, class: class.name, parent: parent.name });
            }
        }
    }

    /// Whatever a class or its parents have in any state must also be there without a state, and take and give the same.
    fn check_states(&mut self, id: ClassId) {
        let class = self.classes.class(id).name;
        let family = self.classes.family(id).filter(|(_, class)| class.progress == Progress::Linked);
        for (&state, functions) in family.flat_map(|(_, class)| &class.states) {
            for (&function, own) in functions {
                let plain = self.classes.method(id, Name::new(""), function);
                if plain.is_none_or(|(_, plain)| !plain.has_signature_of(own)) {
                    self.problems.push(LinkProblem::OnlyInState { function, state, class });
                }
            }
        }
    }
}

/// Finds what contradicts itself in a class, before any name is looked up.
fn check_object(object: &Object, problems: &mut Vec<LinkProblem>) {
    let class = object.name;
    let mut names = HashSet::new();
    for one in &object.structs {
        if !names.insert(one.name) {
            problems.push(LinkProblem::Duplicate { what: "property", name: one.name, class });
        }
        let mut members = HashSet::new();
        for member in &one.members {
            let (member, name) = (member, one.name);
            if !members.insert(member.name) {
                problems.push(LinkProblem::DuplicateMember { member: member.name, name, class });
            } else if let Value::Variable(_) = member.value {
                problems.push(LinkProblem::MemberStartIsVariable { member: member.name, name, class });
            }
        }
    }
    names.clear();
    for variable in &object.variables {
        if !names.insert(variable.name) {
            problems.push(LinkProblem::Duplicate { what: "variable", name: variable.name, class });
        } else if let Value::Variable(_) = variable.value {
            problems.push(LinkProblem::StartIsVariable { name: variable.name, class });
        }
    }
    names.clear();
    for property in &object.properties {
        if !names.insert(property.name) {
            problems.push(LinkProblem::Duplicate { what: "property", name: property.name, class });
        }
        if let Access::Functions { get, set } = &property.access {
            get.iter().chain(set).for_each(|function| check_native(property.name, function, problems));
        }
    }
    check_functions(object, problems);
}

fn check_functions(object: &Object, problems: &mut Vec<LinkProblem>) {
    let class = object.name;
    let (mut states, mut kept) = (HashSet::new(), Vec::new());
    for state in &object.states {
        let printable = if state.name.is_empty() { Name::new("<empty state>") } else { state.name };
        let is_new = states.insert(state.name);
        let (mut methods, mut globals) = (HashSet::new(), HashSet::new());
        for &(name, ref function) in &state.functions {
            check_native(name, function, problems);
            if methods.contains(&name) {
                problems.push(LinkProblem::DuplicateFunction { function: name, state: printable });
            } else if function.is_global && globals.contains(&name) {
                problems.push(LinkProblem::DuplicateGlobal(name));
            } else if function.is_global && !state.name.is_empty() {
                problems.push(LinkProblem::GlobalInState);
            } else if function.is_global {
                globals.insert(name);
            } else {
                methods.insert(name);
                if is_new {
                    kept.push((state.name, name, function));
                }
            }
        }
        if !is_new {
            problems.push(if state.name.is_empty() {
                LinkProblem::DuplicateEmptyState(class)
            } else {
                LinkProblem::Duplicate { what: "state", name: state.name, class }
            });
        }
    }
    if !states.contains(&Name::new("")) {
        problems.push(LinkProblem::NoEmptyState(class));
    }

    // Whether the game does it does not matter.
    let signature = |function: &script::Function| {
        let kinds: Vec<_> = function.parameters.iter().map(|parameter| parameter.kind).collect();
        (function.returns, kinds)
    };
    let quoted = |state: Name| if state.is_empty() { "<empty state>".to_owned() } else { format!("state \"{state}\"") };
    // The functions without a state come first.
    kept.sort_by_key(|(state, ..)| !state.is_empty());
    let mut first = HashMap::new();
    for (state, name, function) in kept {
        let &mut (other, known) = first.entry(name).or_insert((state, function));
        if signature(known) != signature(function) {
            let (state, other) = (quoted(state), quoted(other));
            problems.push(LinkProblem::StatesDiffer { function: name, state, other });
        }
    }
}

fn check_native(name: Name, function: &script::Function, problems: &mut Vec<LinkProblem>) {
    if function.is_native && !function.code.is_empty() {
        problems.push(LinkProblem::NativeCode(name));
    }
    if function.is_native && !function.locals.is_empty() {
        problems.push(LinkProblem::NativeLocals(name));
    }
}
