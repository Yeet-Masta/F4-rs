//! Saves of a made-up game. That all of this is as in the original is tested in `f4-oracle`, which needs the game.

use std::time::Duration;

use f4_formats::script::Operation;
use f4_save::{
    FormNumbers, Reader, Writer,
    scripts::{self, Callback, GameCallback, LatentCallback, ObjectNumber, Scripts, StackState, Thing},
};

use super::{
    super::{
        Machine,
        tests::{COOK, Kitchen, kitchen, machine, name, natives, run},
    },
    Keeper,
};
use crate::{Finished, Given, Handle, LoadProblem, Loaded, StackId, Ticket, Time, Value};

/// Results go to a stack of the game with the number of the ticket.
struct Tickets;

impl Keeper for Tickets {
    fn given(&self, _: Handle) -> Given<'_> {
        Given::default()
    }

    fn callback(&self, ticket: Ticket) -> Option<Callback> {
        let latent = LatentCallback { stack: ticket.0, wants_result: true };
        Some(Callback { kind: GameCallback::Latent(latent), waiting_calls: 1 })
    }

    fn ticket(&mut self, callback: &Callback) -> Option<Ticket> {
        if let GameCallback::Latent(latent) = &callback.kind { Some(Ticket(latent.stack)) } else { None }
    }
}

/// One frame, in which each stack gets one turn, and the update gets as much time as it needs.
fn frame(machine: &mut Machine, kitchen: &mut Kitchen) {
    let natives = natives();
    let mut now = Duration::ZERO;
    let mut clock = || {
        now += Duration::from_millis(1);
        now
    };
    machine.run_scripts(&natives, kitchen, Time::new(Duration::ZERO, &mut clock));
    machine.update(&natives, kitchen, Time::new(Duration::ZERO, &mut || Duration::ZERO));
}

/// Saves a machine. What it says also has to be the same after it was written and read.
fn save(machine: &mut Machine, kitchen: &mut Kitchen) -> Scripts {
    let saved = machine.save(&natives(), kitchen, &Tickets);
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    saved.write(&mut writer);
    let bytes = writer.finish();
    let read = Scripts::read(Reader::new(&bytes, &numbers, 68)).unwrap();
    assert!(read == saved, "{read:#?}\n{saved:#?}");
    saved
}

/// A new machine with what the save says.
fn load(saved: &Scripts, kitchen: &mut Kitchen) -> (Machine, Loaded) {
    let mut machine = Machine::default();
    let loaded = machine.load(&natives(), kitchen, &mut Tickets, saved);
    (machine, loaded)
}

/// Who said something, each time that another one begins to speak.
fn speakers(kitchen: &mut Kitchen) -> Vec<u32> {
    let mut speakers: Vec<_> = kitchen.said.drain(..).map(|(stack, _)| stack.0).collect();
    speakers.dedup();
    speakers
}

/// A machine in which three functions count and never end. Each has had its turn.
fn counting(kitchen: &mut Kitchen) -> Machine {
    let mut machine = machine(kitchen);
    for number in 0..3 {
        assert!(machine.run(kitchen, run(None, "Count", vec![Value::Integer(number * 1000)], number as u32)));
    }
    frame(&mut machine, kitchen);
    assert!(kitchen.said.is_empty());
    frame(&mut machine, kitchen);
    assert_eq!(speakers(kitchen), [0, 1, 2]);
    machine
}

#[test]
fn saving_turns_the_order_of_stacks_round() {
    let mut kitchen = kitchen();
    let mut machine = counting(&mut kitchen);
    let saved = save(&mut machine, &mut kitchen);
    // The one that had its last turn goes on first.
    assert_eq!(saved.machine.frozen, Some((3, 2)));
    let next: Vec<_> = saved.machine.stacks.iter().map(|stack| (stack.id, stack.next_frozen)).collect();
    assert_eq!(next, [(0, None), (1, Some(0)), (2, Some(1))]);

    // Nothing runs before the update. With that it is the same here and after loading.
    let (loaded, _) = load(&saved, &mut kitchen);
    for mut machine in [machine, loaded] {
        frame(&mut machine, &mut kitchen);
        assert!(speakers(&mut kitchen).is_empty());
        for _ in 0..2 {
            frame(&mut machine, &mut kitchen);
            assert_eq!(speakers(&mut kitchen), [2, 1, 0]);
        }
    }
}

#[test]
fn others_go_on_if_the_first_stack_is_lost() {
    let mut kitchen = kitchen();
    let mut saved = save(&mut counting(&mut kitchen), &mut kitchen);
    let first = saved.machine.stacks.iter_mut().find(|stack| stack.id == 2).unwrap();
    // It had two variables of its own and a parameter.
    first.frames.0[0].variables.pop();
    let (mut machine, loaded) = load(&saved, &mut kitchen);
    assert!(loaded.problems.contains(&LoadProblem::Stack(StackId(2))), "{:?}", loaded.problems);
    frame(&mut machine, &mut kitchen);
    frame(&mut machine, &mut kitchen);
    assert_eq!(speakers(&mut kitchen), [1, 0]);
}

/// A machine with a cook who waits for a pot, and the stack of that.
fn boiling(kitchen: &mut Kitchen) -> (Machine, StackId) {
    let mut machine = machine(kitchen);
    assert!(machine.run(kitchen, run(Some(COOK), "Wait", vec![], 7)));
    (0..3).for_each(|_| frame(&mut machine, kitchen));
    let stack = kitchen.boiling[0].stack();
    (machine, stack)
}

#[test]
fn a_wait_can_end_while_everything_stands_still() {
    let mut kitchen = kitchen();
    let (mut machine, stack) = boiling(&mut kitchen);
    save(&mut machine, &mut kitchen);
    machine.resume(&natives(), &mut kitchen, stack, Value::Integer(100));
    assert!(machine.is_running(stack));
    let saved = save(&mut machine, &mut kitchen);
    assert_eq!(saved.machine.returns.0, [scripts::Return { stack: stack.0, value: scripts::Value::Integer(100) }]);

    let (loaded, _) = load(&saved, &mut kitchen);
    for mut machine in [machine, loaded] {
        (0..3).for_each(|_| frame(&mut machine, &mut kitchen));
        assert_eq!(machine.take_finished(), [Finished { ticket: Ticket(7), value: Value::Integer(100) }]);
        assert!(!machine.is_running(stack));
    }
}

#[test]
fn a_stopped_stack_waits_for_its_object() {
    let mut kitchen = kitchen();
    let (mut machine, stack) = boiling(&mut kitchen);
    machine.resume(&natives(), &mut kitchen, stack, Value::Integer(5));
    save(&mut machine, &mut kitchen);

    let cook = machine.objects_on(COOK)[0];
    let other = StackId(stack.0 + 1);
    let set_inside = |machine: &mut Machine, inside| machine.heap.objects.get_mut(cook).unwrap().inside = inside;
    set_inside(&mut machine, Some(other));
    (0..3).for_each(|_| frame(&mut machine, &mut kitchen));
    assert!(machine.take_finished().is_empty());
    set_inside(&mut machine, None);
    (0..3).for_each(|_| frame(&mut machine, &mut kitchen));
    assert_eq!(machine.take_finished(), [Finished { ticket: Ticket(7), value: Value::Integer(5) }]);
}

#[test]
fn calls_wait_in_the_save() {
    let mut kitchen = kitchen();
    let mut machine = machine(&mut kitchen);
    assert!(machine.run(&mut kitchen, run(Some(COOK), "Wait", vec![], 7)));
    let saved = save(&mut machine, &mut kitchen);
    let [errand] = &saved.machine.errands.0[..] else { panic!("{:?}", saved.machine.errands) };
    let call = errand.call.as_ref().unwrap();
    assert_eq!([call.class, call.name].map(|id| saved.machine.texts.get(id).into_owned()), ["Cook", "Wait"]);
    assert_eq!(saved.machine.stacks[0].state, StackState::Running);

    let (mut machine, loaded) = load(&saved, &mut kitchen);
    assert_eq!(loaded.problems, []);
    assert_eq!(loaded.objects.len(), 1);
    (0..4).for_each(|_| frame(&mut machine, &mut kitchen));
    assert_eq!(speakers(&mut kitchen), [0]);
}

#[test]
fn a_script_that_is_gone_loses_its_stacks() {
    let mut kitchen = kitchen();
    let saved = save(&mut counting(&mut kitchen), &mut kitchen);
    kitchen.scripts.truncate(1);
    let (mut machine, loaded) = load(&saved, &mut kitchen);
    assert!(loaded.objects.is_empty() && machine.objects_on(COOK).is_empty());
    let class = LoadProblem::Type { what: "Objects", name: name("Cook") };
    let number = saved.machine.objects[0].number;
    let object = LoadProblem::Object { number, class: name("Cook"), thing: "ffff00000800".into() };
    for problem in [class, object, LoadProblem::Stack(StackId(0)), LoadProblem::Stack(StackId(2))] {
        assert!(loaded.problems.contains(&problem), "{problem} is not in {:#?}", loaded.problems);
    }
    assert!((0..3).all(|stack| !machine.is_running(StackId(stack))));
    frame(&mut machine, &mut kitchen);
    assert!(speakers(&mut kitchen).is_empty());
}

#[test]
fn a_function_goes_on_as_it_was() {
    let mut kitchen = kitchen();
    let saved = save(&mut counting(&mut kitchen), &mut kitchen);
    // The function does nothing now.
    let functions = &mut kitchen.scripts[1].objects[0].states[0].functions;
    let (_, count) = functions.iter_mut().find(|(function, _)| *function == name("Count")).unwrap();
    count.code.iter_mut().for_each(|instruction| {
        instruction.operation = Operation::Nothing;
        instruction.arguments = [].into();
    });
    let (mut machine, loaded) = load(&saved, &mut kitchen);
    let differs =
        |stack| LoadProblem::FunctionDiffers { function: "Cook..Count".into(), frame: 0, stack: StackId(stack) };
    assert_eq!(loaded.problems, [0, 1, 2].map(differs));
    frame(&mut machine, &mut kitchen);
    frame(&mut machine, &mut kitchen);
    assert_eq!(speakers(&mut kitchen), [2, 1, 0]);
}

/// An object on a thing that is gone stays, as it was before.
#[test]
fn objects_on_nothing_stay() {
    let mut kitchen = kitchen();
    let mut saved = save(&mut machine(&mut kitchen), &mut kitchen);
    saved.machine.objects[0].attached.as_mut().unwrap().thing = Thing(Handle::NONE);
    let (mut machine, loaded) = load(&saved, &mut kitchen);
    let object = loaded.objects[&saved.machine.objects[0].number];
    assert_eq!((machine.handle(object), machine.class_of(object)), (None, Some(name("Cook"))));
    let again = save(&mut machine, &mut kitchen);
    assert_eq!(again.machine.objects[0].attached, saved.machine.objects[0].attached);
    assert_eq!(machine.number_of(object), again.machine.objects[0].number);
    assert_ne!(machine.number_of(object), ObjectNumber(0));
}

/// The original refuses to load such a save.
#[test]
fn a_call_that_cannot_be_loaded_ends_its_stack() {
    let mut kitchen = kitchen();
    let mut machine = machine(&mut kitchen);
    assert!(machine.run(&mut kitchen, run(Some(COOK), "Wait", vec![], 7)));
    let mut saved = save(&mut machine, &mut kitchen);
    saved.machine.errands.0[0].call.as_mut().unwrap().class = saved.machine.texts.add("Nobody");
    let (machine, loaded) = load(&saved, &mut kitchen);
    assert!(loaded.problems.contains(&LoadProblem::Errand), "{:?}", loaded.problems);
    assert!(!machine.is_running(StackId(saved.machine.stacks[0].id)));
}

/// The original leaves such an object out, and then refuses to load the save.
#[test]
fn scripts_go_on_without_their_thing() {
    let mut kitchen = kitchen();
    let mut machine = counting(&mut kitchen);
    assert!(machine.run(&mut kitchen, run(Some(COOK), "Wait", vec![], 7)));
    machine.forget(COOK);
    let saved = save(&mut machine, &mut kitchen);
    assert!(matches!(&saved.machine.objects[..], [cook] if cook.attached.is_none()));
    let (mut machine, loaded) = load(&saved, &mut kitchen);
    assert_eq!(loaded.problems, []);
    (0..3).for_each(|_| frame(&mut machine, &mut kitchen));
    assert_eq!((speakers(&mut kitchen), kitchen.boiling.len()), (vec![2, 1, 0, 2, 1, 0, 3], 1));
}
