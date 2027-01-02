//! What the game's functions are replaced with: a trap that looks at what arrives, and gives back what the test wants.

use std::{arch::naked_asm, cell::RefCell, ffi::c_void};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_script::{Handle, Scripted, Value, ValueType};

use super::{
    original::{Original, Variable, get, text},
    table::Signature,
    world::{handle_at, memory},
};

/// What a function of the game gets for an argument.
#[derive(Clone, Debug, PartialEq)]
pub enum Arrived {
    /// A value that is no thing. Whole numbers and truth are here too.
    Value(Value),
    /// A thing of the game, or nothing.
    Thing(Option<Handle>),
    /// What can also be an item in an inventory.
    Carried { thing: Option<FormId>, owner: Option<FormId>, item: u16 },
    /// A script, or nothing.
    Script(Option<Scripted>),
}

/// What a function gives back.
#[derive(Clone, Copy, Debug)]
pub enum Given {
    /// As the processor has it.
    Plain(u64),
    /// Text or a script, which are both a pointer that counts its users.
    Counted(usize),
    Variable(Variable),
    /// A list of things or numbers, made by a function of the game.
    List {
        make: usize,
        items: *const u64,
        count: u32,
    },
}

/// A call that the test waits for.
pub struct Plan {
    pub original: *const Original<'static>,
    pub machine: usize,
    pub signature: Signature,
    pub given: Given,
}

/// What came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub receiver: Option<Arrived>,
    pub arguments: Vec<Arrived>,
    /// The stack that called, if the function is told.
    pub stack: Option<u32>,
}

thread_local! {
    pub static PLAN: RefCell<Option<Plan>> = const { RefCell::new(None) };
    pub static CALLS: RefCell<Vec<Call>> = RefCell::default();
}

/// What the processor has when a function begins.
#[repr(C)]
struct Registers {
    whole: [u64; 4],
    number: [u64; 4],
    /// All arguments. The first four have room there, but are in registers.
    stack: *const u64,
    answer: u64,
}

/// Takes any arguments, and gives what [`caught`] says both as a whole number and as one with a fraction.
#[unsafe(naked)]
pub unsafe extern "win64" fn trap() {
    naked_asm!(
        "push rbp",
        "mov rbp, rsp",
        "sub rsp, 0x80",
        "mov [rsp + 0x20], rcx",
        "mov [rsp + 0x28], rdx",
        "mov [rsp + 0x30], r8",
        "mov [rsp + 0x38], r9",
        "movsd [rsp + 0x40], xmm0",
        "movsd [rsp + 0x48], xmm1",
        "movsd [rsp + 0x50], xmm2",
        "movsd [rsp + 0x58], xmm3",
        "lea rax, [rbp + 0x10]",
        "mov [rsp + 0x60], rax",
        "lea rcx, [rsp + 0x20]",
        "call {caught}",
        "mov rax, [rsp + 0x68]",
        "movsd xmm0, [rsp + 0x68]",
        "leave",
        "ret",
        caught = sym caught,
    )
}

impl Registers {
    fn whole(&self, place: usize) -> u64 {
        // SAFETY: the game passed as many arguments as the signature says.
        self.whole.get(place).copied().unwrap_or_else(|| unsafe { *self.stack.add(place) })
    }

    fn number(&self, place: usize) -> f32 {
        let bits = self.number.get(place).copied().unwrap_or_else(|| self.whole(place));
        f32::from_bits(bits as u32)
    }

    /// Whether something was handed over as a copy on the stack, and not as a thing of the game.
    fn is_on_stack(&self, pointer: u64) -> bool {
        const NEAR: u64 = 0x1_0000;
        let stack = self.stack.addr() as u64;
        (stack..stack + NEAR).contains(&pointer)
    }
}

extern "win64" fn caught(registers: &mut Registers) {
    PLAN.with_borrow(|plan| {
        let Some(plan) = plan else { return eprintln!("nobody waits for this call") };
        let signature = &plan.signature;
        // Large answers go where the first argument says.
        let has_room = !signature.is_latent
            && match signature.result {
                ValueType::Text | ValueType::Any | ValueType::List(_) => true,
                ValueType::Object(class) => class == Name::new("ScriptObject"),
                _ => false,
            };
        let first = usize::from(has_room);
        let (stack, script) = if registers.whole(first) == plan.machine as u64 {
            (Some(registers.whole(first + 1) as u32), first + 2)
        } else {
            (None, first)
        };
        // Global functions get something in the place of the script that means nothing.
        let class = ValueType::Object(Name::new(&signature.class));
        let receiver = signature.is_method.then(|| arrived(plan, registers, script, &class));
        let arguments = signature.parameters.iter().zip(script + 1..);
        let arguments = arguments.map(|(kind, place)| arrived(plan, registers, place, kind)).collect();
        CALLS.with_borrow_mut(|calls| calls.push(Call { receiver, arguments, stack }));

        registers.answer = if signature.is_latent { 1 } else { answer(plan, registers.whole[0] as usize) };
    });
}

fn answer(plan: &Plan, room: usize) -> u64 {
    // SAFETY: the game has room for the answer, which it then owns. Each list is made by the function for its type.
    unsafe {
        match plan.given {
            Given::Plain(value) => return value,
            Given::Counted(pointer) => *(room as *mut usize) = pointer,
            Given::Variable(variable) => *(room as *mut Variable) = variable,
            Given::List { make, items, count } => {
                *(room as *mut Variable) = Variable::default();
                let array = [0, items.addr() as u64, u64::from(count), u64::from(count)];
                let make: unsafe extern "win64" fn(usize, *const u64, *const usize) = std::mem::transmute(make);
                make(room, array.as_ptr(), std::ptr::with_exposed_provenance(plan.machine));
            }
        }
    }
    room as u64
}

fn arrived(plan: &Plan, registers: &Registers, place: usize, kind: &ValueType) -> Arrived {
    let whole = registers.whole(place);
    Arrived::Value(match kind {
        ValueType::Integer => Value::Integer(whole as i32),
        ValueType::Bool => Value::Bool(whole as u8 != 0),
        ValueType::Number => Value::Number(registers.number(place)),
        ValueType::Text => Value::Text(text(whole as usize as *const usize).into()),
        // SAFETY: the plan is only there while the machine is. The game passes a variable of its own.
        ValueType::Any => unsafe { (*plan.original).value(&get(whole as usize, 0)) },
        ValueType::List(_) => Value::List(items_of(plan, whole as usize)),
        ValueType::Object(class) => return thing(registers, whole, *class),
        ValueType::None | ValueType::Struct(_) => panic!("no function of the game takes {kind:?}"),
    })
}

/// The items of a `Var[]`, as functions of the game get them out of what arrives.
fn items_of(plan: &Plan, list: usize) -> Vec<Value> {
    /// `ArrayWrapper::GetArrayCopy`.
    const COPY: usize = 0x1_413d_de40;
    // A `BSScrapArray`, in which the items and their number count here.
    let mut items = [0_usize; 4];
    // SAFETY: the signature of that function. The plan is only there while the machine is.
    unsafe {
        let copy: unsafe extern "win64" fn(usize, *mut usize, usize) = std::mem::transmute(COPY as *const c_void);
        copy(list, items.as_mut_ptr(), plan.machine);
        let [_, first, _, count] = items;
        (0..count as u32 as usize)
            .map(|index| (*plan.original).value(&get(first, index * size_of::<Variable>())))
            .collect()
    }
}

fn thing(registers: &Registers, pointer: u64, class: Name) -> Arrived {
    let place = pointer as usize;
    if class == Name::new("ScriptObject") {
        let script = (place != 0).then(|| Scripted {
            handle: Handle::from_bits(get(place, 0x20)),
            class: Name::new(&text((get::<usize>(place, 8) + 0x10) as _)),
        });
        return Arrived::Script(script);
    }
    // `Actor.DoCombatSpellApply` takes its spell by reference, and gets an empty one instead of none.
    const NO_SPELL: [usize; 2] = [0x1_45ad_dc50, 0x1_45ad_dd90];
    if NO_SPELL.contains(&place) {
        return Arrived::Thing(None);
    }
    if !registers.is_on_stack(pointer) {
        let handle = (place != 0)
            .then(|| handle_at(place).unwrap_or_else(|| panic!("{class} got {place:#x}, which is no thing")));
        return Arrived::Thing(handle);
    }
    let form = |place: usize| (place != 0).then(|| FormId(get(place, 0x14)));
    if class == Name::new("Form") {
        // One pointer for both: with a number, it is whoever carries the item.
        let (pointer, item) = (form(get(place, 0)), get::<u16>(place, 8));
        let (thing, owner) = if item == 0 { (pointer, None) } else { (None, pointer) };
        return Arrived::Carried { thing, owner, item };
    }
    Arrived::Carried { thing: form(get(place, 0)), owner: form(get(place, 8)), item: get(place, 0x10) }
}

/// Puts words where the game can read them.
pub fn keep(items: &[u64]) -> *const u64 {
    let kept = memory(items.len().max(1));
    for (index, &item) in items.iter().enumerate() {
        // SAFETY: there is a word for each.
        unsafe { *kept.add(index) = item as usize };
    }
    kept.cast()
}
