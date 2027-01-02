//! What happens to a thing whose body woke or came to rest: `FOIslandActivationListener` of the game gets made-up things, and
//! has to ask for the same as ours, in the same order.
//!
//! The listener only asks things and calls others. All that it calls is replaced here and writes down what it was asked for.

use std::{cell::RefCell, ffi::c_void};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_save::change::ReferenceChanges;
use f4_world::physics::rest::{self, Branch, Kind, Task, Thing};

/// What the game is told of the thing, and what it asked for.
struct Seen {
    thing: Thing,
    all_rest: bool,
    tasks: Vec<Task>,
}

thread_local! {
    static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) };
}

/// Stands for the addresses of the nodes with what moves and with people.
const MOVING: usize = 0x1000;
const ACTORS: usize = 0x2000;

fn with<R>(action: impl FnOnce(&mut Seen) -> R) -> R {
    // Other tests let whole worlds go on, in which nobody looks.
    SEEN.with_borrow_mut(|seen| {
        let nobody = || Seen { thing: CHAIR, all_rest: false, tasks: Vec::new() };
        action(seen.get_or_insert_with(nobody))
    })
}

fn note(task: Task) {
    with(|seen| seen.tasks.push(task));
}

/// A thing of which nothing special is known.
const CHAIR: Thing = Thing {
    kind: Kind::Other,
    is_in_settlement: false,
    is_animated: false,
    is_attached: false,
    branch: None,
    fades: false,
    is_always_updated: false,
    is_blurred: false,
    has_many_bodies: false,
};

/// What takes the places of functions of the game, each with the signature that it has as far as it matters.
mod stand_ins {
    use super::*;

    pub extern "win64" fn is_limp() -> bool {
        with(|seen| matches!(seen.thing.kind, Kind::Somebody { is_limp: true, .. }))
    }
    pub extern "win64" fn was_always_dead() -> bool {
        with(|seen| matches!(seen.thing.kind, Kind::Somebody { was_always_dead: true, .. }))
    }
    pub extern "win64" fn is_ash_pile() -> bool {
        with(|seen| seen.thing.kind == Kind::AshPile)
    }
    pub extern "win64" fn is_blurred() -> bool {
        with(|seen| seen.thing.is_blurred)
    }
    pub extern "win64" fn is_always_updated() -> bool {
        with(|seen| seen.thing.is_always_updated)
    }
    pub extern "win64" fn no() -> bool {
        false
    }
    pub extern "win64" fn moving() -> usize {
        MOVING
    }
    pub extern "win64" fn actors() -> usize {
        ACTORS
    }
    /// The `BSXFlags` of a model, which are what is found in place of them in the model itself.
    pub extern "win64" fn flags(model: usize) -> usize {
        if model == 0 { 0 } else { model + super::FLAGS }
    }
    pub unsafe extern "win64" fn look_at_bodies(_: usize, visitor: *const *mut bool) {
        // SAFETY: the visitor has the address of the answer.
        unsafe { (*visitor).write(with(|seen| seen.all_rest)) };
    }

    pub extern "win64" fn calm() {
        note(Task::Calm);
    }
    pub extern "win64" fn let_corpse_move(_: usize, moves: bool) {
        note(Task::LetCorpseMove(moves));
    }
    pub extern "win64" fn leave_rooms() {
        note(Task::LeaveRooms);
    }
    pub extern "win64" fn leave_box() {
        note(Task::LeaveBox);
    }
    pub extern "win64" fn move_to(_: usize, node: usize) {
        note(Task::MoveTo(if node == ACTORS { Branch::Actors } else { Branch::Moving }));
    }
    pub extern "win64" fn move_back() {
        note(Task::MoveTo(Branch::Still));
    }
    pub extern "win64" fn settle() {
        note(Task::Settle);
    }
    pub extern "win64" fn fix(model: usize, motion: i32) {
        assert_eq!(motion, 0);
        // The game does nothing either without a model.
        if model != 0 {
            note(Task::Fix);
        }
    }
    pub extern "win64" fn hold(_: usize, motion: i32) {
        assert_eq!(motion, 2);
        note(Task::Hold);
    }
    pub extern "win64" fn save(_: usize, changes: u32) {
        note(Task::Save(ReferenceChanges::from_bits_retain(changes)));
    }
    pub extern "win64" fn end_flight() {
        note(Task::EndFlight);
    }
    /// Virtual functions that give back the object itself, as all that ask whether it is of some class.
    pub extern "win64" fn itself(object: usize) -> usize {
        object
    }
    pub extern "win64" fn projectile(thing: usize) -> usize {
        with(|seen| if seen.thing.kind == Kind::Projectile { thing } else { 0 })
    }
    pub extern "win64" fn explosion(thing: usize) -> usize {
        with(|seen| if seen.thing.kind == Kind::Explosion { thing } else { 0 })
    }
    pub unsafe extern "win64" fn model(thing: *const Memory) -> usize {
        // SAFETY: the thing is made up below, and has the address of its model there.
        unsafe { (*thing).get(super::MODEL) }
    }
}

/// Where a made-up model has its `BSXFlags`, and a made-up thing the address of its model.
const FLAGS: usize = 0x800;
const MODEL: usize = 0x1000;
/// The bit of a model that fades and has to be updated even if one cannot see it.
const ALWAYS: u64 = 1 << 28;

fn replace(game: &mut Game) {
    use stand_ins::*;
    let all: [(usize, *const c_void); 22] = [
        (0x1_40d8_a160, is_limp as *const c_void),
        (0x1_403f_3ae0, was_always_dead as *const c_void),
        (0x1_4040_bbf0, is_ash_pile as *const c_void),
        (0x1_403f_3a90, is_blurred as *const c_void),
        (0x1_4040_82e0, is_always_updated as *const c_void),
        (0x1_41ba_4810, no as *const c_void),
        (0x1_4026_7610, moving as *const c_void),
        (0x1_403d_7990, actors as *const c_void),
        (0x1_41ca_def0, flags as *const c_void),
        (0x1_4063_2d90, look_at_bodies as *const c_void),
        (0x1_4063_c070, calm as *const c_void),
        (0x1_4063_c320, calm as *const c_void),
        (0x1_4063_c220, calm as *const c_void),
        (0x1_4063_c480, calm as *const c_void),
        (0x1_40e2_a350, let_corpse_move as *const c_void),
        (0x1_41cb_cb60, leave_rooms as *const c_void),
        (0x1_4048_0b20, leave_box as *const c_void),
        (0x1_403e_1000, move_to as *const c_void),
        (0x1_403e_0090, move_back as *const c_void),
        (0x1_40d5_86f0, settle as *const c_void),
        (0x1_41d7_0e90, fix as *const c_void),
        (0x1_41d7_ebe0, hold as *const c_void),
    ];
    // SAFETY: the stand-ins have the signatures of these functions, as far as they look at the arguments. No other test of
    // this program needs any of them.
    unsafe { all.into_iter().for_each(|(address, function)| game.replace(address, function)) };
}

/// A `TESObjectREFR`, with all that the listener looks at.
struct MadeUp {
    reference: Box<Memory>,
    model: Box<Memory>,
    loaded: Box<Memory>,
    /// What the others refer to.
    _rest: [Box<Memory>; 3],
}

impl MadeUp {
    const MOVES: u16 = 0x80;

    fn new(thing: &Thing, is_noted: bool) -> Self {
        const SOMEBODY: u8 = 0x41;
        const SCENERY: u8 = 0x24;
        const SETTLEMENT: u16 = 1 << 15;
        const ATTACHED: u16 = 1 << 13;
        const ANIMATED: u16 = 1 << 5;
        const FADES: u64 = 1 << 14;
        const LIMP: i32 = 8;

        let [mut reference, mut model, mut loaded, mut functions, mut base, mut other] =
            [(); 6].map(|()| Memory::new());
        for (slot, function) in [
            (0x20, stand_ins::itself as *const c_void),
            (0x30, stand_ins::itself as *const c_void),
            (0x68, stand_ins::save as *const c_void),
            (0x460, stand_ins::model as *const c_void),
            (0x5a0, stand_ins::explosion as *const c_void),
            (0x5b0, stand_ins::projectile as *const c_void),
            (0x6b0, stand_ins::end_flight as *const c_void),
        ] {
            functions.set(slot, function);
        }
        let is_somebody = matches!(thing.kind, Kind::Somebody { .. });
        base.set(0x1a, if thing.kind == Kind::Scenery { SCENERY } else { 0x20_u8 });
        let bits = [(thing.is_in_settlement, SETTLEMENT), (thing.is_attached, ATTACHED), (thing.is_animated, ANIMATED)];
        let bits = bits.iter().filter(|(is_set, _)| *is_set).fold(0, |all, (_, bit)| all | bit);
        loaded.set(0x20, bits | if is_noted { Self::MOVES } else { 0 });
        model.set(0, functions.address());
        model.set(
            0x28,
            match thing.branch {
                Some(Branch::Moving) => MOVING,
                Some(Branch::Actors) => ACTORS,
                Some(Branch::Still) | None => 0x3000,
            },
        );
        model.set(0x108, if thing.fades { FADES } else { 0 } | if is_noted { ALWAYS } else { 0 });
        model.set(FLAGS + 0x18, if thing.has_many_bodies { LIMP } else { 0 });
        reference.set(0, functions.address());
        reference.set(0x1a, if is_somebody { SOMEBODY } else { 0x40_u8 });
        reference.set(0xe0, base.address());
        reference.set(0xf0, loaded.address());
        // A cell and a process, at which nobody looks.
        other.set(0, 0_usize);
        reference.set(0x300, other.address());
        if thing.branch.is_some() {
            reference.set(0xb8, other.address());
            reference.set(MODEL, model.address());
        }
        Self { reference, model, loaded, _rest: [functions, base, other] }
    }
}

fn any_thing(random: &mut Random) -> Thing {
    let mut is = || random.below(2) == 0;
    let (is_limp, was_always_dead) = (is(), is());
    let mut thing = Thing {
        kind: Kind::Other,
        is_in_settlement: is(),
        is_animated: false,
        is_attached: false,
        branch: None,
        fades: is(),
        is_always_updated: is(),
        is_blurred: is(),
        has_many_bodies: is(),
    };
    (thing.is_animated, thing.is_attached) = (random.below(5) == 0, random.below(5) == 0);
    thing.kind = match random.below(7) {
        0 => Kind::Scenery,
        1 | 2 => Kind::Somebody { is_limp, was_always_dead },
        3 => Kind::Projectile,
        4 => Kind::Explosion,
        5 => Kind::AshPile,
        _ => Kind::Other,
    };
    thing.branch = [None, Some(Branch::Still), Some(Branch::Moving), Some(Branch::Actors)][random.below(4) as usize];
    // That is known from the model.
    thing.has_many_bodies &= thing.branch.is_some();
    thing
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_is_done_with_things_that_wake_and_rest() {
    /// How much is blurred, and what the listener asks whether it is there or what it says.
    const BLURRED: usize = 0x1_4672_1b30;
    const SHADERS: usize = 0x1_4672_1b70;
    const PLUGINS: usize = 0x1_458c_f080;
    const QUEUE: usize = 0x1_45ac_64f0;
    const ROOMS: usize = 0x238;

    let (mut game, mut random) = (game(), Random::new(11));
    replace(&mut game);
    let mut something = Memory::new();
    something.set(ROOMS, something.address());
    let mut counts = [0; 2];
    for round in 0..20_000 {
        let (thing, all_rest, wakes) = (any_thing(&mut random), random.below(2) == 0, random.below(2) == 0);
        let layer = [4, 20][random.below(2) as usize];
        let made_up = MadeUp::new(&thing, !wakes);
        // Now and then a body has no thing.
        let has_thing = wakes || random.below(10) != 0;
        let mut body = Memory::new();
        body.set(0x44, u32::from(layer) | 0x30000);
        body.set(0x88, something.address());
        SEEN.set(Some(Seen { thing, all_rest, tasks: Vec::new() }));
        // SAFETY: the signatures of `ReferenceActivated` and `ReferenceDeactivated`. The thing has what they look at, and
        // for the globals it is enough to be there.
        let blurred = unsafe {
            let all = [SHADERS, PLUGINS, QUEUE].map(|address| game.global::<usize>(address));
            let before = all.map(|global| global.replace(something.address()));
            game.global::<i32>(BLURRED).write(7);
            if wakes {
                let wake: unsafe extern "win64" fn(usize, bool) = game.function(0x1_4063_2530);
                wake(made_up.reference.address(), true);
            } else {
                let rest: unsafe extern "win64" fn(usize, usize) = game.function(0x1_4063_26f0);
                rest(if has_thing { made_up.reference.address() } else { 0 }, body.address());
            }
            all.into_iter().zip(before).for_each(|(global, before)| global.write(before));
            game.global::<i32>(BLURRED).read()
        };
        let mut theirs = SEEN.take().unwrap().tasks;
        if !wakes {
            // It lets go of four things one after the other.
            assert_eq!(theirs.drain(..4).collect::<Vec<_>>(), [Task::Calm; 4]);
            theirs.insert(0, Task::Calm);
        }

        let ours = if wakes { rest::wake(&thing) } else { rest::rest(has_thing.then_some(&thing), all_rest, layer) };
        // These are no calls in the original, but numbers and bits.
        let moves = made_up.loaded.get::<u16>(0x20) & MadeUp::MOVES != 0;
        let is_noted = |task: fn(bool) -> Task| {
            if wakes { ours.contains(&task(true)) } else { !ours.contains(&task(false)) }
        };
        assert_eq!(moves, is_noted(Task::NoteMoving), "{thing:?}: {ours:?}");
        let is_updated = made_up.model.get::<u64>(0x108) & ALWAYS != 0;
        assert_eq!(is_updated, is_noted(Task::UpdateAlways), "{thing:?}: {ours:?}");
        let expected = match (ours.contains(&Task::Blur), ours.contains(&Task::BlurNothing)) {
            (true, _) => 8,
            (false, true) => 0,
            (false, false) => 7,
        };
        assert_eq!(blurred, expected, "{thing:?}: {ours:?}");
        let is_call =
            |task: &Task| !matches!(task, Task::NoteMoving(_) | Task::UpdateAlways(_) | Task::Blur | Task::BlurNothing);
        let calls: Vec<_> = ours.iter().copied().filter(is_call).collect();
        assert_eq!(calls, theirs, "round {round}: {thing:?}, all rest: {all_rest}, wakes: {wakes}");
        counts[usize::from(wakes)] += calls.len();
    }
    println!("calls for what rests and for what wakes: {counts:?}");
}
