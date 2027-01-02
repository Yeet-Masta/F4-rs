//! Calls each of the game's functions through the game's own machine, and hands the same values to the port.

use std::{
    collections::{HashMap, HashSet},
    env,
    ffi::c_void,
    fs,
    rc::Rc,
    sync::Arc,
};

use f4_core::{name::Name, random::Random};
use f4_forms::FormId;
use f4_oracle::game::game;
use f4_script::{
    Call as Caller, Carried, Class, FormOrItem, Handle, Limits, Machine, Natives, Reading, ReferenceOrItem, Scripted,
    Surroundings as _, Value, ValueType,
    value::{Answer as _, Argument as _},
};

use super::{
    classes, example,
    original::{self, Original, Variable, get, make_text},
    small_classes,
    table::{self, Signature},
    trap::{Arrived, CALLS, Call, Given, PLAN, Plan, keep},
    world::{OWNER, PLAIN, TAKEN, TAKEN_REFERENCE, THE_QUEST, World},
};

/// Numbers of plain types in the original.
const TEXT: usize = 2;
const INTEGER: usize = 3;
const NUMBER: usize = 4;
const BOOL: usize = 5;
const ANY: usize = 6;

/// A value of a script, for both.
#[derive(Clone, Debug)]
struct Both {
    theirs: Variable,
    ours: Value,
}

/// What a call was like that is the same in both.
struct Seen {
    is_called: bool,
    /// How many arguments were scripts that are on nothing.
    without_thing: u32,
}

/// The game with its functions, and the same things for the port.
struct Bench<'a> {
    original: Original<'a>,
    world: World,
    random: Random,
    handles: Vec<Handle>,
    /// Scripts on things, which are made only once.
    objects: HashMap<(Name, Option<Handle>), original::Object>,
    /// How many calls there were.
    calls: u32,
    /// The machine of the port, with functions that give things.
    machine: Machine,
    givers: Natives<World>,
}

impl Bench<'_> {
    /// A handle that a script of a class could have: mostly of the right kind and there, but not always.
    fn handle(&mut self, class: Name) -> Option<Handle> {
        let is_right = |handle: &Handle| self.world.is_kind(*handle, class) != Some(false);
        let wanted: Vec<_> = match self.random.below(8) {
            0 => return None,
            1 | 2 => self.handles.clone(),
            _ => self.handles.iter().copied().filter(is_right).collect(),
        };
        wanted.get(self.random.below(wanted.len() as u32) as usize).copied()
    }

    /// A script of a class on something, which counts one more user.
    fn object(&mut self, class: Name, handle: Option<Handle>) -> Variable {
        const COUNT: usize = 0x28;
        let original = &self.original;
        let object = *self.objects.entry((class, handle)).or_insert_with(|| {
            let object = original.object(&class).unwrap_or_else(|| panic!("no {class}: {:?}", original.log()));
            if let Some(handle) = handle {
                original.bind(object, handle.bits());
            }
            object
        });
        // SAFETY: the object counts its users there.
        unsafe { *((object.0 + COUNT) as *mut u32) += 1 };
        Variable { kind: get(object.0, 8), value: object.0 }
    }

    /// Something that a script could give for a type.
    fn value(&mut self, kind: &ValueType) -> Both {
        const NUMBERS: [i32; 6] = [0, 1, -1, i32::MIN, i32::MAX, i32::MIN + 1];
        const TEXTS: [&str; 4] = ["", "OnHit", "a longer text with spaces", "Ünïcode"];
        let plain = |kind, value| Variable { kind, value };
        match kind {
            ValueType::Integer => {
                let number = match self.random.below(3) {
                    0 => NUMBERS[self.random.below(6) as usize],
                    _ => self.random.number().cast_signed(),
                };
                Both { theirs: plain(INTEGER, number.cast_unsigned() as usize), ours: Value::Integer(number) }
            }
            ValueType::Number => {
                let number = self.random.between(-1000.0, 1000.0);
                Both { theirs: plain(NUMBER, number.to_bits() as usize), ours: Value::Number(number) }
            }
            ValueType::Bool => {
                let yes = self.random.below(2) == 1;
                Both { theirs: plain(BOOL, usize::from(yes)), ours: Value::Bool(yes) }
            }
            ValueType::Text => {
                let text = TEXTS[self.random.below(3) as usize];
                Both { theirs: plain(TEXT, make_text(text)), ours: Value::Text(text.into()) }
            }
            ValueType::Object(class) => {
                let handle = self.handle(*class);
                let theirs = self.object(*class, handle);
                // A variable without any object is another way to have nothing.
                let theirs = match handle {
                    None if self.random.below(2) == 0 => Variable { value: 0, ..theirs },
                    _ => theirs,
                };
                let ours = handle.map_or(Value::None, |handle| Value::Object { handle, class: *class });
                Both { theirs, ours }
            }
            ValueType::Any => {
                let kinds =
                    [ValueType::Integer, ValueType::Text, ValueType::Number, ValueType::Object(Name::new("Actor"))];
                let Both { theirs, ours } = match self.random.below(5) {
                    4 => Both { theirs: Variable::default(), ours: Value::None },
                    kind => self.value(&kinds[kind as usize]),
                };
                // SAFETY: the game frees it with `free` of the C library, as its own functions for memory are replaced.
                let inner = unsafe {
                    let inner = libc::malloc(size_of::<Variable>()).cast::<Variable>();
                    inner.write(theirs);
                    inner
                };
                Both { theirs: plain(ANY, inner.expose_provenance()), ours }
            }
            ValueType::List(element) => self.list(element),
            ValueType::None | ValueType::Struct(_) => panic!("no function takes {kind:?}"),
        }
    }

    fn list(&mut self, element: &ValueType) -> Both {
        /// How much more the number of a list is than that of what it has.
        const LIST: usize = 10;
        /// Where the machine makes lists, and where they have their items.
        const MAKE: usize = 25 * 8;
        const ITEMS: usize = 0x18;
        assert_eq!(*element, ValueType::Any, "functions take no other lists");
        let kind = ANY + LIST;
        let count = self.random.below(4);
        if count == 0 && self.random.below(2) == 0 {
            return Both { theirs: Variable { kind, value: 0 }, ours: Value::None };
        }
        let (machine, mut made) = (self.original.machine, 0_usize);
        // SAFETY: the signature of `CreateArray`.
        let is_made = unsafe {
            let make: unsafe extern "win64" fn(usize, *const usize, u32, *mut usize) -> bool =
                std::mem::transmute(get::<usize>(get(machine, 0), MAKE));
            make(machine, &raw const kind, count, &raw mut made)
        };
        assert!(is_made);
        let first: usize = get(made, ITEMS);
        let mut ours = Vec::new();
        for index in 0..count as usize {
            let item = self.value(element);
            // SAFETY: the list has as many items, and nobody else uses it yet.
            unsafe { *(first as *mut Variable).add(index) = item.theirs };
            ours.push(item.ours);
        }
        Both { theirs: Variable { kind, value: made }, ours: Value::List(ours) }
    }

    /// Something that a function could give for its type, and what it is for the port.
    fn answer(&mut self, signature: &Signature) -> (Given, Value) {
        if signature.is_latent {
            return (Given::Plain(1), Value::None);
        }
        // What is in the rest of a register means nothing.
        let noise = u64::from(self.random.number()) << 32;
        match &signature.result {
            ValueType::None => (Given::Plain(noise), ().into_value()),
            ValueType::Integer => {
                let number = self.random.number();
                (Given::Plain(noise | u64::from(number)), number.into_value())
            }
            ValueType::Number => {
                let number = self.random.between(-1e6, 1e6);
                (Given::Plain(noise | u64::from(number.to_bits())), number.into_value())
            }
            ValueType::Bool => {
                let yes = self.random.below(2) == 1;
                (Given::Plain(noise | u64::from(yes)), yes.into_value())
            }
            ValueType::Text => {
                let text = ["", "Mojave", "Diamond City"][self.random.below(3) as usize];
                (Given::Counted(make_text(text)), Arc::<str>::from(text).into_value())
            }
            ValueType::Any => {
                let Both { theirs, ours } = self.value(&ValueType::Integer);
                (Given::Variable(theirs), ours)
            }
            ValueType::Object(class) if *class == Name::new("ScriptObject") => {
                let handle = self.handle(*class);
                let script = handle.map(|handle| Scripted { handle: Some(handle), class: *class });
                let place = handle.map_or(0, |_| self.object(*class, handle).value);
                (Given::Counted(place), script.into_value())
            }
            ValueType::Object(class) => {
                let (place, handle) = self.thing_to_give(*class);
                (Given::Plain(place), self.given("Give", *class, vec![handle]))
            }
            ValueType::List(element) => self.list_to_give(element),
            ValueType::Struct(name) => panic!("no function gives {name}"),
        }
    }

    /// Something that is there and of the right kind, or nothing. And where the original has it.
    fn thing_to_give(&mut self, class: Name) -> (u64, Option<Handle>) {
        let found = self
            .handle(class)
            .filter(|&handle| self.world.is_kind(handle, class) == Some(true) && self.world.place(handle).is_some());
        (found.and_then(|handle| self.world.place(handle)).unwrap_or(0) as u64, found)
    }

    /// What scripts of the port get if a function gives these.
    fn given(&mut self, function: &str, class: Name, given: Vec<Option<Handle>>) -> Value {
        self.world.given = given;
        let function = Name::new(&format!("{function}{class}"));
        let value = self.machine.call_global(&self.givers, &mut self.world, Name::new("Giver"), function, Vec::new());
        let log = self.machine.take_log();
        assert!(log.is_empty(), "{log:?}");
        value
    }

    fn list_to_give(&mut self, element: &ValueType) -> (Given, Value) {
        /// `ArrayWrapper::ReplaceArray` for each type that functions give.
        const MAKERS: [(&str, usize); 4] = [
            ("Actor", 0x1_4139_4f80),
            ("Location", 0x1_413a_bd90),
            ("LocationRefType", 0x1_4141_fdf0),
            ("ObjectReference", 0x1_4141_ff50),
        ];
        const MAKE_NUMBERS: usize = 0x1_4141_fc60;
        let count = self.random.below(4);
        let (items, ours): (Vec<_>, Value);
        let make = match element {
            ValueType::Number => {
                let numbers: Vec<_> = (0..count).map(|_| self.random.between(-9.0, 9.0)).collect();
                // Two of them are in each word.
                items = numbers
                    .chunks(2)
                    .map(|pair| {
                        u64::from(pair[0].to_bits()) | pair.get(1).map_or(0, |next| u64::from(next.to_bits()) << 32)
                    })
                    .collect();
                ours = numbers.into_value();
                MAKE_NUMBERS
            }
            ValueType::Object(class) => {
                let handles: Vec<_>;
                (items, handles) = (0..count).map(|_| self.thing_to_give(*class)).unzip();
                ours = self.given("List", *class, handles);
                MAKERS.iter().find(|(name, _)| *class == Name::new(name)).expect("there is a maker").1
            }
            other => panic!("no function gives a list of {other:?}"),
        };
        (Given::List { make, items: keep(&items), count }, ours)
    }

    /// Lets the game's machine call a function. Gives what arrived, if it was called at all, and what came back.
    fn call(
        &mut self,
        signature: &Signature,
        script: Option<Variable>,
        arguments: &[Variable],
        given: Given,
    ) -> (Option<Call>, Value) {
        /// A call is begun in one update and ended in the next ones.
        const ROUNDS: u32 = 6;
        const TIME: f32 = 1e6;
        self.calls += 1;
        PLAN.set(Some(Plan {
            original: (&raw const self.original).cast(),
            machine: self.original.machine,
            signature: signature.clone(),
            given,
        }));
        CALLS.take();
        let object = script.map(|script| original::Object(script.value));
        self.original.start(self.calls, &signature.class, object, &signature.name, arguments);
        let (mut result, mut call) = (None, None);
        for _ in 0..ROUNDS {
            self.original.run_scripts(TIME);
            self.original.update(TIME);
            if let Some(found) = CALLS.take().pop() {
                if let (true, Some(stack)) = (signature.is_latent, found.stack) {
                    self.original.end_wait(stack, &Variable::default());
                }
                call = Some(found);
            }
            result = result.or(self.original.ended().pop());
            if result.is_some() {
                break;
            }
        }
        PLAN.set(None);
        let (number, result) = result.unwrap_or_else(|| panic!("{signature:?} did not end: {:?}", self.original.log()));
        assert_eq!(number, self.calls);
        (call, result)
    }

    /// Calls a function in the original on a thing, and compares what arrives with what the port makes of the same.
    fn compare(&mut self, signature: &Signature, handle: Option<Handle>, given: &[Both]) -> Result<Seen, String> {
        let class = Name::new(&signature.class);
        let script = signature.is_method.then(|| self.object(class, handle));
        let (answer, expected) = self.answer(signature);
        let theirs: Vec<_> = given.iter().map(|value| value.theirs).collect();
        let (call, result) = self.call(signature, script, &theirs, answer);

        let ours = ours(signature, Scripted { handle, class }, given, &self.world);
        let expected = if ours.is_some() { expected } else { Value::None };
        let mut seen = Seen { is_called: ours.is_some(), without_thing: 0 };
        let mut theirs = call.map(|call| (call.receiver, call.arguments));
        for argument in theirs.iter_mut().flat_map(|(_, arguments)| arguments) {
            // A `Value` cannot be a script that is on nothing, so the port gives nothing at all.
            if matches!(argument, Arrived::Script(Some(Scripted { handle: None, .. }))) {
                *argument = Arrived::Script(None);
                seen.without_thing += 1;
            }
        }
        if ours == theirs && is_same(&expected, &result) {
            return Ok(seen);
        }
        Err(format!(
            "{signature} on {handle:?} with {given:?}:\nours   {ours:?} {expected:?}\ntheirs {theirs:?} {result:?}"
        ))
    }

    /// Finds out how a function reads what it is given, by what arrives.
    fn learn(&mut self, signature: &mut Signature) {
        let right = |bench: &Self, class: Name| {
            let mut things = bench.handles.iter().copied();
            things.find(|&handle| {
                bench.world.is_kind(handle, class) != Some(false) && bench.world.place(handle).is_some()
            })
        };
        let script = signature.is_method.then(|| {
            let class = Name::new(&signature.class);
            let handle = right(self, class);
            self.object(class, handle)
        });
        let arguments: Vec<_> = signature
            .parameters
            .iter()
            .map(|kind| match kind {
                ValueType::Integer => Variable { kind: INTEGER, value: u32::MAX as usize },
                ValueType::Object(class) => {
                    let handle = right(self, *class);
                    self.object(*class, handle)
                }
                _ => self.value(kind).theirs,
            })
            .collect();
        let (given, _) = self.answer(signature);
        let (call, _) = self.call(signature, script, &arguments, given);
        let call = call.unwrap_or_else(|| panic!("{signature:?} is not called: {:?}", self.original.log()));
        let reading = |arrived: &Arrived| match arrived {
            Arrived::Value(Value::Integer(0)) => Reading::Unsigned,
            Arrived::Value(_) | Arrived::Thing(_) => Reading::Plain,
            Arrived::Carried { .. } => Reading::MaybeCarried,
            Arrived::Script(_) => Reading::Script,
        };
        signature.readings = call.arguments.iter().map(reading).collect();
        signature.receiver = call.receiver.as_ref().map(reading);
    }
}

/// What a function of the port gets.
fn arrives(kind: &ValueType, reading: Reading, value: Value, world: &World) -> Arrived {
    fn plain<T: f4_script::value::Argument + f4_script::value::Answer>(value: Value, world: &World) -> Arrived {
        Arrived::Value(T::from_value(value, world).expect("it has the right type").into_value())
    }

    match (kind, reading) {
        (ValueType::Integer, Reading::Unsigned) => plain::<u32>(value, world),
        (ValueType::Integer, _) => plain::<i32>(value, world),
        (ValueType::Number, _) => plain::<f32>(value, world),
        (ValueType::Bool, _) => plain::<bool>(value, world),
        (ValueType::Text, _) => plain::<Arc<str>>(value, world),
        (ValueType::Any, _) => plain::<Value>(value, world),
        (ValueType::List(_), _) => Arrived::Value(Value::List(Vec::from_value(value, world).expect("it is a list"))),
        (ValueType::Object(_), Reading::Script) => {
            Arrived::Script(Option::<Scripted>::from_value(value, world).expect("it is an object"))
        }
        (ValueType::Object(class), Reading::MaybeCarried) if *class == Name::new("Form") => {
            carried(match Option::<FormOrItem>::from_value(value, world).expect("it is an object") {
                None => (None, None),
                Some(FormOrItem::Form(form)) => (Some(form), None),
                Some(FormOrItem::Item(item)) => (None, Some(item)),
            })
        }
        (ValueType::Object(_), Reading::MaybeCarried) => {
            carried(match Option::<ReferenceOrItem>::from_value(value, world).expect("it is an object") {
                None => (None, None),
                Some(ReferenceOrItem::Reference(reference)) => (Some(reference), None),
                Some(ReferenceOrItem::Item { item, reference }) => (reference, Some(item)),
            })
        }
        (ValueType::Object(class), _) => classes::thing(*class, value, world),
        (ValueType::None | ValueType::Struct(_), _) => panic!("no function takes {kind:?}"),
    }
}

fn carried((thing, item): (Option<FormId>, Option<Carried>)) -> Arrived {
    Arrived::Carried { thing, owner: item.map(|item| item.owner), item: item.map_or(0, |item| item.item) }
}

/// Whether two results are the same for scripts. Which script on a thing it is, other tests look at.
fn is_same(ours: &Value, theirs: &Value) -> bool {
    match (ours, theirs) {
        (Value::Object { handle: ours, .. }, Value::Object { handle: theirs, .. }) => ours == theirs,
        (Value::List(ours), Value::List(theirs)) => {
            ours.len() == theirs.len() && ours.iter().zip(theirs).all(|(ours, theirs)| is_same(ours, theirs))
        }
        _ => ours == theirs,
    }
}

/// Runs `action` with all functions of the game, of which is known how they read what they get.
fn with_functions(action: impl FnOnce(&mut Bench<'_>, &[Signature])) {
    let mut game = game();
    World::replace_lookups(&mut game);
    let mut files = table::scripts();
    files.extend([classes::giver()]);
    let files = Rc::new(files);
    let original = Original::new(&mut game, Rc::clone(&files));
    let mut functions = table::register(&original);
    let named = functions.iter().flat_map(|function| {
        let mentioned = function.parameters.iter().chain([&function.result]).filter_map(|kind| match kind {
            ValueType::Object(class) => Some(*class),
            ValueType::List(element) => match **element {
                ValueType::Object(class) => Some(class),
                _ => None,
            },
            _ => None,
        });
        mentioned.chain([Name::new(&function.class)])
    });
    let world = World::new(&original, files, named);
    let handles = world.handles();
    let random = Random::new(7);
    let (machine, givers) = (Machine::new(&Limits::default()), classes::givers());
    let mut bench = Bench { original, world, random, handles, objects: HashMap::new(), calls: 0, machine, givers };
    for function in &mut functions {
        bench.learn(function);
    }
    action(&mut bench, &functions);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_game_has_these_functions() {
    with_functions(|_, functions| {
        // Whoever writes functions can look them up in the file that this names. It is the game's: never commit it.
        if let Some(file) = env::var_os("F4_NATIVES") {
            let lines: Vec<_> = functions.iter().map(Signature::to_string).collect();
            fs::write(file, lines.join("\n") + "\n").unwrap();
        }
        let count = |is_meant: &dyn Fn(&Signature) -> bool| functions.iter().filter(|&f| is_meant(f)).count();
        assert_eq!(functions.len(), 876);
        let counts = [
            count(&|function| function.is_immediate),
            count(&|function| function.is_latent),
            count(&|function| function.readings.contains(&Reading::Unsigned)),
            count(&|function| function.readings.contains(&Reading::MaybeCarried)),
            count(&|function| function.receiver == Some(Reading::MaybeCarried)),
            count(&|function| function.receiver == Some(Reading::Script)),
        ];
        assert_eq!(counts, [159, 55, 70, 3, 32, 57]);

        // Some whose types in the original are known from the names of its templates.
        let known =
            ["RefCollectionAlias.GetAt(Object<RefCollectionAlias>, u32) -> Option<Object<ObjectReference>> at once"];
        for line in known {
            assert!(functions.iter().any(|function| function.to_string().eq_ignore_ascii_case(line)), "{line}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_class_fits_the_game() {
    with_functions(|bench, functions| {
        let mut example = Natives::default();
        example::add_to(&mut example);
        assert_eq!(fitting(&example, functions), 6);

        // All that `f4_gameplay` has.
        let mut small_classes = Natives::<small_classes::World>::default();
        f4_gameplay::scripts::add_small_classes(&mut small_classes);
        assert_eq!(fitting(&small_classes, functions), 87);

        // The scripts of the game declare them like this, so the log has nothing to say.
        let mut machine = Machine::new(&Limits::default());
        machine.expect_natives(&small_classes);
        for (class, ..) in small_classes.iter() {
            assert!(machine.link(&mut bench.world, class), "{class}");
        }
        assert_eq!(machine.take_log(), []);
    });
}

/// Compares all functions of the port with those of the game, and whether none of their classes is missing. Gives how many
/// there are.
fn fitting<E>(natives: &Natives<E>, functions: &[Signature]) -> usize {
    let classes: HashSet<_> = natives.iter().map(|(class, ..)| class).collect();
    let wanted = functions.iter().filter(|function| classes.contains(&Name::new(&function.class)));
    for function in wanted.clone() {
        let native = natives.get(Name::new(&function.class), Name::new(&function.name));
        let native = native.unwrap_or_else(|| panic!("{function} is missing"));
        assert!(function.fits(native), "{function} is {native:?}");
    }
    // Nor does the port have one that the game does not know.
    assert_eq!(natives.iter().count(), wanted.clone().count());
    wanted.count()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_call_a_class() {
    with_functions(|bench, _| {
        let mut natives = Natives::default();
        example::add_to(&mut natives);
        let class = Name::new("RefCollectionAlias");
        let mut machine = Machine::new(&Limits::default());
        let world = &mut bench.world;
        let collection = machine.create(world, class).expect("the script of the game links");
        machine.bind(collection, Handle::Alias { quest: THE_QUEST, alias: 2 });
        let reference = |handle| Value::Object { handle, class: Name::new("ObjectReference") };
        let in_world = reference(Handle::Form(FormId(0x0100_0040)));
        let mut call = |function: &str, arguments: &[Value]| {
            machine.call_method(&natives, world, collection, Name::new(function), arguments.to_vec())
        };

        // A form that is no reference, one that is gone, and an item that never was a reference are nothing.
        for handle in [Handle::Form(FormId(0x0100_0040)), Handle::Form(THE_QUEST), PLAIN.handle(), TAKEN.handle()] {
            call("AddRef", &[reference(handle)]);
        }
        assert_eq!(call("GetCount", &[]), Value::Integer(2));
        assert_eq!(call("GetAt", &[Value::Integer(-5)]), in_world, "a negative number counts as 0");
        assert_eq!(call("GetAt", &[Value::Integer(1)]), reference(TAKEN.handle()), "somebody carries it");
        assert_eq!(call("GetAt", &[Value::Integer(2)]), Value::None);
        assert_eq!(call("Find", &[reference(TAKEN.handle())]), Value::Integer(1));
        call("RemoveRef", std::slice::from_ref(&in_world));
        assert_eq!(call("Find", &[in_world]), Value::Integer(-1));
        call("RemoveAll", &[]);
        assert_eq!(call("GetCount", &[]), Value::Integer(0));

        // The quest does not have this alias, so nothing is called.
        machine.bind(collection, Handle::Alias { quest: THE_QUEST, alias: 7 });
        let count = machine.call_method(&natives, world, collection, Name::new("GetCount"), Vec::new());
        assert_eq!(count, Value::None);
        let log: Vec<_> = machine.take_log().iter().map(|report| report.text(|_| String::new())).collect();
        assert!(log.iter().any(|line| line.contains("no native object bound to the script object")), "{log:?}");
    });
}

/// Functions can give a script itself, and not only what it is on. `CastAs` is the only one that does.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_script_comes_back() {
    with_functions(|bench, functions| {
        let signature = functions.iter().find(|function| function.name == "CastAs").expect("the game has it");
        let (base, actor) = (Name::new("ScriptObject"), Name::new("Actor"));
        let handle = Some(Handle::Form(OWNER));
        let receiver = bench.object(base, handle);
        let script = bench.object(actor, handle);
        let text = Variable { kind: TEXT, value: make_text("Actor") };
        let (_, theirs) = bench.call(signature, Some(receiver), &[text], Given::Counted(script.value));

        let mut natives = Natives::default();
        natives.class::<Base>().method(
            "CastAs",
            move |_: &mut Caller<'_>, _: &mut World, script: Scripted, _: Arc<str>| {
                Some(Scripted { class: actor, ..script })
            },
        );
        let mut machine = Machine::new(&Limits::default());
        let object = machine.create(&mut bench.world, base).expect("the script of the game links");
        machine.bind(object, Handle::Form(OWNER));
        let arguments = vec![Value::Text("Actor".into())];
        let ours = machine.call_method(&natives, &mut bench.world, object, Name::new("CastAs"), arguments);
        assert_eq!(ours, Value::Object { handle: Handle::Form(OWNER), class: actor });
        assert_eq!(ours, theirs);
    });
}

/// The class that all others extend.
enum Base {}

impl Class for Base {
    const NAME: &'static str = "ScriptObject";
}

/// What the original makes of a reference or item that the game hands to a script.
#[test]
#[ignore = "needs the game's executable and files"]
fn items_become_values() {
    /// `GameScript::CreateVarFromValue` for a `FormOrInventoryObj` and a `RefrOrInventoryObj`.
    const FROM_FORM: usize = 0x1_412c_65e0;
    const FROM_REFERENCE: usize = 0x1_412c_6850;
    with_functions(|bench, _| {
        let machine = bench.original.machine;
        let place = |form| bench.world.place(Handle::Form(form)).expect("it is there");
        let theirs = |function: usize, thing: [usize; 3]| {
            let mut made = Variable::default();
            // SAFETY: the signature of both. The second and third word are not read for a form.
            unsafe {
                let make: unsafe extern "win64" fn(*mut Variable, *const usize, usize) =
                    std::mem::transmute(function as *const c_void);
                make(&raw mut made, thing.as_ptr(), machine);
            }
            bench.original.value(&made)
        };
        let ours = |value: Value| match value {
            // As the machine does it when it gets the value.
            Value::Object { handle: Handle::Form(form), class } => {
                let handle = bench.world.item_of(form).map_or(Handle::Form(form), Carried::handle);
                Value::Object { handle, class }
            }
            other => other,
        };

        let in_world = FormId(0x0100_0040);
        let number = usize::from(PLAIN.item);
        let forms = [
            (None, [0, 0, 0]),
            (Some(FormOrItem::Form(THE_QUEST)), [place(THE_QUEST), 0, 0]),
            (Some(FormOrItem::Form(TAKEN_REFERENCE)), [place(TAKEN_REFERENCE), 0, 0]),
            (Some(FormOrItem::Item(PLAIN)), [place(OWNER), number, 0]),
        ];
        for (thing, words) in forms {
            assert!(is_same(&ours(thing.into_value()), &theirs(FROM_FORM, words)), "{thing:?}");
        }
        let item = |item, reference| Some(ReferenceOrItem::Item { item, reference });
        let references = [
            (None, [0, 0, 0]),
            (Some(ReferenceOrItem::Reference(in_world)), [place(in_world), 0, 0]),
            (item(PLAIN, None), [0, place(OWNER), number]),
            (item(TAKEN, Some(TAKEN_REFERENCE)), [place(TAKEN_REFERENCE), place(OWNER), usize::from(TAKEN.item)]),
        ];
        for (thing, words) in references {
            assert!(is_same(&ours(thing.into_value()), &theirs(FROM_REFERENCE, words)), "{thing:?}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_arrives_and_comes_back() {
    /// How often each function is called.
    const TIMES: u32 = 40;
    with_functions(|bench, functions| {
        let (mut refused, mut without_thing, mut differences) = (0, 0, Vec::new());
        for signature in functions {
            for _ in 0..TIMES {
                let handle = bench.handle(Name::new(&signature.class));
                let given: Vec<_> = signature.parameters.iter().map(|kind| bench.value(kind)).collect();
                match bench.compare(signature, handle, &given) {
                    Ok(seen) => {
                        refused += u32::from(!seen.is_called);
                        without_thing += seen.without_thing;
                    }
                    Err(difference) => differences.push(difference),
                }
            }
        }
        println!("{} calls, {refused} on nothing that is there", bench.calls);
        assert!(refused > 1000 && without_thing > 20, "{refused} on what is gone, {without_thing} without a thing");
        assert_none(&differences);
    });
}

/// Every handle that there is, for each way to read a thing of each class.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_thing_arrives_the_same() {
    with_functions(|bench, functions| {
        let (mut looked_at, mut differences) = (HashSet::new(), Vec::new());
        for signature in functions {
            let class = Name::new(&signature.class);
            let mut is_new = signature.receiver.is_some_and(|reading| looked_at.insert((class, reading)));
            for (kind, &reading) in signature.parameters.iter().zip(&signature.readings) {
                if let ValueType::Object(class) = kind {
                    is_new |= looked_at.insert((*class, reading));
                }
            }
            if !is_new {
                continue;
            }
            let right = |bench: &Bench<'_>| {
                bench.handles.iter().copied().find(|&handle| {
                    bench.world.is_kind(handle, class) != Some(false) && bench.world.place(handle).is_some()
                })
            };
            for handle in bench.handles.clone() {
                // Once on that thing, and once on one that is there, so that the arguments count.
                for receiver in [Some(handle), right(bench)] {
                    let mut given = Vec::new();
                    for kind in &signature.parameters {
                        given.push(match kind {
                            ValueType::Object(class) => {
                                let ours = Value::Object { handle, class: *class };
                                Both { theirs: bench.object(*class, Some(handle)), ours }
                            }
                            _ => bench.value(kind),
                        });
                    }
                    differences.extend(bench.compare(signature, receiver, &given).err());
                }
            }
        }
        println!("{} classes and ways to read them, {} calls", looked_at.len(), bench.calls);
        assert!(looked_at.len() > 60, "only {looked_at:?}");
        assert_none(&differences);
    });
}

fn assert_none(differences: &[String]) {
    let first = differences.iter().take(10).cloned().collect::<Vec<_>>().join("\n");
    assert!(differences.is_empty(), "{} differ:\n{first}", differences.len());
}

/// What the port hands to a function: what it is called on, and the arguments. Nothing if it is not called.
fn ours(
    signature: &Signature,
    script: Scripted,
    given: &[Both],
    world: &World,
) -> Option<(Option<Arrived>, Vec<Arrived>)> {
    let receiver = match signature.receiver {
        None => None,
        Some(Reading::Script) => Some(Arrived::Script(Some(script))),
        Some(reading) => {
            let value = script.handle.map_or(Value::None, |handle| Value::Object { handle, class: script.class });
            let receiver = arrives(&ValueType::Object(script.class), reading, value, world);
            if matches!(receiver, Arrived::Thing(None) | Arrived::Carried { thing: None, owner: None, .. }) {
                return None;
            }
            Some(receiver)
        }
    };
    let arguments = signature.parameters.iter().zip(&signature.readings).zip(given);
    let arguments = arguments.map(|((kind, &reading), value)| arrives(kind, reading, value.ours.clone(), world));
    Some((receiver, arguments.collect()))
}
