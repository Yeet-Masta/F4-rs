//! Bytes that are written by hand. Real saves are read and written again in `f4-oracle`, and there the game itself writes
//! and loads such bytes.

use f4_formats::script::Operation;
use f4_forms::FormId;

use super::{
    Argument, Callback, Deed, DelayedDeed, Destination, EventCallback, Freezing, GameCallback, LatentCallback,
    LongText, Machine, Movable, ObjectFlags, ObjectNumber, Scripts, StackState, TextId, Thing, Value, Waiting,
};
use crate::{
    FormNumbers, Reader, Writer,
    fields::{Field, Text},
};

/// The layout of saves of 1.10.984.
const LAYOUT: u8 = 68;
/// The form 14 of the game's own plugin.
const FORM: [u8; 3] = [0x40, 0, 0x14];

/// Reads something from the whole of some bytes, and expects that it gives the same bytes again. Nothing less is enough.
fn read_all<T: Field + std::fmt::Debug>(bytes: &[u8]) -> T {
    let mut numbers = FormNumbers::default();
    for length in 0..bytes.len() {
        let result = T::read(&mut Reader::new(&bytes[..length], &numbers, LAYOUT));
        assert!(result.is_err(), "{length} of {} bytes are enough: {result:?}", bytes.len());
    }
    let mut reader = Reader::new(bytes, &numbers, LAYOUT);
    let value = T::read(&mut reader).unwrap();
    reader.finish().unwrap();
    let mut writer = Writer::new(&mut numbers);
    value.write(&mut writer);
    assert_eq!(writer.finish(), bytes);
    value
}

fn words(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// A number of an object.
fn number(number: u64) -> [u8; 8] {
    number.to_le_bytes()
}

/// A class with a variable, an object that is in a function of it, and one that is on nothing.
fn cook() -> Vec<u8> {
    let texts = ["", "Cook", "ScriptObject", "pots", "int", "Boil", "busy", "cook"];
    let mut bytes = vec![3, 0];
    bytes.extend(words(&[texts.len() as u32]));
    for text in texts {
        bytes.extend((text.len() as u16).to_le_bytes());
        bytes.extend(text.as_bytes());
    }
    // A class that extends another one, with a variable, and no struct.
    bytes.extend(words(&[1, 0, 1, 2, 1, 3, 4]));

    // One object on a form, which comes from a plugin, and one on nothing. No structs and arrays.
    bytes.extend(words(&[1]));
    bytes.extend([&number(70)[..], &words(&[1]), &[0, 0, 0xff, 0xff], &FORM, &[1]].concat());
    bytes.extend(words(&[1]));
    bytes.extend([&number(71)[..], &words(&[1])].concat());
    bytes.extend(words(&[0, 0]));
    // The next stack is 9, and there is one, which waits for the game.
    bytes.extend([&words(&[9, 1, 8])[..], &[1]].concat());

    // The first object is ready and in a state, with stack 8 in it. Its variable is 5.
    bytes.extend([&number(70)[..], &[1 | 2 | 4 | 8], &words(&[6, 0, 8, 1]), &[3], &words(&[5])].concat());
    // The other one is broken, and its class had no variable then.
    bytes.extend([&number(71)[..], &[1], &words(&[0, 2, 0])].concat());

    // The stack waits, was told to stop, and returned text. It has begun, and another stack wants the result.
    bytes.extend([&words(&[8])[..], &[3, 1, 2], &words(&[3]), &[2, 0]].concat());
    bytes.extend([&[2][..], &words(&[6]), &[1], &words(&[1]), &number(0)].concat());
    // Its function has one variable, which is the parameter.
    bytes.extend([&words(&[1, 1])[..], &[2, 0], &words(&[1, 1, 5, 6])].concat());
    bytes.extend([&[3, 9][..], &words(&[4, 0, 0]), &[0], &[1, 0], &words(&[3, 4]), &[0, 0]].concat());
    // Two steps: whether a number is a cook, and a call of it with one argument.
    let is_cook = [&[36, 1][..], &words(&[3]), &[3], &words(&[7]), &[8], &words(&[1])].concat();
    let name = |kind: u8, text| [&[kind][..], &words(&[text])].concat();
    let call = [&[23][..], &name(2, 5), &name(1, 7), &name(1, 3), &[3], &words(&[1]), &[5, 1]].concat();
    bytes.extend([&[2, 0][..], &is_cook, &call].concat());
    // It is at the second one, in the first object.
    bytes.extend([&words(&[1])[..], &name(1, 1), &number(70), &[3], &words(&[4]), &[0]].concat());

    // One call is to be made, and nothing else waits. Nothing and a yes have four bytes as variables.
    bytes.extend([&words(&[1])[..], &[1], &words(&[8]), &[1]].concat());
    bytes.extend([&[1][..], &words(&[1, 5]), &[0], &words(&[0, 1]), &[5], &words(&[1])].concat());
    bytes.extend(words(&[0; 7]));
    bytes
}

#[test]
fn a_machine_is_read() {
    let machine: Machine = read_all(&cook());
    let text = |id| machine.texts.get(id).into_owned();
    let class = &machine.classes[0];
    let variable = &class.variables.0[0];
    let names = [class.name, class.parent, variable.name, variable.kind].map(text);
    assert_eq!(names, ["Cook", "ScriptObject", "pots", "int"]);

    let [cook, gone] = &machine.objects[..] else { panic!("{:?}", machine.objects) };
    let attached = cook.attached.as_ref().unwrap();
    assert_eq!((attached.thing, attached.is_from_plugin), (Thing(0xffff_0000_0014), true));
    assert_eq!((cook.number, text(cook.state), cook.inside), (ObjectNumber(70), "busy".into(), Some(8)));
    assert_eq!(cook.flags, ObjectFlags::CONSTRUCTED | ObjectFlags::VALID | ObjectFlags::INITIALIZED);
    assert_eq!(cook.variables.0, [Value::Integer(5)]);
    assert_eq!((&gone.attached, gone.inside, gone.properties_left), (&None, None, 2));

    let stack = &machine.stacks[0];
    assert_eq!((stack.id, stack.state, stack.freezing), (8, StackState::Latent, Freezing::Begun));
    assert_eq!((&stack.returned, machine.next_stack), (&Value::Text(TextId(3)), 9));
    let latent = LatentCallback { stack: 6, wants_result: true };
    assert_eq!(stack.callback, Some(Callback { kind: GameCallback::Latent(latent), waiting_calls: 1 }));
    let frame = &stack.frames.0[0];
    assert_eq!((text(frame.name), frame.state.map(text), frame.step), ("Boil".into(), Some("busy".into()), 1));
    let [is_cook, call] = &frame.function.code[..] else { panic!("{:?}", frame.function.code) };
    assert_eq!((is_cook.operation, call.operation), (Operation::Is, Operation::CallMethod));
    assert_eq!(is_cook.arguments[2], Argument::Type(TextId(1)));
    assert_eq!(call.arguments[3..], [Argument::Bool(true)]);
    assert_eq!(machine.errands.0[0].call.as_ref().unwrap().arguments.0, [Value::Bool(true)]);
}

/// Whatever is broken, reading ends and says so, or finds something that it can write again.
#[test]
fn broken_bytes_are_no_panic() {
    let bytes = cook();
    let numbers = FormNumbers::default();
    for place in 0..bytes.len() {
        for change in [1, 0x10, 0x80, 0xff] {
            let mut bytes = bytes.clone();
            bytes[place] ^= change;
            if let Ok(machine) = Machine::read(&mut Reader::new(&bytes, &numbers, LAYOUT)) {
                machine.write(&mut Writer::new(&mut FormNumbers::default()));
            }
        }
    }
}

#[test]
fn only_this_layout_is_read() {
    let numbers = FormNumbers::default();
    let problem = |bytes: &[u8]| Scripts::read(Reader::new(bytes, &numbers, LAYOUT)).unwrap_err().to_string();
    let old = problem(&[2, 0]);
    assert!(old.contains("the machine for scripts has layout 2"), "{old}");
    let invalid = problem(&[0xff, 0xff]);
    assert!(invalid.contains("was not saved"), "{invalid}");
    let waiting = problem(&[&cook()[..], &[16, 0]].concat());
    assert!(waiting.contains("what scripts wait for has layout 16"), "{waiting}");
}

#[test]
fn lists_of_what_waits_can_be_empty() {
    const LISTS: usize = 31;
    let bytes = [&[17, 0][..], &words(&[0; LISTS])].concat();
    assert_eq!(read_all::<Waiting>(&bytes), Waiting::default());
}

/// The bytes that each deed has behind its number and its stack, counted in the functions of the original that write them.
/// A form has 3, something that can be moved 5, and a place 12.
const DEEDS: [(u8, usize); 30] = [
    (0, 5 + 3 + 12 + 12 + 2),
    (1, 5),
    (2, 3 + 4),
    (3, 3 + 1),
    (4, 3 + 1),
    (5, 3),
    (6, 5 + 12),
    (7, 5 + 12),
    (8, 3 + 2),
    (9, 3),
    (10, 3),
    (11, 3 + 4),
    (12, 3 + 3 + 4 + 1),
    (13, 3 + 3),
    (15, 3 + 1),
    (16, 3 + 12 + 4),
    (17, 3 + 3),
    (18, 3 + 1),
    (19, 3 + 3 + 2 + 4 + 1),
    (20, 3),
    (21, 4 * 3),
    (22, 3 * 3),
    (23, 3 * 3 + 2 + 4 + 1),
    (24, 3 + 1),
    (25, 4 + 4),
    (26, 5),
    (27, 3),
    (28, 3 + 1),
    (29, 3 + 3 + 4 + 1),
    (30, 3 + 2 + 1),
];

#[test]
fn deeds_have_their_lengths() {
    for (kind, length) in DEEDS {
        let bytes = [&[kind][..], &words(&[12]), &vec![0; length]].concat();
        assert_eq!(read_all::<DelayedDeed>(&bytes).stack, 12);
    }
    let numbers = FormNumbers::default();
    for kind in [14, 31] {
        let bytes = [&[kind][..], &[0; 50]].concat();
        assert!(DelayedDeed::read(&mut Reader::new(&bytes, &numbers, LAYOUT)).is_err());
    }
}

/// The bytes have another value for each field, in the order in which the original writes them.
#[test]
fn deeds_have_their_fields_in_order() {
    let form = |number| [0x40, 0, number];
    let numbers = |first: f32| [0.0, 1.0, 2.0].map(|more| first + more);
    let floats = |numbers: &[f32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>();
    let [one, two, three, four] = [1, 2, 3, 4].map(FormId);
    let what = Movable { reference: one, item: 0x0201 };
    let movable = [&form(1)[..], &[1, 2]].concat();
    let count = words(&[300]);
    let place = Destination {
        target: two,
        offset: numbers(10.0),
        rotation: numbers(20.0),
        matches_rotation: true,
        is_exact: false,
    };
    let deeds = [
        (
            0,
            [&movable[..], &form(2), &floats(&[10.0, 11.0, 12.0, 20.0, 21.0, 22.0]), &[1, 0]].concat(),
            Deed::MoveTo { what: what.clone(), to: place },
        ),
        (6, [&movable[..], &floats(&numbers(5.0))].concat(), Deed::SetPosition { what, position: numbers(5.0) }),
        (8, [&form(1)[..], &[5, 1]].concat(), Deed::SetMotion { object: one, motion: 5, may_wake: true }),
        (
            12,
            [&form(1)[..], &form(2), &count, &[1]].concat(),
            Deed::DropItem { owner: one, item: two, count: 300, is_disabled: true },
        ),
        (13, [form(1), form(2)].concat(), Deed::AttachAshPile { actor: one, pile: two }),
        (
            16,
            [&form(1)[..], &floats(&[5.0, 6.0, 7.0, 0.5])].concat(),
            Deed::Push { object: one, direction: numbers(5.0), strength: 0.5 },
        ),
        (17, [form(1), form(2)].concat(), Deed::Reset { object: one, target: two }),
        (
            19,
            [&form(1)[..], &form(2), &[1, 2], &count, &[1]].concat(),
            Deed::AddItem { container: one, item: two, number: 0x0201, count: 300, is_silent: true },
        ),
        (
            21,
            [form(1), form(2), form(3), form(4)].concat(),
            Deed::Cast { spell: one, caster: two, target: three, culprit: four },
        ),
        (22, [form(1), form(2), form(3)].concat(), Deed::CastScroll { scroll: one, caster: two, target: three }),
        (
            23,
            [&form(1)[..], &form(2), &form(3), &[1, 2], &count, &[1]].concat(),
            Deed::RemoveItem {
                container: one,
                receiver: two,
                item: three,
                number: 0x0201,
                count: 300,
                is_silent: true,
            },
        ),
        (
            25,
            [&words(&[2])[..], b"ab", &words(&[6])].concat(),
            Deed::PlayVideo { name: LongText(Text((*b"ab").into())), flags: 6 },
        ),
        (
            29,
            [&form(1)[..], &form(2), &count, &[1]].concat(),
            Deed::RemoveComponent { container: one, component: two, count: 300, is_silent: true },
        ),
        (
            30,
            [&form(1)[..], &[1, 2, 1]].concat(),
            Deed::DropReference { reference: one, number: 0x0201, is_silent: true },
        ),
    ];
    for (kind, fields, deed) in deeds {
        let bytes = [&[kind][..], &words(&[12]), &fields].concat();
        assert_eq!(read_all::<DelayedDeed>(&bytes), DelayedDeed { stack: 12, deed });
    }
}

#[test]
fn the_game_waits_for_results() {
    let named = |name: &str, rest: &[u8]| [&words(&[name.len() as u32])[..], name.as_bytes(), rest].concat();
    let (scene, number) = (FormId(0x14), 0x0201);
    let long = [&FORM[..], &[1, 2, 0, 0]].concat();
    let callbacks = [
        (named("SceneResults", &FORM), EventCallback::Scene(scene)),
        (named("SceneActionResults", &long), EventCallback::SceneAction { scene, action: number }),
        (named("ScenePhaseResults", &long), EventCallback::ScenePhase { scene, phase: number }),
        (
            named("QuestStage", &[&FORM[..], &[1, 2, 7]].concat()),
            EventCallback::QuestStage { quest: scene, stage: 0x0201, item: 7 },
        ),
        (named("TopicInfo", &[]), EventCallback::Topic),
        (named("TerminalRunResults", &[]), EventCallback::Terminal),
    ];
    for (bytes, callback) in callbacks {
        assert_eq!(read_all::<EventCallback>(&bytes), callback);
    }
    assert_eq!(read_all::<LongText>(&named("misc", &[])), LongText(Text((*b"misc").into())));
}
