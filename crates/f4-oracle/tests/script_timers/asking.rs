//! The functions of `ScriptObject` with which scripts ask for something: those of the game, which are called as the
//! machine would do it, and those of the port.

use std::cell::LazyCell;

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_forms::FormId;
use f4_script::{
    Call, Handle, Natives, NoScript, Request, StackId, Surroundings, Value,
    native::{Outcome, Severity},
    registrations::{Registrations, functions},
    timers::Moment,
};
use proptest::{collection::vec, option, prelude::*};

use super::{
    games::Ours,
    theirs::{Given, Theirs, listeners},
    world::{
        ALIASES, BASES, COMPONENT, EFFECTS, FACTION, GONE, ITEM, KEYWORDS, LISTS, MESSAGE, PROJECTILES, THINGS,
        WEAPONS, facts, is_bound, is_item, is_reference, type_of,
    },
};

/// What a function takes.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// A script on anything.
    Script,
    /// A form.
    Form,
    /// A reference.
    Reference,
    /// An actor.
    Person,
    /// A time or a distance.
    Number,
    /// A whole number.
    Whole,
    /// A whole number that is never negative for the function.
    Count,
    Yes,
    /// The name of a menu, a node of a model or an event.
    Text,
}
use Kind::{Count, Form, Number, Person, Reference, Script as Scripted, Text, Whole, Yes};

/// The names of the functions, where the original has them, and what they take.
const FUNCTIONS: [(&str, usize, &[Kind]); 39] = [
    ("StartTimer", 0x1_413d_98a0, &[Number, Count]),
    ("StartTimerGameTime", 0x1_413d_99f0, &[Number, Count]),
    ("CancelTimer", 0x1_413d_6cd0, &[Count]),
    ("CancelTimerGameTime", 0x1_413d_6d60, &[Count]),
    ("RegisterForDistanceLessThanEvent", 0x1_413d_7ba0, &[Scripted, Scripted, Number]),
    ("RegisterForDistanceGreaterThanEvent", 0x1_413d_7dd0, &[Scripted, Scripted, Number]),
    ("UnregisterForDistanceEvents", 0x1_413d_a2e0, &[Scripted, Scripted]),
    ("RegisterForDetectionLOSGain", 0x1_413d_74a0, &[Person, Reference]),
    ("RegisterForDetectionLOSLost", 0x1_413d_7640, &[Person, Reference]),
    ("RegisterForDirectLOSGain", 0x1_413d_77e0, &[Reference, Reference, Text, Text]),
    ("RegisterForDirectLOSLost", 0x1_413d_79c0, &[Reference, Reference, Text, Text]),
    ("UnregisterForLOS", 0x1_413d_a6f0, &[Reference, Reference]),
    ("RegisterForPlayerSleep", 0x1_413d_8820, &[]),
    ("UnregisterForPlayerSleep", 0x1_413d_ab40, &[]),
    ("RegisterForPlayerWait", 0x1_413d_8a80, &[]),
    ("UnregisterForPlayerWait", 0x1_413d_ac60, &[]),
    ("RegisterForPlayerTeleport", 0x1_413d_8950, &[]),
    ("UnregisterForPlayerTeleport", 0x1_413d_abd0, &[]),
    ("RegisterForHitEvent", 0x1_413d_8000, &[Scripted, Scripted, Form, Form, Whole, Whole, Whole, Whole, Yes]),
    ("UnregisterForHitEvent", 0x1_413d_a440, &[Scripted, Scripted, Form, Form, Whole, Whole, Whole, Whole, Yes]),
    ("UnregisterForAllHitEvents", 0x1_413d_9c60, &[Scripted]),
    ("RegisterForMagicEffectApplyEvent", 0x1_413d_8440, &[Scripted, Scripted, Form, Yes]),
    ("UnregisterForMagicEffectApplyEvent", 0x1_413d_a870, &[Scripted, Scripted, Form, Yes]),
    ("UnregisterForAllMagicEffectApplyEvents", 0x1_413d_9d20, &[Scripted]),
    ("RegisterForRadiationDamageEvent", 0x1_413d_8bb0, &[Scripted]),
    ("UnregisterForRadiationDamageEvent", 0x1_413d_acf0, &[Scripted]),
    ("UnregisterForAllRadiationDamageEvents", 0x1_413d_9e70, &[]),
    ("RegisterForMenuOpenCloseEvent", 0x1_413d_8680, &[Text]),
    ("UnregisterForMenuOpenCloseEvent", 0x1_413d_a9e0, &[Text]),
    ("UnregisterForAllMenuOpenCloseEvents", 0x1_413d_9de0, &[]),
    ("RegisterForLooksMenuEvent", 0x1_413d_8310, &[]),
    ("UnregisterForLooksMenuEvent", 0x1_413d_a660, &[]),
    ("RegisterForTutorialEvent", 0x1_413d_91b0, &[Text]),
    ("UnregisterForTutorialEvent", 0x1_413d_afe0, &[Text]),
    ("RegisterForAnimationEvent", 0x1_413d_7080, &[Reference, Text]),
    ("UnregisterForAnimationEvent", 0x1_413d_a020, &[Reference, Text]),
    ("AddInventoryEventFilter", 0x1_413d_66c0, &[Form]),
    ("RemoveInventoryEventFilter", 0x1_413d_93d0, &[Form]),
    ("RemoveAllInventoryEventFilters", 0x1_413d_9340, &[]),
];

/// A script calls one of these functions.
#[derive(Clone, Debug)]
pub struct Question {
    function: usize,
    /// Who asks, or a script that is on nothing.
    listener: Option<usize>,
    /// From what the arguments are chosen.
    choices: Vec<u16>,
}

pub fn question() -> impl Strategy<Value = Question> {
    let listener = option::weighted(0.97, 0..listeners().len());
    (0..FUNCTIONS.len(), listener, vec(any::<u16>(), 9)).prop_map(|(function, listener, choices)| Question {
        function,
        listener,
        choices,
    })
}

/// Everything that a script can be on here.
fn handles() -> Vec<Handle> {
    let form = |&form: &FormId| Handle::Form(form);
    let things = THINGS.iter().chain(&THINGS).chain(&THINGS).map(form);
    things.chain(ALIASES).chain(ALIASES).chain(forms().iter().map(form)).chain([Handle::Form(GONE)]).collect()
}

fn forms() -> Vec<FormId> {
    let others = [ITEM, MESSAGE, FACTION, COMPONENT, LISTS[0].0, LISTS[1].0, THINGS[4]];
    [&WEAPONS[..], &WEAPONS, &PROJECTILES, &PROJECTILES, &EFFECTS, &EFFECTS, &KEYWORDS, &BASES, &others].concat()
}

/// The argument that a number stands for.
fn argument(kind: Kind, choice: u16) -> Given {
    const TEXTS: [&str; 8] =
        ["PipboyMenu", "DialogueMenu", "NoMenu", "Head", "", "footLeft", "OnCooking", "weaponFire"];
    const NUMBERS: [f32; 8] = [0.0, 0.1, 0.25, 3.0, 7.0, -1.0, f32::NAN, 1e30];
    const WHOLE: [i32; 6] = [-1, -1, 0, 1, 2, -7];

    /// One of these, or nothing in one of eight cases.
    fn one<T: Copy>(of: &[T], choice: u16) -> Option<T> {
        let choice = usize::from(choice);
        (!choice.is_multiple_of(8)).then(|| of[choice / 8 % of.len()])
    }
    let is_there = |form: &FormId| facts(|facts| facts.is_there(*form));
    let any = usize::from(choice);
    match kind {
        Scripted => Given::Script(one(&handles(), choice)),
        Form => Given::Form(one(&forms(), choice).filter(is_there)),
        Reference => Given::Form(one(&THINGS, choice).filter(is_there)),
        Person => Given::Form(one(&THINGS[..3], choice).filter(is_there)),
        Number => Given::Number(NUMBERS[any % NUMBERS.len()]),
        Whole | Count => Given::Whole(WHOLE[any % WHOLE.len()]),
        Yes => Given::Yes(!any.is_multiple_of(4)),
        Text => Given::Text(TEXTS[any % TEXTS.len()]),
    }
}

/// The value that the port gets for an argument.
fn value(kind: Kind, given: &Given) -> Value {
    let class = match kind {
        Scripted => "ScriptObject",
        Reference => "ObjectReference",
        Person => "Actor",
        _ => "Form",
    };
    let object = |handle| Value::Object { handle, class: Name::new(class) };
    match *given {
        Given::Script(handle) => handle.map_or(Value::None, object),
        Given::Form(form) => form.map_or(Value::None, |form| object(Handle::Form(form))),
        Given::Number(number) => Value::Number(number),
        Given::Whole(number) => Value::Integer(number),
        Given::Yes(yes) => Value::Bool(yes),
        Given::Text(text) => Value::Text(text.into()),
    }
}

thread_local! {
    static NATIVES: LazyCell<Natives<Ours>> = const { LazyCell::new(|| {
        let mut natives = Natives::default();
        functions::add_to(&mut natives);
        natives
    }) };
}

/// Lets a script wait with `Wait`, `WaitMenuMode` or `WaitGameTime` of the port.
pub fn wait(clock: usize, length: f32, stack: u32, ours: &mut Ours) {
    let mut complaints = Vec::new();
    let name = ["Wait", "WaitMenuMode", "WaitGameTime"][clock];
    let gave = NATIVES.with(|natives| {
        let native = natives.get(Name::new("Utility"), Name::new(name)).expect("the function");
        native.call(&mut Call::new(StackId(stack), &mut complaints), ours, None, vec![Value::Number(length)])
    });
    assert_eq!(gave, Ok(Outcome::Waiting));
    assert!(complaints.is_empty());
}

/// Calls a function on both sides. They have to give the same, and to say the same in the log.
pub fn ask(question: &Question, ours: &mut Ours, theirs: &Theirs<'_>) {
    let (name, address, kinds) = FUNCTIONS[question.function];
    let given: Vec<_> = kinds.iter().zip(&question.choices).map(|(&kind, &choice)| argument(kind, choice)).collect();
    let for_theirs: Vec<_> = kinds
        .iter()
        .zip(&given)
        .map(|(kind, given)| match given {
            // What hands the arguments over gives 0 for a negative one.
            Given::Whole(number) if matches!(kind, Count) => Given::Whole((*number).max(0)),
            _ => given.clone(),
        })
        .collect();
    let (theirs_said, theirs_gave) = theirs.ask(address, question.listener, &for_theirs);

    let listener = question.listener.map(|listener| ours.listeners[listener]);
    let script = f4_script::Scripted {
        handle: listener.map(|listener| listener.handle),
        class: listener.map_or(Name::new("Form"), |listener| listener.class),
    };
    let arguments = kinds.iter().zip(&given).map(|(&kind, given)| value(kind, given)).collect();
    let mut complaints = Vec::new();
    let gave = NATIVES.with(|natives| {
        let native = natives.get(Name::new("ScriptObject"), Name::new(name)).expect("the function");
        native.call(&mut Call::new(StackId(0), &mut complaints), ours, Some(script), arguments)
    });
    let said: Vec<_> = complaints
        .into_iter()
        .map(|complaint| {
            assert_eq!(complaint.severity, Severity::Error);
            // As the original writes it if no script runs.
            format!("error: {}\nstack:\n\t<empty stack>", complaint.text)
        })
        .collect();
    assert_eq!(said, theirs_said, "left is the port: {name}{given:?}");
    if let Ok(Outcome::Done(Value::Bool(gave))) = gave {
        assert_eq!(gave, theirs_gave, "left is the port: {name}{given:?}");
    } else {
        assert_eq!(gave, Ok(Outcome::Done(Value::None)), "{name}");
    }
}

/// The classes that the functions ask for, with the types of their forms.
const CLASSES: [(&str, u32); 9] = [
    ("FormList", 0x5e),
    ("Keyword", 0x4),
    ("Faction", 0xe),
    ("Weapon", 0x2b),
    ("Projectile", 0x33),
    ("MagicEffect", 0x15),
    ("Component", 0x8),
    ("Spell", 0x19),
    ("Actor", 0x41),
];

impl Surroundings for Ours {
    fn script(&mut self, _: Name) -> Result<Script, NoScript> {
        Err(NoScript::Missing)
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        // As the original's policy of the tests does it.
        format!("{:08X}", handle.map_or(Handle::NONE, Handle::bits))
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        Some(match handle {
            Handle::Form(form) => {
                let of_class = CLASSES.iter().any(|&(name, kind)| class == Name::new(name) && kind == type_of(form));
                of_class || class == Name::new("Form") || class == Name::new("ObjectReference") && is_reference(form)
            }
            Handle::Alias { .. } => {
                class == Name::new(if handle == ALIASES[2] { "RefCollectionAlias" } else { "ReferenceAlias" })
            }
            _ => false,
        })
    }

    fn is_there(&self, handle: Handle) -> bool {
        !matches!(handle, Handle::Form(form) if !facts(|facts| facts.is_there(form)))
    }
}

impl functions::Host for Ours {
    fn registrations(&mut self) -> (&mut Registrations, &mut Vec<Request>) {
        (&mut self.registrations, &mut self.requests)
    }

    fn now(&self) -> Moment {
        self.now
    }

    fn has_menu(&self, name: Name) -> bool {
        name != Name::new("NoMenu")
    }

    fn has_animations(&self, reference: FormId) -> bool {
        super::games::has_animations(reference)
    }

    fn is_player(&self, reference: Handle) -> bool {
        reference == Handle::Form(THINGS[0])
    }

    fn has_references(&self, form: FormId) -> bool {
        is_bound(form)
    }

    fn is_item(&self, form: FormId) -> bool {
        is_item(form)
    }
}
