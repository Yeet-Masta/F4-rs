//! The scripts of the made-up game. They tell of everything that happens to them.

use super::{
    compiled::{Access, Class, Declared, Function, Property},
    deeds,
};

/// The scripts that forms can have.
pub const SCRIPTS: [&str; 5] = ["Lamp", "Heavy", "Switch", "Constant", "Lost"];

/// A class of the game with events that do nothing, as all of the game's are.
fn kind(name: &'static str, parent: &'static str, events: &[&str]) -> Class {
    let events = events.iter().map(|signature| Function::new(signature, "", "")).collect();
    Class { name, parent, states: vec![("", events)], ..Class::default() }
}

fn automatic(name: &'static str, kind: &'static str, variable: &'static str) -> Property {
    Property { name, kind, access: Access::Variable(variable, true, true) }
}

pub fn files() -> Vec<(String, Vec<u8>)> {
    let kinds = [
        kind("Form", "ScriptObject", &[]),
        kind(
            "ObjectReference",
            "Form",
            &["OnActivate(ObjectReference who, int number)", "OnLoad()", "OnText(string text)"],
        ),
        kind("Actor", "ObjectReference", &["OnDeath(int number)", "OnLoad()"]),
        kind("Quest", "Form", &["OnStage(int number)"]),
        kind("Alias", "ScriptObject", &[]),
        kind("ReferenceAlias", "Alias", &["OnActivate(ObjectReference who, int number)"]),
    ];
    let scripts = [lamp(), heavy(), switch(), constant(), lost(), guard(), slow()];
    kinds.into_iter().chain(scripts).chain(deeds::classes()).map(|class| (class.name.into(), class.file())).collect()
}

const WHO: &str = "int r, string s, None n, bool b, Var v, Var[] a, ScriptObject o";

fn function(signature: &str, code: &str) -> Function {
    Function::new(signature, WHO, code)
}

/// A reference with properties of all kinds.
fn lamp() -> Class {
    let variables: Vec<Declared> = vec![
        ("level", "int", "3"),
        ("owner", "Actor", ""),
        ("next", "Lamp", ""),
        ("steps", "int[]", ""),
        ("friends", "ObjectReference[]", ""),
        ("pair", "Lamp#Pair", ""),
        ("pairs", "Lamp#Pair[]", ""),
        ("label", "string", "\"dark\""),
        ("size", "float", "1.5"),
        ("lit", "bool", "true"),
        ("any", "Var", ""),
        ("const kind", "int", "4"),
        ("tuned", "int", "0"),
        ("visits", "int", "0"),
    ];
    let set = function(
        "Tuned(int value)",
        "CallStatic Game Tell r \"tuned\" value\nAssign tuned value\nCallMethod Help self n value",
    );
    let functions = vec![
        // While it is set, the object can call itself.
        function("Help(int value)", "AddInts visits visits value\nCallStatic Game Tell r \"help\" visits"),
        function(
            "OnInit()",
            "CallStatic Game Tell r \"init\" level\nAddInts visits visits 1\nCallStatic Game Ask r label tuned",
        ),
        function("OnActivate(ObjectReference who, int number)", ACTIVATED),
        function("OnText(string text)", "CallStatic Game Wait r text visits\nCallStatic Game Tell r text r"),
        function("Listen(string who, int number)", LISTEN),
        function(
            "ListenAgain(string who, int number)",
            "Cast o next\nCallMethod RegisterForRemoteEvent self b o \"OnActivate\"",
        ),
        function("ListenToNobody(string who, int number)", LISTEN_TO_NOBODY),
        function(
            "Forget(string who, int number)",
            "Cast o next\nCallMethod UnregisterForRemoteEvent self n o \"OnLoad\"\nCallMethod UnregisterForCustomEvent self n o \"Lamp_Blink\"",
        ),
        function(
            "ForgetAll(string who, int number)",
            "CallMethod UnregisterForAllRemoteEvents self n\nCallMethod UnregisterForAllCustomEvents self n",
        ),
        function("Blink(string who, int number)", BLINK),
        function("BlinkEmpty(string who, int number)", "CallMethod SendCustomEvent self n \"Lamp_Blink\" None"),
        function(
            "Ring(string who, int number)",
            "CallMethod Blink next n who number\nCallStatic Game Tell r who visits",
        ),
        function(
            "::remote_ObjectReference_OnActivate(ObjectReference sender, ObjectReference who, int number)",
            REMOTE,
        ),
        function(
            "::remote_ObjectReference_OnLoad(ObjectReference sender)",
            "Cast s sender\nCallStatic Game Tell r s visits",
        ),
        function("::remote_Actor_OnDeath(Actor sender, int number)", "Cast s sender\nCallStatic Game Tell r s number"),
        function("::remote_Lamp_Blink(Lamp sender, Var[] args)", BLINKED),
    ];
    Class {
        name: "Lamp",
        parent: "ObjectReference",
        variables,
        structs: vec![("Pair", vec![("x", "int", "7"), ("who", "ObjectReference", ""), ("f", "float", "")])],
        properties: vec![
            automatic("Level", "int", "level"),
            automatic("Owner", "Actor", "owner"),
            automatic("Next", "Lamp", "next"),
            automatic("Steps", "int[]", "steps"),
            automatic("Friends", "ObjectReference[]", "friends"),
            automatic("Pair", "Lamp#Pair", "pair"),
            automatic("Pairs", "Lamp#Pair[]", "pairs"),
            automatic("Label", "string", "label"),
            automatic("Size", "float", "size"),
            automatic("Lit", "bool", "lit"),
            automatic("Any", "Var", "any"),
            automatic("Kind", "int", "kind"),
            Property { name: "Visits", kind: "int", access: Access::Variable("visits", true, false) },
            Property { name: "Tuned", kind: "int", access: Access::Functions(None, Some(Box::new(set))) },
        ],
        states: vec![("", functions)],
        ..Class::default()
    }
}

/// Others get into the object between the calls.
const ACTIVATED: &str = r#"
    AddInts visits visits number
    Cast s who
    CallStatic Game Tell r s visits
    CallStatic Game Ask r "activated" number
    CallStatic Game Tell r "after" visits
"#;
const LISTEN: &str = r#"
    Cast o next
    CallMethod RegisterForRemoteEvent self b o "OnActivate"
    Cast r b
    CallStatic Game Tell r who r
    CallMethod RegisterForRemoteEvent self b o "OnLoad"
    CallMethod RegisterForRemoteEvent self b o "OnDeath"
    Cast r b
    CallStatic Game Tell r who r
    CallMethod RegisterForCustomEvent self n o "Lamp_Blink"
"#;
const LISTEN_TO_NOBODY: &str = r#"
    Cast o self
    CallMethod RegisterForRemoteEvent self b None "OnLoad"
    CallMethod RegisterForRemoteEvent self b o "OnInit"
    CallMethod RegisterForRemoteEvent self b o "OnNothing"
    Cast r b
    CallStatic Game Tell r who r
    CallMethod RegisterForCustomEvent self n None "Lamp_Blink"
    CallMethod RegisterForCustomEvent self n o "Lamp_Nothing"
    CallMethod UnregisterForRemoteEvent self n None "OnLoad"
    CallMethod UnregisterForCustomEvent self n None "Lamp_Blink"
"#;
const BLINK: &str = r#"
    ArrayCreate a 2
    Cast v number
    ArraySet a 0 v
    Cast v who
    ArraySet a 1 v
    CallMethod SendCustomEvent self n "Lamp_Blink" a
    ArrayClear a
    CallMethod SendCustomEvent self n "Lamp_Nothing" a
"#;
const BLINKED: &str = r#"
    Cast s sender
    CallStatic Game Tell r s visits
    Cast s args
    ArrayLength r args
    CallStatic Game Tell r s r
"#;
const REMOTE: &str = r#"
    Cast s sender
    CallStatic Game Tell r s number
    Cast s who
    CallStatic Game Ask r s visits
"#;

/// A lamp that does more, and calls what the lamp does.
fn heavy() -> Class {
    let functions = vec![
        function("OnInit()", "CallParent OnInit n\nCallStatic Game Tell r \"heavy\" visits"),
        function("OnDeath(int number)", "CallStatic Game Tell r \"never\" number"),
        function("::remote_Lamp_Blink(Lamp sender, Var[] args)", "CallStatic Game Tell r \"heavy blink\" weight"),
    ];
    Class {
        name: "Heavy",
        parent: "Lamp",
        variables: vec![("weight", "int", "9"), ("const metal", "int", "2")],
        properties: vec![automatic("Weight", "int", "weight"), automatic("Metal", "int", "metal")],
        states: vec![("", functions)],
        ..Class::default()
    }
}

/// Begins in a state, and its `OnInit` takes time.
fn switch() -> Class {
    let tell = |text: &str| format!("CallStatic Game Tell r \"{text}\" count");
    let on = vec![
        function("OnActivate(ObjectReference who, int number)", &(tell("off now") + "\nAssign ::State \"Off\"")),
        function("OnLoad()", &tell("loaded while on")),
    ];
    let off = vec![
        function(
            "OnInit()",
            "CallStatic Game Tell r \"switch\" count\nCallStatic Game Wait r \"switch\" count\nAddInts count count 1\nCallStatic Game Tell r \"switch\" count",
        ),
        function("OnActivate(ObjectReference who, int number)", &(tell("on now") + "\nAssign ::State \"On\"")),
    ];
    let broken = vec![function("OnLoad()", "")];
    let any = vec![
        function("OnInit()", &tell("never")),
        function("OnLoad()", "CallStatic Game Tell r \"broken now\" count\nAssign ::State \"Broken\""),
        function("OnActivate(ObjectReference who, int number)", &tell("broken")),
    ];
    Class {
        name: "Switch",
        parent: "ObjectReference",
        start_state: "Off",
        variables: vec![("count", "int", "0"), ("target", "Lamp", "")],
        properties: vec![automatic("Count", "int", "count"), automatic("Target", "Lamp", "target")],
        states: vec![("", any), ("On", on), ("Off", off), ("Broken", broken)],
        ..Class::default()
    }
}

/// Its variables never change, and it does not begin anew.
fn constant() -> Class {
    Class {
        name: "Constant",
        parent: "ObjectReference",
        is_const: true,
        variables: vec![("const number", "int", "5")],
        properties: vec![automatic("Number", "int", "number")],
        states: vec![("", vec![function("OnLoad()", "CallStatic Game Tell r \"constant\" number")])],
        ..Class::default()
    }
}

/// Extends a class that is not there.
fn lost() -> Class {
    Class { name: "Lost", parent: "Missing", ..Class::default() }
}

/// A script that only aliases can have.
fn guard() -> Class {
    let init = function("OnInit()", "CallStatic Game Tell r \"guard\" 1");
    Class { name: "Guard", parent: "ReferenceAlias", states: vec![("", vec![init])], ..Class::default() }
}

/// Two functions that take time set its properties.
fn slow() -> Class {
    let set = || {
        let code = "CallStatic Game Wait r \"set\" value\nAddInts count count value";
        Property {
            name: "First",
            kind: "int",
            access: Access::Functions(None, Some(Box::new(function("Set(int value)", code)))),
        }
    };
    let init = function("OnInit()", "CallStatic Game Tell r \"begins\" count");
    Class {
        name: "Slow",
        parent: "ObjectReference",
        variables: vec![("count", "int", "0")],
        properties: vec![set(), Property { name: "Second", ..set() }],
        states: vec![("", vec![init])],
        ..Class::default()
    }
}
