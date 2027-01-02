//! Packages, which say what people do.

use std::sync::OnceLock;

use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    package::{
        FlagChanges, InputValue, Package, PackageEvent, PackagePlace, PackageTarget, PlaceChoice, Procedure,
        ProcedureName, Step, StepKind, StepOrder, TargetChoice, TopicChoice,
    },
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records,
    conditions::{conditions, same_conditions},
    dialogue::keep_letters_of_occasions,
    field,
    furnishings::same_idles,
    labels::make_labels,
    raw, shown,
};

pub const SPECIAL: Special = Special { least_version, ..Special::NONE };

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        // Older ones have other numbers in `PKDT`.
        b"PACK" => 0x15,
        _ => 0,
    }
}

/// The function at this place of the table that a C++ object begins with.
///
/// # Safety
///
/// It must be such an object, whose table has so many functions.
unsafe fn method(object: &GameForm, place: usize) -> usize {
    // SAFETY: the caller vouches for it.
    unsafe { GameForm { address: object.get(0) }.get(place * 8) }
}

/// The name of its type that an object tells with the function at this place of its table.
///
/// # Safety
///
/// There must be such a function there.
unsafe fn type_name(object: &GameForm, place: usize) -> String {
    // SAFETY: the caller vouches for it.
    unsafe {
        let name = method(object, place);
        let name = game().function::<unsafe extern "win64" fn(usize) -> usize>(name)(object.address);
        game().text(name)
    }
}

fn same_package(ours: &Form<Package>, theirs: &GameForm) {
    let ours = &ours.data;
    same_conditions(&ours.conditions, &conditions(theirs, 0x60));
    let schedule = &ours.schedule;
    // SAFETY: the places and types are those of `TESPackage` and `TESCustomPackageData`.
    unsafe {
        assert_eq!((ours.flags, [ours.kind, ours.interrupt, ours.speed as i8]), (theirs.get(0x20), theirs.get(0x24)));
        assert_eq!([ours.behavior, ours.kind_flags], theirs.get::<[u16; 2]>(0x28));
        let [place, target] = theirs.get::<[u64; 2]>(0x38);
        assert_eq!(place, 0, "only older ones have a place here");
        assert!(target == 0 || ours.kind == 0, "nor a target, but for this kind the original makes an empty one");
        let days = [schedule.month, schedule.day_of_week, schedule.date, schedule.hour, schedule.minute];
        assert_eq!((days, schedule.minutes), (theirs.get(0x50), theirs.get(0x58)));
        assert_eq!((raw(ours.combat_style), raw(ours.quest)), theirs.get(0x68));
        match theirs.get(0x48) {
            0 => assert_eq!(ours.animations, None),
            address => same_idles(ours.animations.as_ref().unwrap(), address),
        }
        for (place, event) in [&ours.begin, &ours.end, &ours.change].into_iter().enumerate() {
            let PackageEvent { animation, topic } = event;
            let theirs = GameForm { address: theirs.address + 0x78 + place * 0x18 };
            assert_eq!(raw(*animation), theirs.get::<u64>(0));
            same_topic_choice(topic, theirs.get(0xc));
        }

        let theirs = GameForm { address: theirs.get(0x30) };
        assert_eq!((raw(ours.based_on), ours.version), (theirs.get(0x30), theirs.get(0x38)));
        assert_eq!((ours.inputs.len(), ours.next_input), (theirs.get::<u16>(0x18).into(), theirs.get(0x1a)));
        let [values, numbers] = theirs.get::<[usize; 2]>(8).map(|address| GameForm { address });
        for (place, input) in ours.inputs.iter().enumerate() {
            assert_eq!(input.number, numbers.get::<u8>(place));
            same_input(&input.value, &GameForm { address: values.get(place * 8) });
        }
        match theirs.get(0x20) {
            0 => assert_eq!(ours.procedures, None),
            address => same_step(ours.procedures.as_ref().unwrap(), &GameForm { address }),
        }
        let names: usize = theirs.get(0x28);
        let names = if names == 0 { Vec::new() } else { GameForm { address: names }.array::<[u64; 2]>(8) };
        assert_eq!(ours.input_names.len(), names.len());
        for (ours, theirs) in ours.input_names.iter().zip(&names) {
            assert!(shown(&ours.name).eq_ignore_ascii_case(&game().text((&raw const *theirs).addr())));
            assert_eq!((u64::from(ours.input), ours.is_public), (theirs[1] & 0xff, theirs[1] >> 8 & 0xff != 0));
        }
    }
}

pub fn same_topic_choice(ours: &TopicChoice, theirs: [u32; 2]) {
    // The original puts topics into the load order at once, and the test has none.
    match *ours {
        TopicChoice::Topic(topic) => assert_eq!([0, raw(topic) as u32 & 0xff_ffff], [theirs[0], theirs[1] & 0xff_ffff]),
        TopicChoice::Occasion(letters) => {
            assert_ne!(theirs[0], 0);
            // The test has something else in place of the function that looks for it.
            assert_eq!(letters, (!theirs[1]).to_le_bytes());
        }
    }
}

fn same_input(ours: &InputValue, theirs: &GameForm) {
    /// Where the function that tells the type is in the table of `IPackageData`.
    const TYPE_NAME: usize = 11;
    // SAFETY: the places and types are those of the classes made from `IPackageData`. Some have another base in front,
    // which does not count here.
    unsafe {
        let name = match *ours {
            InputValue::Bool(value) => {
                assert_eq!(value, theirs.get::<u64>(8) & 2 != 0);
                "Bool"
            }
            InputValue::Int(value) => {
                assert_eq!(value, theirs.get::<i32>(0x10));
                "Int"
            }
            InputValue::Float(value) => {
                assert_eq!(value.to_bits(), theirs.get::<u32>(0x10));
                "Float"
            }
            InputValue::Place(place) => {
                same_package_place(&place, &GameForm { address: theirs.get(0x10) });
                "Location"
            }
            InputValue::Reference(target) => {
                same_package_target(&target, &GameForm { address: theirs.get(0x10) });
                "SingleRef"
            }
            InputValue::Target(target) => {
                same_package_target(&target, &GameForm { address: theirs.get(0x10) });
                "TargetSelector"
            }
            InputValue::Topic(topic) => {
                same_topic_choice(&topic, theirs.get(0x10));
                "Topic"
            }
            InputValue::Objects(distance) => {
                assert_eq!(distance.to_bits(), theirs.get::<u32>(0x30));
                "ObjectList"
            }
        };
        assert_eq!(name, type_name(theirs, TYPE_NAME));
    }
}

fn same_package_place(ours: &PackagePlace, theirs: &GameForm) {
    let (kind, value) = match ours.at {
        PlaceChoice::Reference(link) => (0, raw(link)),
        PlaceChoice::Cell(link) => (1, raw(link)),
        PlaceChoice::Here => (2, 0),
        PlaceChoice::Start => (3, 0),
        PlaceChoice::Object(link) => (4, raw(link)),
        PlaceChoice::Kind(kind) => (5, kind.into()),
        PlaceChoice::Linked(link) => (6, raw(link)),
        PlaceChoice::First => (7, 0),
        PlaceChoice::Alias(alias) => (8, alias.into()),
        PlaceChoice::PlaceAlias(alias) => (9, alias.into()),
        PlaceChoice::Interrupt(what) => (10, what.into()),
        PlaceChoice::Input(input) => (11, input.into()),
        PlaceChoice::Myself => (12, 0),
        PlaceChoice::StartCell => (13, 0),
        PlaceChoice::Aliases(alias) => (14, alias.into()),
        PlaceChoice::Nowhere => (15, 0),
    };
    // SAFETY: the places and types are those of `PackageLocation`.
    unsafe {
        assert_eq!((kind, [ours.radius, ours.place_in_collection]), (theirs.get::<u8>(8).min(15), theirs.get(0xc)));
        // The original writes only as much as the kind has.
        let size = match kind {
            7 | 15 => return,
            11 => 0xff,
            0 | 5 | 8 | 9 | 10 | 14 => u32::MAX.into(),
            _ => u64::MAX,
        };
        assert_eq!(value, theirs.get::<u64>(0x18) & size);
    }
}

fn same_package_target(ours: &PackageTarget, theirs: &GameForm) {
    let (kind, value) = match ours.who {
        TargetChoice::Reference(link) => (0, raw(link)),
        TargetChoice::Object(link) => (1, raw(link)),
        TargetChoice::Kind(kind) => (2, kind.into()),
        TargetChoice::Linked(link) => (3, raw(link)),
        TargetChoice::Alias(alias) => (4, alias.into()),
        TargetChoice::Interrupt(what) => (5, what.into()),
        TargetChoice::Myself => (6, 0),
        TargetChoice::Keyword(link) => (7, raw(link)),
        TargetChoice::Aliases(alias) => (8, alias.into()),
        TargetChoice::Nobody => (9, 0),
    };
    // SAFETY: the places and types are those of `PackageTarget`.
    unsafe {
        assert_eq!((kind, ours.value), (theirs.get::<u8>(0).min(9), theirs.get(0x10)));
        let size = match kind {
            9 => return,
            2 | 4 | 5 | 8 => u32::MAX.into(),
            _ => u64::MAX,
        };
        assert_eq!(value, theirs.get::<u64>(8) & size);
    }
}

fn same_step(ours: &Step, theirs: &GameForm) {
    /// Where the function that tells the type is in the table of `IProcedureTreeItem`.
    const TYPE_NAME: usize = 6;
    same_conditions(&ours.conditions.list, &conditions(theirs, 8));
    // SAFETY: the places and types are those of the classes made from `IProcedureTreeItem`.
    unsafe {
        let name = type_name(theirs, TYPE_NAME);
        let steps = match &ours.what {
            StepKind::Procedure(procedure) => {
                assert_eq!(name, "Procedure");
                return same_procedure(procedure, &GameForm { address: theirs.get(0x10) });
            }
            StepKind::Steps(steps) => steps,
        };
        assert_eq!(name, format!("{:?}", steps.order));
        assert_eq!(steps.flags, theirs.get::<u32>(0x28));
        let changes = if steps.order == StepOrder::Simultaneous { theirs.get(0x30) } else { 0 };
        same_changes(steps.changes.as_ref(), changes);
        let children = theirs.array::<usize>(0x10);
        assert_eq!(steps.steps.len(), children.len());
        steps.steps.iter().zip(children).for_each(|(ours, address)| same_step(ours, &GameForm { address }));
    }
}

/// Compares with a `BGSProcedureBase`.
fn same_procedure(ours: &Procedure, theirs: &GameForm) {
    /// Where the function that tells how many inputs there are is in its table.
    const INPUTS: usize = 17;
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!(theirs.get::<usize>(0), procedure_class(ours.name.unwrap()));
        let inputs = method(theirs, INPUTS);
        let inputs = game().function::<unsafe extern "win64" fn(usize) -> u32>(inputs)(theirs.address);
        assert_eq!(ours.inputs.len(), inputs as usize);
        let our_inputs: Vec<u8> = ours.inputs.iter().map(|input| input.unwrap_or(u8::MAX)).collect();
        let their_inputs: Vec<u8> = theirs.array::<[u8; 8]>(8).iter().map(|input| input[0]).collect();
        assert_eq!(our_inputs, their_inputs);
        assert_eq!(ours.flags, theirs.get::<u32>(0x28));
        same_changes(ours.changes.as_ref(), theirs.get(0x30));
    }
}

/// Compares with a `BGSPackageFlagOverrides`, if there is one.
fn same_changes(ours: Option<&FlagChanges>, address: usize) {
    if address == 0 {
        return assert_eq!(ours, None);
    }
    let theirs = GameForm { address };
    let ours = ours.unwrap();
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        assert_eq!([ours.set, ours.unset], theirs.get::<[u32; 2]>(0));
        assert_eq!([ours.set_behavior, ours.unset_behavior], theirs.get::<[u16; 2]>(8));
        assert_eq!(ours.speed, theirs.get::<u8>(0xc));
    }
}

/// The table of functions that the game's objects for this procedure begin with.
fn procedure_class(name: ProcedureName) -> usize {
    static CLASSES: OnceLock<Vec<usize>> = OnceLock::new();
    let classes = CLASSES.get_or_init(|| {
        let class = |name: &ProcedureName| {
            let data = [
                field(Tag(*b"PKCU"), &[0; 12]),
                field(Tag(*b"XNAM"), &[0]),
                field(Tag(*b"ANAM"), b"Procedure\0"),
                field(Tag(*b"CITC"), &[0; 4]),
                field(Tag(*b"PNAM"), format!("{name:?}\0").as_bytes()),
            ];
            let form = game().load_form(Tag(*b"PACK"), 131, &data.concat());
            // SAFETY: the package has data, that a step, and that a procedure, which begins with the table.
            unsafe {
                [0x30, 0x20, 0x10, 0].into_iter().fold(form.address, |address, offset| GameForm { address }.get(offset))
            }
        };
        ProcedureName::ALL.iter().map(class).collect()
    });
    classes[name as usize]
}

/// The fields of a step with a procedure that has so many inputs.
fn procedure(kind: &str, inputs: u8) -> Vec<u8> {
    let mut data = field(Tag(*b"ANAM"), b"Procedure\0");
    data.extend(field(Tag(*b"CITC"), &[0; 4]));
    data.extend(field(Tag(*b"PNAM"), format!("{kind}\0").as_bytes()));
    data.extend(field(Tag(*b"FNAM"), &[1, 0, 0, 0]));
    data.extend((0..inputs).flat_map(|input| field(Tag(*b"PKC2"), &[input])));
    data
}

/// Packages of a kind that the files do not have, with their versions.
fn unusual_packages() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], data: &[u8]| field(Tag(*tag), data);
    let numbers = |tag: &[u8; 4], numbers: &[u32]| {
        part(tag, &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
    };
    let name = |tag: &[u8; 4], name: &str| part(tag, format!("{name}\0").as_bytes());
    let condition = numbers(b"CTDA", &[0; 8]);
    let changes = |number: u8| part(b"PFO2", &[number; 16]);
    // So many inputs and what it is based on.
    let begin = |inputs, based_on| numbers(b"PKCU", &[inputs, based_on, 1]);
    let steps = |order: &str, count| {
        [name(b"ANAM", order), numbers(b"CITC", &[0]), numbers(b"PRCB", &[count, count + 5])].concat()
    };
    let cases = vec![
        // Inputs without numbers, or with some, and without the number for the next one. Also without a value.
        (131, vec![begin(3, 0), name(b"ANAM", "Bool"), name(b"ANAM", "Topic"), name(b"ANAM", "Location")]),
        (
            131,
            vec![
                begin(2, 0),
                [name(b"ANAM", "Int"), numbers(b"CNAM", &[7]), name(b"ANAM", "Topic"), numbers(b"PDTO", &[0, 5])]
                    .concat(),
                part(b"UNAM", &[9]),
                procedure("Sit", 1),
            ],
        ),
        // Then a combat style, not a value. Also for one that is based on another, and one that has no inputs.
        (131, vec![begin(1, 5), name(b"ANAM", "Int"), part(b"XNAM", &[3]), numbers(b"CNAM", &[7])]),
        (131, vec![begin(0, 5), part(b"XNAM", &[3]), numbers(b"CNAM", &[7])]),
        (131, vec![begin(0, 0), part(b"XNAM", &[3]), procedure("Wait", 2), numbers(b"CNAM", &[7])]),
        // Steps in steps. Changes of flags are those of the last procedure, or else of the steps around it that end there.
        (
            131,
            vec![
                begin(0, 0),
                part(b"XNAM", &[0]),
                [steps("Simultaneous", 3), steps("Sequence", 2), steps("Simultaneous", 1), procedure("Sit", 1)]
                    .concat(),
                [changes(1), changes(2), procedure("Wait", 2), changes(3)].concat(),
                [steps("Stacked", 0), steps("Random", 1), procedure("Travel", 8), changes(5), changes(6)].concat(),
            ],
        ),
        (
            131,
            vec![
                begin(0, 0),
                part(b"XNAM", &[0]),
                [steps("Simultaneous", 2), steps("Simultaneous", 1), procedure("Sit", 1), changes(1), changes(2)]
                    .concat(),
                [procedure("Sit", 1), changes(3), changes(4)].concat(),
            ],
        ),
        (
            131,
            vec![
                [begin(0, 0), part(b"XNAM", &[0]), steps("Simultaneous", 1), steps("Simultaneous", 1)].concat(),
                [procedure("Sit", 1), changes(1), changes(2), changes(3)].concat(),
            ],
        ),
        // Steps after changes that do not belong to the last one, and after all.
        (
            131,
            vec![
                [begin(0, 0), part(b"XNAM", &[0]), steps("Simultaneous", 3), procedure("Sit", 1), changes(1)].concat(),
                [changes(2), procedure("Wait", 2), changes(3)].concat(),
            ],
        ),
        (131, vec![begin(0, 0), part(b"XNAM", &[0]), procedure("Sit", 1), procedure("Wait", 2), condition.clone()]),
        // Fewer inputs than there should be, with more numbers, or with two values.
        (131, vec![begin(3, 0), name(b"ANAM", "Int"), part(b"UNAM", &[4]), numbers(b"CNAM", &[7])]),
        (131, vec![begin(3, 0), name(b"ANAM", "Int"), part(b"UNAM", &[4]), procedure("Sit", 1)]),
        (131, vec![begin(1, 0), name(b"ANAM", "Int"), part(b"UNAM", &[4]), part(b"UNAM", &[5]), name(b"BNAM", "name")]),
        (131, vec![begin(1, 5), name(b"ANAM", "Int"), numbers(b"CNAM", &[7]), numbers(b"CNAM", &[8])]),
        // Steps of one that is based on another.
        (131, vec![begin(0, 5), part(b"XNAM", &[0]), procedure("Sit", 1), part(b"UNAM", &[4])]),
        // Conditions of steps, of which only so many count, and those of the package.
        (
            131,
            vec![
                condition.clone(),
                begin(0, 0),
                part(b"XNAM", &[0]),
                [name(b"ANAM", "Sequence"), numbers(b"CITC", &[2]), condition.clone(), condition.clone()].concat(),
                numbers(b"PRCB", &[1, 0]),
                [name(b"ANAM", "Procedure"), numbers(b"CITC", &[1]), condition.clone(), name(b"PNAM", "Done")].concat(),
                [part(b"UNAM", &[1]), name(b"BNAM", "name"), numbers(b"PNAM", &[2]), part(b"UNAM", &[2])].concat(),
                [numbers(b"PNAM", &[1]), condition.clone(), numbers(b"QNAM", &[5])].concat(),
            ],
        ),
        // What happens at a moment, and what comes behind it.
        (
            131,
            vec![
                [part(b"POBA", &[]), numbers(b"INAM", &[5]), numbers(b"PDTO", &[0, 6]), numbers(b"CNAM", &[7])]
                    .concat(),
                [part(b"POCA", &[]), numbers(b"PDTO", &[1, 0x4141_4141]), numbers(b"QNAM", &[8])].concat(),
                [part(b"POEA", &[]), numbers(b"INAM", &[9]), numbers(b"PDTO", &[1, 0x4141_4142])].concat(),
            ],
        ),
        (0x79, vec![part(b"PSDT", &[0xff, 3, 2, 1, 0, 0, 0, 0, 9, 0, 0, 0])]),
        (0x7a, vec![part(b"PSDT", &[0xff, 3, 2, 1, 0, 0, 0, 0, 9, 0, 0, 0])]),
        (131, vec![part(b"IDLF", &[1]), part(b"IDLC", &[2]), numbers(b"IDLA", &[5, 6]), numbers(b"IDLT", &[7])]),
        (131, vec![part(b"IDLC", &[3]), numbers(b"IDLA", &[5, 6])]),
    ];
    cases.into_iter().map(|(version, fields): (u16, Vec<Vec<u8>>)| (version, fields.concat())).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn packages_mean_the_same() {
    /// Tells the game's classes of what packages consist of. The game does it when it starts.
    const REGISTER_CLASSES: usize = 0x1_406b_2eb0;

    make_labels();
    keep_letters_of_occasions();
    // SAFETY: the signature is that of the original.
    unsafe {
        game().function::<unsafe extern "win64" fn()>(REGISTER_CLASSES)();
    }
    let texts = [b"ANAM", b"PNAM", b"BNAM", b"PKCU", b"PRCB", b"CITC", b"CTDA", b"CIS1", b"CIS2", b"IDLC"];
    compare_records::<Package>(&texts, &[], false, same_package);
    for (version, data) in unusual_packages() {
        compare_one(version, &data, same_package);
    }
    // Every procedure with too few and too many inputs.
    let begin = [field(Tag(*b"PKCU"), &[0; 12]), field(Tag(*b"XNAM"), &[0])].concat();
    for kind in ProcedureName::ALL {
        for inputs in [0, 1, 25] {
            compare_one(131, &[begin.clone(), procedure(&format!("{kind:?}"), inputs)].concat(), same_package);
        }
    }
}
